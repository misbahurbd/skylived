//! The Linux app: a surface behind the desktop icons, live weather, settings and links.
mod tray;
mod wayland;
mod watch;
mod x11;
use engine::{astro, render::{Gpu, View}, scene::Pack, signals::{self, Signal}, weather::{self, Weather, World}};
use raw_window_handle::{RawDisplayHandle, RawWindowHandle};
use serde_json::{json, Value};
use std::{io::{Read, Write}, os::unix::net::{UnixListener, UnixStream}, path::{Path, PathBuf}, sync::mpsc::{channel, Receiver, Sender}, time::{Duration, Instant}};

/// One screen to draw on.
pub struct Target { /** its number in `News` */ pub index: usize, pub display: RawDisplayHandle, pub window: RawWindowHandle, pub size: (u32, u32) }
/// What happened on the desktop since the last look.
#[derive(Default)]
pub struct News { pub quit: bool, pub rebuild: bool, pub click: bool, pub pointer: Option<(usize, [f32; 2])>,
    /// For each screen: nobody can see the wallpaper there.
    pub hidden: Vec<bool>,
    /// For each screen: it hasn't shown the last frame yet, and drawing another would hold up everything else.
    pub busy: Vec<bool> }
impl News {
    fn hides(&self, i: usize) -> bool { self.hidden.get(i).copied().unwrap_or(false) }
    fn waits(&self, i: usize) -> bool { self.busy.get(i).copied().unwrap_or(false) }
}
/// A way to sit behind the icons. Each windowing system has its own.
pub trait Desk {
    fn name(&self) -> &'static str;
    fn targets(&self) -> Vec<Target>;
    fn poll(&mut self) -> News;
    /// Screens were added, removed or resized: make the surfaces again.
    fn reopen(&mut self);
    /// A frame is about to be handed to this screen.
    fn showing(&mut self, _index: usize) {}
}
/// Mail for the main loop, from the network, other programs and the tray.
/// A weather report carries the number of the question it answers.
pub enum Msg { Event(Signal), Report(u64, Option<weather::Report>), Place(f64, f64, String), City(String), Note(String), Add(PathBuf), Toggle(String), Quit }

const HELP: &str = "Skylived: a living wallpaper that follows the real sky

  skylived                       start the wallpaper
  skylived city Sylhet           follow a city's weather, Sun and Moon
  skylived wallpaper haor-boat   change wallpaper (skylived list shows them)
  skylived weather Rain          Live, Clear, Partly cloudy, Cloudy, Rain, Thunderstorm, Fog, Snow, Windy
  skylived time Night            Now, Sunrise, Morning, Noon, Sunset, Night
  skylived toggle rain-on-glass  or: pointer, events, daily, best (full speed on battery), login
  skylived add file.sky          add a wallpaper
  skylived skylived://ping       open a link
  skylived quit

Options when starting: --allow-cpu draws without a graphics chip (slow), --seconds N stops by itself.
SKYLIVED_BACKEND=x11 or wayland picks the window type, SKYLIVED_GRAPHICS=vulkan or gl the driver.";

fn log(s: &str) { eprintln!("skylived: {s}"); }
fn home(var: &str, rest: &str) -> PathBuf { std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(rest)) }
fn socket() -> PathBuf { std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(|| home("XDG_CACHE_HOME", ".cache")).join("skylived.sock") }
/// Where this program is installed. After an update Linux adds " (deleted)" to the path of the copy still running.
fn program() -> PathBuf { let p = std::env::current_exe().unwrap_or("skylived".into()); let now = p.to_str().and_then(|s| s.strip_suffix(" (deleted)")).map(PathBuf::from); now.filter(|n| n.exists()).unwrap_or(p) }
fn own_folder() -> PathBuf { home("XDG_DATA_HOME", ".local/share").join("skylived/Wallpapers") }
fn resource(name: &str) -> Option<PathBuf> {
    let exe = program().parent().map(|d| d.join("../share/skylived"));
    exe.into_iter().chain([home("XDG_DATA_HOME", ".local/share").join("skylived"), "/usr/local/share/skylived".into(), "/usr/share/skylived".into(), "assets".into()]).map(|d| d.join(name)).find(|p| p.exists())
}
fn autostart() -> PathBuf { home("XDG_CONFIG_HOME", ".config").join("autostart/skylived.desktop") }
fn map(p: &Path) -> Result<memmap2::Mmap, String> { let f = std::fs::File::open(p).map_err(|e| format!("{}: {e}", p.display()))?; unsafe { memmap2::Mmap::map(&f) }.map_err(|e| e.to_string()) }
fn now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) }
/// Seconds since the computer started, counting time asleep, which `Instant` leaves out.
fn awake() -> f64 { unsafe { let mut t: libc::timespec = std::mem::zeroed(); libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut t); t.tv_sec as f64 + t.tv_nsec as f64 * 1e-9 } }
/// Seconds east of UTC, right now. Follows a change of time zone only after `tzset`.
fn zone() -> f64 { unsafe { let t = now() as libc::time_t; let mut o: libc::tm = std::mem::zeroed(); libc::localtime_r(&t, &mut o); o.tm_gmtoff as f64 } }

#[derive(Clone, PartialEq)]
pub struct Entry { pub path: PathBuf, pub id: String, pub name: String }
pub fn library() -> Vec<Entry> {
    let mut v: Vec<Entry> = vec![];
    // installed, or run from the project folder
    let ours = resource("bundled").map_or_else(|| vec!["assets/linux".into(), "assets/Wallpapers".into()], |d| vec![d]);
    for (dir, own) in ours.into_iter().map(|d| (d, false)).chain([(own_folder(), true)]) { let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "sky")).collect(); files.sort();
        for p in files { let Ok(m) = map(&p) else { continue };
            match Pack::read(&m) { Ok(k) if k.is_scene() && k.card.fits("linux") => keep(&mut v, Entry { path: p, id: k.card.id, name: k.card.name }, own), Ok(_) => {}, Err(e) => log(&format!("skipped {}: {e}", p.display())) } } }
    v
}

/// One wallpaper per id. The user's own file takes the place of one that came with the app.
fn keep(v: &mut Vec<Entry>, e: Entry, own: bool) {
    match v.iter_mut().find(|x| x.id == e.id) { None => v.push(e), Some(x) => if own && x.path.parent() != e.path.parent() { *x = e; } }
}

/// Settings, kept as a small JSON file in ~/.config/skylived.
struct Config { v: Value, path: PathBuf }
impl Config {
    fn load() -> Config { let path = home("XDG_CONFIG_HOME", ".config").join("skylived/config.json"); let v = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).filter(|v| v.is_object()).unwrap_or(json!({})); Config { v, path } }
    fn on(&self, k: &str, d: bool) -> bool { self.v[k].as_bool().unwrap_or(d) }
    fn set(&mut self, k: &str, x: Value) {
        self.v[k] = x; let tmp = self.path.with_extension("part");
        let r = self.path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(&tmp, format!("{:#}\n", self.v))).and_then(|_| std::fs::rename(&tmp, &self.path));
        if let Err(e) = r { log(&format!("settings not saved: {e}")); }
    }
}

/// (on battery, charge in percent). Read from the kernel, so it needs no desktop service.
fn power() -> (bool, Option<i64>) {
    let (mut mains, mut battery, mut using) = (None, None, false);
    for e in std::fs::read_dir("/sys/class/power_supply").into_iter().flatten().flatten() {
        let get = |n: &str| std::fs::read_to_string(e.path().join(n)).unwrap_or_default().trim().to_string();
        if get("scope") == "Device" { continue; } // a mouse or headset
        match get("type").as_str() { "Mains" | "USB" => if let Ok(x) = get("online").parse::<i32>() { mains = Some(mains.unwrap_or(false) || x == 1); },
            "Battery" => { battery = battery.or(get("capacity").parse().ok()); using |= get("status") == "Discharging"; } _ => {} }
    }
    (battery.is_some() && mains.map_or(using, |m| !m), battery)
}
/// IPv4 first: many home networks have an IPv6 route that leads nowhere, and waiting for it takes long.
fn web(url: &str) -> Option<String> {
    use ureq::config::IpFamily; [IpFamily::Ipv4Only, IpFamily::Any].into_iter().find_map(|f| { let a: ureq::Agent = ureq::Agent::config_builder().ip_family(f).timeout_global(Some(Duration::from_secs(20))).build().into(); a.get(url).call().ok()?.body_mut().read_to_string().ok() })
}
fn escape(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }

/// The command without the start options, wherever those stand.
fn words(a: &[String]) -> Vec<String> { let mut skip = false; a.iter().filter(|x| { if std::mem::take(&mut skip) { return false; } skip = *x == "--seconds"; !skip && *x != "--allow-cpu" }).cloned().collect() }
/// Turns command-line words into one line for the running app.
fn request(a: &[String]) -> Option<String> {
    let rest = a.get(1..).unwrap_or(&[]).join(" ");
    Some(match a.first()?.as_str() {
        "quit" => "quit".into(), x if x.starts_with("skylived://") => x.into(),
        "wallpaper" if !rest.is_empty() => format!("skylived://wallpaper?name={}", escape(&rest)),
        k @ ("weather" | "time") if !rest.is_empty() => format!("skylived://{k}?set={}", escape(&rest)),
        k @ ("city" | "toggle") if !rest.is_empty() => format!("{k} {rest}"),
        "add" if !rest.is_empty() => format!("add {}", std::fs::canonicalize(&rest).ok()?.display()),
        x if x.ends_with(".sky") => format!("add {}", std::fs::canonicalize(x).ok()?.display()), _ => return None })
}
fn understand(line: &str) -> Option<Msg> {
    let l = line.trim(); if l.starts_with("skylived://") { return signals::from_link(l).map(Msg::Event); }
    let (k, r) = l.split_once(' ').unwrap_or((l, "")); match k { "quit" => Some(Msg::Quit), "city" => Some(Msg::City(r.into())), "toggle" => Some(Msg::Toggle(r.into())), "add" => Some(Msg::Add(r.into())), _ => None }
}
/// Held for as long as this copy runs, so there is never a second one. The system lets go of it even after a crash.
struct Only(#[allow(dead_code)] Option<std::fs::File>);
impl Only {
    /// None when another copy has it.
    fn take(p: &Path) -> Option<Only> {
        use std::os::fd::AsRawFd; if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); }
        let f = match std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(p) { Ok(f) => f, Err(e) => { log(&format!("{}: {e}", p.display())); return Some(Only(None)); } };
        if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 { return Some(Only(Some(f))); }
        if std::io::Error::last_os_error().kind() == std::io::ErrorKind::WouldBlock { None } else { Some(Only(None)) }
    }
}
/// Takes the socket away when this copy ends, while it still holds the lock.
struct Door(#[allow(dead_code)] Only);
impl Drop for Door { fn drop(&mut self) { let _ = std::fs::remove_file(socket()); } }
fn listen(tx: Sender<Msg>) {
    let p = socket(); let _ = std::fs::remove_file(&p); let l = match UnixListener::bind(&p) { Ok(l) => l, Err(e) => return log(&format!("commands are off: {e}")) };
    std::thread::spawn(move || for s in l.incoming().flatten() {
        let _ = s.set_read_timeout(Some(Duration::from_secs(1))); let mut t = String::new(); let _ = (&s).take(8192).read_to_string(&mut t);
        let r = match understand(&t) { Some(m) => { let _ = tx.send(m); "ok\n" } None => "not understood\n" }; let _ = (&s).write_all(r.as_bytes()); });
}

/// With several screens, one that holds us up this long gets a pause, so the others stay smooth.
/// A covered screen takes a frame about once a second and queues two, so after the pause it is ready again.
const SLOW: Duration = Duration::from_millis(250);
const PAUSE: Duration = Duration::from_millis(2500);
struct Out { index: usize, surface: wgpu::Surface<'static>, conf: wgpu::SurfaceConfiguration, view: View, drawn: Option<Instant>, pause: Option<Instant> }
struct App { inst: wgpu::Instance, adapter: wgpu::Adapter, gpu: Gpu, format: wgpu::TextureFormat, outs: Vec<Out>, world: World, cfg: Config, tx: Sender<Msg>, rx: Receiver<Msg>,
    lib: Vec<Entry>, current: String, next: Option<PathBuf>, place: String, label: String, known: bool, first: bool, fetch_at: Option<Instant>, power_at: Option<Instant>, plugged: Option<bool>, low: bool, saver: bool, day: i64, redo: Option<Instant>, tries: u32, asked: u64, report: Option<weather::Report>,
    weather_pick: Option<String>, time_pick: String, moment: Option<(String, i64, f64)>, last: f64, frames: u64 }

fn surface(inst: &wgpu::Instance, t: &Target) -> Result<wgpu::Surface<'static>, String> { unsafe { inst.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle { raw_display_handle: t.display, raw_window_handle: t.window }) }.map_err(|e| e.to_string()) }

/// Runs something that may go wrong on a screen that is just going away, without ending the program.
fn guarded<T>(d: &wgpu::Device, f: impl FnOnce() -> T) -> Result<T, String> { d.push_error_scope(wgpu::ErrorFilter::Validation); let r = f(); match pollster::block_on(d.pop_error_scope()) { Some(e) => Err(e.to_string()), None => Ok(r) } }

/// Keeps the Vulkan loader from opening drivers for graphics chips this computer doesn't have. Some bring a whole compiler into memory.
fn only_our_drivers(cpu: bool) {
    const KEY: &str = "VK_LOADER_DRIVERS_DISABLE"; if std::env::var_os(KEY).is_some() || std::env::var_os("VK_LOADER_DRIVERS_SELECT").is_some() { return; }
    let found: Vec<String> = std::fs::read_dir("/sys/class/drm").into_iter().flatten().flatten().filter_map(|e| std::fs::read_to_string(e.path().join("device/vendor")).ok()).map(|v| v.trim().to_string()).collect();
    std::env::set_var(KEY, unneeded(&found, cpu));
}
/// Driver files to leave out, given the makers of the chips that are present.
fn unneeded(found: &[String], cpu: bool) -> String {
    let mut v = vec![]; if !cpu { v.push("*lvp*"); }
    // without a known maker, for example on ARM boards, every driver stays
    if !found.is_empty() { for (maker, file) in [("0x1002", "*radeon*"), ("0x10de", "*nouveau*"), ("0x8086", "*intel*"), ("0x1af4", "*virtio*")] { if !found.iter().any(|f| f == maker) { v.push(file); } } }
    v.join(",")
}
/// Hands memory that was only needed for a moment back to the system.
fn tidy() { #[cfg(target_env = "gnu")] unsafe { libc::malloc_trim(0); } }

/// The best graphics chip that can show this surface: a real one, frugal before powerful, Vulkan before OpenGL.
fn choose(inst: &wgpu::Instance, s: &wgpu::Surface, cpu: bool) -> Result<wgpu::Adapter, String> {
    use wgpu::{Backend, DeviceType, Features};
    let mut v: Vec<wgpu::Adapter> = inst.enumerate_adapters(wgpu::Backends::all()).into_iter().filter(|a| a.is_surface_supported(s) && a.features().contains(Features::TEXTURE_COMPRESSION_BC)).collect();
    let rank = |a: &wgpu::Adapter| { let i = a.get_info(); let soft = i.device_type == DeviceType::Cpu || ["llvmpipe", "softpipe", "swrast"].iter().any(|n| i.name.contains(n)); (soft, i.backend != Backend::Vulkan, i.device_type != DeviceType::IntegratedGpu) };
    v.sort_by_key(rank); let a = v.into_iter().next().ok_or("no graphics driver can show the wallpaper. Install your graphics card's Vulkan driver (mesa-vulkan-drivers on Ubuntu)")?;
    if rank(&a).0 && !cpu { return Err("only software drawing was found, which would keep the processor busy. Install your graphics driver, or start with --allow-cpu".into()); } Ok(a)
}

pub fn run() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.iter().any(|x| x == "-h" || x == "--help" || x == "help") { return println!("{HELP}"); }
    if a.first().is_some_and(|x| x == "list") { for e in library() { println!("{:<24} {}", e.id, e.name); } return; }
    let words = words(&a); let ask = request(&words); if ask.is_none() && !words.is_empty() { eprintln!("{HELP}"); std::process::exit(2); }
    if let Some(p) = ask.as_deref().and_then(|q| q.strip_prefix("add ")) { if let Err(e) = check_file(Path::new(p)) { log(&format!("can't add {p}: {e}")); std::process::exit(1); } }
    let mut tries = 0;
    let only = loop {
        let Ok(mut s) = UnixStream::connect(socket()) else {
            if let Some(o) = Only::take(&socket().with_extension("lock")) { break o; }
            // another copy is just starting or just ending
            tries += 1; if tries > 60 { log("another copy is running but doesn't answer"); std::process::exit(1); } std::thread::sleep(Duration::from_millis(50)); continue
        };
        let Some(q) = ask else { return log("already running") }; let _ = s.write_all(q.as_bytes()); let _ = s.shutdown(std::net::Shutdown::Write); let mut r = String::new(); let _ = s.read_to_string(&mut r);
        if r.trim() != "ok" { log(r.trim()); std::process::exit(1); } return;
    };
    if ask.as_deref() == Some("quit") { return log("not running"); }
    let after = a.iter().position(|x| x == "--seconds").and_then(|i| a.get(i + 1)?.parse().ok());
    if let Err(e) = start(a.iter().any(|x| x == "--allow-cpu"), after, ask, only) { log(&format!("can't start: {e}")); std::process::exit(1); }
}

/// The layer shell where the desktop has it, otherwise an X11 desktop window.
fn desk() -> Result<Box<dyn Desk>, String> {
    let pick = std::env::var("SKYLIVED_BACKEND").unwrap_or_default(); let mut why = String::new();
    if pick == "wayland" || (pick != "x11" && std::env::var_os("WAYLAND_DISPLAY").is_some()) { match wayland::Wayland::new() { Ok(d) => return Ok(Box::new(d)), Err(e) => { if pick == "wayland" { return Err(e); } why = format!("{e}; "); } } }
    x11::X11::new().map(|d| Box::new(d) as Box<dyn Desk>).map_err(|e| format!("no desktop to draw on: {why}X11: {e}"))
}

fn start(cpu: bool, after: Option<u64>, ask: Option<String>, only: Only) -> Result<(), String> {
    let (tx, rx) = channel(); if let Some(m) = ask.as_deref().and_then(understand) { let _ = tx.send(m); }
    // answer other programs from the first moment: loading takes a while
    let _door = Door(only); listen(tx.clone());
    let mut d = desk()?; let mut app = App::new(&*d, cpu, tx, rx)?; if !app.known && !ask.as_deref().is_some_and(|q| q.starts_with("city ")) { log("choose a city to start live weather: skylived city Sylhet"); }
    let mut look = app.look(); let menu = tray::show(app.tx.clone(), look.clone()); let mut looked = Instant::now();
    let begin = Instant::now(); let mut mark = (Instant::now(), 0u64); let mut covered = false;
    loop {
        let t = Instant::now(); let n = d.poll(); if n.quit || after.is_some_and(|s| begin.elapsed().as_secs() >= s) { break; }
        if n.rebuild { app.tries = 0; }
        if n.rebuild || app.redo.is_some_and(|t| Instant::now() >= t) { app.outs.clear(); d.reopen(); app.open(&*d); }
        let fps = match app.frame(&n, &mut *d) { Some(f) => f, None => break };
        if let Some(m) = menu.as_ref().filter(|_| looked.elapsed().as_millis() > 700) { looked = Instant::now(); let l = app.look(); if l != look { look = l.clone(); tray::update(m, l); } }
        let rest = app.resting(&n); if covered != rest { covered = rest; if std::env::var_os("SKYLIVED_STATS").is_some() { log(if covered { "covered, resting" } else { "visible again" }); } }
        if mark.0.elapsed().as_secs() >= 10 { if std::env::var_os("SKYLIVED_STATS").is_some() { log(&format!("{:.1} frames a second, {} {}", (app.frames - mark.1) as f32 / mark.0.elapsed().as_secs_f32(), app.place, app.label)); } mark = (Instant::now(), app.frames); }
        std::thread::sleep(Duration::from_secs_f32(1.0 / fps).saturating_sub(t.elapsed()));
    }
    app.outs.clear(); Ok(())
}

impl App {
    fn new(d: &dyn Desk, cpu: bool, tx: Sender<Msg>, rx: Receiver<Msg>) -> Result<App, String> {
        let cfg = Config::load(); let lib = library(); let want = cfg.v["wallpaper"].as_str().unwrap_or("pine-lake");
        let e = lib.iter().find(|e| e.id == want).or(lib.first()).ok_or("no wallpapers were found")?.clone();
        let (file, shared) = (map(&e.path)?, map(&resource("shared.sky").ok_or("shared.sky is missing")?)?); let (pack, shared) = (Pack::read(&file)?, Pack::read(&shared)?);
        // some older chips have a Vulkan driver marked incomplete that still draws this well
        // OpenGL is opened only when Vulkan can't do it, because just having it open costs memory
        only_our_drivers(cpu); let (vk, gl) = (wgpu::Backends::VULKAN, wgpu::Backends::GL);
        let tries = match std::env::var("SKYLIVED_GRAPHICS").as_deref() { Ok("vulkan") => vec![vk], Ok("gl") => vec![gl], _ => vec![vk, gl] };
        let targets = d.targets(); let first = targets.first().ok_or("no screen was found")?; let sizes: Vec<(u32, u32)> = targets.iter().map(|t| t.size).collect(); let mut got = Err(String::new());
        // software drawing, when allowed at all, is the last thing to try
        for (backends, soft) in tries.iter().map(|b| (*b, false)).chain(tries.iter().filter(|_| cpu).map(|b| (*b, true))) {
            let inst = wgpu::Instance::new(&wgpu::InstanceDescriptor { backends, flags: wgpu::InstanceFlags::ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER, ..Default::default() });
            got = surface(&inst, first).and_then(|s| choose(&inst, &s, soft).map(|a| (inst, s, a))); if got.is_ok() { break; }
        }
        let (inst, s, adapter) = got?; let i = adapter.get_info();
        log(&format!("{}, {} ({:?})", d.name(), i.name, i.backend));
        // the engine does its own gamma, so the surface must not
        let format = s.get_capabilities(&adapter).formats.into_iter().find(|f| matches!(f, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm)).ok_or("the screen offers no usable colour format")?; drop(s);
        let gpu = Gpu::sized(&adapter, &shared, &pack, format, &sizes)?;
        let known = cfg.v["lat"].is_number() && cfg.v["lon"].is_number(); let (lat, lon) = (cfg.v["lat"].as_f64().unwrap_or(24.0), cfg.v["lon"].as_f64().unwrap_or(zone() / 240.0));
        let mut world = World::new(lat, lon, now()); world.open = gpu.facts.open; world.interactive = cfg.on("pointer", true);
        let place = cfg.v["place"].as_str().unwrap_or("Unknown place").to_string();
        let mut a = App { inst, adapter, gpu, format, outs: vec![], world, cfg, tx, rx, lib, current: e.id, next: None, place, label: "Waiting for weather".into(), known, first: true, fetch_at: None, power_at: None, plugged: None, low: false, saver: false, day: -1, redo: None, tries: 0, asked: 0, report: None, weather_pick: None, time_pick: "now".into(), moment: None, last: awake(), frames: 0 };
        a.open(d); if a.outs.is_empty() { return Err("no screen could be used".into()); } tidy(); Ok(a)
    }
    /// Makes a surface for every screen. A screen that fails is left out and tried again shortly.
    fn open(&mut self, d: &dyn Desk) {
        self.outs.clear(); self.redo = None; let mut failed = false;
        // a larger screen may need more of the picture
        if let Some(p) = self.lib.iter().find(|e| e.id == self.current).map(|e| e.path.clone()) {
            let r = map(&p).and_then(|m| { let k = Pack::read(&m)?; if self.gpu.set_screens(&k, &d.targets().iter().map(|t| t.size).collect::<Vec<_>>()) { self.gpu.set_scene(&k); } Ok(()) });
            if let Err(e) = r { log(&format!("keeping the picture as it is: {e}")); } }
        for t in d.targets() { let surface = match surface(&self.inst, &t) { Ok(s) => s, Err(e) => { log(&format!("a screen was skipped: {e}")); failed = true; continue } }; let caps = surface.get_capabilities(&self.adapter); if !caps.formats.contains(&self.format) { log("a screen on another graphics chip was skipped"); continue; }
            let conf = wgpu::SurfaceConfiguration { usage: wgpu::TextureUsages::RENDER_ATTACHMENT, format: self.format, width: t.size.0, height: t.size.1, present_mode: wgpu::PresentMode::Fifo, desired_maximum_frame_latency: 1, alpha_mode: if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) { wgpu::CompositeAlphaMode::Opaque } else { wgpu::CompositeAlphaMode::Auto }, view_formats: vec![] };
            if let Err(e) = guarded(&self.gpu.device, || surface.configure(&self.gpu.device, &conf)) { log(&format!("a screen was skipped: {e}")); failed = true; continue; }
            let mut view = self.gpu.view(t.size); view.glass_on = self.cfg.on("rain-on-glass", true); self.outs.push(Out { index: t.index, surface, conf, view, drawn: None, pause: None }); }
        if !failed && !self.outs.is_empty() { self.tries = 0; } else if self.tries < 6 { self.redo = Some(Instant::now() + Duration::from_secs(1 << self.tries)); self.tries += 1; }
    }
    fn resting(&self, n: &News) -> bool { self.outs.iter().all(|o| n.hides(o.index)) }
    /// One turn of the main loop. Gives the wanted frame rate, or None to stop.
    fn frame(&mut self, n: &News, d: &mut dyn Desk) -> Option<f32> {
        let gap = (awake() - self.last) as f32; self.last = awake();
        // the computer was asleep: the old weather, zone and day say nothing any more
        let slept = gap > 90.0; if slept { self.fetch_at = None; self.first = true; self.power_at = None; }
        while let Ok(m) = self.rx.try_recv() { match m { Msg::Quit => return None, m => self.mail(m) } }
        if self.known && self.fetch_at.is_none_or(|t| Instant::now() >= t) { self.fetch_at = Some(Instant::now() + Duration::from_secs(600)); self.fetch(); }
        if self.power_at.is_none_or(|t| t.elapsed().as_secs() >= 15) { self.power_at = Some(Instant::now()); self.check(); }
        let real = now(); self.world.clock = ((real + zone()).rem_euclid(43200.0) / 3600.0) as f32;
        let shown = self.shown(real); if slept { self.world.now = self.world.goal; } self.world.step(gap.min(0.3), shown);
        if self.next.is_some() { self.world.fade -= gap.min(0.1) * 2.6; if self.world.fade <= 0.0 { self.world.fade = 0.0; self.swap(); } } else if self.world.fade < 1.0 { self.world.fade = (self.world.fade + gap.min(0.1) * 1.8).min(1.0); }
        // covered: rest, but draw one frame now and then, so what shows behind a see-through bar stays right
        let rest = self.resting(n); let many = self.outs.len() > 1; let mut drew = false;
        if let Some((i, u)) = n.pointer.filter(|p| !n.hides(p.0)) { if let Some(o) = self.outs.iter().find(|o| o.index == i) { let p = self.gpu.to_scene((o.conf.width, o.conf.height), u); self.world.point(p, gap.min(0.1)); if n.click { self.world.click(p, self.gpu.facts.horizon); } } }
        for o in &mut self.outs {
            if n.waits(o.index) || o.pause.is_some_and(|t| Instant::now() < t) || (n.hides(o.index) && o.drawn.is_some_and(|t| t.elapsed().as_secs() < 10)) { continue; }
            let begin = Instant::now(); let dev = &self.gpu.device;
            let got = guarded(dev, || o.surface.get_current_texture()); let late = matches!(got, Ok(Err(wgpu::SurfaceError::Timeout)));
            match got {
                Ok(Ok(tex)) => {
                    let took = begin.elapsed(); let dt = o.drawn.map_or(0.0, |t| t.elapsed().as_secs_f32()).min(0.1);
                    self.gpu.draw(&mut o.view, &self.world, dt, n.pointer.filter(|p| p.0 == o.index).map(|p| p.1), &tex.texture.create_view(&Default::default()));
                    let begin = Instant::now(); d.showing(o.index); tex.present(); o.drawn = Some(Instant::now()); drew = true;
                    if many && took + begin.elapsed() > SLOW { o.pause = Some(Instant::now() + PAUSE); }
                }
                Ok(Err(wgpu::SurfaceError::Outdated | wgpu::SurfaceError::Lost)) => if let Err(e) = guarded(dev, || o.surface.configure(dev, &o.conf)) { log(&format!("a screen went away: {e}")); self.redo = Some(Instant::now() + Duration::from_secs(2)); },
                Ok(Err(wgpu::SurfaceError::Timeout)) => {}
                Ok(Err(wgpu::SurfaceError::OutOfMemory)) => { log("drawing stopped: out of graphics memory"); return None }
                Ok(Err(e)) => { log(&format!("a screen can't be drawn on: {e}")); self.redo = Some(Instant::now() + Duration::from_secs(2)); }
                Err(e) => { log(&format!("a screen can't be drawn on: {e}")); self.redo = Some(Instant::now() + Duration::from_secs(2)); }
            }
            if many && late { o.pause = Some(Instant::now() + PAUSE); }
        }
        if drew { self.frames += 1; } Some(if rest { 8.0 } else { self.world.wanted_fps(self.saver) })
    }
    fn shown(&mut self, real: f64) -> f64 {
        if self.time_pick == "now" { return real; } let hour = (real / 3600.0) as i64;
        if !self.moment.as_ref().is_some_and(|m| m.0 == self.time_pick && m.1 == hour) { self.moment = Some((self.time_pick.clone(), hour, astro::moment(&self.time_pick, real, self.world.lat, self.world.lon))); }
        self.moment.as_ref().unwrap().2
    }
    fn mail(&mut self, m: Msg) { match m {
        Msg::Event(s) => self.signal(s), Msg::Note(n) => { log(&n); self.label = n; } Msg::Quit => {}
        Msg::Report(id, _) if id != self.asked => {} // about a place we left, or an older question
        Msg::Report(_, Some(r)) => { self.signal(Signal::Weather(r)); tidy(); } Msg::Report(_, None) => { self.label = "Weather unavailable, trying again in a minute".into(); self.fetch_at = Some(Instant::now() + Duration::from_secs(60)); }
        Msg::Place(lat, lon, name) => { log(&format!("following {name}")); self.world.lat = lat; self.world.lon = lon; for (k, v) in [("lat", json!(lat)), ("lon", json!(lon)), ("place", json!(name))] { self.cfg.set(k, v); } self.place = name; self.known = true; self.first = true; self.fetch_at = None; self.moment = None; self.asked += 1; self.report = None; self.label = "Waiting for weather".into(); }
        Msg::City(n) => { let tx = self.tx.clone(); std::thread::spawn(move || { let r = web(&format!("https://geocoding-api.open-meteo.com/v1/search?count=1&name={}", escape(n.trim()))); let _ = tx.send(match r.and_then(|t| weather::parse_place(&t)) { Some((a, b, c)) => Msg::Place(a, b, c), None => Msg::Note(format!("couldn't find {n}")) }); }); }
        Msg::Add(p) => match add(&p) { Ok(p) => { self.lib = library(); self.cfg.set("daily", json!(false)); self.next = Some(p); } Err(e) => log(&format!("can't add {}: {e}", p.display())) },
        Msg::Toggle(k) if k == "login" => { let p = autostart(); let r = if p.exists() { std::fs::remove_file(&p) } else { let exe = program(); p.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(&p, format!("[Desktop Entry]\nType=Application\nName=Skylived\nExec=\"{}\"\nX-GNOME-Autostart-Delay=5\n", exe.display()))) }; log(&match r { Ok(()) => format!("login: {}", if p.exists() { "on" } else { "off" }), Err(e) => format!("login: {e}") }); }
        Msg::Toggle(k) => { let d = match k.as_str() { "pointer" | "events" | "rain-on-glass" => true, "daily" | "best" => false, _ => return log(&format!("no setting called {k}")) }; let x = !self.cfg.on(&k, d); self.cfg.set(&k, json!(x)); log(&format!("{k}: {}", if x { "on" } else { "off" }));
            self.world.interactive = self.cfg.on("pointer", true); let g = self.cfg.on("rain-on-glass", true); for o in &mut self.outs { o.view.glass_on = g; } self.power_at = None; if k == "daily" { self.day = -1; } }
    } }
    fn signal(&mut self, s: Signal) {
        match s {
            Signal::Weather(r) => { self.label = format!("{}, {:.0}°", r.label, r.temp); self.report = Some(r.clone()); if self.weather_pick.is_none() { self.world.report(&r, self.first); self.first = false; } }
            Signal::ShowWallpaper(n) => { self.lib = library(); match self.lib.iter().find(|e| e.name.eq_ignore_ascii_case(&n) || e.id.eq_ignore_ascii_case(&n)) { Some(e) => { self.next = (e.id != self.current).then(|| e.path.clone()); if self.cfg.on("daily", false) { self.cfg.set("daily", json!(false)); } } None => log(&format!("no wallpaper called {n}")) } }
            Signal::ShowWeather(n) => { if n.eq_ignore_ascii_case("live") { self.weather_pick = None; self.fetch_at = None; self.first = true;
                // until new weather arrives, if it does: the last we know, or a plain day
                match self.report.clone() { Some(r) => self.world.report(&r, true), None => { self.world.goal = Weather::PRESETS[1].1; self.world.settle(); } } } else if let Some(p) = Weather::PRESETS.iter().find(|p| p.0.eq_ignore_ascii_case(&n)) { self.weather_pick = Some(p.0.into()); self.world.goal = p.1; } self.live(); }
            Signal::ShowTime(n) => { let n = n.to_lowercase(); if ["now", "sunrise", "morning", "noon", "sunset", "night"].contains(&n.as_str()) { self.time_pick = n; self.live(); } }
            other => if self.cfg.on("events", true) { self.world.feel(&other) },
        }
    }
    fn look(&self) -> tray::Look {
        let s = &self.world.sky; let shape = match (s.illum, s.waxing) { (x, _) if x > 0.985 => "Full Moon", (x, _) if x < 0.015 => "New Moon", (x, true) if x > 0.53 => "Waxing gibbous", (x, false) if x > 0.53 => "Waning gibbous", (x, true) if x > 0.47 => "First quarter", (x, false) if x > 0.47 => "Last quarter", (_, true) => "Waxing crescent", _ => "Waning crescent" };
        tray::Look { head: format!("{} · {}", self.place, self.label), moon: format!("{shape}, {:.0}% lit, {}", s.illum * 100.0, if s.moon.alt > 0.0 { "up now" } else { "below the horizon" }), papers: self.lib.clone(), current: self.current.clone(), weather: self.weather_pick.clone().unwrap_or("Live".into()), time: self.time_pick.clone(),
            switches: vec![("daily", "Change Every Day", self.cfg.on("daily", false)), ("pointer", "React to the Pointer", self.cfg.on("pointer", true)), ("rain-on-glass", "Raindrops on the Screen", self.cfg.on("rain-on-glass", true)), ("events", "React to System Events", self.cfg.on("events", true)), ("best", "Full Speed on Battery", self.cfg.on("best", false)), ("login", "Open at Login", autostart().exists())] }
    }
    fn live(&mut self) { self.world.live = self.weather_pick.is_none() && self.time_pick == "now"; }
    fn check(&mut self) {
        unsafe { libc::tzset(); } // the time zone may have changed
        let (battery, charge) = power(); if self.plugged.is_some_and(|p| p == battery) { self.signal(Signal::Power { plugged: !battery }); } self.plugged = Some(!battery);
        let low = battery && charge.is_some_and(|c| c <= 20); if low && !self.low { self.signal(Signal::LowBattery); } self.low = low; self.saver = battery && !self.cfg.on("best", false);
        let day = ((now() + zone()) / 86400.0) as i64; if self.cfg.on("daily", false) && day != self.day && !self.lib.is_empty() { self.day = day; let e = &self.lib[day.rem_euclid(self.lib.len() as i64) as usize]; if e.id != self.current { self.next = Some(e.path.clone()); } }
    }
    fn swap(&mut self) {
        let Some(p) = self.next.take() else { return };
        let r = (|| -> Result<String, String> { let m = map(&p)?; let k = Pack::read(&m)?; if !k.is_scene() { return Err("no scene inside".into()); } self.gpu.set_scene(&k); self.world.open = k.card.facts.open; let g = self.cfg.on("rain-on-glass", true); for o in &mut self.outs { o.view = self.gpu.view((o.conf.width, o.conf.height)); o.view.glass_on = g; } Ok(k.card.id) })();
        match r { Ok(id) => { self.cfg.set("wallpaper", json!(id)); self.current = id; tidy(); } Err(e) => log(&format!("can't show {}: {e}", p.display())) }
    }
    fn fetch(&mut self) { self.asked += 1; let id = self.asked; let tx = self.tx.clone(); let url = format!("https://api.open-meteo.com/v1/forecast?latitude={:.2}&longitude={:.2}&current=temperature_2m,precipitation,rain,showers,snowfall,snow_depth,weather_code,cloud_cover,wind_speed_10m,wind_gusts_10m,visibility", self.world.lat, self.world.lon); std::thread::spawn(move || { let _ = tx.send(Msg::Report(id, web(&url).as_deref().and_then(weather::parse))); }); }
}
fn check_file(p: &Path) -> Result<String, String> { let m = map(p)?; let k = Pack::read(&m)?; if !k.is_scene() { return Err("this file holds no wallpaper".into()); } k.card.check()?; Ok(k.card.id) }
/// Copies a wallpaper into the user's own folder, after checking it.
fn add(from: &Path) -> Result<PathBuf, String> {
    let safe: String = check_file(from)?.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' }).collect(); let to = own_folder().join(format!("{safe}.sky"));
    if from != to { let tmp = to.with_extension("part"); std::fs::create_dir_all(own_folder()).and_then(|_| std::fs::copy(from, &tmp)).and_then(|_| std::fs::rename(&tmp, &to)).map_err(|e| e.to_string())?; } Ok(to)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn line(a: &[&str]) -> Option<String> { request(&a.iter().map(|x| x.to_string()).collect::<Vec<_>>()) }
    #[test] fn words_become_messages() {
        assert!(matches!(understand(&line(&["weather", "Partly", "cloudy"]).unwrap()), Some(Msg::Event(Signal::ShowWeather(n))) if n == "Partly cloudy"));
        assert!(matches!(understand(&line(&["wallpaper", "haor-boat"]).unwrap()), Some(Msg::Event(Signal::ShowWallpaper(n))) if n == "haor-boat"));
        assert!(matches!(understand(&line(&["city", "Cox's", "Bazar"]).unwrap()), Some(Msg::City(n)) if n == "Cox's Bazar"));
        assert!(matches!(understand("quit\n"), Some(Msg::Quit)));
        for bad in [&["city"][..], &["weather"], &["nonsense"], &[]] { assert!(line(bad).is_none()); }
        for bad in ["", "rm -rf", "skylived://nothing"] { assert!(understand(bad).is_none()); }
    }
    #[test] fn options_can_stand_anywhere() { let w = |a: &[&str]| words(&a.iter().map(|x| x.to_string()).collect::<Vec<_>>()).join(" "); assert_eq!(w(&["--seconds", "26", "city", "Sylhet"]), "city Sylhet"); assert_eq!(w(&["city", "Sylhet", "--allow-cpu"]), "city Sylhet"); assert_eq!(w(&["--seconds", "5"]), ""); }
    #[test] fn only_absent_chips_lose_their_driver() {
        let v = |a: &[&str]| a.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(unneeded(&v(&["0x8086"]), false), "*lvp*,*radeon*,*nouveau*,*virtio*"); assert_eq!(unneeded(&v(&["0x8086", "0x10de"]), true), "*radeon*,*virtio*"); assert_eq!(unneeded(&[], false), "*lvp*"); assert_eq!(unneeded(&[], true), "");
    }
    #[test] fn addresses_are_escaped() { assert_eq!(escape("Cox's Bazar&x"), "Cox%27s%20Bazar%26x"); }
    #[test] fn own_wallpapers_replace_ours() {
        let e = |d: &str, id: &str| Entry { path: format!("{d}/{id}.sky").into(), id: id.into(), name: d.into() }; let mut v = vec![];
        for (d, id, own) in [("ours", "a", false), ("ours", "b", false), ("mine", "a", true), ("mine", "c", true)] { keep(&mut v, e(d, id), own); }
        assert_eq!(v.iter().map(|e| format!("{}-{}", e.name, e.id)).collect::<Vec<_>>(), ["mine-a", "ours-b", "mine-c"]);
    }
    #[test] fn only_one_copy_runs() {
        let p = std::env::temp_dir().join(format!("skylived-test-{}.lock", std::process::id()));
        let a = Only::take(&p); assert!(a.is_some()); assert!(Only::take(&p).is_none()); drop(a); assert!(Only::take(&p).is_some()); let _ = std::fs::remove_file(&p);
    }
}
