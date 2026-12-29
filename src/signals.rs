//! Everything that can happen around the wallpaper goes through here.
//!
//! To connect something new (calendar, music, a build server), turn it into a `Signal`.
//! The scene decides how it looks, so every wallpaper reacts without extra work.
use crate::weather::Report;

#[derive(Clone, Debug)]
pub enum Signal {
    Weather(Report),
    /// plugged in or unplugged
    Power { plugged: bool },
    LowBattery,
    /// something wants attention: a light crosses the scene
    Ping { color: [f32; 3], strength: f32 },
    ShowWallpaper(String),
    ShowWeather(String),
    ShowTime(String),
}

pub fn colour(hex: &str) -> Option<[f32; 3]> {
    let h = hex.trim_start_matches('#'); if h.len() != 6 || !h.is_ascii() { return None; }
    let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok().map(|x| (x as f32 / 255.0).powf(2.2)); Some([c(0)?, c(2)?, c(4)?])
}
fn plain(s: &str) -> String {
    let b = s.as_bytes(); let (mut o, mut i) = (vec![], 0);
    while i < b.len() && o.len() < 80 { if b[i] == b'%' && i + 2 < b.len() + 0 { if let Ok(x) = u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16) { o.push(x); i += 3; continue; } } o.push(if b[i] == b'+' { b' ' } else { b[i] }); i += 1; }
    String::from_utf8_lossy(&o).into_owned()
}
/// Links any app, script or Shortcut can open:
///   skylived://ping?color=ff8a3c&strength=1     skylived://wallpaper?name=Tea+Hills
///   skylived://weather?set=Rain (or Live)       skylived://time?set=Night (or Now)
pub fn from_link(url: &str) -> Option<Signal> {
    let r = url.strip_prefix("skylived://")?; let (what, q) = r.split_once('?').unwrap_or((r, ""));
    let get = |k: &str| q.split('&').filter_map(|p| p.split_once('=')).find(|p| p.0 == k).map(|p| plain(p.1));
    Some(match what.trim_end_matches('/') {
        "ping" => Signal::Ping { color: get("color").and_then(|c| colour(&c)).unwrap_or([1.0, 0.55, 0.18]), strength: get("strength").and_then(|s| s.parse::<f32>().ok()).filter(|s| s.is_finite()).unwrap_or(1.0).clamp(0.2, 1.5) },
        "wallpaper" => Signal::ShowWallpaper(get("name")?), "weather" => Signal::ShowWeather(get("set")?), "time" => Signal::ShowTime(get("set")?), _ => return None })
}

/// A light that drifts across the scene, and how the clock answers it.
#[derive(Default)]
pub struct Wisps { queue: std::collections::VecDeque<([f32; 3], f32)>, color: [f32; 3], strength: f32, age: f32, side: bool, on: bool }
const TRIP: f32 = 5.5;
impl Wisps {
    pub fn send(&mut self, color: [f32; 3], strength: f32) { if self.queue.len() < 5 { self.queue.push_back((color, strength)); } }
    pub fn active(&self) -> bool { self.on || !self.queue.is_empty() }
    pub fn step(&mut self, dt: f32) {
        if self.on { self.age += dt; if self.age > TRIP { self.on = false; } }
        if !self.on { if let Some((c, s)) = self.queue.pop_front() { self.color = c; self.strength = s; self.age = 0.0; self.on = true; self.side = !self.side; } }
    }
    /// (x, y, strength, unused) and (colour, clock glow)
    pub fn look(&self, half: f32, level: f32) -> ([f32; 4], [f32; 4]) {
        if !self.on { return ([0.0; 4], [0.0; 4]); }
        let u = self.age / TRIP; let e = u * u * (3.0 - 2.0 * u); let dir = if self.side { 1.0 } else { -1.0 };
        let x = dir * (e * 2.0 - 1.0) * (half + 0.08); let y = level + 0.10 + 0.11 * (u * 7.0).sin() * (1.0 - u) + 0.16 * u * u;
        let s = self.strength * (u * 8.0).min(1.0) * ((1.0 - u) * 6.0).min(1.0);
        ([x, y, s, 0.0], [self.color[0], self.color[1], self.color[2], self.strength * (1.0 - u) * (0.5 - 0.5 * (self.age * 4.2).cos())])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn links() {
        assert!(matches!(from_link("skylived://ping?color=00ff00"), Some(Signal::Ping { color, .. }) if color[1] > 0.99 && color[0] == 0.0));
        assert!(matches!(from_link("skylived://ping"), Some(Signal::Ping { .. })));
        assert!(matches!(from_link("skylived://wallpaper?name=Tea+Hills"), Some(Signal::ShowWallpaper(n)) if n == "Tea Hills"));
        assert!(matches!(from_link("skylived://weather?set=Partly%20cloudy"), Some(Signal::ShowWeather(n)) if n == "Partly cloudy"));
        for bad in ["http://x", "skylived://", "skylived://weather", "skylived://format?disk=1", "skylived://ping?color=%zz&strength=NaN%"] { let r = from_link(bad); assert!(r.is_none() || matches!(r, Some(Signal::Ping { strength, .. }) if strength == 1.0), "{bad}"); }
    }
    #[test] fn wisps_queue_and_finish() { let mut w = Wisps::default(); for _ in 0..50 { w.send([1.0; 3], 1.0); } let mut n = 0; while w.active() { w.step(0.1); let (p, c) = w.look(0.8, 0.45); assert!(p.iter().chain(&c).all(|x| x.is_finite())); n += 1; assert!(n < 2000); } }
}
