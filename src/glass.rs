//! Rain on the screen itself: drops land, merge, slide and are wiped by the cursor.
//! The physics is a few hundred circles on the CPU, a few microseconds a frame.
use bytemuck::{Pod, Zeroable};

#[repr(C)] #[derive(Clone, Copy, Pod, Zeroable)]
pub struct Dab { pub x: f32, pub y: f32, pub rx: f32, pub ry: f32 } // screen heights, y down

#[derive(Clone, Copy)]
struct Drop { x: f32, y: f32, r: f32, v: f32, hold: f32, trail: f32, stretch: f32 }

pub struct Glass {
    drops: Vec<Drop>,
    pub big: Vec<Dab>,    // redrawn every frame
    pub tiny: Vec<Dab>,   // stamped once into the lasting layer
    pub erase: Vec<Dab>,  // cleared from the lasting layer
    pub fade: f32,        // how much of the lasting layer dries this frame
    pub life: f32,        // above zero while anything is on the glass
    seed: u32, last: Option<[f32; 2]>, acc: [f32; 2],
}
const MAX: usize = 300;
impl Default for Glass { fn default() -> Self { Self::new() } }
impl Glass {
    pub fn new() -> Self { Glass { drops: Vec::with_capacity(MAX), big: vec![], tiny: vec![], erase: vec![], fade: 0.0, life: 0.0, seed: 77321, last: None, acc: [0.0; 2] } }
    fn rnd(&mut self) -> f32 { self.seed ^= self.seed << 13; self.seed ^= self.seed >> 17; self.seed ^= self.seed << 5; (self.seed >> 8) as f32 / 16777216.0 }
    pub fn active(&self) -> bool { self.life > 0.0 }
    pub fn clear(&mut self) { self.drops.clear(); self.life = 0.0; }

    /// `cursor` in screen heights from the top left, or None when it is elsewhere or interaction is off.
    pub fn step(&mut self, dt: f32, rain: f32, aspect: f32, cursor: Option<[f32; 2]>) {
        self.big.clear(); self.tiny.clear(); self.erase.clear();
        if rain > 0.02 { self.life = 45.0; } else { self.life -= dt; }
        if self.life <= 0.0 { self.drops.clear(); return; }
        self.fade = if rain > 0.02 { dt * 0.012 } else { dt * 0.085 };
        self.acc[0] += dt * rain * 150.0; self.acc[1] += dt * rain * 17.0;
        while self.acc[0] >= 1.0 { self.acc[0] -= 1.0;
            let (x, y, q) = (self.rnd() * aspect, self.rnd(), self.rnd()); let r = 0.0016 + 0.0036 * q * q * q;
            let e = 0.85 + 0.3 * self.rnd(); self.tiny.push(Dab { x, y, rx: r * e, ry: r }); }
        while self.acc[1] >= 1.0 { self.acc[1] -= 1.0;
            if self.drops.len() < MAX { let q = self.rnd(); let r = 0.0055 + 0.0120 * q * q;
                let d = Drop { x: self.rnd() * aspect, y: self.rnd() * 1.02 - 0.04, r, v: 0.0, hold: self.rnd() * 2.0, trail: 0.0, stretch: 1.0 };
                self.erase.push(Dab { x: d.x, y: d.y, rx: r * 1.3, ry: r * 1.3 }); self.drops.push(d); } }
        // cursor wipes a clean path and gathers the water at its edge
        if let Some(c) = cursor {
            if let Some(l) = self.last {
                let (dx, dy) = (c[0] - l[0], c[1] - l[1]); let len = dx.hypot(dy);
                if len > 0.0015 { let n = ((len / 0.010).ceil() as usize).min(60); let w = 0.021; let mut got = 0.0;
                    for k in 1..=n { let f = k as f32 / n as f32; let (x, y) = (l[0] + dx * f, l[1] + dy * f);
                        self.erase.push(Dab { x, y, rx: w, ry: w });
                        self.drops.retain(|d| { let hit = (d.x - x).hypot(d.y - y) < w + d.r * 0.4; if hit { got += d.r * d.r; } !hit }); }
                    if got > 0.00004 && self.drops.len() < MAX { let r = f32::sqrt(got).min(0.015);
                        self.drops.push(Drop { x: c[0], y: c[1] + w + r, r, v: 0.05, hold: 0.0, trail: 0.0, stretch: 1.0 }); } }
            }
        }
        self.last = cursor;
        // slide: a drop holds until heavy enough, then runs in short slips
        let mut i = 0;
        while i < self.drops.len() {
            let (a, b, c) = (self.rnd(), self.rnd(), self.rnd());
            let d = &mut self.drops[i];
            d.hold -= dt;
            let heavy = (d.r - 0.0115).max(0.0);
            let target = if d.hold > 0.0 { 0.0 } else { heavy * 46.0 + if d.r > 0.0135 { 0.05 } else { 0.0 } };
            d.v += (target - d.v) * (1.0 - (-dt * 5.0).exp());
            if d.hold <= 0.0 && a < dt * 0.7 { d.hold = 0.15 + b * 0.9; }
            let dy = d.v * dt; d.y += dy; d.x += (c - 0.5) * dy * 0.42;
            d.stretch += ((1.0 + d.v * 2.6).min(1.9) - d.stretch) * 0.2;
            let mut bead = None;
            if dy > 0.0 { self.erase.push(Dab { x: d.x, y: d.y - d.r * 0.4, rx: d.r * 1.02, ry: d.r * 1.25 + dy });
                d.trail += dy; if d.trail > 0.018 + b * 0.03 { d.trail = 0.0; let r = d.r * (0.16 + 0.16 * a); d.r = (d.r * d.r - r * r * 0.9).max(1e-6).sqrt(); bead = Some(Dab { x: d.x + (c - 0.5) * d.r * 0.5, y: d.y - d.r * 2.2, rx: r, ry: r * 1.25 }); } }
            if rain <= 0.02 { d.r -= dt * 0.00012; } else { d.r += dt * rain * 0.00012; }
            let gone = d.y - d.r > 1.05 || d.r < 0.0018;
            if let Some(b) = bead { self.tiny.push(b); }
            if gone { self.drops.swap_remove(i); } else { i += 1; }
        }
        // touching drops become one
        let mut i = 0;
        while i < self.drops.len() { let mut j = i + 1;
            while j < self.drops.len() { let (a, b) = (self.drops[i], self.drops[j]);
                let (dx, dy, s) = (a.x - b.x, a.y - b.y, (a.r + b.r) * 0.82);
                if dx * dx + dy * dy < s * s { let (big, small) = if a.r >= b.r { (a, b) } else { (b, a) };
                    let mut m = big; m.r = (big.r * big.r + small.r * small.r).sqrt().min(0.024); m.hold = 0.0; m.y = m.y.max(small.y.min(m.y + m.r));
                    self.drops[i] = m; self.drops.swap_remove(j); } else { j += 1; } }
            i += 1; }
        for d in &self.drops { self.big.push(Dab { x: d.x, y: d.y, rx: d.r / d.stretch.sqrt(), ry: d.r * d.stretch.sqrt() }); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn rain_fills_then_dries_and_the_cursor_wipes() {
        let mut g = Glass::new(); for _ in 0..900 { g.step(1.0 / 30.0, 1.0, 1.6, None); } let n = g.big.len(); assert!(n > 40 && n <= MAX, "{n}");
        assert!(g.big.iter().all(|d| d.rx.is_finite() && d.ry > 0.0));
        for k in 0..200 { let y = 0.02 + 0.02 * (k / 4) as f32; let x = if k % 4 < 2 { 0.0 } else { 1.6 }; g.step(1.0 / 30.0, 0.0, 1.6, Some([x, y])); } assert!(g.big.len() < n / 2);
        for _ in 0..1500 { g.step(1.0 / 30.0, 0.0, 1.6, None); } assert!(!g.active() && g.big.is_empty());
    }
}
