// no black console window behind the wallpaper
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "windows")]
mod windows;
fn main() {
    #[cfg(target_os = "macos")]
    mac::run();
    #[cfg(target_os = "windows")]
    windows::run();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    eprintln!("This app runs on macOS and Windows.");
}
