//! A desktop window through X11. Used on X11 sessions, and on GNOME through XWayland,
//! because GNOME's own Wayland has no way for an app to sit behind the icons.
use super::{watch::Watch, Desk, News, Target};
use raw_window_handle::{RawDisplayHandle, RawWindowHandle, XcbDisplayHandle, XcbWindowHandle};
use std::{num::NonZeroU32, ptr::NonNull, time::Instant};
use x11rb::{connection::Connection, protocol::{randr::{self, ConnectionExt as _}, xfixes::ConnectionExt as _, xproto::*, Event}, wrapper::ConnectionExt as _, xcb_ffi::XCBConnection};

pub type R<T> = Result<T, Box<dyn std::error::Error>>;
x11rb::atom_manager! {
    pub Atoms: AtomsCookie {
        _NET_WM_WINDOW_TYPE, _NET_WM_WINDOW_TYPE_DESKTOP, _NET_WM_STATE, _NET_WM_STATE_BELOW, _NET_WM_STATE_STICKY, _NET_WM_STATE_SKIP_TASKBAR, _NET_WM_STATE_SKIP_PAGER,
        _NET_WM_STATE_FULLSCREEN, _NET_WM_DESKTOP, _NET_WM_NAME, _NET_ACTIVE_WINDOW, _NET_WORKAREA, _NET_SUPPORTING_WM_CHECK, _GTK_WORKAREAS_D0, WM_PROTOCOLS, WM_DELETE_WINDOW, UTF8_STRING,
    }
}
pub struct Win { pub id: Window, pub x: i32, pub y: i32, pub w: u32, pub h: u32 }
pub struct X11 { c: XCBConnection, screen: usize, root: Window, visual: Visualid, at: Atoms, wins: Vec<Win>, looked: Instant, barred: Instant, hidden: Vec<bool>, held: bool, watch: Watch }

impl X11 {
    pub fn new() -> R<X11> {
        let (c, screen) = XCBConnection::connect(None)?;
        let s = &c.setup().roots[screen]; let (root, visual) = (s.root, s.root_visual);
        let at = Atoms::new(&c)?.reply()?;
        c.xfixes_query_version(5, 0)?.reply()?; c.randr_query_version(1, 5)?.reply()?;
        c.randr_select_input(root, randr::NotifyMask::SCREEN_CHANGE)?;
        let mut x = X11 { c, screen, root, visual, at, wins: vec![], looked: Instant::now(), barred: Instant::now(), hidden: vec![], held: false, watch: Watch::new() };
        x.open()?; Ok(x)
    }
    fn open(&mut self) -> R<()> {
        self.hidden.clear(); for w in self.wins.drain(..) { self.c.destroy_window(w.id)?; }
        let mut areas: Vec<(i32, i32, u32, u32)> = self.c.randr_get_monitors(self.root, true)?.reply()?.monitors.iter().map(|m| (m.x as i32, m.y as i32, m.width as u32, m.height as u32)).filter(|a| a.2 > 0 && a.3 > 0).collect();
        areas.dedup(); // mirrored screens need one window
        for (x, y, w, h) in areas {
            let id = self.c.generate_id()?; let (c, a) = (&self.c, &self.at);
            c.create_window(x11rb::COPY_DEPTH_FROM_PARENT, id, self.root, x as i16, y as i16, w as u16, h as u16, 0, WindowClass::INPUT_OUTPUT, self.visual, &CreateWindowAux::new().background_pixel(0).event_mask(EventMask::STRUCTURE_NOTIFY))?;
            c.change_property32(PropMode::REPLACE, id, a._NET_WM_WINDOW_TYPE, AtomEnum::ATOM, &[a._NET_WM_WINDOW_TYPE_DESKTOP])?;
            c.change_property32(PropMode::REPLACE, id, a._NET_WM_STATE, AtomEnum::ATOM, &[a._NET_WM_STATE_BELOW, a._NET_WM_STATE_STICKY, a._NET_WM_STATE_SKIP_TASKBAR, a._NET_WM_STATE_SKIP_PAGER])?;
            c.change_property32(PropMode::REPLACE, id, a._NET_WM_DESKTOP, AtomEnum::CARDINAL, &[u32::MAX])?;
            c.change_property32(PropMode::REPLACE, id, a.WM_PROTOCOLS, AtomEnum::ATOM, &[a.WM_DELETE_WINDOW])?;
            c.change_property8(PropMode::REPLACE, id, AtomEnum::WM_NAME, AtomEnum::STRING, b"Skylived")?;
            c.change_property8(PropMode::REPLACE, id, a._NET_WM_NAME, a.UTF8_STRING, b"Skylived")?;
            c.change_property8(PropMode::REPLACE, id, AtomEnum::WM_CLASS, AtomEnum::STRING, b"skylived\0Skylived\0")?;
            // never take the keyboard; keep the place we ask for
            c.change_property32(PropMode::REPLACE, id, AtomEnum::WM_HINTS, AtomEnum::WM_HINTS, &[1, 0, 0, 0, 0, 0, 0, 0, 0])?;
            let mut size = [0u32; 18]; size[0] = 1 | 4 | 8; size[1] = x as u32; size[2] = y as u32; size[3] = w; size[4] = h;
            c.change_property32(PropMode::REPLACE, id, AtomEnum::WM_NORMAL_HINTS, AtomEnum::WM_SIZE_HINTS, &size)?;
            // clicks go through to whatever is behind
            let none = c.generate_id()?; c.xfixes_create_region(none, &[])?; c.xfixes_set_window_shape_region(id, x11rb::protocol::shape::SK::INPUT, 0, 0, none)?; c.xfixes_destroy_region(none)?;
            c.map_window(id)?; c.configure_window(id, &ConfigureWindowAux::new().x(x).y(y).width(w).height(h).stack_mode(StackMode::BELOW))?;
            self.wins.push(Win { id, x, y, w, h });
        }
        self.c.sync()?; self.bars(); Ok(())
    }
    /// Bars and docks can appear, move or hide at any time. Without the watch the wallpaper simply never rests.
    fn bars(&mut self) { self.barred = Instant::now(); if let Err(e) = self.watch.open(&self.c, self.root, self.screen, &self.at, &self.wins) { eprintln!("skylived: can't tell when windows cover the wallpaper: {e}"); } }
    /// A full-screen app hides everything on its screen, so there is nothing to draw there.
    fn covered(&self) -> R<Vec<bool>> {
        let a = &self.at; let p = self.c.get_property(false, self.root, a._NET_ACTIVE_WINDOW, AtomEnum::WINDOW, 0, 1)?.reply()?;
        let Some(w) = p.value32().and_then(|mut v| v.next()).filter(|w| *w != 0) else { return Ok(vec![]) };
        let s = self.c.get_property(false, w, a._NET_WM_STATE, AtomEnum::ATOM, 0, 32)?.reply()?;
        if !s.value32().is_some_and(|mut v| v.any(|x| x == a._NET_WM_STATE_FULLSCREEN)) { return Ok(vec![]); }
        let (g, o) = (self.c.get_geometry(w)?, self.c.translate_coordinates(w, self.root, 0, 0)?); let (g, o) = (g.reply()?, o.reply()?); let (x, y) = (o.dst_x as i32, o.dst_y as i32);
        Ok(self.wins.iter().map(|q| x <= q.x && y <= q.y && x + g.width as i32 >= q.x + q.w as i32 && y + g.height as i32 >= q.y + q.h as i32).collect())
    }
    fn look(&mut self, n: &mut News) -> R<()> {
        let mut again = false;
        while let Some(e) = self.c.poll_for_event()? { match e {
            Event::RandrScreenChangeNotify(_) => again = true,
            Event::ClientMessage(m) if m.data.as_data32()[0] == self.at.WM_DELETE_WINDOW => n.quit = true,
            Event::PresentCompleteNotify(e) => self.watch.answer(&self.c, &e)?,
            _ => {} } }
        if again { n.rebuild = true; }
        if self.looked.elapsed().as_millis() > 1500 { self.looked = Instant::now();
            self.hidden = self.covered().unwrap_or_default();
            // stay under the desktop icons even when the icons' own window was lowered
            for w in &self.wins { self.c.configure_window(w.id, &ConfigureWindowAux::new().stack_mode(StackMode::BELOW))?; } }
        if self.barred.elapsed().as_secs() >= 10 { self.bars(); } self.watch.step(&self.c)?;
        n.hidden = self.wins.iter().enumerate().map(|(i, w)| self.hidden.get(i) == Some(&true) || self.watch.covers(w)).collect(); if n.hidden.iter().all(|h| *h) { self.c.flush()?; return Ok(()); }
        let p = self.c.query_pointer(self.root)?.reply()?; let (px, py) = (p.root_x as i32, p.root_y as i32);
        n.pointer = self.wins.iter().position(|w| px >= w.x && py >= w.y && px < w.x + w.w as i32 && py < w.y + w.h as i32).map(|i| { let w = &self.wins[i]; (i, [(px - w.x) as f32 / w.w as f32, (py - w.y) as f32 / w.h as f32]) });
        let down = u16::from(p.mask) & u16::from(KeyButMask::BUTTON1) != 0;
        n.click = down && !self.held && (p.child == 0 || self.wins.iter().any(|w| w.id == p.child)); self.held = down;
        self.c.flush()?; Ok(())
    }
}
impl Desk for X11 {
    fn name(&self) -> &'static str { "X11 desktop window" }
    fn poll(&mut self) -> News { let mut n = News::default(); if self.look(&mut n).is_err() { n.quit = true; } n }
    fn reopen(&mut self) { if let Err(e) = self.open() { eprintln!("screens: {e}"); } }
    fn targets(&self) -> Vec<Target> {
        let d = RawDisplayHandle::Xcb(XcbDisplayHandle::new(NonNull::new(self.c.get_raw_xcb_connection()), self.screen as i32));
        self.wins.iter().enumerate().map(|(index, w)| { let mut h = XcbWindowHandle::new(NonZeroU32::new(w.id).unwrap()); h.visual_id = NonZeroU32::new(self.visual); Target { index, display: d, window: RawWindowHandle::Xcb(h), size: (w.w, w.h) } }).collect()
    }
}
