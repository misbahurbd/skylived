//! What the weather is, and how the scene moves toward it.
use crate::{astro::{self, Sky}, render::NEW_LOOK};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weather {
    pub cloud: f32, pub rain: f32, pub wind: f32, pub fog: f32, pub fall: f32, pub storm: f32,
}
impl Weather {
    pub const PRESETS: [(&'static str, Weather); 8] = [
        ("Clear",        Weather { cloud: 0.12, rain: 0.0, wind: 0.14, fog: 0.02, fall: 0.0, storm: 0.0 }),
        ("Partly cloudy",Weather { cloud: 0.38, rain: 0.0, wind: 0.25, fog: 0.02, fall: 0.0, storm: 0.0 }),
        ("Cloudy",       Weather { cloud: 0.92, rain: 0.0, wind: 0.30, fog: 0.05, fall: 0.0, storm: 0.0 }),
        ("Rain",         Weather { cloud: 0.95, rain: 0.62, wind: 0.28, fog: 0.07, fall: 0.0, storm: 0.0 }),
        ("Thunderstorm", Weather { cloud: 1.0, rain: 1.0, wind: 0.75, fog: 0.08, fall: 0.0, storm: 1.0 }),
        ("Fog",          Weather { cloud: 0.55, rain: 0.0, wind: 0.05, fog: 0.42, fall: 0.0, storm: 0.0 }),
        ("Snow",         Weather { cloud: 0.88, rain: 0.0, wind: 0.14, fog: 0.05, fall: 0.7, storm: 0.0 }),
        ("Windy",        Weather { cloud: 0.42, rain: 0.0, wind: 0.95, fog: 0.0, fall: 0.0, storm: 0.0 }),
    ];
    pub fn preset(name: &str) -> Option<Weather> {
        Self::PRESETS.iter().find(|p| p.0 == name).map(|p| p.1)
    }
    fn arr(&self) -> [f32; 6] { [self.cloud, self.rain, self.wind, self.fog, self.fall, self.storm] }
    fn from(a: [f32; 6]) -> Self { Weather { cloud: a[0], rain: a[1], wind: a[2], fog: a[3], fall: a[4], storm: a[5] } }
    fn toward(&self, o: &Weather, k: f32) -> Weather {
        let (a, b) = (self.arr(), o.arr());
        Weather::from(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k))
    }
}

/// One reading from the weather service.
#[derive(Clone, Debug)]
pub struct Report { pub weather: Weather, pub temp: f32, pub label: String, pub snow_depth: f32 }

/// Reads an Open-Meteo "current" answer.
pub fn parse(json: &str) -> Option<Report> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let c = v.get("current")?;
    let f = |k: &str| c.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
    let code = c.get("weather_code")?.as_i64()?;
    let wet = f("rain").max(f("showers")).max(f("precipitation") - f("snowfall"));
    let storm = matches!(code, 95..=99);
    let base: f32 = match code { 51 | 56 => 0.12, 53 => 0.2, 55 | 57 | 61 | 66 | 80 => 0.32, 63 | 81 => 0.6, 65 | 67 | 82 => 0.95, 95 => 0.75, 96 | 99 => 1.0, _ => 0.0 };
    // the reading covers 15 minutes
    let rain = if base > 0.0 { f32::max(base, (wet * 4.0 / 12.0).sqrt().min(1.0)) } else { 0.0 };
    let fall = match code { 71 | 85 => 0.3, 73 => 0.6, 75 | 86 => 0.95, 77 => 0.2, _ => 0.0 };
    let vis = c.get("visibility").and_then(|x| x.as_f64()).unwrap_or(24000.0) as f32;
    let mut fog: f32 = if matches!(code, 45 | 48) { 0.36 } else { 0.02 };
    if vis < 6000.0 { fog = fog.max(0.42 * (1.0 - vis / 6000.0)); }
    let gust = f("wind_gusts_10m") * 0.55;
    let wind = (f("wind_speed_10m").max(gust) / 55.0).clamp(0.03, 1.0);
    let mut cloud = (f("cloud_cover") / 100.0).clamp(0.0, 1.0);
    if storm { cloud = cloud.max(0.9); }
    let label = match code {
        0 => "Clear", 1 => "Mostly clear", 2 => "Partly cloudy", 3 => "Cloudy", 45 | 48 => "Fog",
        51..=57 => "Drizzle", 61 | 66 | 80 => "Light rain", 63 | 81 => "Rain", 65 | 67 | 82 => "Heavy rain",
        71 | 77 | 85 => "Light snow", 73 => "Snow", 75 | 86 => "Heavy snow", 95..=99 => "Thunderstorm", _ => "Weather" };
    Some(Report { weather: Weather { cloud, rain, wind, fog, fall, storm: if storm { 1.0 } else { 0.0 } },
        temp: f("temperature_2m"), label: label.into(), snow_depth: f("snow_depth") })
}

/// Everything the renderer needs to know about "now".
pub struct World {
    pub now: Weather, pub goal: Weather,
    pub live: bool,          // real weather changes slowly, previews quickly
    pub temp: f32,
    pub snow: f32, pub wet: f32,
    pub lat: f64, pub lon: f64,
    pub unix: f64,           // the moment being shown
    pub sky: Sky, sky_at: (f64, f64, f64),
    pub t: f32, pub sway: f32, pub wind_path: f32, pub cloud_path: f32,
    pub flash: f32, pub bolt: f32, pub struck: bool, next_bolt: f32, reflash: f32,
    pub meteor: [f32; 4], next_meteor: f32,
    pub cursor: [f32; 2], pub vel: [f32; 2], pub ripples: [[f32; 4]; 8], rip_i: usize, rip_gap: f32,
    /// wall-clock hours, 0 to 12, for the clock in the tree
    pub clock: f32,
    pub interactive: bool, pub open: [f32; 4],
    pub wisps: crate::signals::Wisps, /** 1 normally; dips to 0 while wallpapers change */ pub fade: f32,
    seed: u32,
}
impl World {
    pub fn new(lat: f64, lon: f64, unix: f64) -> Self {
        let w = Weather::PRESETS[1].1;
        World { now: w, goal: w, live: true, temp: 15.0, snow: 0.0, wet: 0.1, lat, lon, unix, sky: astro::sky(unix, lat, lon), sky_at: (unix, lat, lon),
            t: 20.0, sway: 0.0, wind_path: 0.0, cloud_path: if NEW_LOOK { (unix % 86400.0 / 86400.0 * 40.0) as f32 } else { 0.0 }, flash: 0.0, bolt: 0.2, struck: false, next_bolt: 1.0, reflash: -1.0,
            meteor: [0.0, 0.0, 0.0, 9.0], next_meteor: 40.0, cursor: [-9.0, -9.0], vel: [0.0; 2], ripples: [[0.0, 0.0, 99.0, 0.0]; 8],
            rip_i: 0, rip_gap: 0.0, clock: 10.15, interactive: true, open: [-0.5, 0.5, 0.7, 0.95], wisps: Default::default(), fade: 1.0, seed: (unix as u32) | 1 }
    }
    pub fn rnd(&mut self) -> f32 {
        self.seed ^= self.seed << 13; self.seed ^= self.seed >> 17; self.seed ^= self.seed << 5;
        (self.seed >> 8) as f32 / 16777216.0
    }
    pub fn report(&mut self, r: &Report, first: bool) {
        self.temp = r.temp;
        self.goal = r.weather;
        if first {
            self.now = r.weather;
            self.snow = if r.temp < 3.0 { (r.snow_depth / 0.06).min(0.92) } else { 0.0 };
            self.wet = if r.weather.rain > 0.0 { 1.0 } else { 0.1 };
        }
    }
    pub fn settle(&mut self) {
        self.now = self.goal;
        self.wet = if self.goal.rain > 0.0 { 1.0 } else { 0.1 };
        self.snow = if self.goal.fall > 0.05 { 0.85 } else { 0.0 };
    }
    pub fn step(&mut self, dt: f32, unix: f64) {
        self.unix = unix;
        // the Sun moves 0.002 degrees in half a second, so this need not run every frame
        let key = (unix, self.lat, self.lon); if !NEW_LOOK || (key.0 - self.sky_at.0).abs() > 0.5 || (key.1, key.2) != (self.sky_at.1, self.sky_at.2) { self.sky = astro::sky(unix, self.lat, self.lon); self.sky_at = key; }
        let tau = if self.live { 25.0 } else { 1.2 };
        self.now = self.now.toward(&self.goal, 1.0 - (-dt / tau).exp());
        let n = self.now;
        // rain wets the forest in minutes and dries over an hour; previews are quick
        let k = if self.live { 0.02 } else { 1.0 };
        self.wet = (self.wet + dt * k * if n.rain > 0.03 { n.rain * 0.3 } else { -0.03 * (1.0 + n.wind) }).clamp(0.05, 1.0);
        let melt = if self.live { if self.temp > 1.0 { 0.0009 * self.temp.min(12.0) } else { 0.0 } } else { 0.09 };
        self.snow = (self.snow + dt * if n.fall > 0.05 { n.fall * if self.live { 0.0006 } else { 0.13 } } else { -melt * (1.0 + 2.0 * n.rain) }).clamp(0.0, 0.92);
        self.t += dt;
        self.sway += dt * (1.2 + n.wind * 1.6);
        self.wind_path += dt * (0.15 + n.wind * 2.6);
        self.cloud_path += dt * (0.0016 + n.wind * 0.012);
        // lightning, often in twos
        self.struck = false;
        self.flash *= (-dt * 5.5).exp();
        if self.reflash > 0.0 { self.reflash -= dt; if self.reflash <= 0.0 { self.flash = self.flash.max(0.85); } }
        if n.storm > 0.25 { self.next_bolt -= dt; if self.next_bolt < 0.0 {
            let x = self.open[0] + self.rnd() * (self.open[1] - self.open[0]); self.strike(x);
            self.next_bolt = if self.live { 6.0 + 22.0 * self.rnd() } else { 2.0 + 5.0 * self.rnd() }; } }
        // shooting stars on clear nights
        self.meteor[3] += dt;
        if self.sky.sun.alt < -12.0 && n.cloud < 0.5 { self.next_meteor -= dt; if self.next_meteor < 0.0 {
            let (x, y) = (self.open[0] + self.rnd() * (self.open[1] - self.open[0]), self.open[3] - 0.03 + 0.08 * self.rnd()); self.shoot(x, y); self.next_meteor = 45.0 + 160.0 * self.rnd(); } }
        self.wisps.step(dt);
        for r in &mut self.ripples { r[2] += dt; }
        self.rip_gap -= dt;
        let d = (-dt * 5.0).exp(); self.vel = [self.vel[0] * d, self.vel[1] * d];
    }
    fn strike(&mut self, x: f32) {
        self.flash = 0.8 + 0.5 * self.rnd(); self.bolt = x; self.struck = true;
        if self.rnd() < 0.55 { self.reflash = 0.13; }
    }
    fn shoot(&mut self, x: f32, y: f32) { let dir = if self.rnd() < 0.5 { -1.0 } else { 1.0 }; self.meteor = [x, y, dir, 0.0]; }
    pub fn ripple(&mut self, p: [f32; 2], strength: f32) {
        self.ripples[self.rip_i] = [p[0], p[1], 0.0, strength]; self.rip_i = (self.rip_i + 1) % 8;
    }
    /// Cursor in scene units: x centred, y up, 1 = picture height.
    pub fn point(&mut self, p: [f32; 2], dt: f32) {
        if !self.interactive { self.cursor = [-9.0, -9.0]; return; }
        if self.cursor[0] > -5.0 && dt > 0.0 {
            let v = [(p[0] - self.cursor[0]) / dt, (p[1] - self.cursor[1]) / dt];
            for i in 0..2 { self.vel[i] = (self.vel[i] * 0.6 + v[i] * 0.4).clamp(-2.5, 2.5); }
            let sp = v[0].hypot(v[1]);
            if sp > 0.12 && self.rip_gap <= 0.0 { self.ripple(p, (sp * 0.5).min(0.6)); self.rip_gap = 0.11; }
        }
        self.cursor = p;
    }
    /// A click: a splash on water, a strike in a storm, a shooting star at night.
    pub fn click(&mut self, p: [f32; 2], horizon: f32) {
        if !self.interactive { return; }
        self.ripple(p, 1.0);
        if p[1] > horizon {
            if self.now.storm > 0.25 { self.strike(p[0]); }
            else if self.sky.sun.alt < -8.0 { self.shoot(p[0], p[1]); }
        }
    }
    /// The scene's answer to something that happened.
    pub fn feel(&mut self, s: &crate::signals::Signal) {
        use crate::signals::Signal::*;
        match s { Ping { color, strength } => self.wisps.send(*color, *strength), Power { plugged: true } => self.wisps.send([0.16, 1.0, 0.36], 0.9), LowBattery => self.wisps.send([1.0, 0.16, 0.05], 1.1), _ => {} }
    }
    /// Frames per second worth drawing right now.
    pub fn wanted_fps(&self, saver: bool) -> f32 {
        let n = self.now;
        let busy = n.rain > 0.02 || n.fall > 0.02 || n.wind > 0.5 || self.flash > 0.05 || self.vel[0].hypot(self.vel[1]) > 0.05 || !self.live || self.wisps.active() || self.fade < 1.0;
        match (saver, busy) { (false, true) => 30.0, (false, false) => 20.0, (true, true) => 20.0, (true, false) => 12.0 }
    }
}

/// First match from the city search: latitude, longitude, name.
pub fn parse_place(json: &str) -> Option<(f64, f64, String)> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?; let r = v.get("results")?.get(0)?;
    Some((r.get("latitude")?.as_f64()?, r.get("longitude")?.as_f64()?, r.get("name")?.as_str()?.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(code: i32, rain: f32, cloud: i32, wind: f32, vis: f32) -> Report {
        parse(&format!(r#"{{"current":{{"time":"2026-12-29T06:00","interval":900,"temperature_2m":17.4,"precipitation":{rain},"rain":{rain},"showers":0.0,"snowfall":0.0,"snow_depth":0.0,"weather_code":{code},"cloud_cover":{cloud},"wind_speed_10m":{wind},"wind_gusts_10m":{wind},"visibility":{vis}}}}}"#)).unwrap()
    }
    #[test] fn clear() { let r = at(0, 0.0, 4, 6.0, 24000.0); assert_eq!(r.label, "Clear"); assert!(r.weather.rain == 0.0 && r.weather.cloud < 0.1 && r.weather.storm == 0.0); }
    #[test] fn heavy_rain() { let r = at(65, 3.0, 100, 20.0, 8000.0); assert!(r.weather.rain > 0.9); }
    #[test] fn storm() { let r = at(95, 1.0, 80, 40.0, 5000.0); assert!(r.weather.storm == 1.0 && r.weather.cloud >= 0.9 && r.weather.rain > 0.5); }
    #[test] fn fog() { let r = at(45, 0.0, 60, 2.0, 200.0); assert!(r.weather.fog > 0.35); }
    #[test] fn broken_answer_is_ignored() { assert!(parse("oops").is_none()); assert!(parse(r#"{"error":true}"#).is_none()); }
    #[test] fn city() { assert_eq!(parse_place(r#"{"results":[{"name":"Sylhet","latitude":24.89904,"longitude":91.87198}]}"#).unwrap().2, "Sylhet"); assert!(parse_place("{}").is_none()); }
    #[test] fn snow_melts_and_rain_dries() { let mut w = World::new(24.9, 91.9, 1.798e9); w.live = false; w.goal = Weather::preset("Snow").unwrap(); for _ in 0..600 { w.step(1.0 / 30.0, 1.798e9); } assert!(w.snow > 0.8); w.goal = Weather::preset("Clear").unwrap(); for _ in 0..900 { w.step(1.0 / 30.0, 1.798e9); } assert!(w.snow < 0.01); }
}
