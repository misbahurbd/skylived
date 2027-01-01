//! Small pieces of Windows: text, settings storage, power, time and web requests.
use std::{ffi::c_void, path::PathBuf, ptr::{null, null_mut}};
use windows_sys::Win32::{Foundation::*, Networking::WinHttp::*, System::{Power::*, Registry::*, SystemInformation::GetTickCount, Time::*}, UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO}};

pub fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
pub fn narrow(w: &[u16]) -> String { String::from_utf16_lossy(&w[..w.iter().position(|c| *c == 0).unwrap_or(w.len())]) }
pub fn folder(var: &str) -> PathBuf { std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(std::env::temp_dir).join("Skylived") }
pub fn now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) }

/// Seconds east of UTC, right now.
pub fn zone() -> f64 { unsafe {
    let mut z: TIME_ZONE_INFORMATION = std::mem::zeroed();
    let extra = match GetTimeZoneInformation(&mut z) { 1 => z.StandardBias, 2 => z.DaylightBias, _ => 0 }; -(z.Bias + extra) as f64 * 60.0 } }
/// Seconds since the keyboard or mouse was last used.
pub fn idle() -> f32 { unsafe { let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 }; if GetLastInputInfo(&mut i) == 0 { 0.0 } else { GetTickCount().wrapping_sub(i.dwTime) as f32 / 1000.0 } } }

/// What the power supply is doing.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Supply { pub battery: bool, pub charge: Option<u8>, pub saving: bool }
pub fn power() -> Supply { unsafe { let mut s: SYSTEM_POWER_STATUS = std::mem::zeroed(); if GetSystemPowerStatus(&mut s) == 0 { return supply(255, 255, 128, 0); } supply(s.ACLineStatus, s.BatteryLifePercent, s.BatteryFlag, s.SystemStatusFlag) } }
/// Flag 128 means there is no battery, 255 means nobody knows.
fn supply(line: u8, percent: u8, flag: u8, saver: u8) -> Supply { let has = flag & 128 == 0; Supply { battery: has && line == 0, charge: (has && percent <= 100).then_some(percent), saving: saver == 1 } }

const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
pub fn at_login() -> bool { let (k, n) = (wide(RUN), wide("Skylived")); unsafe { RegGetValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr(), RRF_RT_REG_SZ, null_mut(), null_mut(), null_mut()) == ERROR_SUCCESS } }
pub fn set_login(on: bool) -> Result<(), String> {
    let (k, n) = (wide(RUN), wide("Skylived"));
    let r = unsafe { if on { let v = wide(&format!("\"{}\"", std::env::current_exe().map_err(|e| e.to_string())?.display())); RegSetKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr(), REG_SZ, v.as_ptr().cast(), v.len() as u32 * 2) } else { RegDeleteKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr()) } };
    if r == ERROR_SUCCESS { Ok(()) } else { Err(std::io::Error::from_raw_os_error(r as i32).to_string()) }
}

struct Net(*mut c_void);
impl Drop for Net { fn drop(&mut self) { unsafe { WinHttpCloseHandle(self.0); } } }
fn net(h: *mut c_void) -> Option<Net> { (!h.is_null()).then_some(Net(h)) }
/// A plain web request through the system's own networking, so its proxy and certificates count.
pub fn web(url: &str) -> Option<String> { unsafe {
    let (host, path) = url.strip_prefix("https://")?.split_once('/')?; let (agent, host, path, get) = (wide("Skylived"), wide(host), wide(&format!("/{path}")), wide("GET"));
    let s = net(WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0)).or_else(|| net(WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, null(), null(), 0)))?;
    WinHttpSetTimeouts(s.0, 10000, 10000, 10000, 20000);
    let c = net(WinHttpConnect(s.0, host.as_ptr(), 443, 0))?; let r = net(WinHttpOpenRequest(c.0, get.as_ptr(), path.as_ptr(), null(), null(), null(), WINHTTP_FLAG_SECURE))?;
    if WinHttpSendRequest(r.0, null(), 0, null(), 0, 0, 0) == 0 || WinHttpReceiveResponse(r.0, null_mut()) == 0 { return None; }
    let (mut code, mut n) = (0u32, 4u32); WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, null(), (&mut code as *mut u32).cast(), &mut n, null_mut()); if code != 200 { return None; }
    let mut out = vec![]; let mut b = [0u8; 8192];
    loop { let mut got = 0; if WinHttpReadData(r.0, b.as_mut_ptr().cast(), b.len() as u32, &mut got) == 0 { return None; } if got == 0 { break; } out.extend_from_slice(&b[..got as usize]); if out.len() > 1 << 20 { return None; } }
    String::from_utf8(out).ok() } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn power_states() {
        assert_eq!(supply(0, 15, 2, 0), Supply { battery: true, charge: Some(15), saving: false });
        assert_eq!(supply(1, 80, 8, 0), Supply { battery: false, charge: Some(80), saving: false });
        assert_eq!(supply(0, 255, 128, 0), Supply { battery: false, charge: None, saving: false }); // a desktop computer
        assert!(supply(0, 50, 0, 1).saving);
    }
    #[test] fn text_survives() { assert_eq!(narrow(&wide("সিলেট")), "সিলেট"); assert_eq!(narrow(&[65, 66]), "AB"); }
    #[test] fn zone_is_sane() { assert!(zone().abs() <= 15.0 * 3600.0); }
}
