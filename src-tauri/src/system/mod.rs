//! Everything that touches the operating system.

pub mod art_protocol;
pub mod filesystem;
#[cfg(desktop)]
pub mod islands;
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

/// Links inside a source's own player, such as "Watch on YouTube", open in the
/// browser.
pub fn open_outside(handle: &tauri::AppHandle, url: &tauri::Url) {
    use tauri_plugin_opener::OpenerExt;
    if url.scheme() != "https" {
        return;
    }
    let (handle, url) = (handle.clone(), url.clone());
    // The web view asks on the main thread, which a phone needs to open it.
    std::thread::spawn(move || {
        if let Err(e) = handle.opener().open_url(url.as_str(), None::<&str>) {
            tracing::warn!("could not open a link: {e}");
        }
    });
}
