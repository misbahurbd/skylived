//! A background surface through the layer shell: KDE Plasma, Sway, Hyprland, COSMIC, labwc, Wayfire, niri and others.
use super::{Desk, News, Target};
use raw_window_handle::{RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, FrameCallbackData}, delegate_registry, output::{OutputHandler, OutputState}, registry::{ProvidesRegistryState, RegistryState}, registry_handlers,
    reexports::client::{globals::registry_queue_init, protocol::{wl_output, wl_pointer, wl_seat, wl_surface}, Connection, EventQueue, Proxy, QueueHandle},
    seat::{pointer::{CursorIcon, ThemeSpec, ThemedPointer, PointerEvent, PointerEventKind, PointerHandler}, Capability, SeatHandler, SeatState},
    shm::{Shm, ShmHandler},
    shell::{wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure}, WaylandSurface},
};
use std::{os::fd::AsRawFd, ptr::NonNull, time::Instant};

/// `sent`: when a frame was handed over that the desktop has not shown yet. It doesn't show any while the wallpaper is covered.
struct Paper { layer: LayerSurface, size: (u32, u32), scale: i32, sent: Option<Instant>, nudged: Instant }
struct State { registry: RegistryState, seat: SeatState, output: OutputState, papers: Vec<Paper>, shm: Shm, comp: CompositorState, pointer: Option<ThemedPointer>, at: Option<(usize, [f32; 2])>, click: bool, changed: bool }
pub struct Wayland { conn: Connection, queue: EventQueue<State>, st: State, shell: LayerShell }

impl Wayland {
    pub fn new() -> Result<Wayland, String> {
        let conn = Connection::connect_to_env().map_err(|e| e.to_string())?; let (globals, queue) = registry_queue_init(&conn).map_err(|e| e.to_string())?; let qh = queue.handle();
        let shell = LayerShell::bind(&globals, &qh).map_err(|_| "this desktop has no layer shell")?; let comp = CompositorState::bind(&globals, &qh).map_err(|e| e.to_string())?;
        let st = State { registry: RegistryState::new(&globals), seat: SeatState::new(&globals, &qh), output: OutputState::new(&globals, &qh), papers: vec![], shm: Shm::bind(&globals, &qh).map_err(|e| e.to_string())?, comp, pointer: None, at: None, click: false, changed: false };
        let mut w = Wayland { conn, queue, st, shell }; w.trip()?; w.open()?; Ok(w)
    }
    fn trip(&mut self) -> Result<(), String> { self.queue.roundtrip(&mut self.st).map(|_| ()).map_err(|e| e.to_string()) }
    fn open(&mut self) -> Result<(), String> {
        self.st.papers.clear(); self.st.at = None; let qh = self.queue.handle();
        for o in self.st.output.outputs().collect::<Vec<_>>() {
            let scale = self.st.output.info(&o).map_or(1, |i| i.scale_factor.max(1)); let s = self.st.comp.create_surface(&qh); s.set_buffer_scale(scale);
            let layer = self.shell.create_layer_surface(&qh, s, Layer::Background, Some("skylived"), Some(&o));
            layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT); layer.set_exclusive_zone(-1); layer.set_keyboard_interactivity(KeyboardInteractivity::None); layer.commit();
            self.st.papers.push(Paper { layer, size: (0, 0), scale, sent: None, nudged: Instant::now() });
        }
        // the desktop answers with the size of each surface
        for _ in 0..5 { self.trip()?; if self.st.papers.iter().all(|p| p.size.0 > 0) { break; } }
        self.st.changed = false; Ok(())
    }
    fn read(&mut self) -> Result<(), String> {
        self.queue.dispatch_pending(&mut self.st).map_err(|e| e.to_string())?; self.conn.flush().map_err(|e| e.to_string())?;
        if let Some(g) = self.queue.prepare_read() { let mut p = libc::pollfd { fd: g.connection_fd().as_raw_fd(), events: libc::POLLIN, revents: 0 };
            if unsafe { libc::poll(&mut p, 1, 0) } > 0 { g.read().map_err(|e| e.to_string())?; } }
        self.queue.dispatch_pending(&mut self.st).map(|_| ()).map_err(|e| e.to_string())
    }
}
impl Desk for Wayland {
    fn name(&self) -> &'static str { "Wayland background layer" }
    fn poll(&mut self) -> News {
        if let Err(e) = self.read() { eprintln!("skylived: the desktop closed the connection: {e}"); return News { quit: true, ..Default::default() }; }
        // ask once more now and then, in case the last frame never reached the desktop. This changes nothing on screen
        for p in &mut self.st.papers { if p.sent.is_some() && p.nudged.elapsed().as_secs() >= 10 { p.nudged = Instant::now(); p.layer.commit(); } }
        let wait = |secs: f32| self.st.papers.iter().map(|p| p.sent.is_some_and(|t| t.elapsed().as_secs_f32() >= secs)).collect();
        News { busy: wait(0.0), hidden: wait(1.0), rebuild: std::mem::take(&mut self.st.changed), click: std::mem::take(&mut self.st.click), pointer: self.st.at, ..Default::default() }
    }
    fn reopen(&mut self) { if let Err(e) = self.open() { eprintln!("skylived: screens: {e}"); } }
    fn showing(&mut self, i: usize) {
        let qh = self.queue.handle(); let Some(p) = self.st.papers.get_mut(i) else { return };
        let s = p.layer.wl_surface(); s.frame(&qh, FrameCallbackData(s.clone())); p.sent = Some(Instant::now()); p.nudged = Instant::now();
    }
    fn targets(&self) -> Vec<Target> {
        let Some(d) = NonNull::new(self.conn.backend().display_ptr() as *mut _) else { return vec![] };
        self.st.papers.iter().enumerate().filter(|(_, p)| p.size.0 > 0).filter_map(|(index, p)| Some(Target { index, display: RawDisplayHandle::Wayland(WaylandDisplayHandle::new(d)), window: RawWindowHandle::Wayland(WaylandWindowHandle::new(NonNull::new(p.layer.wl_surface().id().as_ptr() as *mut _)?)), size: (p.size.0 * p.scale as u32, p.size.1 * p.scale as u32) })).collect()
    }
}
type Q = QueueHandle<State>;
impl CompositorHandler for State {
    fn scale_factor_changed(&mut self, _: &Connection, _: &Q, s: &wl_surface::WlSurface, k: i32) { if self.papers.iter().any(|p| p.layer.wl_surface() == s && p.scale != k) { self.changed = true; } }
    fn transform_changed(&mut self, _: &Connection, _: &Q, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &Q, s: &wl_surface::WlSurface, _: u32) { if let Some(p) = self.papers.iter_mut().find(|p| p.layer.wl_surface() == s) { p.sent = None; } }
    fn surface_enter(&mut self, _: &Connection, _: &Q, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &Q, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}
impl OutputHandler for State {
    fn output_state(&mut self) -> &mut OutputState { &mut self.output }
    fn new_output(&mut self, _: &Connection, _: &Q, _: wl_output::WlOutput) { self.changed = true; }
    fn update_output(&mut self, _: &Connection, _: &Q, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &Q, _: wl_output::WlOutput) { self.changed = true; }
}
impl LayerShellHandler for State {
    fn closed(&mut self, _: &Connection, _: &Q, _: &LayerSurface) { self.changed = true; }
    fn configure(&mut self, _: &Connection, _: &Q, l: &LayerSurface, c: LayerSurfaceConfigure, _: u32) {
        if let Some(p) = self.papers.iter_mut().find(|p| p.layer.wl_surface() == l.wl_surface()) { if p.size != c.new_size && c.new_size.0 > 0 && c.new_size.1 > 0 { p.size = c.new_size; self.changed = true; } } }
}
impl SeatHandler for State {
    fn seat_state(&mut self) -> &mut SeatState { &mut self.seat }
    fn new_seat(&mut self, _: &Connection, _: &Q, _: wl_seat::WlSeat) {}
    fn new_capability(&mut self, _: &Connection, qh: &Q, seat: wl_seat::WlSeat, c: Capability) { if c == Capability::Pointer && self.pointer.is_none() { let s = self.comp.create_surface(qh); self.pointer = self.seat.get_pointer_with_theme::<_, ()>(qh, &seat, self.shm.wl_shm(), s, ThemeSpec::System).ok(); } }
    fn remove_capability(&mut self, _: &Connection, _: &Q, _: wl_seat::WlSeat, c: Capability) { if c == Capability::Pointer { if let Some(p) = self.pointer.take() { p.pointer().release(); } self.at = None; } }
    fn remove_seat(&mut self, _: &Connection, _: &Q, _: wl_seat::WlSeat) {}
}
impl ShmHandler for State { fn shm_state(&mut self) -> &mut Shm { &mut self.shm } }
impl PointerHandler for State {
    fn pointer_frame(&mut self, c: &Connection, _: &Q, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        for e in events { let Some(i) = self.papers.iter().position(|p| p.layer.wl_surface() == &e.surface) else { continue }; let s = self.papers[i].size;
            // without this the pointer keeps the last window's shape, or stays hidden
            if let (PointerEventKind::Enter { .. }, Some(p)) = (&e.kind, &self.pointer) { let _ = p.set_cursor(c, CursorIcon::Default); }
            match e.kind { PointerEventKind::Leave { .. } => self.at = None, PointerEventKind::Axis { .. } => {}, _ => { self.at = Some((i, [e.position.0 as f32 / s.0 as f32, e.position.1 as f32 / s.1 as f32])); if matches!(e.kind, PointerEventKind::Press { button: 0x110, .. }) { self.click = true; } } } }
    }
}
impl ProvidesRegistryState for State { fn registry(&mut self) -> &mut RegistryState { &mut self.registry } registry_handlers![OutputState, SeatState]; }
delegate_registry!(State);
smithay_client_toolkit::delegate_dispatch2!(State);
