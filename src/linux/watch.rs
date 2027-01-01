//! Finds out whether windows cover the whole wallpaper, so it can rest while nobody can see it.
//!
//! On GNOME an app can't ask which windows are open. But GNOME answers "your change was shown" at once for a window
//! that can be seen, and only about once a second for one that is fully covered. The wallpaper itself always shows a
//! little behind the top bar, so instead we keep a few invisible lines, one pixel thin, over the area outside the bars.
//! If any of them is answered quickly twice in a row, some of the wallpaper can be seen.
//!
//! Care is needed: Xwayland 24.1 crashes, and takes every X11 app with it, when something is painted into a transparent
//! window before the window manager is ready, as can happen at login. So nothing is made here until it has been ready for
//! five seconds. Thousands of such windows after that point caused no trouble.
use super::x11::{Atoms, Win, R};
use std::time::{Duration, Instant};
use x11rb::{connection::Connection, protocol::{present::{self, ConnectionExt as _}, xfixes::ConnectionExt as _, xproto::*}, wrapper::ConnectionExt as _, xcb_ffi::XCBConnection};

struct Line { id: Window, pic: Pixmap, msc: u64, sent: u64, waiting: bool, quick: u8 }
/// The part of one screen outside the bars, and the lines over it.
struct Spot { area: [i32; 4], lines: Vec<Line>, check: Option<Instant>, next: Instant, covered: bool }
pub struct Watch { spots: Vec<Spot>, ready: Option<Instant> }
/// Answers slower than this, in microseconds, mean "covered".
const QUICK: u64 = 150_000;
/// No line answered quickly twice for this long: covered.
const PATIENCE: Duration = Duration::from_millis(2000);

fn clock() -> u64 { unsafe { let mut t: libc::timespec = std::mem::zeroed(); libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t); t.tv_sec as u64 * 1_000_000 + t.tv_nsec as u64 / 1000 } }
/// The part of each work area that lies on a screen.
fn meet(areas: &[[i32; 4]], screens: &[[i32; 4]]) -> Vec<[i32; 4]> {
    let mut v: Vec<[i32; 4]> = vec![];
    for s in screens { for a in areas { let (x, y) = (a[0].max(s[0]), a[1].max(s[1])); let (r, b) = ((a[0] + a[2]).min(s[0] + s[2]), (a[1] + a[3]).min(s[1] + s[3])); let q = [x, y, r - x, b - y]; if q[2] > 50 && q[3] > 50 && !v.contains(&q) { v.push(q); } } }
    v
}
/// Four lines across and four down. Only a gap with windows on all sides, smaller than a ninth of the screen, can hide between them.
/// They stop just short of the edges: GNOME counts a line that touches the next screen as visible there.
fn grid(a: &[i32; 4]) -> Vec<[i32; 4]> { let a = [a[0] + 3, a[1] + 3, a[2] - 6, a[3] - 6]; (0..4).flat_map(|i| [[a[0], a[1] + (a[3] - 1) * i / 3, a[2], 1], [a[0] + (a[2] - 1) * i / 3, a[1], 1, a[3]]]).collect() }

impl Watch {
    pub fn new() -> Watch { Watch { spots: vec![], ready: None } }
    /// True when windows cover this screen.
    pub fn covers(&self, w: &Win) -> bool { let mut mine = self.spots.iter().filter(|s| s.area[0] >= w.x && s.area[1] >= w.y && s.area[0] < w.x + w.w as i32 && s.area[1] < w.y + w.h as i32).peekable(); mine.peek().is_some() && mine.all(|s| s.covered) }
    /// Call when the screens changed, and now and then, because bars come and go.
    pub fn open(&mut self, c: &XCBConnection, root: Window, screen: usize, at: &Atoms, wins: &[Win]) -> R<()> {
        // other X servers answer the same whether covered or not
        if !c.query_extension(b"XWAYLAND")?.reply()?.present || !c.query_extension(b"Present")?.reply()?.present { return Ok(()); }
        // wait until the window manager has been there for a while
        let wm = c.get_property(false, root, at._NET_SUPPORTING_WM_CHECK, AtomEnum::WINDOW, 0, 1)?.reply()?.value_len > 0;
        if !wm { self.ready = None; return Ok(()); } if self.ready.get_or_insert_with(Instant::now).elapsed() < Duration::from_secs(5) { return Ok(()); }
        let get = |p: Atom| -> R<Vec<[i32; 4]>> { let r = c.get_property(false, root, p, AtomEnum::CARDINAL, 0, 256)?.reply()?; let v: Vec<i32> = r.value32().map_or(vec![], |v| v.map(|x| x as i32).collect()); Ok(v.chunks_exact(4).map(|q| [q[0], q[1], q[2], q[3]]).collect()) };
        let mut areas = get(at._GTK_WORKAREAS_D0)?; if areas.is_empty() { areas = get(at._NET_WORKAREA)?.into_iter().take(1).collect(); }
        let areas = meet(&areas, &wins.iter().map(|w| [w.x, w.y, w.w as i32, w.h as i32]).collect::<Vec<_>>());
        if areas.iter().eq(self.spots.iter().map(|s| &s.area)) { return Ok(()); }
        for l in self.spots.drain(..).flat_map(|s| s.lines) { c.free_pixmap(l.pic)?; c.destroy_window(l.id)?; }
        let Some(visual) = c.setup().roots[screen].allowed_depths.iter().filter(|d| d.depth == 32).flat_map(|d| &d.visuals).find(|v| v.class == VisualClass::TRUE_COLOR).map(|v| v.visual_id) else { return Ok(()) };
        let map = c.generate_id()?; c.create_colormap(ColormapAlloc::NONE, map, root, visual)?;
        for area in areas { let mut lines = vec![]; for [x, y, w, h] in grid(&area) {
            let id = c.generate_id()?;
            c.create_window(32, id, root, x as i16, y as i16, w as u16, h as u16, 0, WindowClass::INPUT_OUTPUT, visual, &CreateWindowAux::new().border_pixel(0).colormap(map))?;
            c.change_property32(PropMode::REPLACE, id, at._NET_WM_WINDOW_TYPE, AtomEnum::ATOM, &[at._NET_WM_WINDOW_TYPE_DESKTOP])?;
            c.change_property32(PropMode::REPLACE, id, at._NET_WM_STATE, AtomEnum::ATOM, &[at._NET_WM_STATE_BELOW, at._NET_WM_STATE_STICKY, at._NET_WM_STATE_SKIP_TASKBAR, at._NET_WM_STATE_SKIP_PAGER])?;
            c.change_property32(PropMode::REPLACE, id, at._NET_WM_DESKTOP, AtomEnum::CARDINAL, &[u32::MAX])?;
            c.change_property8(PropMode::REPLACE, id, AtomEnum::WM_NAME, AtomEnum::STRING, b"Skylived")?; c.change_property8(PropMode::REPLACE, id, AtomEnum::WM_CLASS, AtomEnum::STRING, b"skylived\0Skylived\0")?;
            c.change_property32(PropMode::REPLACE, id, AtomEnum::WM_HINTS, AtomEnum::WM_HINTS, &[1, 0, 0, 0, 0, 0, 0, 0, 0])?;
            let mut size = [0u32; 18]; size[0] = 1 | 4 | 8; size[1] = x as u32; size[2] = y as u32; size[3] = w as u32; size[4] = h as u32;
            c.change_property32(PropMode::REPLACE, id, AtomEnum::WM_NORMAL_HINTS, AtomEnum::WM_SIZE_HINTS, &size)?;
            let none = c.generate_id()?; c.xfixes_create_region(none, &[])?; c.xfixes_set_window_shape_region(id, x11rb::protocol::shape::SK::INPUT, 0, 0, none)?; c.xfixes_destroy_region(none)?;
            let e = c.generate_id()?; c.present_select_input(e, id, present::EventMask::COMPLETE_NOTIFY)?; 
            // a picture with nothing in it, to show again and again
            let (gc, pic, all) = (c.generate_id()?, c.generate_id()?, Rectangle { x: 0, y: 0, width: w as u16, height: h as u16 });
            c.create_pixmap(32, pic, id, all.width, all.height)?; c.create_gc(gc, pic, &CreateGCAux::new().foreground(0))?; c.poly_fill_rectangle(pic, gc, &[all])?; c.free_gc(gc)?;
            c.map_window(id)?; lines.push(Line { id, pic, msc: 0, sent: 0, waiting: false, quick: 0 });
        } self.spots.push(Spot { area, lines, check: None, next: Instant::now() + Duration::from_secs(2), covered: false }); }
        c.free_colormap(map)?; c.flush()?; Ok(())
    }
    /// Shows the empty picture again and asks when that reached the screen. One question at a time, so none pile up.
    fn ask(c: &XCBConnection, l: &mut Line) -> R<()> {
        if !l.waiting { l.waiting = true; l.sent = clock(); c.present_pixmap(l.id, l.pic, 0, 0, 0, 0, 0, 0, 0, 0, 0, l.msc + 1, 0, 0, &[])?; } Ok(())
    }
    pub fn answer(&mut self, c: &XCBConnection, e: &present::CompleteNotifyEvent) -> R<()> {
        if e.kind != present::CompleteKind::PIXMAP { return Ok(()); }
        let Some((s, i)) = self.spots.iter_mut().find_map(|s| s.lines.iter().position(|l| l.id == e.window).map(|i| (s, i))) else { return Ok(()) }; let l = &mut s.lines[i];
        l.waiting = false; l.msc = e.msc; if s.check.is_none() { return Ok(()); }
        l.quick = if e.ust.saturating_sub(l.sent) < QUICK { l.quick + 1 } else { 0 };
        if l.quick < 2 { return Self::ask(c, l); }
        s.covered = false; s.check = None; s.next = Instant::now() + Duration::from_millis(1500); Ok(())
    }
    pub fn step(&mut self, c: &XCBConnection) -> R<()> {
        for s in &mut self.spots { match s.check {
            Some(t) => s.covered |= t.elapsed() > PATIENCE,
            None if Instant::now() >= s.next => { s.check = Some(Instant::now()); for l in &mut s.lines { l.quick = 0; Self::ask(c, l)?; } }
            None => {} } }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn areas_stay_on_their_screen() {
        let screens = [[0, 0, 1600, 900], [1600, 0, 1920, 1080]];
        assert_eq!(meet(&[[57, 32, 1543, 868], [1600, 0, 1920, 1080]], &screens), vec![[57, 32, 1543, 868], [1600, 0, 1920, 1080]]);
        assert_eq!(meet(&[[0, 30, 3520, 1050]], &screens), vec![[0, 30, 1600, 870], [1600, 30, 1920, 1050]]);
    }
    #[test] fn lines_go_around_just_inside() { let g = grid(&[57, 32, 1543, 868]); assert_eq!(g.len(), 8); assert!(g.contains(&[60, 35, 1537, 1]) && g.contains(&[60, 896, 1537, 1]) && g.contains(&[60, 35, 1, 862]) && g.contains(&[1596, 35, 1, 862])); }
}
