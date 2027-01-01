//! The Windows app: a window behind the desktop icons, an icon by the clock, live weather, settings and links.
mod desk;
mod sys;
mod ui;
use desk::Desk;
use engine::{astro, render::{Gpu, View}, scene::Pack, signals::{self, Signal}, weather::{self, Weather, World}};
use serde_json::{json, Value};
use std::{io::Write, num::NonZeroIsize, path::{Path, PathBuf}, ptr::null, sync::{atomic::{AtomicBool, Ordering}, mpsc::{channel, Receiver, Sender}, Arc, Mutex}, time::{Duration, Instant}};
use sys::{now, web, wide, zone};
use windows_sys::Win32::{Foundation::*, System::{Console::*, LibraryLoader::GetModuleHandleW, Threading::CreateMutexW}, UI::HiDpi::*};

/// Mail for the main loop, from the network, other programs and the menu. A weather report carries the number of the question it answers.
pub enum Msg { Event(Signal), Report(u64, Option<weather::Report>), Place(f64, f64, String), City(String), Note(String), Add(PathBuf), Toggle(String), Away(bool), Woke, Quit }
/// What the menu shows.
#[derive(Clone, Default)]
pub struct Look { pub head: String, pub moon: String, pub current: String, pub weather: String, pub time: String, pub on: [bool; 6] }

const HELP: &str = "Skylived: a living wallpaper that follows the real sky

  skylived                       start the wallpaper
  skylived city Sylhet           follow a city's weather, Sun and Moon
  skylived wallpaper haor-boat   change wallpaper (skylived list shows them)
  skylived weather Rain          Live, Clear, Partly cloudy, Cloudy, Rain, Thunderstorm, Fog, Snow, Windy
  skylived time Night            Now, Sunrise, Morning, Noon, Sunset, Night
  skylived toggle rain-on-glass  or: pointer, events, daily, best (full quality on battery), login
  skylived add file.sky          add a wallpaper
  skylived skylived://ping       open a link
  skylived quit

Options when starting: --allow-cpu draws without a graphics chip (slow), --plain uses an ordinary window, --seconds N stops by itself.
SKYLIVED_GRAPHICS=dx12 or vulkan picks the driver. The log is in %LOCALAPPDATA%\\Skylived\\skylived.log";

pub fn log(s: &str) {
    println_quietly(s); let d = sys::folder("LOCALAPPDATA"); let p = d.join("skylived.log"); let _ = std::fs::create_dir_all(&d);
    if std::fs::metadata(&p).is_ok_and(|m| m.len() > 1 << 20) { let _ = std::fs::rename(&p, d.join("skylived.old.log")); }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) { let _ = writeln!(f, "{:.1} {s}", now()); }
}
/// There is often nowhere to print to, and that is fine.
fn println_quietly(s: &str) { let _ = writeln!(std::io::stdout(), "{s}"); }
fn stats() -> bool { std::env::var_os("SKYLIVED_STATS").is_some() }
pub fn own_folder() -> PathBuf { sys::folder("LOCALAPPDATA").join("Wallpapers") }
/// Files that came with the app stand beside it. Run from the project folder, they are in assets.
pub fn resource(name: &str) -> Option<PathBuf> { std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.to_path_buf())).into_iter().chain(["assets".into()]).map(|d| d.join(name)).find(|p| p.exists()) }
fn map(p: &Path) -> Result<memmap2::Mmap, String> { let f = std::fs::File::open(p).map_err(|e| format!("{}: {e}", p.display()))?; unsafe { memmap2::Mmap::map(&f) }.map_err(|e| e.to_string()) }

#[derive(Clone, PartialEq)]
pub struct Entry { pub path: PathBuf, pub id: String, pub name: String }
pub fn library() -> Vec<Entry> {
    let mut v: Vec<Entry> = vec![];
    for (dir, own) in resource("Wallpapers").map(|d| (d, false)).into_iter().chain([(own_folder(), true)]) { let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("sky"))).collect(); files.sort();
        for p in files { let Ok(m) = map(&p) else { continue }; match Pack::read(&m) { Ok(k) if k.is_scene() => keep(&mut v, Entry { path: p, id: k.card.id, name: k.card.name }, own), Ok(_) => {}, Err(e) => log(&format!("skipped {}: {e}", p.display())) } } }
    v
}
/// One wallpaper per id. The user's own file takes the place of one that came with the app.
fn keep(v: &mut Vec<Entry>, e: Entry, own: bool) { match v.iter_mut().find(|x| x.id == e.id) { None => v.push(e), Some(x) => if own && x.path.parent() != e.path.parent() { *x = e; } } }

/// Settings, kept as a small JSON file in %APPDATA%\Skylived.
struct Config { v: Value, path: PathBuf }
impl Config {
    fn load() -> Config { let path = sys::folder("APPDATA").join("config.json"); let v = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).filter(|v| v.is_object()).unwrap_or(json!({})); Config { v, path } }
    fn on(&self, k: &str, d: bool) -> bool { self.v[k].as_bool().unwrap_or(d) }
    fn set(&mut self, k: &str, x: Value) {
        self.v[k] = x; let tmp = self.path.with_extension("part");
        let r = self.path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(&tmp, format!("{:#}\n", self.v))).and_then(|_| std::fs::rename(&tmp, &self.path));
        if let Err(e) = r { log(&format!("settings not saved: {e}")); }
    }
}

fn escape(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }
/// The command without the start options, wherever those stand.
fn words(a: &[String]) -> Vec<String> { let mut skip = false; a.iter().filter(|x| { if std::mem::take(&mut skip) { return false; } skip = matches!(x.as_str(), "--seconds" | "--again"); !skip && *x != "--allow-cpu" && *x != "--plain" }).cloned().collect() }
fn number(a: &[String], k: &str) -> Option<u64> { a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)?.parse().ok()) }
/// Turns command-line words into one line for the running app.
fn request(a: &[String]) -> Option<String> {
    let rest = a.get(1..).unwrap_or(&[]).join(" "); let full = |p: &str| std::path::absolute(p).ok().filter(|p| p.is_file()).map(|p| format!("add {}", p.display()));
    Some(match a.first()?.as_str() {
        "quit" => "quit".into(), x if x.starts_with("skylived://") => x.into(),
        "wallpaper" if !rest.is_empty() => format!("skylived://wallpaper?name={}", escape(&rest)),
        k @ ("weather" | "time") if !rest.is_empty() => format!("skylived://{k}?set={}", escape(&rest)),
        k @ ("city" | "toggle") if !rest.is_empty() => format!("{k} {rest}"),
        "add" if !rest.is_empty() => full(&rest)?, x if x.to_lowercase().ends_with(".sky") => full(x)?, _ => return None })
}
pub fn understand(line: &str) -> Option<Msg> {
    let l = line.trim(); if l.starts_with("skylived://") { return signals::from_link(l).map(Msg::Event); }
    let (k, r) = l.split_once(' ').unwrap_or((l, "")); match k { "quit" => Some(Msg::Quit), "city" => Some(Msg::City(r.into())), "toggle" => Some(Msg::Toggle(r.into())), "add" => Some(Msg::Add(r.into())), _ => None }
}

/// Held for as long as this copy runs, so there is never a second one. The system lets go of it even after a crash.
struct Only(HANDLE);
impl Only { fn take() -> Option<Only> { let n = wide("Local\\Skylived.app"); unsafe { let h = CreateMutexW(null(), 0, n.as_ptr()); if h.is_null() || GetLastError() != ERROR_ALREADY_EXISTS { return Some(Only(h)); } CloseHandle(h); None } } }
impl Drop for Only { fn drop(&mut self) { unsafe { if !self.0.is_null() { CloseHandle(self.0); } } } }

struct Out { spot: usize, surface: wgpu::Surface<'static>, conf: wgpu::SurfaceConfiguration, view: View, drawn: Option<Instant>, hidden: f32 }
struct App { inst: wgpu::Instance, adapter: wgpu::Adapter, gpu: Gpu, scales: bool, outs: Vec<Out>, world: World, cfg: Config, tx: Sender<Msg>, rx: Receiver<Msg>, look: Arc<Mutex<Look>>, lost: Arc<AtomicBool>,
    lib: Vec<Entry>, current: String, next: Option<PathBuf>, place: String, label: String, known: bool, first: bool, fetch_at: Option<Instant>, power_at: Option<Instant>, looked: Option<Instant>, plugged: Option<bool>, low: bool, saver: bool, day: i64, redo: Option<Instant>, tries: u32, asked: u64, report: Option<weather::Report>,
    weather_pick: Option<String>, time_pick: String, moment: Option<(String, i64, f64)>, last: Instant, held: bool, away: bool, zone: f64, frames: u64 }

fn surface(inst: &wgpu::Instance, w: HWND) -> Result<wgpu::Surface<'static>, String> {
    use wgpu::rwh::*; let mut h = Win32WindowHandle::new(NonZeroIsize::new(w as isize).ok_or("no window")?); h.hinstance = NonZeroIsize::new(unsafe { GetModuleHandleW(null()) } as isize);
    unsafe { inst.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle { raw_display_handle: RawDisplayHandle::Windows(WindowsDisplayHandle::new()), raw_window_handle: RawWindowHandle::Win32(h) }) }.map_err(|e| e.to_string())
}
/// Runs something that may go wrong on a screen that is just going away, without ending the program.
fn guarded<T>(d: &wgpu::Device, f: impl FnOnce() -> T) -> Result<T, String> { d.push_error_scope(wgpu::ErrorFilter::Validation); let r = f(); match pollster::block_on(d.pop_error_scope()) { Some(e) => Err(e.to_string()), None => Ok(r) } }
/// The best graphics chip that can show this surface: a real one, frugal before powerful.
fn choose(inst: &wgpu::Instance, s: &wgpu::Surface, cpu: bool) -> Result<wgpu::Adapter, String> {
    use wgpu::{DeviceType, Features, TextureFormat::Bgra8Unorm}; let rank = |a: &wgpu::Adapter| { let t = a.get_info().device_type; (t == DeviceType::Cpu, t != DeviceType::IntegratedGpu) };
    let mut v: Vec<wgpu::Adapter> = inst.enumerate_adapters(wgpu::Backends::all()).into_iter().filter(|a| a.is_surface_supported(s) && a.features().contains(Features::TEXTURE_COMPRESSION_BC) && s.get_capabilities(a).formats.contains(&Bgra8Unorm)).collect();
    v.sort_by_key(rank); let a = v.into_iter().next().ok_or("No graphics driver here can show the wallpaper. Updating your graphics driver may help.")?;
    if rank(&a).0 && !cpu { return Err("Only software drawing was found, which would keep the processor busy. Update your graphics driver, or start with --allow-cpu.".into()); } Ok(a)
}
/// Drawing size for a monitor: at most about 6 million pixels, fewer on battery. The system stretches the picture.
fn pixels(w: u32, h: u32, saver: bool) -> (u32, u32) { let k = ((if saver { 2.4e6 } else { 6.2e6 }) / (w as f64 * h as f64)).sqrt().min(if saver { 0.70 } else { 1.0 }); if k >= 1.0 { return (w, h); } (((w as f64 * k) as u32 & !1).max(2), ((h as f64 * k) as u32 & !1).max(2)) }

pub fn run() {
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS); SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); }
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.iter().any(|x| matches!(x.as_str(), "-h" | "--help" | "help")) { return println_quietly(HELP); }
    if a.first().is_some_and(|x| x == "list") { for e in library() { println_quietly(&format!("{:<24} {}", e.id, e.name)); } return; }
    let w = words(&a); let ask = request(&w); if ask.is_none() && !w.is_empty() { println_quietly(HELP); std::process::exit(2); }
    if let Some(p) = ask.as_deref().and_then(|q| q.strip_prefix("add ")) { if let Err(e) = check_file(Path::new(p)) { ui::alert(&format!("This wallpaper can't be added.\n\n{e}")); std::process::exit(1); } }
    let mut tries = 0;
    let only = loop {
        if let Some(o) = Only::take() { break o; }
        match ui::tell(ask.as_deref().unwrap_or("")) { Some(ok) => { if ask.is_some() && !ok { println_quietly("not understood"); std::process::exit(1); } if ask.is_none() { println_quietly("already running"); } return; }
            // the other copy is just starting or just ending
            None => { tries += 1; if tries > 100 { println_quietly("another copy is running but doesn't answer"); std::process::exit(1); } std::thread::sleep(Duration::from_millis(100)); } }
    };
    if ask.as_deref() == Some("quit") { return println_quietly("not running"); }
    std::panic::set_hook(Box::new(|p| log(&format!("stopped: {p}")))); log(concat!("start ", env!("CARGO_PKG_VERSION")));
    let (born, again) = (Instant::now(), number(&a, "--again").unwrap_or(0));
    match start(&a, ask) {
        Ok(false) => {}
        // the graphics driver was updated or crashed: begin again, but not forever
        Ok(true) => { let n = if born.elapsed().as_secs() > 120 { 1 } else { again + 1 }; if n > 4 { log("the graphics driver keeps failing"); std::process::exit(1); } log("the graphics driver was reset, starting again"); drop(only); std::thread::sleep(Duration::from_secs(2));
            let mut args: Vec<String> = a.iter().filter(|x| x.starts_with("--a") && *x != "--again" || *x == "--plain").cloned().collect(); args.extend(["--again".into(), n.to_string()]); if let Ok(e) = std::env::current_exe() { let _ = std::process::Command::new(e).args(args).spawn(); } }
        Err(e) => { log(&format!("can't start: {e}")); ui::alert(&format!("Skylived can't start.\n\n{e}")); std::process::exit(1); }
    }
}
/// True when the graphics driver was lost and the app should begin again.
fn start(a: &[String], ask: Option<String>) -> Result<bool, String> {
    let plain = a.iter().any(|x| x == "--plain"); let cpu = a.iter().any(|x| x == "--allow-cpu"); let after = number(a, "--seconds");
    let (tx, rx) = channel(); if let Some(m) = ask.as_deref().and_then(understand) { let _ = tx.send(m); }
    let mut cfg = Config::load(); let known = cfg.v["lat"].is_number() && cfg.v["lon"].is_number();
    // the very first time, ask which city to follow
    let hello = !known && !cfg.on("greeted", false) && after.is_none() && !ask.as_deref().is_some_and(|q| q.starts_with("city ")); if hello { cfg.set("greeted", json!(true)); }
    let look = Arc::new(Mutex::new(Look { head: "Starting…".into(), weather: "Live".into(), time: "now".into(), on: ui::switches(|k, d| cfg.on(k, d)), ..Default::default() })); ui::start(tx.clone(), look.clone(), hello);
    let mut d = Desk::new(plain); let r = App::new(&d, cpu, cfg, tx, rx, look).and_then(|mut app| { let r = app.run(&mut d, after); app.outs.clear(); r }); d.clear(); ui::end(); r
}

impl App {
    fn new(d: &Desk, cpu: bool, cfg: Config, tx: Sender<Msg>, rx: Receiver<Msg>, look: Arc<Mutex<Look>>) -> Result<App, String> {
        let lib = library(); let want = cfg.v["wallpaper"].as_str().unwrap_or("ali-amjad-clock");
        let e = lib.iter().find(|e| e.id == want).or(lib.first()).ok_or("No wallpapers were found.")?.clone();
        let (file, shared) = (map(&e.path)?, map(&resource("shared.sky").ok_or("shared.sky is missing.")?)?); let (pack, shared) = (Pack::read(&file)?, Pack::read(&shared)?);
        let (dx, vk) = (wgpu::Backends::DX12, wgpu::Backends::VULKAN); let order = match std::env::var("SKYLIVED_GRAPHICS").as_deref() { Ok("vulkan") => vec![vk], Ok("dx12") => vec![dx], _ => vec![dx, vk] };
        let first = d.spots.first().ok_or("No screen was found.")?; let mut got = Err(String::new()); let mut why = vec![];
        for (backends, soft) in order.iter().map(|b| (*b, false)).chain(order.iter().filter(|_| cpu).map(|b| (*b, true))) {
            let inst = wgpu::Instance::new(&wgpu::InstanceDescriptor { backends, flags: wgpu::InstanceFlags::ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER, ..Default::default() });
            got = surface(&inst, first.window).and_then(|s| choose(&inst, &s, soft)).and_then(|a| Gpu::new(&a, &shared, &pack, wgpu::TextureFormat::Bgra8Unorm).map(|g| (inst, a, g))); match &got { Ok(_) => break, Err(e) => why.push(format!("{backends:?}: {e}")) }
        }
        for w in &why { log(w); } let (inst, adapter, gpu) = got?; let i = adapter.get_info(); log(&format!("{}, {} ({:?}), {} screens", d.name(), i.name, i.backend, d.spots.len()));
        let lost = Arc::new(AtomicBool::new(false)); let l = lost.clone(); gpu.device.set_device_lost_callback(move |r, m| if r != wgpu::DeviceLostReason::Destroyed { log(&format!("graphics lost: {m}")); l.store(true, Ordering::Release); });
        gpu.device.on_uncaptured_error(Box::new(|e| log(&format!("graphics: {e}"))));
        let known = cfg.v["lat"].is_number() && cfg.v["lon"].is_number(); let zone = zone(); let (lat, lon) = (cfg.v["lat"].as_f64().unwrap_or(24.0), cfg.v["lon"].as_f64().unwrap_or(zone / 240.0)); // until we know better, the time zone gives a fair longitude
        let mut world = World::new(lat, lon, now()); world.open = gpu.facts.open; world.interactive = cfg.on("pointer", true); let place = cfg.v["place"].as_str().unwrap_or("Unknown place").to_string();
        let mut a = App { scales: i.backend == wgpu::Backend::Dx12, inst, adapter, gpu, outs: vec![], world, cfg, tx, rx, look, lost, lib, current: e.id, next: None, place, label: if known { "Waiting for weather" } else { "Choose a city to start live weather" }.into(), known, first: true, fetch_at: None, power_at: None, looked: None, plugged: None, low: false, saver: false, day: -1, redo: None, tries: 0, asked: 0, report: None, weather_pick: None, time_pick: "now".into(), moment: None, last: Instant::now(), held: false, away: false, zone, frames: 0 };
        a.check(); a.open(d); if a.outs.is_empty() { return Err("No screen could be used.".into()); } Ok(a)
    }
    fn size(&self, s: &desk::Spot) -> (u32, u32) { let (w, h) = (s.area.2 as u32, s.area.3 as u32); if self.scales { pixels(w, h, self.saver) } else { (w, h) } }
    /// Makes a surface for every screen. A screen that fails is left out and tried again shortly.
    fn open(&mut self, d: &Desk) {
        self.outs.clear(); self.redo = None; self.looked = None; let mut failed = d.spots.is_empty();
        for (spot, s) in d.spots.iter().enumerate() {
            let (width, height) = self.size(s); let conf = wgpu::SurfaceConfiguration { usage: wgpu::TextureUsages::RENDER_ATTACHMENT, format: wgpu::TextureFormat::Bgra8Unorm, width, height, present_mode: wgpu::PresentMode::Fifo, desired_maximum_frame_latency: 1, alpha_mode: wgpu::CompositeAlphaMode::Auto, view_formats: vec![] };
            let made = surface(&self.inst, s.window).and_then(|f| if f.get_capabilities(&self.adapter).formats.contains(&conf.format) { guarded(&self.gpu.device, || f.configure(&self.gpu.device, &conf)).map(|_| f) } else { Err("its graphics chip is another one".into()) });
            match made { Ok(surface) => { let mut view = self.gpu.view((width, height)); view.glass_on = self.cfg.on("rain-on-glass", true); self.outs.push(Out { spot, surface, conf, view, drawn: None, hidden: 0.0 }); } Err(e) => { log(&format!("a screen was skipped: {e}")); failed = true; } }
        }
        if !failed { self.tries = 0; } else if self.tries < 6 { self.redo = Some(Instant::now() + Duration::from_secs(1 << self.tries)); self.tries += 1; }
    }
    fn run(&mut self, d: &mut Desk, after: Option<u64>) -> Result<bool, String> {
        let begin = Instant::now(); let mut mark = (Instant::now(), 0u64); let mut seen = Instant::now(); let mut told = Instant::now() - Duration::from_secs(9); let mut stale = false;
        loop {
            let t = Instant::now(); desk::pump(); if after.is_some_and(|s| begin.elapsed().as_secs() >= s) { return Ok(false); } if self.lost.load(Ordering::Acquire) { return Ok(true); }
            if self.outs.is_empty() && self.tries >= 6 && self.redo.is_none() && !d.spots.is_empty() { log("no screen can be drawn on any more"); return Ok(true); }
            // changes come in bursts, so they must hold for two looks in a row
            if seen.elapsed().as_millis() > 700 { seen = Instant::now(); let now = d.stale(); if now && stale { log("the desktop changed"); self.outs.clear(); d.reopen(); self.tries = 0; self.open(d); stale = false; } else { stale = now; } }
            if self.redo.is_some_and(|t| Instant::now() >= t) { self.outs.clear(); d.reopen(); self.open(d); }
            let Some(fps) = self.frame(d) else { return Ok(false) };
            if told.elapsed().as_millis() > 700 { told = Instant::now(); let l = self.look(); if let Ok(mut k) = self.look.lock() { *k = l; } }
            if mark.0.elapsed().as_secs() >= 10 { if stats() { log(&format!("{:.1} frames a second, hidden {:?}, {} {}", (self.frames - mark.1) as f32 / mark.0.elapsed().as_secs_f32(), self.outs.iter().map(|o| (o.hidden * 100.0) as i32).collect::<Vec<_>>(), self.place, self.label)); } mark = (Instant::now(), self.frames); }
            std::thread::sleep(Duration::from_secs_f32(1.0 / fps).saturating_sub(t.elapsed()));
        }
    }
    /// One turn of the main loop. Gives the wanted frame rate, or None to stop.
    fn frame(&mut self, d: &Desk) -> Option<f32> {
        let gap = self.last.elapsed().as_secs_f32(); self.last = Instant::now(); let slept = gap > 90.0; if slept { self.woke(); }
        while let Ok(m) = self.rx.try_recv() { match m { Msg::Quit => return None, m => self.mail(m) } }
        if self.known && self.fetch_at.is_none_or(|t| Instant::now() >= t) { self.fetch_at = Some(Instant::now() + Duration::from_secs(600)); self.fetch(); }
        if self.power_at.is_none_or(|t| t.elapsed().as_secs() >= 15) { let was = self.saver; self.check(); if was != self.saver && self.scales { self.open(d); } }
        let real = now(); self.world.clock = ((real + self.zone).rem_euclid(43200.0) / 3600.0) as f32; let shown = self.shown(real); if slept { self.world.now = self.world.goal; } self.world.step(gap.min(0.3), shown);
        if self.next.is_some() { self.world.fade -= gap.min(0.1) * 2.6; if self.world.fade <= 0.0 { self.world.fade = 0.0; self.swap(); } } else if self.world.fade < 1.0 { self.world.fade = (self.world.fade + gap.min(0.1) * 1.8).min(1.0); }
        let all = self.outs.iter().all(|o| o.hidden > 0.985); if self.looked.is_none_or(|t| t.elapsed().as_millis() > if all { 250 } else { 1000 }) { self.looked = Some(Instant::now()); let h = d.hidden(); for o in &mut self.outs { o.hidden = h.get(o.spot).copied().unwrap_or(0.0); } }
        let pointer = d.pointer();
        if let Some((i, u)) = pointer { if let Some(o) = self.outs.iter().find(|o| o.spot == i) { let p = self.gpu.to_scene((o.conf.width, o.conf.height), u); self.world.point(p, gap.min(0.1)); let down = desk::pressed(); if down && !self.held { self.world.click(p, self.gpu.facts.horizon); } self.held = down; } }
        let mut drew = false; if self.away { return Some(2.0); } // locked: nobody can see it
        for o in &mut self.outs {
            // covered: rest, but draw one frame now and then, so what shows through the taskbar stays right
            if o.hidden > 0.985 && o.drawn.is_some_and(|t| t.elapsed().as_secs() < 10) { continue; }
            let dev = &self.gpu.device; let wrong = match guarded(dev, || o.surface.get_current_texture()) {
                Ok(Ok(tex)) => { let dt = o.drawn.map_or(0.0, |t| t.elapsed().as_secs_f32()).min(0.1); self.gpu.draw(&mut o.view, &self.world, dt, pointer.filter(|p| p.0 == o.spot).map(|p| p.1), &tex.texture.create_view(&Default::default())); tex.present(); o.drawn = Some(Instant::now()); drew = true; None }
                Ok(Err(wgpu::SurfaceError::Outdated | wgpu::SurfaceError::Lost)) => guarded(dev, || o.surface.configure(dev, &o.conf)).err(), Ok(Err(wgpu::SurfaceError::Timeout)) => None, Ok(Err(e)) => Some(e.to_string()), Err(e) => Some(e) };
            if let Some(e) = wrong { if self.redo.is_none() { log(&format!("a screen can't be drawn on: {e}")); self.redo = Some(Instant::now() + Duration::from_secs(2)); } }
        }
        if drew { self.frames += 1; if self.frames == 1 { log("first frame drawn"); } }
        let least = self.outs.iter().map(|o| o.hidden).fold(1.0, f32::min); Some(self.world.wanted_fps(self.saver).min(rate(least, sys::idle(), self.world.fade)))
    }
    fn woke(&mut self) { self.fetch_at = None; self.first = true; self.power_at = None; } // the old weather, zone and day say nothing any more
    fn shown(&mut self, real: f64) -> f64 {
        if self.time_pick == "now" { return real; } let hour = (real / 3600.0) as i64;
        if !self.moment.as_ref().is_some_and(|m| m.0 == self.time_pick && m.1 == hour) { self.moment = Some((self.time_pick.clone(), hour, astro::moment(&self.time_pick, real, self.world.lat, self.world.lon))); }
        self.moment.as_ref().map_or(real, |m| m.2)
    }
    fn mail(&mut self, m: Msg) { match m {
        Msg::Event(s) => self.signal(s), Msg::Note(n) => { log(&n); self.label = n; } Msg::Quit => {} Msg::Woke => self.woke(), Msg::Away(x) => self.away = x,
        Msg::Report(id, _) if id != self.asked => {} // about a place we left, or an older question
        Msg::Report(_, Some(r)) => self.signal(Signal::Weather(r)), Msg::Report(_, None) => { self.label = "Weather unavailable, trying again soon".into(); self.fetch_at = Some(Instant::now() + Duration::from_secs(60)); }
        Msg::Place(lat, lon, name) => { log(&format!("following {name}")); self.world.lat = lat; self.world.lon = lon; for (k, v) in [("lat", json!(lat)), ("lon", json!(lon)), ("place", json!(name))] { self.cfg.set(k, v); } self.place = name; self.known = true; self.first = true; self.fetch_at = None; self.moment = None; self.asked += 1; self.report = None; self.label = "Waiting for weather".into(); }
        Msg::City(n) => { self.label = format!("Finding {n}…"); let tx = self.tx.clone(); std::thread::spawn(move || { let r = web(&format!("https://geocoding-api.open-meteo.com/v1/search?count=1&name={}", escape(n.trim()))); let _ = tx.send(match r.and_then(|t| weather::parse_place(&t)) { Some((a, b, c)) => Msg::Place(a, b, c), None => Msg::Note(format!("Couldn't find {n}")) }); }); }
        Msg::Add(p) => match add(&p) { Ok(p) => { self.lib = library(); self.cfg.set("daily", json!(false)); self.next = Some(p); } Err(e) => { log(&format!("can't add {}: {e}", p.display())); std::thread::spawn(move || ui::alert(&format!("This wallpaper can't be added.\n\n{e}"))); } },
        Msg::Toggle(k) if k == "login" => if let Err(e) = sys::set_login(!sys::at_login()) { log(&format!("login: {e}")) },
        Msg::Toggle(k) => { let d = match k.as_str() { "pointer" | "events" | "rain-on-glass" => true, "daily" | "best" => false, _ => return log(&format!("no setting called {k}")) }; let x = !self.cfg.on(&k, d); self.cfg.set(&k, json!(x));
            self.world.interactive = self.cfg.on("pointer", true); let g = self.cfg.on("rain-on-glass", true); for o in &mut self.outs { o.view.glass_on = g; } self.power_at = None; if k == "daily" { self.day = -1; } }
    } }
    /// Every event, wherever it came from, ends up here.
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
    fn live(&mut self) { self.world.live = self.weather_pick.is_none() && self.time_pick == "now"; }
    fn look(&self) -> Look {
        let s = &self.world.sky; let shape = match (s.illum, s.waxing) { (x, _) if x > 0.985 => "Full Moon", (x, _) if x < 0.015 => "New Moon", (x, true) if x > 0.53 => "Waxing gibbous", (x, false) if x > 0.53 => "Waning gibbous", (x, true) if x > 0.47 => "First quarter", (x, false) if x > 0.47 => "Last quarter", (_, true) => "Waxing crescent", _ => "Waning crescent" };
        Look { head: format!("{} · {}", self.place, self.label), moon: format!("{shape}, {:.0}% lit, {}", s.illum * 100.0, if s.moon.alt > 0.0 { "up now" } else { "below the horizon" }), current: self.current.clone(), weather: self.weather_pick.clone().unwrap_or("Live".into()), time: self.time_pick.clone(), on: ui::switches(|k, d| self.cfg.on(k, d)) }
    }
    fn check(&mut self) {
        self.power_at = Some(Instant::now()); self.zone = zone(); let p = sys::power(); if self.plugged.is_some_and(|x| x == p.battery) { self.signal(Signal::Power { plugged: !p.battery }); } self.plugged = Some(!p.battery);
        let low = p.battery && p.charge.is_some_and(|c| c <= 20); if low && !self.low { self.signal(Signal::LowBattery); } self.low = low; self.saver = p.saving || (p.battery && !self.cfg.on("best", false));
        let day = ((now() + self.zone) / 86400.0) as i64; if self.cfg.on("daily", false) && day != self.day && !self.lib.is_empty() { self.day = day; let e = &self.lib[day.rem_euclid(self.lib.len() as i64) as usize]; if e.id != self.current { self.next = Some(e.path.clone()); } }
    }
    fn swap(&mut self) {
        let Some(p) = self.next.take() else { return };
        let r = (|| -> Result<String, String> { let m = map(&p)?; let k = Pack::read(&m)?; if !k.is_scene() { return Err("no scene inside".into()); } self.gpu.set_scene(&k); self.world.open = k.card.facts.open; let g = self.cfg.on("rain-on-glass", true); for o in &mut self.outs { o.view = self.gpu.view((o.conf.width, o.conf.height)); o.view.glass_on = g; } Ok(k.card.id) })();
        match r { Ok(id) => { log(&format!("wallpaper {id}")); self.cfg.set("wallpaper", json!(id)); self.current = id; } Err(e) => log(&format!("can't show {}: {e}", p.display())) }
    }
    fn fetch(&mut self) { self.asked += 1; let id = self.asked; let tx = self.tx.clone(); let url = format!("https://api.open-meteo.com/v1/forecast?latitude={:.2}&longitude={:.2}&current=temperature_2m,precipitation,rain,showers,snowfall,snow_depth,weather_code,cloud_cover,wind_speed_10m,wind_gusts_10m,visibility", self.world.lat, self.world.lon); std::thread::spawn(move || { let _ = tx.send(Msg::Report(id, web(&url).as_deref().and_then(weather::parse))); }); }
}
/// Nobody can see much, or nobody is there: draw less.
fn rate(hidden: f32, idle: f32, fade: f32) -> f32 { if hidden > 0.985 { 8.0 } else if fade < 1.0 { 30.0 } else if hidden > 0.85 { 6.0 } else if hidden > 0.6 { 12.0 } else if idle > 300.0 { 8.0 } else { 60.0 } }
fn check_file(p: &Path) -> Result<String, String> { let m = map(p)?; let k = Pack::read(&m)?; if !k.is_scene() { return Err("This file holds no wallpaper.".into()); } Ok(k.card.id) }
/// Copies a wallpaper into the user's own folder, after checking it.
fn add(from: &Path) -> Result<PathBuf, String> {
    let safe: String = check_file(from)?.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' }).collect(); let to = own_folder().join(format!("{safe}.sky"));
    if from != to { let tmp = to.with_extension("part"); std::fs::create_dir_all(own_folder()).and_then(|_| std::fs::copy(from, &tmp)).and_then(|_| std::fs::rename(&tmp, &to)).map_err(|e| e.to_string())?; } Ok(to)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn v(a: &[&str]) -> Vec<String> { a.iter().map(|x| x.to_string()).collect() }
    #[test] fn words_become_messages() {
        let line = |a: &[&str]| request(&v(a)); assert!(matches!(understand(&line(&["weather", "Partly", "cloudy"]).unwrap()), Some(Msg::Event(Signal::ShowWeather(n))) if n == "Partly cloudy"));
        assert!(matches!(understand(&line(&["city", "Cox's", "Bazar"]).unwrap()), Some(Msg::City(n)) if n == "Cox's Bazar")); assert!(matches!(understand("quit\n"), Some(Msg::Quit)));
        for bad in [&["city"][..], &["weather"], &["nonsense"], &["add", "missing.sky"], &[]] { assert!(line(bad).is_none()); } for bad in ["", "format c:", "skylived://nothing"] { assert!(understand(bad).is_none()); }
    }
    #[test] fn options_can_stand_anywhere() { let w = |a: &[&str]| words(&v(a)).join(" "); assert_eq!(w(&["--seconds", "26", "city", "Sylhet"]), "city Sylhet"); assert_eq!(w(&["--plain", "--again", "2"]), ""); assert_eq!(number(&v(&["--again", "2"]), "--again"), Some(2)); }
    #[test] fn sizes() { assert_eq!(pixels(1920, 1080, false), (1920, 1080)); assert_eq!(pixels(1366, 768, false), (1366, 768)); let (w, h) = pixels(3840, 2160, false); assert!((w * h) as f64 <= 6.2e6 && w > 3000); let (w, h) = pixels(1920, 1080, true); assert_eq!((w, h), (1344, 756)); }
    #[test] fn rests_when_unseen() { assert_eq!(rate(0.0, 0.0, 1.0), 60.0); assert_eq!(rate(1.0, 0.0, 0.5), 8.0); assert_eq!(rate(0.9, 0.0, 1.0), 6.0); assert_eq!(rate(0.0, 400.0, 1.0), 8.0); }
    #[test] fn own_wallpapers_replace_ours() {
        let e = |d: &str, id: &str| Entry { path: format!("{d}/{id}.sky").into(), id: id.into(), name: d.into() }; let mut l = vec![]; for (d, id, own) in [("ours", "a", false), ("ours", "b", false), ("mine", "a", true), ("mine", "c", true)] { keep(&mut l, e(d, id), own); }
        assert_eq!(l.iter().map(|e| format!("{}-{}", e.name, e.id)).collect::<Vec<_>>(), ["mine-a", "ours-b", "mine-c"]);
    }
}
