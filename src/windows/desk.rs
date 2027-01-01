//! The place behind the desktop icons: one window for each monitor, and what can be seen of it.
use super::sys::{narrow, wide};
use std::ptr::{null, null_mut};
use windows_sys::{core::BOOL, Win32::{Foundation::*, Graphics::{Dwm::*, Gdi::*}, System::LibraryLoader::GetModuleHandleW, UI::{Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON}, WindowsAndMessaging::*}}};

pub type Area = (i32, i32, i32, i32); // left, top, width, height
fn area(r: &RECT) -> Area { (r.left, r.top, r.right - r.left, r.bottom - r.top) }
pub struct Spot { pub window: HWND, pub area: Area }
/// Where wallpaper windows go.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Host {
    /// Windows 10 and 11: Explorer keeps an empty window behind the one with the icons.
    Behind(HWND),
    /// Windows 11 24H2 and later: inside Explorer's desktop window, right under the icons. `layered` is what that desktop is drawn with.
    Under { desk: HWND, icons: HWND, back: HWND, layered: bool },
    /// No Explorer: an ordinary window that stays at the very back.
    Plain,
}
pub struct Desk { host: Host, plain: bool, pub spots: Vec<Spot> }

pub fn class_of(w: HWND) -> String { let mut b = [0u16; 64]; let n = unsafe { GetClassNameW(w, b.as_mut_ptr(), b.len() as i32) }; narrow(&b[..n.max(0) as usize]) }
fn child(parent: HWND, after: HWND, class: &str) -> HWND { let c = wide(class); unsafe { FindWindowExW(parent, after, c.as_ptr(), null()) } }
fn tops() -> Vec<HWND> { // front to back
    unsafe extern "system" fn add(w: HWND, v: LPARAM) -> BOOL { unsafe { (*(v as *mut Vec<HWND>)).push(w); } 1 }
    let mut v: Vec<HWND> = vec![]; unsafe { EnumWindows(Some(add), &mut v as *mut _ as LPARAM); } v
}
pub fn monitors() -> Vec<Area> {
    unsafe extern "system" fn add(_m: HMONITOR, _d: HDC, r: *mut RECT, v: LPARAM) -> BOOL { unsafe { (*(v as *mut Vec<Area>)).push(area(&*r)); } 1 }
    let mut v: Vec<Area> = vec![]; unsafe { EnumDisplayMonitors(null_mut(), null(), Some(add), &mut v as *mut _ as LPARAM); } v.retain(|a| a.2 > 0 && a.3 > 0); v
}

fn host(plain: bool) -> Host { unsafe {
    if plain { return Host::Plain; }
    let n = wide("Progman"); let desk = FindWindowW(n.as_ptr(), null()); if desk.is_null() { return Host::Plain; }
    // asks Explorer to make room between the icons and the picture
    let mut r = 0; SendMessageTimeoutW(desk, 0x052C, 0xD, 0x1, SMTO_NORMAL, 1000, &mut r);
    let icons = child(desk, null_mut(), "SHELLDLL_DefView"); let layered = GetWindowLongPtrW(desk, GWL_EXSTYLE) as u32 & WS_EX_NOREDIRECTIONBITMAP != 0;
    if layered && !icons.is_null() { return Host::Under { desk, icons, back: child(desk, null_mut(), "WorkerW"), layered }; }
    if let Some(top) = tops().into_iter().find(|w| !child(*w, null_mut(), "SHELLDLL_DefView").is_null()) { let b = child(null_mut(), top, "WorkerW"); if !b.is_null() && top != desk { return Host::Behind(b); } }
    if icons.is_null() { Host::Plain } else { Host::Under { desk, icons, back: null_mut(), layered: false } } } }

unsafe extern "system" fn wallpaper(w: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT { unsafe { match m {
    WM_ERASEBKGND => 1,
    WM_PAINT => { ValidateRect(w, null()); 0 }
    WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
    WM_CLOSE => 0, // it goes away with the app, not on its own
    // without Explorer, never come in front of anything
    WM_WINDOWPOSCHANGING if GetWindowLongPtrW(w, GWL_STYLE) as u32 & WS_CHILD == 0 => { (*(b as *mut WINDOWPOS)).hwndInsertAfter = HWND_BOTTOM; 0 }
    _ => DefWindowProcW(w, m, a, b) } } }
const CLASS: &str = "SkylivedWallpaper";

impl Desk {
    /// Explorer may still be starting right after login. `stale` tells when it is there.
    pub fn new(plain: bool) -> Desk {
        unsafe { let n = wide(CLASS); let mut c: WNDCLASSW = std::mem::zeroed(); c.lpfnWndProc = Some(wallpaper); c.hInstance = GetModuleHandleW(null()); c.lpszClassName = n.as_ptr(); c.hCursor = LoadCursorW(null_mut(), IDC_ARROW); RegisterClassW(&c); }
        let mut d = Desk { host: host(plain), plain, spots: vec![] }; d.fill(); d
    }
    pub fn name(&self) -> &'static str { match self.host { Host::Behind(_) => "behind the icons", Host::Under { layered: true, .. } => "behind the icons (24H2 desktop)", Host::Under { .. } => "under the icons", Host::Plain => "plain window, no Explorer desktop" } }
    pub fn reopen(&mut self) { self.clear(); self.host = host(self.plain); self.fill(); }
    pub fn clear(&mut self) { for s in self.spots.drain(..) { unsafe { if IsWindow(s.window) != 0 { DestroyWindow(s.window); } } }
        // let Explorer paint the ordinary wallpaper again
        let w = match self.host { Host::Behind(w) => w, Host::Under { desk, .. } => desk, Host::Plain => return }; unsafe { RedrawWindow(w, null(), null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN); } }
    /// Explorer ended or came back, or a monitor came, went or changed.
    pub fn stale(&self) -> bool { (self.host == Host::Plain && !self.plain && host(false) != Host::Plain) || self.spots.iter().any(|s| unsafe { IsWindow(s.window) } == 0) || self.spots.iter().map(|s| s.area).ne(monitors()) }
    fn fill(&mut self) { for a in monitors() { if let Some(window) = self.open(a) { self.spots.push(Spot { window, area: a }); } } }
    fn open(&self, a: Area) -> Option<HWND> { unsafe {
        let (c, t) = (wide(CLASS), wide("Skylived"));
        let w = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, c.as_ptr(), t.as_ptr(), WS_POPUP, a.0, a.1, a.2, a.3, null_mut(), null_mut(), GetModuleHandleW(null()), null()); if w.is_null() { return None; }
        let into = |desk: HWND, after: HWND| -> bool {
            SetWindowLongPtrW(w, GWL_STYLE, (WS_CHILD | WS_CLIPSIBLINGS) as isize); if SetParent(w, desk).is_null() { return false; }
            let mut p = POINT { x: a.0, y: a.1 }; MapWindowPoints(null_mut(), desk, &mut p, 1);
            SetWindowPos(w, after, p.x, p.y, a.2, a.3, SWP_NOACTIVATE | SWP_SHOWWINDOW) != 0 };
        let ok = match self.host {
            Host::Plain => { SetWindowPos(w, HWND_BOTTOM, a.0, a.1, a.2, a.3, SWP_NOACTIVATE | SWP_SHOWWINDOW); true }
            Host::Behind(desk) => into(desk, HWND_TOP),
            Host::Under { desk, icons, back, layered } => {
                // that desktop shows only layered children
                if layered { let e = GetWindowLongPtrW(w, GWL_EXSTYLE); SetWindowLongPtrW(w, GWL_EXSTYLE, e | WS_EX_LAYERED as isize); SetLayeredWindowAttributes(w, 0, 255, LWA_ALPHA); }
                let ok = into(desk, icons); if ok && !back.is_null() { SetWindowPos(back, w, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); } ok
            } };
        if ok { Some(w) } else { DestroyWindow(w); None } } }
    /// How much of each monitor is hidden behind windows, 0 to 1. Reads window outlines only.
    pub fn hidden(&self) -> Vec<f32> {
        let mut r: Vec<Area> = vec![];
        for w in tops() { unsafe {
            if IsWindowVisible(w) == 0 || IsIconic(w) != 0 || self.spots.iter().any(|s| s.window == w) { continue; }
            let ex = GetWindowLongPtrW(w, GWL_EXSTYLE) as u32; if ex & WS_EX_TRANSPARENT != 0 { continue; }
            if ex & WS_EX_LAYERED != 0 { let (mut alpha, mut how) = (0u8, 0u32); if GetLayeredWindowAttributes(w, null_mut(), &mut alpha, &mut how) == 0 || how & LWA_COLORKEY != 0 || (how & LWA_ALPHA != 0 && alpha < 242) { continue; } }
            let mut cloak = 0u32; DwmGetWindowAttribute(w, DWMWA_CLOAKED as u32, (&mut cloak as *mut u32).cast(), 4); if cloak != 0 { continue; } // on another desktop, or a sleeping store app
            if matches!(class_of(w).as_str(), "Progman" | "WorkerW") { continue; }
            let mut b: RECT = std::mem::zeroed(); if DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS as u32, (&mut b as *mut RECT).cast(), size_of::<RECT>() as u32) != 0 && GetWindowRect(w, &mut b) == 0 { continue; }
            r.push(area(&b)); } }
        self.spots.iter().map(|s| covered(s.area, &r)).collect()
    }
    /// The monitor under the pointer, and the place on it from 0 to 1, y down.
    pub fn pointer(&self) -> Option<(usize, [f32; 2])> { let mut p = POINT { x: 0, y: 0 }; if unsafe { GetCursorPos(&mut p) } == 0 { return None; }
        self.spots.iter().enumerate().find_map(|(i, s)| { let u = [(p.x - s.area.0) as f32 / s.area.2 as f32, (p.y - s.area.1) as f32 / s.area.3 as f32]; u.iter().all(|x| (0.0..1.0).contains(x)).then_some((i, u)) }) }
}
/// True while the left button is down on the bare desktop, and not on some app's window.
pub fn pressed() -> bool { unsafe { if GetAsyncKeyState(VK_LBUTTON as i32) >= 0 { return false; } let mut p = POINT { x: 0, y: 0 }; if GetCursorPos(&mut p) == 0 { return false; } let w = GetAncestor(WindowFromPoint(p), GA_ROOT); matches!(class_of(w).as_str(), "Progman" | "WorkerW" | CLASS) } }
/// Answers the windows' messages. They are Explorer's children, so it must never wait for us.
pub fn pump() { unsafe { let mut m: MSG = std::mem::zeroed(); while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 { TranslateMessage(&m); DispatchMessageW(&m); } } }

/// The part of `a` that lies under any of these windows, measured on a grid.
fn covered(a: Area, windows: &[Area]) -> f32 {
    const W: i32 = 32; const H: i32 = 20; let mut n = 0;
    for j in 0..H { for i in 0..W { let (x, y) = (a.0 + (2 * i + 1) * a.2 / (2 * W), a.1 + (2 * j + 1) * a.3 / (2 * H)); if windows.iter().any(|r| x >= r.0 && y >= r.1 && x < r.0 + r.2 && y < r.1 + r.3) { n += 1; } } }
    n as f32 / (W * H) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn measures_what_is_hidden() {
        let m = (1920, 0, 1920, 1080); assert_eq!(covered(m, &[]), 0.0); assert_eq!(covered(m, &[(1912, -8, 1936, 1096)]), 1.0);
        assert_eq!(covered(m, &[(0, 0, 1920, 1080)]), 0.0); // the monitor beside it
        assert!((covered(m, &[(1920, 0, 960, 1080)]) - 0.5).abs() < 0.01);
        assert_eq!(covered(m, &[(1920, 0, 1920, 1040), (1920, 1040, 1920, 40)]), 1.0); // maximised, plus the taskbar
        assert_eq!(covered((-1280, -200, 1280, 1024), &[(-1280, -200, 1280, 1024)]), 1.0);
    }
}
