//! Sun and Moon as seen from a place on Earth. Accurate to well under a degree,
//! which is far finer than anything visible on a wallpaper.
use std::f64::consts::PI;
const R: f64 = PI / 180.0;

#[derive(Clone, Copy, Debug)]
pub struct Body {
    pub alt: f64, // degrees above the horizon
    pub az: f64,  // degrees clockwise from north
}
#[derive(Clone, Copy, Debug)]
pub struct Sky {
    pub sun: Body,
    pub moon: Body,
    /// lit fraction of the disc, 0 new to 1 full
    pub illum: f64,
    /// true while the lit part grows
    pub waxing: bool,
    /// direction to the Sun from the Moon, in screen axes: right, up, toward the viewer
    pub moon_light: [f64; 3],
    /// how far the Moon's north pole leans from straight up, counter-clockwise radians
    pub moon_tilt: f64,
}

fn norm(a: f64) -> f64 { a.rem_euclid(360.0) }

fn equatorial(lon: f64, lat: f64, eps: f64) -> (f64, f64) {
    let (l, b, e) = (lon * R, lat * R, eps * R);
    let ra = (l.sin() * e.cos() - b.tan() * e.sin()).atan2(l.cos());
    let dec = (b.sin() * e.cos() + b.cos() * e.sin() * l.sin()).asin();
    (ra, dec)
}
fn horizontal(h: f64, dec: f64, lat: f64) -> Body {
    let alt = (lat.sin() * dec.sin() + lat.cos() * dec.cos() * h.cos()).asin();
    let az = h.sin().atan2(h.cos() * lat.sin() - dec.tan() * lat.cos());
    Body { alt: alt / R, az: norm(az / R + 180.0) }
}

/// `unix` seconds UTC; `lat`, `lon` degrees, east positive.
pub fn sky(unix: f64, lat: f64, lon: f64) -> Sky {
    let d = unix / 86400.0 + 2440587.5 - 2451545.0;
    let t = d / 36525.0;
    let eps = 23.4393 - 0.0130 * t;
    // Sun
    let ms = norm(357.5291 + 0.98560028 * d) * R;
    let ls = norm(280.4665 + 0.98564736 * d + 1.9146 * ms.sin() + 0.0200 * (2.0 * ms).sin());
    // Moon, principal terms (Meeus ch. 47, truncated)
    let lp = 218.3165 + 13.17639648 * d;
    let dd = norm(297.8502 + 12.19074912 * d) * R;
    let mm = norm(134.9634 + 13.06499295 * d) * R;
    let f = norm(93.2721 + 13.22935024 * d) * R;
    let lm = lp + 6.2888 * mm.sin() + 1.2740 * (2.0 * dd - mm).sin() + 0.6583 * (2.0 * dd).sin()
        + 0.2136 * (2.0 * mm).sin() - 0.1851 * ms.sin() - 0.1143 * (2.0 * f).sin()
        + 0.0588 * (2.0 * dd - 2.0 * mm).sin() + 0.0571 * (2.0 * dd - ms - mm).sin()
        + 0.0533 * (2.0 * dd + mm).sin() + 0.0458 * (2.0 * dd - ms).sin()
        - 0.0409 * (ms - mm).sin() - 0.0347 * dd.sin() - 0.0304 * (ms + mm).sin();
    let bm = 5.1281 * f.sin() + 0.2806 * (mm + f).sin() + 0.2777 * (mm - f).sin()
        + 0.1732 * (2.0 * dd - f).sin() + 0.0554 * (2.0 * dd - mm + f).sin()
        + 0.0463 * (2.0 * dd - mm - f).sin() + 0.0326 * (2.0 * dd + f).sin();
    let (ras, decs) = equatorial(ls, 0.0, eps);
    let (ram, decm) = equatorial(lm, bm, eps);
    let lst = norm(280.46061837 + 360.98564736629 * d + lon) * R;
    let phi = lat * R;
    let (hs, hm) = (lst - ras, lst - ram);
    let sun = horizontal(hs, decs, phi);
    let mut moon = horizontal(hm, decm, phi);
    moon.alt -= 0.95 * (moon.alt * R).cos(); // we stand on the surface, not at the centre
    // phase
    let cos_e = (decs.sin() * decm.sin() + decs.cos() * decm.cos() * (ras - ram).cos()).clamp(-1.0, 1.0);
    let elong = cos_e.acos();
    let i = PI - elong - 0.0026 * elong.sin();
    let illum = (1.0 + i.cos()) / 2.0;
    let waxing = norm(lm - ls) < 180.0;
    // which way the bright edge faces, measured from the zenith
    let chi = (decs.cos() * (ras - ram).sin())
        .atan2(decs.sin() * decm.cos() - decs.cos() * decm.sin() * (ras - ram).cos());
    let q = hm.sin().atan2(phi.tan() * decm.cos() - decm.sin() * hm.cos());
    let a = chi - q;
    Sky {
        sun, moon, illum, waxing,
        moon_light: [-a.sin() * i.sin(), a.cos() * i.sin(), i.cos()],
        moon_tilt: -q,
    }
}

/// Finds a moment near `unix` for the preview times, such as "sunset".
pub fn moment(kind: &str, unix: f64, lat: f64, lon: f64) -> f64 {
    let noon = {
        // local solar noon of the current solar day
        let solar = unix + lon * 240.0;
        unix - solar.rem_euclid(86400.0) + 43200.0
    };
    let find = |from: f64, to: f64, alt: f64| {
        let n = 288;
        (0..n).map(|k| from + (to - from) * k as f64 / n as f64)
            .min_by(|a, b| {
                let e = |t: f64| (sky(t, lat, lon).sun.alt - alt).abs();
                e(*a).total_cmp(&e(*b))
            }).unwrap()
    };
    match kind {
        "sunrise" => find(noon - 43200.0, noon, 5.0),
        "morning" => find(noon - 43200.0, noon, 28.0),
        "noon" => noon,
        "sunset" => find(noon, noon + 43200.0, 4.5),
        "night" => {
            // the coming night, at the hour when the Moon stands best if it rises at all
            (0..48).map(|k| noon + 28800.0 + k as f64 * 600.0)
                .max_by(|a, b| {
                    let e = |t: f64| 40.0 - (sky(t, lat, lon).moon.alt - 38.0).abs();
                    e(*a).total_cmp(&e(*b))
                }).unwrap()
        }
        _ => unix,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_moon_december_2026() {
        // full moon: 24 December 2026, 01:28 UTC
        let s = sky(1798075680.0, 24.9, 91.87);
        assert!(s.illum > 0.995, "{}", s.illum);
    }
}
