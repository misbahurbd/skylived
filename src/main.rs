#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "linux")]
mod linux;
fn main() {
    #[cfg(target_os = "macos")]
    mac::run();
    #[cfg(target_os = "linux")]
    linux::run();
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    eprintln!("This app runs on macOS and Linux.");
}
