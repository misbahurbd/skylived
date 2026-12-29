//! Compresses pictures into a wallpaper pack.
use intel_tex_2::bc7;
struct T { w: u32, h: u32, d: u32, mips: u32, kind: u32, data: Vec<u8> }
fn lin(x: u8) -> f32 { let c = x as f32 / 255.0; if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) } }
fn enc(x: f32) -> u8 { let c = if x <= 0.0031308 { x * 12.92 } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 }; (c * 255.0 + 0.5) as u8 }
fn bc7(path: &str, srgb: bool, alpha: bool) -> T {
    let im = image::open(path).unwrap().to_rgba8(); let (w0, h0) = im.dimensions(); assert!(w0 % 4 == 0 && h0 % 4 == 0, "{path} {w0}x{h0}");
    let (mut w, mut h, mut px) = (w0, h0, im.into_raw()); let mut out = vec![]; let mut mips = 0;
    loop {
        let (pw, ph) = (w.div_ceil(4) * 4, h.div_ceil(4) * 4); let mut p = vec![0u8; (pw * ph * 4) as usize];
        for y in 0..ph { for x in 0..pw { let s = ((y.min(h - 1) * w + x.min(w - 1)) * 4) as usize; let d = ((y * pw + x) * 4) as usize; p[d..d + 4].copy_from_slice(&px[s..s + 4]); } }
        let set = if alpha { bc7::alpha_basic_settings() } else { bc7::opaque_slow_settings() };
        out.extend(bc7::compress_blocks(&set, &intel_tex_2::RgbaSurface { data: &p, width: pw, height: ph, stride: pw * 4 })); mips += 1;
        if w == 1 && h == 1 { break; }
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1)); let mut n = vec![0u8; (nw * nh * 4) as usize];
        for y in 0..nh { for x in 0..nw { for c in 0..4 { let mut s = 0.0; for (a, b) in [(0, 0), (1, 0), (0, 1), (1, 1)] { let v = px[(((y * 2 + b).min(h - 1) * w + (x * 2 + a).min(w - 1)) * 4 + c) as usize]; s += if srgb && c < 3 { lin(v) } else { v as f32 / 255.0 }; }
            s /= 4.0; n[((y * nw + x) * 4 + c) as usize] = if srgb && c < 3 { enc(s) } else { (s * 255.0 + 0.5) as u8 }; } } }
        w = nw; h = nh; px = n;
    }
    T { w: w0, h: h0, d: 1, mips, kind: srgb as u32, data: out }
}
/// packer out.sky card.json file:kind...   kinds: srgb, map (keeps alpha), data, noise, thumb
fn main() {
    let a: Vec<String> = std::env::args().collect(); let card = std::fs::read(&a[2]).unwrap();
    let t: Vec<T> = a[3..].iter().map(|x| { let (f, k) = x.rsplit_once(':').unwrap(); match k { "srgb" => bc7(f, true, false), "map" => bc7(f, false, true), "data" => bc7(f, false, false),
        "noise" => T { w: 64, h: 64, d: 64, mips: 1, kind: 2, data: std::fs::read(f).unwrap() }, "thumb" => T { w: 0, h: 0, d: 1, mips: 1, kind: 100, data: std::fs::read(f).unwrap() }, _ => panic!("kind {k}") } }).collect();
    let mut b = b"SKY2".to_vec(); b.extend((card.len() as u32).to_le_bytes()); b.extend(&card); b.resize((b.len() + 15) & !15, 0); b.extend((t.len() as u32).to_le_bytes());
    let mut off = (b.len() + t.len() * 28 + 15) & !15; let start = off;
    for x in &t { for v in [x.w, x.h, x.d, x.mips, x.kind, off as u32, x.data.len() as u32] { b.extend(v.to_le_bytes()); } off += (x.data.len() + 15) & !15; }
    b.resize(start, 0); for x in &t { b.extend(&x.data); let n = (b.len() + 15) & !15; b.resize(n, 0); }
    std::fs::write(&a[1], &b).unwrap(); println!("{} {:.1} MB", a[1], b.len() as f32 / 1e6);
}
