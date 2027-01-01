//! A wallpaper pack: one `.sky` file with a small JSON card and textures ready for the GPU.
//!
//! "SKY2", card length, card, then (16-byte aligned) texture count, a table and the data.
//! Packs can come from anyone, so everything is checked before the GPU sees it.
pub struct Tex<'a> { pub w: u32, pub h: u32, pub d: u32, pub mips: u32, pub kind: u32, pub data: &'a [u8] }

/// What the engine must know about a scene. All positions are in scene units: x centred, y up, 1 = picture height.
#[derive(Clone, Copy, Debug)]
pub struct Facts {
    pub horizon: f32, pub waterline: f32, pub aspect: f32,
    /// which part of a too-tall picture to keep, 0 bottom to 1 top
    pub base: f32,
    /// the open sky where Sun, Moon and lightning may show: x from, x to, y from, y to
    pub open: [f32; 4],
    /// a clock face: x, y, half width, half height; zero when the scene has none
    pub clock: [f32; 4],
    /// up to three printed clock faces that only need hands: x, y, half width, half height, then lean and hand colour (0 dark, 1 pale)
    pub dials: [[f32; 4]; 6],
}
#[derive(Clone, Debug)]
pub struct Card { pub id: String, pub name: String, pub credit: String, pub facts: Facts,
    /// the systems this wallpaper is meant for, such as "linux" or "macos"; empty means all of them
    pub os: Vec<String> }
impl Card {
    pub fn fits(&self, os: &str) -> bool { self.os.is_empty() || self.os.iter().any(|o| o == os) }
    /// Says why a wallpaper can't be used here, if it can't.
    pub fn check(&self) -> Result<(), String> { if self.fits(std::env::consts::OS) { Ok(()) } else { Err(format!("{} is made for {} only.", self.name, self.os.iter().map(|o| match o.as_str() { "macos" => "macOS", "linux" => "Linux", "windows" => "Windows", x => x }).collect::<Vec<_>>().join(" and "))) } }
}
pub struct Pack<'a> { pub card: Card, pub tex: Vec<Tex<'a>>, pub thumb: Option<&'a [u8]> }

pub const BC7: u32 = 0;
pub const BC7_SRGB: u32 = 1;
pub const RG8_3D: u32 = 2;
pub const THUMB: u32 = 100;

fn bytes_needed(t: &Tex) -> Option<usize> {
    let mut n = 0usize; let (mut w, mut h) = (t.w, t.h);
    if t.kind == RG8_3D { return Some(t.w as usize * t.h as usize * t.d as usize * 2); }
    for _ in 0..t.mips { n = n.checked_add(w.div_ceil(4) as usize * h.div_ceil(4) as usize * 16)?; w = (w / 2).max(1); h = (h / 2).max(1); }
    Some(n)
}

impl<'a> Pack<'a> {
    pub fn read(b: &'a [u8]) -> Result<Pack<'a>, &'static str> {
        const BAD: &str = "This isn't a wallpaper file, or it is damaged.";
        if b.get(..4) != Some(b"SKY2") { return Err(if b.get(..4) == Some(b"SKY1") { "This wallpaper was made for an older version." } else { BAD }); }
        let u = |o: usize| -> Option<u32> { Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?)) };
        let n = u(4).ok_or(BAD)? as usize; let card = b.get(8..8usize.checked_add(n).ok_or(BAD)?).ok_or(BAD)?;
        let v: serde_json::Value = serde_json::from_slice(card).map_err(|_| BAD)?;
        let num = |k: &str, d: f32| v.get(k).and_then(|x| x.as_f64()).map_or(d, |x| x as f32);
        let four = |k: &str, d: [f32; 4]| -> [f32; 4] { v.get(k).and_then(|x| x.as_array()).filter(|a| a.len() == 4).map_or(d, |a| std::array::from_fn(|i| a[i].as_f64().unwrap_or(0.0) as f32)) };
        let text = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").chars().take(80).collect::<String>();
        let facts = Facts { horizon: num("horizon", 0.5), waterline: num("waterline", 0.0), aspect: num("aspect", 1.75).clamp(0.5, 4.0), base: num("base", 0.5).clamp(0.0, 1.0), open: four("open", [-0.4, 0.4, 0.75, 0.93]), clock: four("clock", [0.0; 4]),
            dials: { let mut d = [[0.0; 4]; 6]; if let Some(a) = v.get("dials").and_then(|x| x.as_array()) { for (i, x) in a.iter().take(3).enumerate() { if let Some(q) = x.as_array() { for (k, n) in q.iter().take(6).enumerate() { d[i * 2 + k / 4][k % 4] = (n.as_f64().unwrap_or(0.0) as f32).clamp(-4.0, 4.0); } } } } d } };
        let card = Card { id: text("id"), name: text("name"), credit: text("credit"), facts,
            os: v.get("os").and_then(|x| x.as_array()).map_or(vec![], |a| a.iter().take(8).map(|x| x.as_str().unwrap_or("").chars().take(20).collect::<String>().to_lowercase()).collect()) };
        if card.id.is_empty() || card.name.is_empty() { return Err(BAD); }
        let at = (8 + n + 15) & !15; let count = u(at).ok_or(BAD)? as usize; if count > 16 { return Err(BAD); }
        let (mut tex, mut thumb) = (vec![], None);
        for i in 0..count { let o = at + 4 + i * 28; let g = |k: usize| u(o + k * 4).ok_or(BAD);
            let (off, len) = (g(5)? as usize, g(6)? as usize); let data = b.get(off..off.checked_add(len).ok_or(BAD)?).ok_or(BAD)?;
            let t = Tex { w: g(0)?, h: g(1)?, d: g(2)?, mips: g(3)?, kind: g(4)?, data };
            if t.kind == THUMB { thumb = Some(data); continue; }
            let max_mips = 32 - t.w.max(t.h).max(1).leading_zeros();
            if t.kind > RG8_3D || t.w == 0 || t.h == 0 || t.w > 8192 || t.h > 8192 || t.d == 0 || t.d > 256 || t.mips == 0 || t.mips > max_mips || (t.kind != RG8_3D && (t.d != 1 || t.w % 4 != 0 || t.h % 4 != 0)) || bytes_needed(&t) != Some(data.len()) { return Err(BAD); }
            tex.push(t); }
        Ok(Pack { card, tex, thumb })
    }
    /// A scene needs its colour, its map and its relief, in that order.
    pub fn is_scene(&self) -> bool { self.tex.len() == 3 && self.tex[0].kind == BC7_SRGB && self.tex[1].kind == BC7 && self.tex[2].kind == BC7 }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(len: u32) -> Vec<u8> { with(len, br#"{"id":"t","name":"Test","clock":[0,0.5,0.04,0.04]}"#) }
    fn with(len: u32, card: &[u8]) -> Vec<u8> {
        let mut b = b"SKY2".to_vec(); b.extend((card.len() as u32).to_le_bytes()); b.extend(card); b.resize((b.len() + 15) & !15, 0);
        b.extend(1u32.to_le_bytes()); let off = b.len() as u32 + 28; for x in [4, 4, 1, 1, 0, off, len] { b.extend((x as u32).to_le_bytes()); } b.extend([0; 16]); b
    }
    #[test] fn reads_a_good_pack() { let b = sample(16); let p = Pack::read(&b).unwrap(); assert_eq!(p.card.name, "Test"); assert!(p.card.facts.clock[2] > 0.03 && p.tex.len() == 1 && !p.is_scene()); }
    #[test] fn a_card_can_name_its_systems() {
        let card = |c: &[u8]| { let b = with(16, c); Pack::read(&b).unwrap().card }; let any = card(br#"{"id":"t","name":"T"}"#); assert!(any.fits("linux") && any.fits("macos") && any.check().is_ok());
        let one = card(br#"{"id":"t","name":"T","os":["Linux"]}"#); assert!(one.fits("linux") && !one.fits("macos")); assert_eq!(one.check().is_ok(), cfg!(target_os = "linux"));
        let two = card(br#"{"id":"t","name":"T","os":["macos","plan9"]}"#); assert!(two.fits("macos") && !two.fits("linux"));
        // a list we can't read must not put the wallpaper everywhere
        assert!(!card(br#"{"id":"t","name":"T","os":[7]}"#).fits("linux"));
    }
    #[test] fn refuses_damage() {
        assert!(Pack::read(b"nope").is_err()); assert!(Pack::read(&sample(8)).is_err()); assert!(Pack::read(&sample(9999)).is_err());
        let b = sample(16); for cut in 0..b.len() { assert!(Pack::read(&b[..cut]).is_err()); }
    }
}
