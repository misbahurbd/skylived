//! The icon by the clock with its menu, the small dialogs, and messages from other programs. Runs on its own thread, so an open menu never stops the wallpaper.
use super::{library, own_folder, sys::{self, narrow, wide}, understand, Look, Msg};
use engine::{signals::Signal, weather::Weather};
use std::{cell::RefCell, ffi::c_void, ptr::{null, null_mut}, sync::{mpsc::Sender, Arc, Mutex}};
use windows_sys::Win32::{Foundation::*, System::{DataExchange::COPYDATASTRUCT, LibraryLoader::GetModuleHandleW, RemoteDesktop::*}, UI::{Controls::Dialogs::*, Shell::*, WindowsAndMessaging::*}};

const CLASS: &str = "SkylivedControl";
const TRAY: u32 = WM_APP + 1; const ASK_CITY: u32 = WM_APP + 2;
const TIMES: [&str; 6] = ["Now", "Sunrise", "Morning", "Noon", "Sunset", "Night"];
const PAPER: usize = 1000; const WEATHER: usize = 2000; const TIME: usize = 3000; const SWITCH: usize = 4000;
const CITY: usize = 5000; const ADD: usize = 5001; const FOLDER: usize = 5002; const TEST: usize = 5003; const QUIT: usize = 5004;
const SWITCHES: [&str; 6] = ["daily", "pointer", "rain-on-glass", "events", "best", "login"];

struct State { tx: Sender<Msg>, look: Arc<Mutex<Look>>, icon: HICON, back: u32, papers: Vec<String>, busy: bool }
thread_local! { static STATE: RefCell<Option<State>> = const { RefCell::new(None) }; }
fn send(m: Msg) { STATE.with(|s| if let Ok(s) = s.try_borrow() { if let Some(s) = s.as_ref() { let _ = s.tx.send(m); } }); }

/// Starts the thread. `ask` opens the city dialog right away.
pub fn start(tx: Sender<Msg>, look: Arc<Mutex<Look>>, ask: bool) { std::thread::spawn(move || unsafe {
    let (c, t, b) = (wide(CLASS), wide("Skylived"), wide("TaskbarCreated"));
    let mut k: WNDCLASSW = std::mem::zeroed(); k.lpfnWndProc = Some(control); k.hInstance = GetModuleHandleW(null()); k.lpszClassName = c.as_ptr(); RegisterClassW(&k);
    STATE.with(|s| *s.borrow_mut() = Some(State { tx, look, icon: icon(), back: RegisterWindowMessageW(b.as_ptr()), papers: vec![], busy: false }));
    // an ordinary hidden window and not a message-only one, which would miss the system's announcements
    let w = CreateWindowExW(WS_EX_TOOLWINDOW, c.as_ptr(), t.as_ptr(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), k.hInstance, null()); if w.is_null() { return super::log("no menu: the control window could not be made"); }
    tray(w, NIM_ADD); WTSRegisterSessionNotification(w, NOTIFY_FOR_THIS_SESSION); if ask { PostMessageW(w, ASK_CITY, 0, 0); }
    let mut m: MSG = std::mem::zeroed(); while GetMessageW(&mut m, null_mut(), 0, 0) > 0 { TranslateMessage(&m); DispatchMessageW(&m); }
}); }
/// Takes the icon away. Otherwise a dead one stays until the pointer passes over it.
pub fn end() { if let Some(w) = running() { tray(w, NIM_DELETE); } }
fn running() -> Option<HWND> { let c = wide(CLASS); let w = unsafe { FindWindowW(c.as_ptr(), null()) }; (!w.is_null()).then_some(w) }
/// Hands a command to the copy that is already running. None when it has no window yet.
pub fn tell(line: &str) -> Option<bool> { unsafe {
    let w = running()?; let b = line.as_bytes(); let d = COPYDATASTRUCT { dwData: 0x534B59, cbData: b.len() as u32, lpData: b.as_ptr() as *mut c_void }; let mut r = 0;
    AllowSetForegroundWindow(ASFW_ANY); if SendMessageTimeoutW(w, WM_COPYDATA, 0, &d as *const _ as LPARAM, SMTO_ABORTIFHUNG, 5000, &mut r) == 0 { return None; } Some(r == 1) } }

fn icon() -> HICON { unsafe {
    let (w, h) = (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
    if let Some(p) = super::resource("skylived.ico") { let p = wide(&p.to_string_lossy()); let i = LoadImageW(null_mut(), p.as_ptr(), IMAGE_ICON, w, h, LR_LOADFROMFILE); if !i.is_null() { return i; } }
    LoadIconW(null_mut(), IDI_APPLICATION) } }
fn data(w: HWND) -> NOTIFYICONDATAW { let mut d: NOTIFYICONDATAW = unsafe { std::mem::zeroed() }; d.cbSize = size_of::<NOTIFYICONDATAW>() as u32; d.hWnd = w; d.uID = 1; d }
fn tray(w: HWND, what: u32) { unsafe {
    let mut d = data(w); d.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP; d.uCallbackMessage = TRAY;
    STATE.with(|s| if let Ok(s) = s.try_borrow() { if let Some(s) = s.as_ref() { d.hIcon = s.icon; } }); for (a, b) in d.szTip.iter_mut().zip(wide("Skylived")) { *a = b; }
    Shell_NotifyIconW(what, &d); } }

unsafe extern "system" fn control(w: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT { unsafe {
    let back = STATE.with(|s| s.try_borrow().ok().and_then(|s| s.as_ref().map(|s| s.back)).unwrap_or(0)); if m == back && back != 0 { tray(w, NIM_ADD); return 0; } // Explorer started again
    match m {
        TRAY => { if matches!(b as u32, WM_LBUTTONUP | WM_RBUTTONUP | WM_CONTEXTMENU) { alone(|| menu(w)); } 0 }
        ASK_CITY => { alone(|| ask_city(w)); 0 }
        WM_COPYDATA => { let d = &*(b as *const COPYDATASTRUCT); if d.dwData != 0x534B59 || d.lpData.is_null() || d.cbData > 8192 { return 0; }
            let t = String::from_utf8_lossy(std::slice::from_raw_parts(d.lpData as *const u8, d.cbData as usize)).into_owned(); match understand(&t) { Some(x) => { send(x); 1 } None => 0 } }
        WM_WTSSESSION_CHANGE => { match a as u32 { WTS_SESSION_LOCK | WTS_CONSOLE_DISCONNECT | WTS_REMOTE_DISCONNECT => send(Msg::Away(true)), WTS_SESSION_UNLOCK | WTS_CONSOLE_CONNECT | WTS_REMOTE_CONNECT => send(Msg::Away(false)), _ => {} } 0 }
        WM_POWERBROADCAST => { if a as u32 == PBT_APMRESUMEAUTOMATIC { send(Msg::Woke); } 1 }
        WM_ENDSESSION => { if a != 0 { send(Msg::Quit); } 0 }
        _ => DefWindowProcW(w, m, a, b) } } }
/// One menu or dialog at a time.
fn alone(f: impl FnOnce()) {
    let free = STATE.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.as_mut().map(|s| !std::mem::replace(&mut s.busy, true))).unwrap_or(false)); if !free { return; }
    f(); STATE.with(|s| if let Ok(mut s) = s.try_borrow_mut() { if let Some(s) = s.as_mut() { s.busy = false; } });
}
fn weathers() -> Vec<&'static str> { std::iter::once("Live").chain(Weather::PRESETS.iter().map(|p| p.0)).collect() }

fn menu(w: HWND) { unsafe {
    let Some(look) = STATE.with(|s| s.borrow().as_ref().and_then(|s| s.look.lock().ok().map(|l| l.clone()))) else { return };
    // the list is read fresh each time the menu opens, so new files simply appear
    let lib = library(); STATE.with(|s| if let Some(s) = s.borrow_mut().as_mut() { s.papers = lib.iter().map(|e| e.id.clone()).collect(); });
    let item = |m: HMENU, id: usize, text: &str, on: bool| { let t = wide(&text.replace('&', "&&")); AppendMenuW(m, MF_STRING | if on { MF_CHECKED } else { 0 }, id, t.as_ptr()); };
    let note = |m: HMENU, text: &str| { let t = wide(&text.replace('&', "&&")); AppendMenuW(m, MF_STRING | MF_GRAYED, 0, t.as_ptr()); }; let line = |m: HMENU| { AppendMenuW(m, MF_SEPARATOR, 0, null()); };
    let m = CreatePopupMenu(); let sub = |title: &str| { let s = CreatePopupMenu(); let t = wide(title); AppendMenuW(m, MF_POPUP, s as usize, t.as_ptr()); s };
    note(m, &look.head); note(m, &look.moon); line(m);
    let s = sub("Wallpaper"); for (i, e) in lib.iter().enumerate() { item(s, PAPER + i, &e.name, e.id == look.current); } line(s); item(s, SWITCH, "Change Every Day", look.on[0]); item(s, ADD, "Add Wallpaper…", false); item(s, FOLDER, "Open Wallpapers Folder", false);
    let s = sub("Weather"); for (i, n) in weathers().iter().enumerate() { item(s, WEATHER + i, n, n.eq_ignore_ascii_case(&look.weather)); }
    let s = sub("Time"); for (i, n) in TIMES.iter().enumerate() { item(s, TIME + i, n, n.eq_ignore_ascii_case(&look.time)); }
    line(m); item(m, CITY, "Choose City…", false); line(m);
    for (i, t) in ["React to the Pointer", "Raindrops on the Screen", "React to System Events", "Full Quality on Battery", "Open at Login"].iter().enumerate() { item(m, SWITCH + 1 + i, t, look.on[1 + i]); }
    line(m); item(m, TEST, "Send a Test Light", false); note(m, "Weather data by Open-Meteo.com"); item(m, QUIT, "Quit Skylived", false);
    let mut p = POINT { x: 0, y: 0 }; GetCursorPos(&mut p); SetForegroundWindow(w); // or the menu would not close when clicking elsewhere
    let got = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, p.x, p.y, 0, w, null()) as usize; PostMessageW(w, WM_NULL, 0, 0); DestroyMenu(m);
    match got {
        CITY => ask_city(w), ADD => add(w), FOLDER => { let d = own_folder(); let _ = std::fs::create_dir_all(&d); let (d, o) = (wide(&d.to_string_lossy()), wide("open")); ShellExecuteW(w, o.as_ptr(), d.as_ptr(), null(), null(), SW_SHOWNORMAL); }
        TEST => send(Msg::Event(Signal::Ping { color: [1.0, 0.5, 0.14], strength: 1.0 })), QUIT => send(Msg::Quit),
        x if x >= SWITCH => if let Some(k) = SWITCHES.get(x - SWITCH) { send(Msg::Toggle(k.to_string())) },
        x if x >= TIME => if let Some(t) = TIMES.get(x - TIME) { send(Msg::Event(Signal::ShowTime(t.to_string()))) },
        x if x >= WEATHER => if let Some(t) = weathers().get(x - WEATHER) { send(Msg::Event(Signal::ShowWeather(t.to_string()))) },
        x if x >= PAPER => if let Some(id) = lib.get(x - PAPER).map(|e| e.id.clone()) { send(Msg::Event(Signal::ShowWallpaper(id))) },
        _ => {} } } }

fn add(w: HWND) { unsafe {
    let mut file = vec![0u16; 4096]; let filter: Vec<u16> = "Skylived wallpaper (*.sky)\0*.sky\0\0".encode_utf16().collect(); let title = wide("Choose a Skylived wallpaper");
    let mut o: OPENFILENAMEW = std::mem::zeroed(); o.lStructSize = size_of::<OPENFILENAMEW>() as u32; o.hwndOwner = w; o.lpstrFilter = filter.as_ptr(); o.lpstrFile = file.as_mut_ptr(); o.nMaxFile = file.len() as u32; o.lpstrTitle = title.as_ptr(); o.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY;
    if GetOpenFileNameW(&mut o) != 0 { send(Msg::Add(narrow(&file).into())); } } }

/// Asks for a city in a small dialog.
fn ask_city(w: HWND) { unsafe {
    let t = template("Choose a city", "The wallpaper will follow this city's weather, Sun and Moon."); let mut name: Vec<u16> = vec![0; 120];
    SetForegroundWindow(w); let r = DialogBoxIndirectParamW(GetModuleHandleW(null()), t.as_ptr().cast(), w, Some(city), name.as_mut_ptr() as LPARAM);
    let n = narrow(&name); if r == 1 && !n.trim().is_empty() { send(Msg::City(n.trim().into())); } } }
unsafe extern "system" fn city(d: HWND, m: u32, a: WPARAM, b: LPARAM) -> isize { unsafe { match m {
    WM_INITDIALOG => { SetWindowLongPtrW(d, GWLP_USERDATA, b); SetForegroundWindow(d); 1 }
    WM_COMMAND => match (a & 0xffff) as i32 { IDOK => { let p = GetWindowLongPtrW(d, GWLP_USERDATA) as *mut u16; if !p.is_null() { GetDlgItemTextW(d, 100, p, 119); } EndDialog(d, 1); 1 } IDCANCEL => { EndDialog(d, 0); 1 } _ => 0 },
    _ => 0 } } }
/// The dialog's description in the form Windows wants: 16-bit words, each part starting on a multiple of four bytes. Kept in 32-bit units so it is aligned.
fn template(title: &str, text: &str) -> Vec<u32> {
    let mut v: Vec<u16> = vec![]; let long = |v: &mut Vec<u16>, x: u32| v.extend([x as u16, (x >> 16) as u16]); let words = |v: &mut Vec<u16>, s: &str| v.extend(wide(s));
    long(&mut v, WS_POPUP | WS_CAPTION | WS_SYSMENU | (DS_MODALFRAME | DS_CENTER | DS_SETFONT) as u32); long(&mut v, 0); v.extend([4u16, 0, 0, 230, 76, 0, 0]); words(&mut v, title); v.push(9); words(&mut v, "Segoe UI");
    for (style, class, id, r, s) in [(0, 0x82u16, 200u16, [10u16, 9, 210, 18], text), (WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32, 0x81, 100, [10, 30, 210, 13], ""), (WS_TABSTOP | BS_DEFPUSHBUTTON as u32, 0x80, IDOK as u16, [114, 54, 50, 14], "Use City"), (WS_TABSTOP, 0x80, IDCANCEL as u16, [170, 54, 50, 14], "Cancel")] {
        if v.len() % 2 == 1 { v.push(0); } long(&mut v, WS_CHILD | WS_VISIBLE | style); long(&mut v, 0); v.extend(r); v.extend([id, 0xffff, class]); words(&mut v, s); v.push(0); }
    if v.len() % 2 == 1 { v.push(0); } v.chunks(2).map(|c| c[0] as u32 | (c[1] as u32) << 16).collect()
}
pub fn alert(text: &str) { let (t, c) = (wide(text), wide("Skylived")); unsafe { MessageBoxW(null_mut(), t.as_ptr(), c.as_ptr(), MB_OK | MB_ICONWARNING | MB_SETFOREGROUND); } }
pub fn switches(on: impl Fn(&str, bool) -> bool) -> [bool; 6] { [on("daily", false), on("pointer", true), on("rain-on-glass", true), on("events", true), on("best", false), sys::at_login()] }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn dialog_is_well_formed() {
        let t = template("A", "B"); let w: Vec<u16> = t.iter().flat_map(|x| [*x as u16, (*x >> 16) as u16]).collect(); assert_eq!(w[4], 4); // four parts
        // Windows itself reads it and makes the window
        unsafe extern "system" fn quiet(d: HWND, m: u32, _a: WPARAM, b: LPARAM) -> isize { unsafe { if m == WM_INITDIALOG { let ids = [200, 100, IDOK, IDCANCEL]; *(b as *mut i32) = ids.iter().filter(|i| !GetDlgItem(d, **i).is_null()).count() as i32; } 0 } }
        let mut n = 0i32; let d = unsafe { CreateDialogIndirectParamW(GetModuleHandleW(null()), t.as_ptr().cast(), null_mut(), Some(quiet), &mut n as *mut i32 as LPARAM) }; assert!(!d.is_null()); unsafe { DestroyWindow(d); } assert_eq!(n, 4);
    }
}
