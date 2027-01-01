//! The Mac app: a window behind the desktop icons, a menu bar item, live weather and location.
#![allow(non_upper_case_globals)]
use block2::RcBlock;
use engine::{astro, render::{Gpu, View}, scene::Pack, signals::{self, Signal}, weather::{self, Weather, World}};
use objc2::{define_class, msg_send, rc::Retained, runtime::{AnyObject, ProtocolObject}, sel, AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::*;
use objc2_core_location::*;
use objc2_foundation::*;
use objc2_quartz_core::*;
use objc2_service_management::{SMAppService, SMAppServiceStatus};
use std::{cell::RefCell, collections::VecDeque, ffi::c_void, path::{Path, PathBuf}, sync::{Arc, Mutex}, time::Instant};

#[link(name = "IOKit", kind = "framework")]
extern "C" { fn IOPSGetTimeRemainingEstimate() -> f64; fn IOPSCopyPowerSourcesInfo() -> *mut AnyObject; fn IOPSCopyPowerSourcesList(info: *const AnyObject) -> *mut NSArray<AnyObject>; fn IOPSGetPowerSourceDescription(info: *const AnyObject, source: *const AnyObject) -> *const NSDictionary<NSString, AnyObject>; }
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" { fn CGWindowLevelForKey(key: i32) -> i32; fn CGWindowListCopyWindowInfo(option: u32, window: u32) -> *mut NSArray<NSDictionary<NSString, AnyObject>>; fn CGEventSourceSecondsSinceLastEventType(state: i32, kind: u32) -> f64; }

/// Test builds keep a short log and one picture in ~/Library/Logs/Skylived. Nothing leaves the Mac.
mod diag {
    use std::io::Write;
    pub fn dir() -> std::path::PathBuf { let d = std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default()).join("Library/Logs/Skylived"); let _ = std::fs::create_dir_all(&d); d }
    pub fn log(s: &str) { eprintln!("{s}"); if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir().join("skylived.log")) { let _ = writeln!(f, "{:.1} {s}", super::now()); } }
    #[repr(C)] struct Usage { user: [i64; 2], sys: [i64; 2], maxrss: i64, rest: [i64; 13] }
    extern "C" { fn getrusage(who: i32, u: *mut Usage) -> i32; }
    /// processor seconds used, peak memory in MB
    pub fn usage() -> (f64, f64) { let mut u: Usage = unsafe { std::mem::zeroed() }; unsafe { getrusage(0, &mut u) }; let s = |t: [i64; 2]| t[0] as f64 + (t[1] & 0xffff_ffff) as f64 / 1e6; (s(u.user) + s(u.sys), u.maxrss as f64 / 1e6) }
}

struct Screen { window: Retained<NSWindow>, layer: Retained<CAMetalLayer>, surface: wgpu::Surface<'static>, conf: wgpu::SurfaceConfiguration,
    view: View, link: Retained<CADisplayLink>, frame: NSRect, last: Instant, fps: f32, hidden: f32, looked: Option<Instant> }
#[derive(Default)]
struct Inbox { signals: VecDeque<Signal>, place: Option<(f64, f64, String)>, note: Option<String> }

/// One wallpaper on disk. Only its card and small picture are read until it is chosen.
struct Entry { path: PathBuf, id: String, name: String, credit: String, thumb: Option<Retained<NSImage>> }
fn own_folder() -> PathBuf { let d = PathBuf::from(std::env::var("HOME").unwrap_or_default()).join("Library/Application Support/Skylived/Wallpapers"); let _ = std::fs::create_dir_all(&d); d }
fn resource(name: &str) -> PathBuf { NSBundle::mainBundle().resourcePath().map(|p| PathBuf::from(p.to_string()).join(name)).filter(|p| p.exists()).unwrap_or_else(|| Path::new("assets").join(name)) }
/// Files are mapped, not loaded: the system reads only the parts we touch and can drop them again.
fn map(p: &Path) -> Result<memmap2::Mmap, String> { let f = std::fs::File::open(p).map_err(|e| format!("{}: {e}", p.display()))?; unsafe { memmap2::Mmap::map(&f) }.map_err(|e| e.to_string()) }
fn library() -> Vec<Entry> {
    let mut v: Vec<Entry> = vec![];
    for dir in [resource("Wallpapers"), own_folder()] { let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "sky")).collect(); files.sort();
        for p in files { let Ok(m) = map(&p) else { continue };
            match Pack::read(&m) { Ok(k) if k.is_scene() && k.card.fits("macos") && !v.iter().any(|e| e.id == k.card.id) => {
                    let thumb = k.thumb.and_then(|t| NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(t))); if let Some(t) = &thumb { t.setSize(NSSize::new(64.0, 40.0)); }
                    v.push(Entry { path: p, id: k.card.id, name: k.card.name, credit: k.card.credit, thumb }) }
                Ok(_) => {} Err(e) => diag::log(&format!("skipped {}: {e}", p.display())) } } }
    v
}
/// Charge in percent, when there is a battery.
fn battery() -> Option<i64> { unsafe {
    let info = Retained::from_raw(IOPSCopyPowerSourcesInfo())?; let list = Retained::from_raw(IOPSCopyPowerSourcesList(&*info))?;
    let d = IOPSGetPowerSourceDescription(&*info, &*list.firstObject()?).as_ref()?; Some(d.objectForKey(&ns("Current Capacity"))?.downcast_ref::<NSNumber>()?.integerValue() as i64) } }
/// How much of a screen is hidden behind windows, 0 to 1. Reads window outlines only, which needs no permission.
fn covered(f: &NSRect, main_h: f64) -> f32 {
    let Some(list) = (unsafe { Retained::from_raw(CGWindowListCopyWindowInfo(1 | 16, 0)) }) else { return 0.0 };
    const W: usize = 24; const H: usize = 15; let mut hit = [false; W * H]; let top = main_h - (f.origin.y + f.size.height);
    let num = |d: &NSDictionary<NSString, AnyObject>, k: &str| d.objectForKey(&ns(k)).and_then(|x| x.downcast_ref::<NSNumber>().map(|n| n.doubleValue()));
    for w in list.iter() { if num(&w, "kCGWindowLayer") != Some(0.0) || num(&w, "kCGWindowAlpha").unwrap_or(1.0) < 0.95 { continue; }
        let Some(b) = w.objectForKey(&ns("kCGWindowBounds")) else { continue }; let Some(b) = b.downcast_ref::<NSDictionary>() else { continue }; let b: &NSDictionary<NSString, AnyObject> = unsafe { &*(b as *const NSDictionary).cast() };
        let (Some(x), Some(y), Some(ww), Some(hh)) = (num(b, "X"), num(b, "Y"), num(b, "Width"), num(b, "Height")) else { continue };
        for j in 0..H { let py = top + (j as f64 + 0.5) / H as f64 * f.size.height; if py < y || py > y + hh { continue; } for i in 0..W { let px = f.origin.x + (i as f64 + 0.5) / W as f64 * f.size.width; if px >= x && px <= x + ww { hit[j * W + i] = true; } } } }
    hit.iter().filter(|x| **x).count() as f32 / (W * H) as f32
}

struct App {
    inst: wgpu::Instance, gpu: Gpu, screens: Vec<Screen>, world: World, inbox: Arc<Mutex<Inbox>>,
    place: String, manual: bool, known: bool, label: String, first_report: bool,
    last_step: Instant, last_fetch: Option<Instant>, last_power: Option<Instant>, saver: bool, always_best: bool,
    weather_pick: Option<String>, time_pick: String, held: bool,
    glass: bool, status: Retained<NSStatusItem>, head: Retained<NSMenuItem>, moon: Retained<NSMenuItem>, menu: Retained<NSMenu>,
    loc: Option<Retained<CLLocationManager>>, zone: f64, plugged: Option<bool>, low: bool, listen: bool,
    lib: Vec<Entry>, current: String, next: Option<PathBuf>, daily: bool, day: i64, papers: Retained<NSMenu>, frames: u64, born: Instant, mark: (Instant, u64, f64),
}
#[derive(Default)]
struct Ivars { app: RefCell<Option<App>> }

fn now() -> f64 { NSDate::now().timeIntervalSince1970() }
fn ns(s: &str) -> Retained<NSString> { NSString::from_str(s) }
fn prefs() -> Retained<NSUserDefaults> { NSUserDefaults::standardUserDefaults() }

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SkylivedDelegate"]
    #[ivars = Ivars]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl NSApplicationDelegate for Delegate {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn launched(&self, _n: &NSNotification) { self.start(); }
        #[unsafe(method(applicationDidChangeScreenParameters:))]
        fn screens_changed(&self, _n: &NSNotification) { self.build_screens(); }
        // skylived:// links from other apps and Shortcuts, and .sky files that are double-clicked
        #[unsafe(method(application:openURLs:))]
        fn open_urls(&self, _a: &NSApplication, urls: &NSArray<NSURL>) {
            for u in urls.iter() { if u.isFileURL() { if let Some(p) = u.path() { self.install(Path::new(&p.to_string())); } }
                else if let Some(sg) = u.absoluteString().and_then(|t| signals::from_link(&t.to_string())) { self.with(|a| a.inbox.lock().unwrap().signals.push_back(sg)); } }
        }
    }
    unsafe impl NSWindowDelegate for Delegate {
        // fully covered, asleep or locked: stop drawing completely
        #[unsafe(method(windowDidChangeOcclusionState:))]
        fn occlusion(&self, _n: &NSNotification) {
            if let Ok(mut a) = self.ivars().app.try_borrow_mut() { if let Some(a) = a.as_mut() { for s in &mut a.screens {
                let hidden = !s.window.occlusionState().contains(NSWindowOcclusionState::Visible);
                if !hidden && s.link.isPaused() { s.last = Instant::now(); }
                s.link.setPaused(hidden);
            } } }
        }
    }
    unsafe impl CLLocationManagerDelegate for Delegate {
        #[unsafe(method(locationManager:didUpdateLocations:))]
        fn located(&self, m: &CLLocationManager, l: &NSArray<CLLocation>) {
            if let Some(p) = l.lastObject() { let c = unsafe { p.coordinate() }; unsafe { m.stopUpdatingLocation() };
                self.with(|a| if !a.manual { a.moved(c.latitude, c.longitude, "Your location".into()); }); }
        }
        #[unsafe(method(locationManager:didFailWithError:))]
        fn lost(&self, _m: &CLLocationManager, _e: &NSError) { self.with(|a| if !a.known { a.label = "Choose a city to start live weather".into(); }); }
        #[unsafe(method(locationManagerDidChangeAuthorization:))]
        fn allowed(&self, m: &CLLocationManager) {
            let s = unsafe { m.authorizationStatus() };
            if s == CLAuthorizationStatus::AuthorizedAlways || s == CLAuthorizationStatus::AuthorizedWhenInUse { unsafe { m.startUpdatingLocation() } }
        }
    }
    unsafe impl NSMenuDelegate for Delegate {
        #[unsafe(method(menuNeedsUpdate:))]
        fn refresh_menu(&self, _m: &NSMenu) { let mtm = self.mtm(); self.with(|a| { a.refresh(); a.list_papers(mtm, self); }); }
    }

    impl Delegate {
        #[unsafe(method(tick:))]
        fn tick(&self, link: &CADisplayLink) {
            let mtm = self.mtm();
            self.with(|a| if let Some(i) = a.screens.iter().position(|s| std::ptr::eq(&*s.link, link)) { a.frame(i, mtm); });
        }
        #[unsafe(method(pickWeather:))]
        fn pick_weather(&self, it: &NSMenuItem) { let t = it.title().to_string(); self.with(|a| a.show_weather(&t)); }
        #[unsafe(method(pickPaper:))]
        fn pick_paper(&self, it: &NSMenuItem) { let k = it.tag() as usize; self.with(|a| { a.daily = false; prefs().setBool_forKey(false, &ns("daily")); if let Some(e) = a.lib.get(k) { a.next = Some(e.path.clone()); } }); }
        #[unsafe(method(addPaper:))]
        fn add_paper(&self, _s: &AnyObject) { let mtm = self.mtm(); let p = NSOpenPanel::openPanel(mtm); p.setMessage(Some(&ns("Choose a Skylived wallpaper (.sky)"))); p.setAllowsMultipleSelection(true);
            #[allow(deprecated)] NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
            if p.runModal() == NSModalResponseOK { for u in p.URLs().iter() { if let Some(x) = u.path() { self.install(Path::new(&x.to_string())); } } } }
        #[unsafe(method(showFolder:))]
        fn show_folder(&self, _s: &AnyObject) { NSWorkspace::sharedWorkspace().openURL(&NSURL::fileURLWithPath(&ns(&own_folder().to_string_lossy()))); }
        #[unsafe(method(toggleDaily:))]
        fn toggle_daily(&self, _s: &AnyObject) { self.with(|a| { a.daily = !a.daily; a.day = -1; prefs().setBool_forKey(a.daily, &ns("daily")); }); }
        #[unsafe(method(toggleListen:))]
        fn toggle_listen(&self, _s: &AnyObject) { self.with(|a| { a.listen = !a.listen; prefs().setBool_forKey(!a.listen, &ns("deaf")); }); }
        #[unsafe(method(tryPing:))]
        fn try_ping(&self, _s: &AnyObject) { self.with(|a| a.world.feel(&Signal::Ping { color: [1.0, 0.5, 0.14], strength: 1.0 })); }
        #[unsafe(method(pickTime:))]
        fn pick_time(&self, it: &NSMenuItem) { let t = it.title().to_string(); self.with(|a| { a.time_pick = t.to_lowercase(); a.sync_live(); }); }
        #[unsafe(method(toggleTouch:))]
        fn toggle_touch(&self, _s: &AnyObject) { self.with(|a| { a.world.interactive = !a.world.interactive; prefs().setBool_forKey(!a.world.interactive, &ns("noTouch")); }); }
        #[unsafe(method(toggleGlass:))]
        fn toggle_glass(&self, _s: &AnyObject) { self.with(|a| { a.glass = !a.glass; prefs().setBool_forKey(!a.glass, &ns("noGlass")); for s in &mut a.screens { s.view.glass_on = a.glass; } }); }
        #[unsafe(method(toggleBest:))]
        fn toggle_best(&self, _s: &AnyObject) { self.with(|a| { a.always_best = !a.always_best; prefs().setBool_forKey(a.always_best, &ns("best")); a.last_power = None; }); }
        #[unsafe(method(toggleLogin:))]
        fn toggle_login(&self, _s: &AnyObject) { unsafe { let s = SMAppService::mainAppService();
            let _ = if s.status() == SMAppServiceStatus::Enabled { s.unregisterAndReturnError() } else { s.registerAndReturnError() }; } }
        #[unsafe(method(useLocation:))]
        fn use_location(&self, _s: &AnyObject) { self.with(|a| { a.manual = false; prefs().setBool_forKey(false, &ns("manual")); }); self.ask_location(); }
        #[unsafe(method(chooseCity:))]
        fn choose_city(&self, _s: &AnyObject) { self.city(); }
        #[unsafe(method(quit:))]
        fn quit(&self, _s: &AnyObject) { NSApplication::sharedApplication(self.mtm()).terminate(None); }
    }
);

impl Delegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> { let this = Self::alloc(mtm).set_ivars(Ivars::default()); unsafe { msg_send![super(this), init] } }
    fn with(&self, f: impl FnOnce(&mut App)) { if let Ok(mut a) = self.ivars().app.try_borrow_mut() { if let Some(a) = a.as_mut() { f(a) } } }

    fn start(&self) {
        let mtm = self.mtm();
        match self.setup(mtm) {
            Ok(a) => { *self.ivars().app.borrow_mut() = Some(a); self.build_screens(); let manual = self.ivars().app.borrow().as_ref().is_some_and(|a| a.manual); if !manual { self.ask_location(); } }
            Err(e) => { diag::log(&format!("could not start: {e}")); let al = NSAlert::new(mtm); al.setMessageText(&ns("Skylived can't start")); al.setInformativeText(&ns(&e)); al.runModal(); NSApplication::sharedApplication(mtm).terminate(None); }
        }
    }
    fn setup(&self, mtm: MainThreadMarker) -> Result<App, String> {
        let p = prefs(); let want = p.stringForKey(&ns("wallpaper")).map(|s| s.to_string()); let lib = library();
        let e = lib.iter().find(|e| Some(&e.id) == want.as_ref()).or(lib.iter().find(|e| e.id == "ali-amjad-clock")).or(lib.first()).ok_or("No wallpapers were found.")?; let current = e.id.clone();
        let (file, shared_file) = (map(&e.path)?, map(&resource("shared.sky"))?); let pack = Pack::read(&file)?; let shared = Pack::read(&shared_file)?;
        let inst = wgpu::Instance::new(&wgpu::InstanceDescriptor { backends: wgpu::Backends::METAL, ..Default::default() });
        // on Macs with two graphics chips this picks the frugal one
        let ad = pollster::block_on(inst.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::LowPower, ..Default::default() })).map_err(|e| e.to_string())?;
        let info = ad.get_info(); diag::log(&format!("graphics: {} {:?}", info.name, info.backend));
        let gpu = Gpu::new(&ad, &shared, &pack, wgpu::TextureFormat::Bgra8Unorm)?;
        let known = p.objectForKey(&ns("lat")).is_some();
        // until we know better, the time zone gives a fair longitude
        let (lat, lon) = if known { (p.doubleForKey(&ns("lat")), p.doubleForKey(&ns("lon"))) } else { (24.0, NSTimeZone::localTimeZone().secondsFromGMT() as f64 / 240.0) };
        let mut world = World::new(lat, lon, now()); world.open = pack.card.facts.open; world.interactive = !p.boolForKey(&ns("noTouch"));
        let (status, menu, head, moon, papers) = self.menu(mtm);
        Ok(App { inst, gpu, screens: vec![], world, inbox: Default::default(), place: p.stringForKey(&ns("place")).map_or("Unknown place".into(), |s| s.to_string()), manual: p.boolForKey(&ns("manual")), known, label: "Waiting for weather".into(),
            first_report: true, last_step: Instant::now(), last_fetch: None, last_power: None, saver: false, always_best: p.boolForKey(&ns("best")), weather_pick: None, time_pick: "now".into(), held: false, glass: !p.boolForKey(&ns("noGlass")), status, head, moon, menu, loc: None, zone: NSTimeZone::localTimeZone().secondsFromGMT() as f64, plugged: None, low: false, listen: !p.boolForKey(&ns("deaf")), lib, current, next: None, daily: p.boolForKey(&ns("daily")), day: -1, papers, frames: 0, born: Instant::now(), mark: (Instant::now(), 0, 0.0) })
    }
    fn menu(&self, mtm: MainThreadMarker) -> (Retained<NSStatusItem>, Retained<NSMenu>, Retained<NSMenuItem>, Retained<NSMenuItem>, Retained<NSMenu>) {
        let item = |t: &str, a: Option<objc2::runtime::Sel>, k: &str| { let i = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &ns(t), a, &ns(k)) }; unsafe { i.setTarget(Some(self)) }; i };
        let menu = NSMenu::new(mtm); menu.setDelegate(Some(ProtocolObject::from_ref(self)));
        let head = item("Waiting for weather", None, ""); let moon = item("Moon", None, ""); menu.addItem(&head); menu.addItem(&moon); menu.addItem(&NSMenuItem::separatorItem(mtm));
        let top = item("Wallpaper", None, ""); let papers = NSMenu::initWithTitle(NSMenu::alloc(mtm), &ns("Wallpaper")); top.setSubmenu(Some(&papers)); menu.addItem(&top);
        let sub = |title: &str, names: Vec<&str>, act| { let top = item(title, None, ""); let m = NSMenu::initWithTitle(NSMenu::alloc(mtm), &ns(title)); for n in names { m.addItem(&item(n, Some(act), "")); } top.setSubmenu(Some(&m)); menu.addItem(&top); };
        sub("Weather", std::iter::once("Live").chain(Weather::PRESETS.iter().map(|p| p.0)).collect(), sel!(pickWeather:));
        sub("Time", vec!["Now", "Sunrise", "Morning", "Noon", "Sunset", "Night"], sel!(pickTime:));
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        for (t, a) in [("Use My Location", sel!(useLocation:)), ("Choose City…", sel!(chooseCity:))] { menu.addItem(&item(t, Some(a), "")); }
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        for (t, a) in [("React to the Pointer", sel!(toggleTouch:)), ("Raindrops on the Screen", sel!(toggleGlass:)), ("React to System Events", sel!(toggleListen:)), ("Full Quality on Battery", sel!(toggleBest:)), ("Open at Login", sel!(toggleLogin:))] { menu.addItem(&item(t, Some(a), "")); }
        menu.addItem(&NSMenuItem::separatorItem(mtm)); menu.addItem(&item("Send a Test Light", Some(sel!(tryPing:)), "")); menu.addItem(&item("Weather data by Open-Meteo.com", None, "")); menu.addItem(&item("Quit Skylived", Some(sel!(quit:)), "q"));
        let st = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        if let Some(b) = st.button(mtm) { match NSImage::imageWithSystemSymbolName_accessibilityDescription(&ns("cloud.sun"), Some(&ns("Skylived"))) { Some(i) => b.setImage(Some(&i)), None => b.setTitle(&ns("Sky")) } }
        st.setMenu(Some(&menu)); (st, menu, head, moon, papers)
    }
    /// Copies a pack into the user's own folder, after checking it, and shows it.
    fn install(&self, from: &Path) {
        let done = (|| -> Result<PathBuf, String> { let m = map(from)?; let k = Pack::read(&m)?; if !k.is_scene() { return Err("This file holds no wallpaper.".into()); } k.card.check()?;
            let safe: String = k.card.id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' }).collect(); let to = own_folder().join(format!("{safe}.sky"));
            if from != to { let tmp = to.with_extension("part"); std::fs::copy(from, &tmp).and_then(|_| std::fs::rename(&tmp, &to)).map_err(|e| e.to_string())?; } Ok(to) })();
        match done { Ok(p) => self.with(|a| { a.lib = library(); a.daily = false; a.next = Some(p); }),
            Err(e) => { diag::log(&format!("could not add {}: {e}", from.display())); let al = NSAlert::new(self.mtm()); al.setMessageText(&ns("This wallpaper can't be added")); al.setInformativeText(&ns(&e)); al.runModal(); } }
    }
    fn build_screens(&self) {
        let mtm = self.mtm(); let mut b = self.ivars().app.borrow_mut(); let Some(a) = b.as_mut() else { return };
        for s in a.screens.drain(..) { s.link.invalidate(); s.window.orderOut(None); }
        for sc in NSScreen::screens(mtm) {
            let frame = sc.frame();
            let win = unsafe { NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(mtm), frame, NSWindowStyleMask::Borderless, NSBackingStoreType::Buffered, false) };
            unsafe { win.setReleasedWhenClosed(false) };
            win.setLevel(unsafe { CGWindowLevelForKey(2) } as NSWindowLevel); // the desktop picture's level, under the icons
            win.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::Stationary | NSWindowCollectionBehavior::IgnoresCycle | NSWindowCollectionBehavior::FullScreenNone);
            win.setIgnoresMouseEvents(true); win.setOpaque(true); win.setHasShadow(false); win.setBackgroundColor(Some(&NSColor::blackColor())); win.setCanHide(false);
            win.setAnimationBehavior(NSWindowAnimationBehavior::None);
            let layer = CAMetalLayer::new(); layer.setOpaque(true);
            let v = NSView::initWithFrame(NSView::alloc(mtm), NSRect::new(NSPoint::new(0.0, 0.0), frame.size)); layer.setFrame(NSRect::new(NSPoint::new(0.0, 0.0), frame.size)); layer.setContentsScale(sc.backingScaleFactor()); v.setLayer(Some(&layer)); v.setWantsLayer(true); win.setContentView(Some(&v));
            let Ok(surface) = (unsafe { a.inst.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(Retained::as_ptr(&layer) as *mut c_void)) }) else { diag::log("no drawing surface"); continue };
            let (w, h) = App::pixels(&frame, sc.backingScaleFactor(), a.saver);
            let conf = wgpu::SurfaceConfiguration { usage: wgpu::TextureUsages::RENDER_ATTACHMENT, format: wgpu::TextureFormat::Bgra8Unorm, width: w, height: h, present_mode: wgpu::PresentMode::Fifo, desired_maximum_frame_latency: 1, alpha_mode: wgpu::CompositeAlphaMode::Opaque, view_formats: vec![] };
            surface.configure(&a.gpu.device, &conf);
            let mut view = a.gpu.view((w, h)); view.glass_on = a.glass;
            win.setDelegate(Some(ProtocolObject::from_ref(self))); win.orderFront(None);
            let link = unsafe { v.displayLinkWithTarget_selector(self, sel!(tick:)) };
            unsafe { link.addToRunLoop_forMode(&NSRunLoop::mainRunLoop(), NSRunLoopCommonModes) };
            diag::log(&format!("screen {}x{} at {}x, drawing {w}x{h}", frame.size.width, frame.size.height, sc.backingScaleFactor()));
            a.screens.push(Screen { window: win, layer, surface, conf, view, link, frame, last: Instant::now(), fps: 0.0, hidden: 0.0, looked: None });
        }
    }
    fn ask_location(&self) {
        let m = unsafe { CLLocationManager::new() };
        unsafe { m.setDelegate(Some(ProtocolObject::from_ref(self))); m.setDesiredAccuracy(3000.0); m.requestWhenInUseAuthorization(); m.startUpdatingLocation(); }
        self.with(|a| a.loc = Some(m));
    }
    fn city(&self) {
        let mtm = self.mtm(); let al = NSAlert::new(mtm); al.setMessageText(&ns("Choose a city")); al.setInformativeText(&ns("The wallpaper will follow this city's weather, Sun and Moon."));
        al.addButtonWithTitle(&ns("Use City")); al.addButtonWithTitle(&ns("Cancel"));
        let f = NSTextField::initWithFrame(NSTextField::alloc(mtm), NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(260.0, 24.0))); f.setPlaceholderString(Some(&ns("Sylhet"))); al.setAccessoryView(Some(&f));
        #[allow(deprecated)] NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
        al.window().setInitialFirstResponder(Some(&f));
        if al.runModal() != NSAlertFirstButtonReturn { return; }
        let name = f.stringValue().to_string(); if name.trim().is_empty() { return; }
        let q = f.stringValue().stringByAddingPercentEncodingWithAllowedCharacters(&NSCharacterSet::alphanumericCharacterSet()); let Some(q) = q else { return };
        self.with(|a| { let inbox = a.inbox.clone(); a.label = format!("Finding {name}…");
            get(&format!("https://geocoding-api.open-meteo.com/v1/search?count=1&name={q}"), move |r| { let mut i = inbox.lock().unwrap();
                let v = r.and_then(|t| weather::parse_place(&t)); match v { Some(p) => i.place = Some(p), None => i.note = Some(format!("Couldn't find {name}")) } }); });
    }
}

/// A plain web request through the system's own networking.
fn get(url: &str, done: impl Fn(Option<String>) + 'static + Send) {
    let Some(u) = NSURL::URLWithString(&ns(url)) else { return done(None) };
    let b = RcBlock::new(move |d: *mut NSData, _r: *mut NSURLResponse, _e: *mut NSError| {
        let t = unsafe { d.as_ref() }.and_then(|d| String::from_utf8(d.to_vec()).ok()); done(t) });
    unsafe { NSURLSession::sharedSession().dataTaskWithURL_completionHandler(&u, &b) }.resume();
}

impl App {
    fn pixels(f: &NSRect, scale: f64, saver: bool) -> (u32, u32) {
        let (w, h) = (f.size.width * scale, f.size.height * scale); let q = if saver { 0.70 } else { 1.0 };
        let cap = ((if saver { 2.4e6 } else { 6.2e6 }) / (w * h)).sqrt().min(q); ((w * cap) as u32 & !1, (h * cap) as u32 & !1)
    }
    fn sync_live(&mut self) { self.world.live = self.weather_pick.is_none() && self.time_pick == "now"; }
    fn moved(&mut self, lat: f64, lon: f64, name: String) {
        self.world.lat = lat; self.world.lon = lon; self.place = name; self.known = true; self.last_fetch = None; self.first_report = true;
        let p = prefs(); p.setDouble_forKey(lat, &ns("lat")); p.setDouble_forKey(lon, &ns("lon")); unsafe { p.setObject_forKey(Some(&ns(&self.place)), &ns("place")) };
    }
    fn frame(&mut self, i: usize, mtm: MainThreadMarker) {
        if !self.screens[i].window.occlusionState().contains(NSWindowOcclusionState::Visible) && self.screens[i].last.elapsed().as_secs() < 5 && self.screens[i].fps > 0.0 { self.screens[i].link.setPaused(true); return; }
        let t = Instant::now();
        // mail from the network
        let (sigs, place, note) = { let mut b = self.inbox.lock().unwrap(); (std::mem::take(&mut b.signals), b.place.take(), b.note.take()) };
        if let Some(n) = note { self.label = n; }
        if let Some((la, lo, n)) = place { self.manual = true; prefs().setBool_forKey(true, &ns("manual")); self.moved(la, lo, n); }
        for x in sigs { self.signal(x); }
        // checks that rarely change
        if self.known && self.last_fetch.is_none_or(|x| x.elapsed().as_secs() > 600) { self.last_fetch = Some(t); self.fetch(); }
        if self.last_power.is_none_or(|x| x.elapsed().as_secs() > 15) { self.last_power = Some(t);
            let pi = NSProcessInfo::processInfo(); let battery = unsafe { IOPSGetTimeRemainingEstimate() } != -2.0; let hot = matches!(pi.thermalState(), NSProcessInfoThermalState::Serious | NSProcessInfoThermalState::Critical);
            self.zone = NSTimeZone::localTimeZone().secondsFromGMT() as f64;
            if self.plugged.is_some_and(|p| p == battery) { self.signal(Signal::Power { plugged: !battery }); } self.plugged = Some(!battery);
            let low = battery && crate::mac::battery().is_some_and(|c| c <= 20); if low && !self.low { self.signal(Signal::LowBattery); } self.low = low;
            let day = ((now() + self.zone) / 86400.0) as i64; if self.daily && day != self.day && !self.lib.is_empty() { self.day = day; let e = &self.lib[day.rem_euclid(self.lib.len() as i64) as usize]; if e.id != self.current { self.next = Some(e.path.clone()); } }
            let s = pi.isLowPowerModeEnabled() || hot || (battery && !self.always_best);
            if s != self.saver { self.saver = s; for k in 0..self.screens.len() { self.resize(k); } } }
        // one shared world, however many screens
        let gap = t.duration_since(self.last_step).as_secs_f32();
        if gap > 0.006 { self.last_step = t; let real = now(); self.world.clock = ((real + self.zone).rem_euclid(43200.0) / 3600.0) as f32; let shown = if self.time_pick == "now" { real } else { astro_cached(&self.time_pick, real, self.world.lat, self.world.lon) };
            if gap > 90.0 { self.world.now = self.world.goal; self.world.step(0.05, shown); } else { self.world.step(gap.min(0.3), shown); } }
        // changing wallpaper: dim, swap, brighten. Only one wallpaper is ever kept in memory.
        if self.next.is_some() { self.world.fade -= gap.min(0.1) * 2.6; if self.world.fade <= 0.0 { self.world.fade = 0.0; self.swap(); } } else if self.world.fade < 1.0 { self.world.fade = (self.world.fade + gap.min(0.1) * 1.8).min(1.0); }
        let main_h = self.screens.first().map_or(0.0, |s| s.frame.size.height); let idle = unsafe { CGEventSourceSecondsSinceLastEventType(0, u32::MAX) };
        let s = &mut self.screens[i]; let dt = t.duration_since(s.last).as_secs_f32().min(0.1); s.last = t;
        // pointer: asking where it is needs no permission
        let m = NSEvent::mouseLocation(); let f = s.frame; let u = [((m.x - f.origin.x) / f.size.width) as f32, (1.0 - (m.y - f.origin.y) / f.size.height) as f32];
        let inside = u.iter().all(|x| (0.0..=1.0).contains(x));
        if inside { let size = (s.conf.width, s.conf.height); let p = self.gpu.to_scene(size, u); self.world.point(p, dt);
            let down = NSEvent::pressedMouseButtons() & 1 != 0; if down && !self.held && on_desktop(m, mtm) { self.world.click(p, self.gpu.facts.horizon); } self.held = down; }
        if s.looked.is_none_or(|x| x.elapsed().as_millis() > 2500) { s.looked = Some(t); s.hidden = covered(&f, main_h); }
        // nobody can see much, or nobody is there: draw less
        let cap = if self.world.fade < 1.0 { 30.0 } else if s.hidden > 0.985 { 2.0 } else if s.hidden > 0.85 { 6.0 } else if s.hidden > 0.6 { 12.0 } else if idle > 300.0 { 8.0 } else { 60.0 };
        let fps = self.world.wanted_fps(self.saver).min(cap); if fps != s.fps { s.fps = fps; s.link.setPreferredFrameRateRange(CAFrameRateRange { minimum: fps * 0.5, maximum: fps, preferred: fps }); }
        let tex = match s.surface.get_current_texture() { Ok(x) => x, Err(wgpu::SurfaceError::Outdated | wgpu::SurfaceError::Lost) => { s.surface.configure(&self.gpu.device, &s.conf); return } Err(e) => { diag::log(&format!("frame skipped: {e}")); return } };
        let tv = tex.texture.create_view(&Default::default());
        self.gpu.draw(&mut s.view, &self.world, dt, inside.then_some(u), &tv); tex.present();
        self.frames += 1; if self.frames == 1 { diag::log("first frame drawn"); }
        if self.frames == 240 { self.picture(); }
        if self.mark.0.elapsed().as_secs() >= 30 { let (cpu, mem) = diag::usage(); let s = self.mark.0.elapsed().as_secs_f64();
            if self.born.elapsed().as_secs() < 900 { diag::log(&format!("{:.0} fps, {:.0}% hidden, {:.1}% of one processor core, peak memory {mem:.0} MB, battery saver {}, {} {}", (self.frames - self.mark.1) as f64 / s, self.screens[i].hidden * 100.0, (cpu - self.mark.2) / s * 100.0, self.saver, self.place, self.label)); }
            self.mark = (Instant::now(), self.frames, cpu); }
    }
    /// Every event, wherever it came from, ends up here.
    fn signal(&mut self, x: Signal) {
        match x {
            Signal::Weather(r) => { self.label = format!("{}, {:.0}°", r.label, r.temp); if self.weather_pick.is_none() { self.world.report(&r, self.first_report); self.first_report = false; } }
            Signal::ShowWallpaper(n) => if let Some(e) = self.lib.iter().find(|e| e.name.eq_ignore_ascii_case(&n) || e.id.eq_ignore_ascii_case(&n)) { if e.id != self.current { self.next = Some(e.path.clone()); } },
            Signal::ShowWeather(n) => self.show_weather(&n),
            Signal::ShowTime(n) => { let n = n.to_lowercase(); if ["now", "sunrise", "morning", "noon", "sunset", "night"].contains(&n.as_str()) { self.time_pick = n; self.sync_live(); } }
            other => if self.listen { self.world.feel(&other) },
        }
    }
    fn show_weather(&mut self, n: &str) {
        if n.eq_ignore_ascii_case("live") { self.weather_pick = None; self.last_fetch = None; self.first_report = true; }
        else if let Some(p) = Weather::PRESETS.iter().find(|p| p.0.eq_ignore_ascii_case(n)) { self.weather_pick = Some(p.0.into()); self.world.goal = p.1; } self.sync_live();
    }
    fn swap(&mut self) {
        let Some(p) = self.next.take() else { return };
        let r = (|| -> Result<String, String> { let m = map(&p)?; let k = Pack::read(&m)?; if !k.is_scene() { return Err("no scene inside".into()); }
            self.gpu.set_scene(&k); self.world.open = k.card.facts.open; for s in &mut self.screens { s.view = self.gpu.view((s.conf.width, s.conf.height)); s.view.glass_on = self.glass; } Ok(k.card.id) })();
        match r { Ok(id) => { diag::log(&format!("wallpaper {id}")); prefs_set("wallpaper", &id); self.current = id; } Err(e) => diag::log(&format!("could not show {}: {e}", p.display())) }
    }
    fn picture(&self) {
        let g = &self.gpu;
        // how long the graphics chip needs for one full-size frame
        if let Some(s) = self.screens.first() { let e = wgpu::Extent3d { width: s.conf.width, height: s.conf.height, depth_or_array_layers: 1 }; let mut v = g.view((e.width, e.height));
            let t = g.device.create_texture(&wgpu::TextureDescriptor { label: None, size: e, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Bgra8Unorm, usage: wgpu::TextureUsages::RENDER_ATTACHMENT, view_formats: &[] }).create_view(&Default::default());
            for _ in 0..3 { g.draw(&mut v, &self.world, 0.01, None, &t); } let _ = g.device.poll(wgpu::PollType::Wait); let a = Instant::now(); for _ in 0..10 { g.draw(&mut v, &self.world, 0.01, None, &t); let _ = g.device.poll(wgpu::PollType::Wait); }
            diag::log(&format!("{:.2} ms of graphics time per {}x{} frame", a.elapsed().as_secs_f64() * 100.0, e.width, e.height)); }
        let (w, h) = (1024u32, 640u32); let mut v = g.view((w, h)); v.glass_on = false;
        let e = wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 };
        let t = g.device.create_texture(&wgpu::TextureDescriptor { label: None, size: e, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Bgra8Unorm, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[] });
        g.draw(&mut v, &self.world, 0.03, None, &t.create_view(&Default::default()));
        let b = g.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (w * h * 4) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        let mut c = g.device.create_command_encoder(&Default::default());
        c.copy_texture_to_buffer(t.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &b, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) } }, e);
        g.queue.submit([c.finish()]); b.slice(..).map_async(wgpu::MapMode::Read, |_| {}); if g.device.poll(wgpu::PollType::Wait).is_err() { return; }
        let d = b.slice(..).get_mapped_range(); let mut f = b"BM".to_vec(); let n = 54 + d.len() as u32;
        for x in [n, 0, 54, 40, w] { f.extend(x.to_le_bytes()); } f.extend((-(h as i32)).to_le_bytes()); f.extend([1, 0, 32, 0]); f.extend([0u8; 24]); f.extend_from_slice(&d);
        diag::log(if std::fs::write(diag::dir().join("frame.bmp"), &f).is_ok() { "picture saved" } else { "picture not saved" });
    }
    fn resize(&mut self, k: usize) { let s = &mut self.screens[k]; let (w, h) = Self::pixels(&s.frame, s.window.backingScaleFactor(), self.saver); s.conf.width = w; s.conf.height = h; s.surface.configure(&self.gpu.device, &s.conf); s.view = self.gpu.view((w, h)); s.view.glass_on = self.glass; let _ = &s.layer; }
    fn fetch(&self) {
        let inbox = self.inbox.clone();
        get(&format!("https://api.open-meteo.com/v1/forecast?latitude={:.2}&longitude={:.2}&current=temperature_2m,precipitation,rain,showers,snowfall,snow_depth,weather_code,cloud_cover,wind_speed_10m,wind_gusts_10m,visibility", self.world.lat, self.world.lon), move |r| {
            let mut i = inbox.lock().unwrap(); match r.as_deref().and_then(weather::parse) { Some(x) => i.signals.push_back(Signal::Weather(x)), None => i.note = Some("Weather unavailable, trying again soon".into()) } });
    }
    fn refresh(&mut self) {
        self.head.setTitle(&ns(&format!("{} · {}", self.place, self.label)));
        let s = &self.world.sky; let shape = match (s.illum, s.waxing) { (x, _) if x > 0.985 => "Full Moon", (x, _) if x < 0.015 => "New Moon", (x, true) if x > 0.53 => "Waxing gibbous", (x, false) if x > 0.53 => "Waning gibbous", (x, true) if x > 0.47 => "First quarter", (x, false) if x > 0.47 => "Last quarter", (_, true) => "Waxing crescent", _ => "Waning crescent" };
        self.moon.setTitle(&ns(&format!("{shape}, {:.0}% lit, {}", s.illum * 100.0, if s.moon.alt > 0.0 { "up now" } else { "below the horizon" })));
        let login = unsafe { SMAppService::mainAppService().status() } == SMAppServiceStatus::Enabled;
        let mark = |i: &NSMenuItem, on: bool| i.setState(if on { NSControlStateValueOn } else { NSControlStateValueOff });
        for i in self.menu.itemArray() { let t = i.title().to_string();
            match t.as_str() { "React to the Pointer" => mark(&i, self.world.interactive), "Raindrops on the Screen" => mark(&i, self.glass), "React to System Events" => mark(&i, self.listen), "Full Quality on Battery" => mark(&i, self.always_best), "Open at Login" => mark(&i, login), "Use My Location" => mark(&i, !self.manual && self.known), _ => {} }
            if t == "Wallpaper" { continue; }
            if let Some(m) = i.submenu() { let pick = if t == "Weather" { self.weather_pick.clone().unwrap_or("Live".into()) } else { self.time_pick.clone() }; for j in m.itemArray() { mark(&j, j.title().to_string().eq_ignore_ascii_case(&pick)); } } }
        let _ = &self.status;
    }
    /// The list is read fresh each time the menu opens, so new files simply appear.
    fn list_papers(&mut self, mtm: MainThreadMarker, me: &AnyObject) {
        self.lib = library(); let m = &self.papers; m.removeAllItems();
        let item = |t: &str, a: objc2::runtime::Sel| { let i = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &ns(t), Some(a), &ns("")) }; unsafe { i.setTarget(Some(me)) }; i };
        for (k, e) in self.lib.iter().enumerate() { let i = item(&e.name, sel!(pickPaper:)); i.setTag(k as isize); i.setImage(e.thumb.as_deref()); if !e.credit.is_empty() { i.setToolTip(Some(&ns(&e.credit))); } if e.id == self.current { i.setState(NSControlStateValueOn); } m.addItem(&i); }
        m.addItem(&NSMenuItem::separatorItem(mtm)); let d = item("Change Every Day", sel!(toggleDaily:)); if self.daily { d.setState(NSControlStateValueOn); } m.addItem(&d);
        m.addItem(&item("Add Wallpaper…", sel!(addPaper:))); m.addItem(&item("Open Wallpapers Folder", sel!(showFolder:)));
    }
}
fn prefs_set(k: &str, v: &str) { unsafe { prefs().setObject_forKey(Some(&ns(v)), &ns(k)) } }
fn astro_cached(kind: &str, real: f64, lat: f64, lon: f64) -> f64 {
    thread_local! { static C: RefCell<(String, i64, f64, f64)> = const { RefCell::new((String::new(), 0, 0.0, 0.0)) }; }
    C.with(|c| { let mut c = c.borrow_mut(); let day = (real / 3600.0) as i64; if c.0 != kind || c.1 != day || c.3 != lat + lon { *c = (kind.into(), day, astro::moment(kind, real, lat, lon), lat + lon); } c.2 })
}
/// True when the click landed on the bare desktop and not on some app's window.
fn on_desktop(p: NSPoint, mtm: MainThreadMarker) -> bool {
    let n = NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(p, 0, mtm); if n <= 0 { return true; }
    let info = unsafe { Retained::from_raw(CGWindowListCopyWindowInfo(1 << 3, n as u32)) };
    info.and_then(|a| a.firstObject()).and_then(|d| d.objectForKey(&ns("kCGWindowLayer"))).and_then(|x| x.downcast_ref::<NSNumber>().map(|l| l.intValue())).is_none_or(|l| l < 0)
}
pub fn run() {
    std::panic::set_hook(Box::new(|p| diag::log(&format!("stopped: {p}"))));
    diag::log(concat!("start ", env!("CARGO_PKG_VERSION")));
    let mtm = MainThreadMarker::new().expect("main thread"); let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let d = Delegate::new(mtm); app.setDelegate(Some(ProtocolObject::from_ref(&*d))); app.run();
}
