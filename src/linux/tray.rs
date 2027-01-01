//! The menu in the system tray. Desktops without a tray can use the command line instead.
use super::{Entry, Msg};
use engine::{signals::Signal, weather::Weather};
use ksni::{blocking::{Handle, TrayMethods}, menu::*, MenuItem};
use std::sync::mpsc::Sender;

/// What the menu shows. The main loop sends a new one when something changed.
#[derive(Clone, PartialEq, Default)]
pub struct Look { pub head: String, pub moon: String, pub papers: Vec<Entry>, pub current: String, pub weather: String, pub time: String, pub switches: Vec<(&'static str, &'static str, bool)> }
pub struct Tray { tx: Sender<Msg>, look: Look }
const TIMES: [&str; 6] = ["Now", "Sunrise", "Morning", "Noon", "Sunset", "Night"];

/// At login the panel may come up after us, so the icon waits for it.
pub fn show(tx: Sender<Msg>, look: Look) -> Option<Handle<Tray>> { match (Tray { tx, look }).assume_sni_available(true).spawn() { Ok(h) => Some(h), Err(e) => { eprintln!("skylived: no tray here, use the command line ({e})"); None } } }
pub fn update(h: &Handle<Tray>, look: Look) { h.update(|t| t.look = look); }

impl Tray {
    fn send(&self, m: Msg) { let _ = self.tx.send(m); }
    fn pick(title: &str, names: Vec<String>, now: usize, make: fn(&Tray, usize) -> Option<Msg>) -> MenuItem<Tray> {
        Submenu { label: title.into(), submenu: vec![RadioGroup { selected: now, select: Box::new(move |t: &mut Tray, i, _| if let Some(m) = make(t, i) { t.send(m) }), options: names.into_iter().map(|label| RadioItem { label, ..Default::default() }).collect() }.into()], ..Default::default() }.into()
    }
}
fn weathers() -> Vec<String> { std::iter::once("Live").chain(Weather::PRESETS.iter().map(|p| p.0)).map(String::from).collect() }
/// Asks for a city with whichever small dialog the desktop has.
fn ask_city(tx: Sender<Msg>) { std::thread::spawn(move || {
    let text = "The wallpaper will follow this city's weather, Sun and Moon.";
    for (p, a) in [("zenity", vec!["--entry", "--title=Skylived", "--text", text]), ("kdialog", vec!["--title", "Skylived", "--inputbox", text])] {
        let Ok(o) = std::process::Command::new(p).args(a).output() else { continue }; let n = String::from_utf8_lossy(&o.stdout).trim().to_string(); if o.status.success() && !n.is_empty() { let _ = tx.send(Msg::City(n)); } return; }
    let _ = tx.send(Msg::Note("run: skylived city Sylhet".into())); }); }

impl ksni::Tray for Tray {
    const MENU_ON_ACTIVATE: bool = true;
    fn id(&self) -> String { "skylived".into() }
    fn tray_unavailable(&self, e: ksni::Error) -> bool { eprintln!("skylived: no tray yet, the command line works too ({e})"); true }
    fn title(&self) -> String { "Skylived".into() }
    fn icon_name(&self) -> String { "weather-few-clouds-symbolic".into() }
    fn menu(&self) -> Vec<MenuItem<Tray>> {
        let l = &self.look; let note = |s: &str| -> MenuItem<Tray> { StandardItem { label: s.replace('_', "__"), enabled: false, ..Default::default() }.into() };
        let at = |v: &[String], x: &str| v.iter().position(|n| n.eq_ignore_ascii_case(x)).unwrap_or(0); let times: Vec<String> = TIMES.map(String::from).to_vec();
        let mut m = vec![note(&l.head), note(&l.moon), MenuItem::Separator,
            Tray::pick("Wallpaper", l.papers.iter().map(|e| e.name.clone()).collect(), l.papers.iter().position(|e| e.id == l.current).unwrap_or(0), |t, i| t.look.papers.get(i).map(|e| Msg::Event(Signal::ShowWallpaper(e.id.clone())))),
            Tray::pick("Weather", weathers(), at(&weathers(), &l.weather), |_, i| Some(Msg::Event(Signal::ShowWeather(weathers().get(i)?.clone())))),
            Tray::pick("Time", times.clone(), at(&times, &l.time), |_, i| Some(Msg::Event(Signal::ShowTime((*TIMES.get(i)?).into())))), MenuItem::Separator,
            StandardItem { label: "Choose City…".into(), activate: Box::new(|t: &mut Tray, _| ask_city(t.tx.clone())), ..Default::default() }.into(), MenuItem::Separator];
        for (key, label, on) in l.switches.iter().copied() { m.push(CheckmarkItem { label: label.into(), checked: on, activate: Box::new(move |t: &mut Tray, _| t.send(Msg::Toggle(key.into()))), ..Default::default() }.into()); }
        m.extend([MenuItem::Separator, StandardItem { label: "Send a Test Light".into(), activate: Box::new(|t: &mut Tray, _| t.send(Msg::Event(Signal::Ping { color: [1.0, 0.5, 0.14], strength: 1.0 }))), ..Default::default() }.into(), note("Weather data by Open-Meteo.com"), StandardItem { label: "Quit Skylived".into(), activate: Box::new(|t: &mut Tray, _| t.send(Msg::Quit)), ..Default::default() }.into()]); m
    }
}
