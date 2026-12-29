#[cfg(target_os = "macos")]
mod mac;
fn main() {
    #[cfg(target_os = "macos")]
    mac::run();
    #[cfg(not(target_os = "macos"))]
    eprintln!("This app runs on macOS.");
}
