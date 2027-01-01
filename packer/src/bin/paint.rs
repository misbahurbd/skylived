//! Builds a landscape in 3D and paints it as wallpaper textures, with exact sky, water and distance maps.
//!   paint out-folder [width] [seed]     then pack the folder: see tools/paint.sh
//! World: x right, y up, z away from the viewer, in metres. The lake is y = 0.
use std::f32::consts::{PI, TAU};
type C = [f32; 3];
const ASPECT: f32 = 1.75; const F: f32 = 1.68; const EYE: f32 = 6.0; const LEVEL: f32 = 0.42; const FAR: f32 = 1e9;

fn hash(x: i32, y: i32, s: u32) -> f32 { let mut h = (x as u32).wrapping_mul(0x9E3779B1) ^ (y as u32).wrapping_mul(0x85EBCA77) ^ s.wrapping_mul(0xC2B2AE3D); h ^= h >> 15; h = h.wrapping_mul(0x2C1B3C6D); h ^= h >> 12; h = h.wrapping_mul(0x297A2D39); h ^= h >> 15; (h >> 8) as f32 / 16777216.0 }
fn noise(x: f32, y: f32, s: u32) -> f32 { let (i, j) = (x.floor(), y.floor()); let (u, v) = (x - i, y - j); let q = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0); let (a, b) = (q(u), q(v)); let (i, j) = (i as i32, j as i32);
    let g = |di: i32, dj: i32| { let t = hash(i + di, j + dj, s) * TAU; t.cos() * (u - di as f32) + t.sin() * (v - dj as f32) }; let (t0, t1) = (g(0, 0) + (g(1, 0) - g(0, 0)) * a, g(0, 1) + (g(1, 1) - g(0, 1)) * a); (t0 + (t1 - t0) * b) * 1.5 }
fn fbm(mut x: f32, mut y: f32, n: u32, s: u32) -> f32 { let (mut a, mut t) = (0.5, 0.0); for i in 0..n { t += a * noise(x, y, s + i); (x, y) = (1.62 * x - 1.21 * y, 1.21 * x + 1.62 * y); a *= 0.5; } t }
fn ridge(mut x: f32, mut y: f32, n: u32, s: u32) -> f32 { let (mut a, mut t, mut w) = (0.5, 0.0, 1.0f32); for i in 0..n { let mut r = 1.0 - noise(x, y, s + i).abs() * 1.25; r *= r; t += a * r * w; w = (r * 1.5).clamp(0.0, 1.0); (x, y) = (1.62 * x - 1.21 * y, 1.21 * x + 1.62 * y); a *= 0.48; } t }
fn ss(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
fn mix(a: C, b: C, t: f32) -> C { std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t) }
fn mul(a: C, k: f32) -> C { a.map(|x| x * k) }
struct Rng(u32);
impl Rng { fn n(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 17; self.0 ^= self.0 << 5; (self.0 >> 8) as f32 / 16777216.0 } fn r(&mut self, a: f32, b: f32) -> f32 { a + (b - a) * self.n() } }

/// Height of the land. Below zero is lake bed.
fn land(x: f32, z: f32, s: u32) -> f32 {
    let q = x / z.max(20.0);
    let near = 27.0 + 5.0 * noise(x * 0.06, 0.0, s + 1) + 7.0 * ss(0.12, 0.55, q.abs()); let far = 390.0 + 120.0 * noise(x * 0.004, 3.0, s + 2) - 90.0 * ss(0.25, 0.6, q.abs());
    let bank = (near - z) * 0.12; let shore = (z - far) * 0.06; let mut h = bank.min(1.7).max(shore.min(6.0)).max(-3.0);
    // a wooded spit on the right carries the cabin
    let e = ((x - 62.0) / 46.0).powi(2) + ((z - 150.0) / 26.0).powi(2); h = h.max((1.0 - e) * 3.2 + 0.7 * noise(x * 0.05, z * 0.05, s + 3));
    if h > -1.0 { h += 0.35 * fbm(x * 0.16, z * 0.16, 4, s + 4); }
    if z > 330.0 { let hill = ss(380.0, 1900.0, z) * (95.0 + 260.0 * fbm(x * 0.0016, z * 0.0016, 6, s + 5) + 300.0 * ss(0.10, 0.50, (q + 0.03).abs())); h += hill.max(0.0); }
    if z > 3600.0 { let (wx, wz) = (x + 500.0 * noise(x * 0.0004, z * 0.0004, s + 6), z); let r = ridge(wx * 0.00030, wz * 0.00030, 10, s + 7); let env = ss(3600.0, 8200.0, z); let hero = 700.0 * (-((x + 1150.0) / 1500.0).powi(2) - ((z - 9300.0) / 1500.0).powi(2)).exp(); h += env * (r * 2050.0 - 560.0 + hero + 500.0 * ss(0.2, 0.55, q.abs())); }
    h
}
/// Colour, snow catch and leaves for a piece of ground. `up` is how flat it lies.
fn ground(x: f32, z: f32, h: f32, up: f32, lean: f32, s: u32) -> (C, f32, f32) {
    let n = fbm(x * 0.05, z * 0.05, 4, s + 20);
    if z > 3600.0 && h > 330.0 {
        let big = fbm(x * 0.003, h * 0.008, 5, s + 21); let strata = 0.5 + 0.5 * (h * 0.05 + 6.0 * big).sin(); let rock = mix([0.075, 0.074, 0.082], [0.125, 0.112, 0.102], (0.5 + big + 0.2 * strata).clamp(0.0, 1.0));
        let snow = ss(0.50, 0.68, up + 0.22 * big + 0.22 * ss(700.0, 1700.0, h) - 0.06) * ss(420.0, 820.0, h + 260.0 * big); let woods = 1.0 - ss(380.0, 640.0, h + 300.0 * big);
        let c = mix(mix(rock, [0.36, 0.385, 0.42], snow), mul([0.030, 0.048, 0.034], 0.8 + 0.7 * n), woods); return (mul(c, (0.62 + 0.42 * up) * (1.0 + 0.30 * lean)), 0.32 + 0.35 * up, 0.0);
    }
    if h < 0.55 { let c = mix([0.075, 0.066, 0.052], [0.13, 0.122, 0.108], (0.5 + n * 1.3).clamp(0.0, 1.0)); return (mul(c, 0.55 + 0.45 * ss(-0.1, 0.5, h)), 0.45, 0.0); }
    let c = mix([0.046, 0.072, 0.020], [0.120, 0.128, 0.040], (0.45 + n * 1.1).clamp(0.0, 1.0)); let c = mix(c, [0.024, 0.040, 0.018], ss(60.0, 700.0, z) * 0.75); (mul(c, 0.7 + 0.35 * up), 0.42 + 0.2 * up, 0.10)
}

struct Canvas { w: usize, h: usize, c: Vec<C>, z: Vec<f32>, a: Vec<[u8; 4]> } // a: facing, snow catch, leaves, lamp
fn aux(nx: f32, snow: f32, leaf: f32, lamp: f32) -> [u8; 4] { [nx * 0.5 + 0.5, snow, leaf, lamp].map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8) }
impl Canvas {
    fn put(&mut self, x: i32, y: i32, z: f32, c: C, a: [u8; 4]) { if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 { return; } let i = y as usize * self.w + x as usize; if z <= self.z[i] { self.z[i] = z; self.c[i] = c; self.a[i] = a; } }
    /// Screen place of a point, in pixels.
    fn at(&self, p: C) -> (f32, f32) { let k = F / p[2] * self.h as f32; (self.w as f32 * 0.5 + p[0] * k, self.h as f32 * (1.0 - LEVEL) - (p[1] - EYE) * k) }
    fn px(&self, z: f32) -> f32 { F / z * self.h as f32 }
    fn stroke(&mut self, p: (f32, f32), q: (f32, f32), w0: f32, w1: f32, z: f32, c: C, a: [u8; 4]) {
        let (dx, dy) = (q.0 - p.0, q.1 - p.1); let l = dx.hypot(dy).max(0.01); let n = (l / 0.7).ceil() as i32;
        for i in 0..=n { let t = i as f32 / n as f32; let (x, y, r) = (p.0 + dx * t, p.1 + dy * t, (w0 + (w1 - w0) * t) * 0.5); if r <= 0.75 { self.put(x as i32, y as i32, z, c, a); continue; }
            let k = r.ceil() as i32; for j in -k..=k { for m in -k..=k { if ((j * j + m * m) as f32) <= r * r { self.put(x as i32 + m, y as i32 + j, z, c, a); } } } }
    }
    /// A flat four-cornered piece. `f` gives colour and lamp from the place on it.
    fn quad(&mut self, p: [C; 4], nx: f32, snow: f32, f: impl Fn(f32, f32) -> (C, f32)) {
        for t in [[0, 1, 2], [0, 2, 3]] { let uv = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]; let s = t.map(|i| self.at(p[i])); let area = (s[1].0 - s[0].0) * (s[2].1 - s[0].1) - (s[2].0 - s[0].0) * (s[1].1 - s[0].1); if area.abs() < 1e-3 { continue; }
            let (x0, x1) = (s.iter().map(|v| v.0).fold(f32::MAX, f32::min).max(0.0) as i32, s.iter().map(|v| v.0).fold(f32::MIN, f32::max).min(self.w as f32) as i32); let (y0, y1) = (s.iter().map(|v| v.1).fold(f32::MAX, f32::min).max(0.0) as i32, s.iter().map(|v| v.1).fold(f32::MIN, f32::max).min(self.h as f32) as i32);
            for y in y0..=y1 { for x in x0..=x1 { let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5); let b1 = ((fx - s[0].0) * (s[2].1 - s[0].1) - (s[2].0 - s[0].0) * (fy - s[0].1)) / area; let b2 = ((s[1].0 - s[0].0) * (fy - s[0].1) - (fx - s[0].0) * (s[1].1 - s[0].1)) / area; let b0 = 1.0 - b1 - b2; if b0 < 0.0 || b1 < 0.0 || b2 < 0.0 { continue; }
                let w = [b0 / p[t[0]][2], b1 / p[t[1]][2], b2 / p[t[2]][2]]; let k = 1.0 / (w[0] + w[1] + w[2]); let (u, v) = (0..3).fold((0.0, 0.0), |a, i| (a.0 + w[i] * k * uv[t[i]].0, a.1 + w[i] * k * uv[t[i]].1)); let (c, lamp) = f(u, v); self.put(x, y, k, c, aux(nx, snow, 0.0, lamp)); } } }
    }
    /// A distant conifer, drawn row by row.
    fn far_tree(&mut self, p: C, tall: f32, fat: f32, tone: C, seed: u32) {
        let (cx, by) = self.at(p); let hp = tall * self.px(p[2]); if hp < 2.0 { return; } let hw = hp * fat; let tiers = 9.0 + 5.0 * hash(seed as i32, 1, 9); let n = hp as i32;
        for j in 0..n { let v = j as f32 / hp; let t = (v * tiers).fract(); let k = (v * tiers) as i32; let y = by - hp + j as f32; if v > 0.94 { self.put(cx as i32, y as i32, p[2], [0.03, 0.024, 0.018], aux(0.0, 0.2, 0.0, 0.0)); continue; }
            let side = |s: i32| hw * v.powf(0.85) * (0.52 + 0.48 * t) * (0.72 + 0.5 * hash(k * 2 + s, seed as i32, 5)) + 0.6; let (l, r) = (side(0), side(1));
            for x in (cx - l) as i32..=(cx + r) as i32 { let u = (x as f32 - cx) / if (x as f32) < cx { l } else { r }; if u.abs() > 0.7 && hash(x, j, seed) < 0.35 { continue; }
                let g = 0.45 + 0.55 * t * (0.6 + 0.4 * u.abs()) + 0.40 * (hash(x / 2, j / 2, seed) - 0.5); self.put(x, y as i32, p[2], mul(tone, g.max(0.2)), aux(u * 0.8, 0.30 + 0.32 * t, 0.12, 0.0)); } }
    }
    /// A near conifer: trunk, whorls of drooping branches, twigs and needles.
    fn near_tree(&mut self, p: C, tall: f32, r: &mut Rng) {
        let k = self.px(p[2]); let bark = [0.060, 0.045, 0.034]; let top = [p[0] + r.r(-0.3, 0.3), p[1] + tall, p[2]]; let (a, b) = (self.at(p), self.at(top)); self.stroke(a, b, 0.52 * k, 0.03 * k, p[2] + 0.05, mul(bark, 0.40), aux(0.1, 0.2, 0.0, 0.0));
        for i in 0..260 { let t = r.n() * 0.9; let w = 0.25 * k * (1.0 - t); let x = a.0 + (b.0 - a.0) * t + r.r(-w, w); let y = a.1 + (b.1 - a.1) * t; let c = mul(bark, r.r(0.5, 1.8) * (0.32 + 0.68 * ss(0.16, 0.04, t))); self.stroke((x, y), (x + r.r(-1.0, 1.0), y + r.r(0.1, 0.45) * k), 1.5, 1.0, p[2] + 0.04, c, aux((i % 3) as f32 * 0.3 - 0.3, 0.2, 0.0, 0.0)); }
        let count = (tall * 46.0) as i32; let own = r.0 as i32 & 0xffff;
        for i in 0..count { let t = 0.05 + 0.94 * (i as f32 + r.n()) / count as f32; let y = p[1] + tall * t; let x = p[0] + (top[0] - p[0]) * t; let reach = tall * 0.215 * (1.0 - t).powf(0.80) * (0.86 + 0.42 * noise(t * tall * 1.1, own as f32 * 0.37, 61)) + 0.05; let sparse = ss(0.03, 0.20, t);
            { if r.n() > 0.35 + 0.65 * sparse { continue; } let az = r.n() * TAU; let len = reach * r.r(0.50, 1.15); let droop = r.r(0.16, 0.42) * (1.2 - t); let z = p[2] - az.sin() * len * 0.8;
                let point = |s: f32| [x + az.cos() * len * s, y - droop * len * s * (1.55 - 0.75 * s), p[2] - az.sin() * len * s]; let light = 0.62 + 0.38 * az.sin(); let n = (len * 13.0) as i32 + 4;
                let (p0, p1, p2) = (self.at(point(0.0)), self.at(point(0.5)), self.at(point(1.0))); self.stroke(p0, p1, 0.05 * k, 0.03 * k, z, mul(bark, 0.7), aux(az.cos(), 0.3, 0.3, 0.0)); self.stroke(p1, p2, 0.03 * k, 1.0, z, mul(bark, 0.7), aux(az.cos(), 0.3, 0.5, 0.0));
                for j in 0..n { let s = (j as f32 + r.n()) / n as f32; if s < 0.10 { continue; } let q = self.at(point(s)); let side = if j % 2 == 0 { 1.0 } else { -1.0 }; let l = (0.17 + 0.33 * (1.0 - s)) * len.min(2.6) * 0.42 * k * r.r(0.7, 1.2); let dir = az.cos() * 0.75 + side * 0.45 * az.sin().abs().max(0.35); let e = (q.0 + l * dir, q.1 + l * r.r(0.12, 0.52));
                    let m = (l / 3.2) as i32 + 3; for g in 0..m { let u = g as f32 / m as f32; let c = (q.0 + (e.0 - q.0) * u, q.1 + (e.1 - q.1) * u); let nl = 0.075 * k * r.r(0.6, 1.2); let sd = if g % 2 == 0 { 1.0 } else { -1.0 }; let tip = ss(0.35, 1.0, s) * 0.6 + 0.4 * u; let col = mul(mix([0.014, 0.030, 0.013], [0.050, 0.092, 0.030], (tip * light).clamp(0.0, 1.0)), r.r(0.65, 1.3));
                        self.stroke(c, (c.0 + nl * (0.7 * dir.signum() + 0.3 * sd), c.1 + nl * (0.45 + 0.55 * sd)), 1.6, 1.0, z - 0.02 * s, col, aux(az.cos() * 0.8, 0.34 + 0.30 * tip, 0.35 + 0.6 * s, 0.0)); } } } }
    }
    fn stone(&mut self, p: C, rx: f32, ry: f32, seed: u32) {
        let (cx, cy) = self.at(p); let k = self.px(p[2]); let (a, b) = (rx * k, ry * k); let base = 0.085 + 0.07 * hash(seed as i32, 7, 3);
        for y in (cy - b * 1.2) as i32..(cy + b * 0.35) as i32 { for x in (cx - a * 1.2) as i32..(cx + a * 1.2) as i32 { let (u, v) = ((x as f32 - cx) / a, (cy - y as f32) / b); let e = u * u + v * v; let edge = 1.0 + 0.32 * fbm(u * 1.3 + seed as f32, v * 1.3, 3, seed); if e > edge * edge { continue; }
            let n = fbm(u * 5.0 + seed as f32, v * 7.0, 5, seed + 3); let up = (v + 0.3).clamp(0.0, 1.0); let moss = ss(0.15, 0.55, up - 0.5 + n + 0.15 * u); let c = mix(mul([1.0, 0.96, 0.90], base * (0.55 + 0.65 * up + 0.9 * n)), mul([0.052, 0.080, 0.022], 1.0 + n), moss * 0.7); self.put(x, y, p[2] - 0.01, c, aux(u * 0.9 + n * 0.5, 0.35 + 0.4 * up, 0.0, 0.0)); } }
    }
}

fn terrain(cv: &mut Canvas, s: u32) {
    let (w, h) = (cv.w, cv.h); let threads = std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(1).max(1)); let next = std::sync::atomic::AtomicUsize::new(0); let done = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|sc| for _ in 0..threads { sc.spawn(|| loop { let x0 = next.fetch_add(64, std::sync::atomic::Ordering::Relaxed); if x0 >= w { break; } let mut col = vec![];
        for x in x0..(x0 + 64).min(w) { let q = (x as f32 + 0.5 - w as f32 * 0.5) / (F * h as f32); let mut z = 12.0f32; let mut top = h as i32; let mut out: Vec<(i32, i32, f32, C, [u8; 4])> = vec![];
            while z < 14500.0 && top > 0 { let wx = q * z; let y = land(wx, z, s); let e = y.max(0.0); let sy = (h as f32 * (1.0 - LEVEL) - (e - EYE) * F / z * h as f32) as i32;
                if sy < top { if y > 0.0 { let d = (z * 0.0022).max(0.05); let (gx, gz) = ((land(wx + d, z, s) - y) / d, (land(wx, z + d, s) - y) / d); let l = (gx * gx + gz * gz + 1.0).sqrt(); let up = 1.0 / l; let (c, sn, lf) = ground(wx, z, y, up, -gx / l, s); out.push((sy.max(0), top, z, c, aux(-gx / l * 1.3, sn, lf, 0.0))); } else { out.push((sy.max(0), top, -z, [0.0; 3], [128, 0, 0, 0])); } top = sy; }
                z += z * if z < 3000.0 { 0.0024 } else { 0.0011 }; }
            col.push((x, out)); }
        done.lock().unwrap().extend(col); }); });
    for (x, v) in done.into_inner().unwrap() { for (a, b, z, c, m) in v { for y in a..b { let i = y as usize * w + x; if z > 0.0 { cv.z[i] = z; cv.c[i] = c; cv.a[i] = m; } } } }
}
fn cabin(cv: &mut Canvas, s: u32) {
    // turned a little, so two walls show
    let (cx, cz, a) = (47.0, 140.0, 0.42f32); let g = land(cx, cz, s).max(0.6) + 0.25; let at = |x: f32, y: f32, z: f32| [cx + x * a.cos() - z * a.sin(), g + y, cz + x * a.sin() + z * a.cos()]; let (w, d, hh, top) = (5.2, 3.6, 3.1, 6.3);
    let logs = |v: f32, u: f32| { let t = (v * 11.0).fract(); let n = noise(u * 5.0, (v * 11.0).floor() * 7.3, 77); mul([0.098, 0.063, 0.040], (0.35 + 1.0 * (t * PI).sin()) * (0.9 + 0.5 * n)) };
    let pane = |u: f32, v: f32, x: f32, y: f32, w: f32, h: f32| { let (a, b) = ((u - x) / w, (v - y) / h); if a.abs() > 1.0 || b.abs() > 1.0 { None } else if a.abs() > 0.84 || b.abs() > 0.86 || a.abs() < 0.07 || b.abs() < 0.06 { Some(([0.16, 0.14, 0.11], 0.0)) } else { Some(([0.10, 0.10, 0.095], 1.0)) } };
    cv.quad([at(-w, 0.0, -d), at(w, 0.0, -d), at(w, hh, -d), at(-w, hh, -d)], 0.25, 0.2, |u, v| { if (u - 0.5).abs() < 0.085 && v < 0.72 { return if (u - 0.5).abs() > 0.072 || v > 0.69 { ([0.16, 0.14, 0.11], 0.0) } else { (mul([0.10, 0.045, 0.022], 0.8 + 0.4 * ((u * 70.0).fract() - 0.5)), 0.0) }; } pane(u, v, 0.22, 0.55, 0.095, 0.20).or(pane(u, v, 0.78, 0.55, 0.095, 0.20)).unwrap_or((logs(v, u), 0.0)) });
    cv.quad([at(-w, 0.0, d), at(-w, 0.0, -d), at(-w, hh, -d), at(-w, hh, d)], -0.8, 0.2, |u, v| pane(u, v, 0.5, 0.55, 0.14, 0.20).unwrap_or((logs(v, u), 0.0)));
    cv.quad([at(-w, hh, d), at(-w, hh, -d), at(-w, top, 0.0), at(-w, top, 0.0)], -0.8, 0.2, |u, v| (logs(v, u), 0.0));
    let o = 0.75; let tin = |u: f32, v: f32| { let n = noise(u * 60.0, v * 9.0, 78); let r = (v * 15.0).fract(); (mul([0.070, 0.066, 0.064], (0.6 + 0.6 * r) * (0.9 + 0.6 * n)), 0.0) }; let low = hh - o * (top - hh) / d;
    cv.quad([at(-w - o, low, -d - o), at(w + o, low, -d - o), at(w + o, top + 0.1, 0.0), at(-w - o, top + 0.1, 0.0)], 0.2, 0.78, tin); cv.quad([at(-w - o, low, d + o), at(w + o, low, d + o), at(w + o, top + 0.1, 0.0), at(-w - o, top + 0.1, 0.0)], -0.2, 0.75, tin);
    for (x0, x1) in [(1.9, 2.8)] { let b = |u: f32, v: f32| (mul([0.12, 0.105, 0.09], 0.7 + 0.5 * hash((u * 5.0 + (v * 9.0).floor() * 0.5) as i32, (v * 9.0) as i32, 4)), 0.0); cv.quad([at(x0, 4.6, -0.9), at(x1, 4.6, -0.9), at(x1, 7.5, -0.9), at(x0, 7.5, -0.9)], 0.2, 0.3, b); cv.quad([at(x0, 4.6, 0.1), at(x0, 4.6, -0.9), at(x0, 7.5, -0.9), at(x0, 7.5, 0.1)], -0.8, 0.3, b); }
    // a jetty from the shore toward us, with a lamp at its end
    let j = |x: f32, y: f32, z: f32| [30.0 + x + (z - 128.0) * -0.10, y, z]; let wood = |u: f32, v: f32| { let k = (v * 34.0).floor(); (mul([0.125, 0.108, 0.088], (0.65 + 0.6 * hash(k as i32, 3, 8)) * if (v * 34.0).fract() < 0.10 { 0.35 } else { 1.0 } * (0.92 + 0.3 * noise(u * 9.0, k, 6))), 0.0) };
    cv.quad([j(-1.3, 0.85, 98.0), j(1.3, 0.85, 98.0), j(1.3, 0.95, 137.0), j(-1.3, 0.95, 137.0)], 0.0, 0.8, wood); cv.quad([j(-1.3, 0.55, 98.0), j(1.3, 0.55, 98.0), j(1.3, 0.85, 98.0), j(-1.3, 0.85, 98.0)], 0.0, 0.2, |_, _| ([0.05, 0.042, 0.034], 0.0)); cv.quad([j(-1.3, 0.55, 137.0), j(-1.3, 0.55, 98.0), j(-1.3, 0.85, 98.0), j(-1.3, 0.85, 137.0)], -0.8, 0.2, |_, _| ([0.045, 0.038, 0.03], 0.0));
    let k = cv.px(98.0); for i in 0..6 { let z = 98.3 + i as f32 * 7.0; for x in [-1.25, 1.25] { let (a, b) = (cv.at(j(x, 0.0, z)), cv.at(j(x, 1.25, z))); cv.stroke(a, b, 0.20 * k, 0.20 * k, z - 0.1, [0.05, 0.04, 0.03], aux(0.0, 0.5, 0.0, 0.0)); } }
    let (a, b) = (cv.at(j(1.25, 1.0, 98.2)), cv.at(j(1.25, 3.3, 98.2))); cv.stroke(a, b, 0.10 * k, 0.09 * k, 98.0, [0.04, 0.035, 0.03], aux(0.0, 0.3, 0.0, 0.0)); cv.stroke(b, (b.0, b.1 + 0.32 * k), 0.30 * k, 0.30 * k, 97.9, [0.14, 0.12, 0.09], aux(0.0, 0.3, 0.0, 1.0));
}

fn main() {
    let a: Vec<String> = std::env::args().collect(); let dir = a.get(1).expect("paint out-folder [width] [seed]"); let ow: usize = a.get(2).map_or(3360, |x| x.parse().unwrap()); let s: u32 = a.get(3).map_or(7, |x| x.parse().unwrap()); let oh = (ow as f32 / ASPECT) as usize & !7; assert!(ow % 8 == 0);
    std::fs::create_dir_all(dir).unwrap(); let (w, h) = (ow * 2, oh * 2); let mut cv = Canvas { w, h, c: vec![[0.0; 3]; w * h], z: vec![FAR; w * h], a: vec![[128, 0, 0, 0]; w * h] }; let mut r = Rng(s.wrapping_mul(7919) | 1);
    terrain(&mut cv, s); println!("land");
    // forests on the far shore, the hills and the spit
    let mut count = 0; let mut z = 118.0f32; while z < 3300.0 { let step = if z < 260.0 { 4.2 } else if z < 1000.0 { 7.5 } else { 12.5 }; let half = z * 0.56; let mut x = -half; while x < half { let (px, pz) = (x + r.r(-0.5, 0.5) * step, z + r.r(-0.5, 0.5) * step); x += step; let g = land(px, pz, s); let woods = fbm(px * 0.007, pz * 0.007, 3, s + 40) + 0.24 + 0.2 * ss(500.0, 1100.0, pz);
            if g < 0.9 || r.n() > ss(-0.02, 0.16, woods) * 0.93 { continue; } if ((px - 45.0) / 12.5).powi(2) + ((pz - 134.0) / 13.0).powi(2) < 1.0 || (pz < 137.0 && px < 50.0 && px > 20.0) { continue; }
            let tall = r.r(9.0, 21.0) * if pz < 260.0 { 0.72 } else { 1.0 }; let tone = mix([0.028, 0.052, 0.026], [0.058, 0.082, 0.030], r.n() * 0.8 + 0.5 * fbm(px * 0.01, pz * 0.01, 2, s + 41)); let sd = r.0; if pz < 260.0 { cv.near_tree([px, g - 0.2, pz], tall, &mut r); } else { cv.far_tree([px, g - 0.3, pz], tall, r.r(0.13, 0.19), tone, sd); } count += 1; } z += step; }
    println!("{count} trees"); cabin(&mut cv, s);
    // the lake mirrors the scene as it is before the near bank is drawn, so nothing close leaves a hole in it
    let (mc, mz, ma) = (cv.c.clone(), cv.z.clone(), cv.a.clone());
    for i in 0..150 { let x = r.r(-24.0, 24.0); let z = r.r(21.0, 40.0); let g = land(x, z, s); if g > -0.25 && g < 0.7 { let k = r.n().powi(3); cv.stone([x, g.max(-0.05), z], 0.16 + 1.0 * k, 0.12 + 0.62 * k, s + 100 + i); } }
    for _ in 0..90000 { let x = r.r(-21.0, 21.0); let z = r.r(17.0, 36.0); let g = land(x, z, s); let n = fbm(x * 0.35, z * 0.35, 3, s + 50); if g < 0.42 || r.n() > 0.55 + 1.5 * n { continue; } let l = r.r(0.12, 0.42) * (1.0 + n); let p = cv.at([x, g - 0.03, z]); let k = cv.px(z); let lean = r.r(-0.4, 0.4); let c = mul(mix([0.040, 0.066, 0.016], [0.150, 0.150, 0.050], r.n() * 0.8 + n * 0.5), r.r(0.7, 1.2)); let m = aux(lean, 0.55, 0.55, 0.0); let q = (p.0 + lean * l * k * 0.5, p.1 - l * k * 0.65); cv.stroke(p, q, 0.022 * k, 0.018 * k, z, mul(c, 0.7), m); cv.stroke(q, (q.0 + lean * l * k * 0.6, q.1 - l * k * 0.35), 0.018 * k, 1.0, z, c, m); }
    for (x, z, t) in [(-13.4, 27.5, 19.0), (-17.2, 33.0, 23.0), (-10.9, 34.0, 13.5), (14.9, 27.0, 21.0), (19.0, 34.0, 18.0)] { let mut k = 1.0; while k > 0.6 && land(x * k, z * k, s) < 0.35 { k -= 0.01; } let g = land(x * k, z * k, s); cv.near_tree([x * k, g - 0.15, z * k], t * k, &mut r); }
    println!("trees, cabin, shore");
    // the lake: what it mirrors, and how much of it is open sky
    let mut out = vec![0u8; ow * oh * 3]; let mut map = vec![0u8; ow * oh * 4]; let mut rel = vec![0u8; ow / 2 * (oh / 2) * 4]; let enc = |x: f32| ((if x <= 0.0031308 { x * 12.92 } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 }).clamp(0.0, 1.0) * 255.0 + 0.5) as u8; let line = h as f32 * (1.0 - LEVEL);
    let mut hold = vec![[0.05f32, 0.07, 0.05]; ow]; let mut relsum = vec![[0f32; 4]; ow / 2 * (oh / 2)]; let (mut wl, mut hz) = (0f32, 0usize);
    for y in (0..oh).rev() { for x in 0..ow { let (mut c, mut nc, mut sky, mut wat, mut dep, mut mir, mut m) = ([0f32; 3], 0f32, 0f32, 0f32, 0f32, 0f32, [0f32; 4]);
        for k in 0..4 { let (sx, sy) = (x * 2 + k % 2, y * 2 + k / 2); let i = sy * w + sx;
            if cv.z[i] < FAR { c = std::array::from_fn(|q| c[q] + cv.c[i][q]); nc += 1.0; dep += (16.0 / cv.z[i]).min(1.0).sqrt(); for q in 0..4 { m[q] += cv.a[i][q] as f32 / 255.0; } }
            else if (sy as f32) > line + 1.0 { wat += 1.0; let z = EYE * F * h as f32 / (sy as f32 - line); let mut far = 420.0f32; let mut hit = None; for _ in 0..5 { let mut yy = 2.0 * line + 2.0 * EYE * F * h as f32 / far - sy as f32; let mut j = yy.clamp(0.0, h as f32 - 1.0) as usize * w + sx;
                    // still on the water, or on land in front of this spot: go up to the shore behind it
                    while yy > 0.0 && ((mz[j] >= FAR && yy > line) || mz[j] < z * 0.98) { yy -= 1.0; j = yy.max(0.0) as usize * w + sx; }
                    if yy < 0.0 || mz[j] >= FAR { hit = None; break; } far = mz[j]; hit = Some(j); }
                let deep = mix([0.012, 0.030, 0.030], [0.030, 0.045, 0.030], ss(60.0, 24.0, z)); let (cc, mm, lamp) = match hit { Some(j) => (mix(mul(mc[j], 0.62), deep, 0.15), 0.16, ma[j][3] as f32 / 255.0), None => (deep, 0.78, 0.0) }; c = std::array::from_fn(|q| c[q] + cc[q]); nc += 1.0; mir += mm; dep += (16.0 / z).min(1.0).sqrt(); m[0] += 0.5; m[3] += lamp * 0.5; }
            else { sky += 0.25; m[0] += 0.5; } }
        let i = y * ow + x; if nc > 0.0 { c = mul(c, 1.0 / nc); dep /= nc; hold[x] = c; } else { c = hold[x]; dep = 0.02; } let t = ow * y + x; for q in 0..3 { out[t * 3 + q] = enc(c[q]); }
        let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8; map[i * 4] = b(dep); map[i * 4 + 1] = b(sky); map[i * 4 + 2] = b(wat / 4.0); map[i * 4 + 3] = if wat > 2.0 { b(mir / wat) } else { 0 };
        if wat > 3.0 { wl = wl.max(1.0 - y as f32 / oh as f32); } if sky > 0.5 { hz = hz.max(y); } let j = (y / 2) * (ow / 2) + x / 2; if y / 2 < oh / 2 { for q in 0..4 { relsum[j][q] += m[q] / 16.0; } } } }
    for (j, v) in relsum.iter().enumerate() { let e = |x: f32| (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8; rel[j * 4..j * 4 + 4].copy_from_slice(&[e(v[0]), e(v[1]), e(v[2]), e(1.0 - v[3])]); }
    let p = std::path::Path::new(dir); let im = image::RgbImage::from_raw(ow as u32, oh as u32, out).unwrap(); im.save(p.join("alb.png")).unwrap(); image::RgbaImage::from_raw(ow as u32, oh as u32, map).unwrap().save(p.join("map.png")).unwrap(); image::RgbaImage::from_raw(ow as u32 / 2, oh as u32 / 2, rel).unwrap().save(p.join("rel.png")).unwrap();
    println!("waterline {:.4}  lowest sky {:.3}", wl, 1.0 - hz as f32 / oh as f32);
}
