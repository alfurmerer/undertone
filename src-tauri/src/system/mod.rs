//! Everything that touches the operating system.

pub mod art_protocol;
pub mod filesystem;
pub mod logging;
pub mod media_controls;
#[cfg(mobile)]
pub mod phone;
pub mod secrets;
#[cfg(desktop)]
pub mod tray;
#[cfg(desktop)]
pub mod window;

/// The windows only ever show the app's own pages. Anything else, such as a
/// link dropped onto a window, is not opened.
pub fn is_own_page(url: &tauri::Url) -> bool {
    match url.scheme() {
        "tauri" | "about" => true,
        // "localhost" is the development server.
        "http" | "https" => {
            url.host_str() == Some("tauri.localhost") || (cfg!(debug_assertions) && url.host_str() == Some("localhost"))
        }
        _ => false,
    }
}
