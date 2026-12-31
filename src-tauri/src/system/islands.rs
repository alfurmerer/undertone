//! The "Floating Islands" interface: no window to be seen, only its panels,
//! each on its own on the desktop.
//!
//! There is still one window. It fills the screen beside the taskbar, and
//! Windows cuts it down to the shapes the page asks for, so that whatever
//! lies between the panels stays visible and can be clicked. One key, which
//! works in every program, hides and shows it.

use crate::app::App;
use crate::error::{Error, Result};
use crate::system::window::{self, MAIN};
use parking_lot::Mutex;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager, WebviewWindow};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

/// Whether the main window is in this form now.
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// The key Windows holds for the app.
static KEY: Mutex<Option<Shortcut>> = Mutex::new(None);

/// More would be a mistake, and every one costs a little.
const MOST_SHAPES: usize = 48;

pub fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

/// What the settings ask for.
#[derive(Debug, PartialEq)]
struct Wanted {
    on: bool,
    on_top: bool,
    key: String,
}

fn wanted(app: &App) -> Wanted {
    read(&serde_json::json!(app.settings.get().appearance))
}

fn read(appearance: &serde_json::Value) -> Wanted {
    let islands = &appearance["islands"];
    Wanted {
        on: appearance["interface"] == "islands",
        on_top: islands["onTop"].as_bool().unwrap_or(true),
        key: islands["key"].as_str().unwrap_or_default().to_owned(),
    }
}

pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|handle, _, event| {
            if event.state() == ShortcutState::Pressed {
                toggle(handle);
            }
        })
        .build()
}

fn toggle(handle: &AppHandle) {
    let app = handle.state::<Arc<App>>();
    if let Some(window) = handle.get_webview_window(MAIN)
        && !window.is_minimized().unwrap_or(false)
        // Behind other windows, the key brings the panels to the front first.
        && (wanted(&app).on_top || window.is_focused().unwrap_or(true))
    {
        let _ = window.minimize();
        return;
    }
    window::open_main(handle);
}

/// Follows a change of the settings, or the start of the app.
pub fn sync(app: &Arc<App>) {
    let wanted = wanted(app);
    if let Err(e) = hold_key(&app.handle, if wanted.on { &wanted.key } else { "" }) {
        tracing::warn!("toggle key: {e}");
    }
    if let Some(window) = app.handle.get_webview_window(MAIN)
        && let Err(e) = dress(app, &window)
    {
        tracing::warn!("islands: {e}");
    }
}

/// Gives a new main window the form the settings ask for.
pub fn dress_new(app: &App, window: &WebviewWindow) -> Result<()> {
    ACTIVE.store(false, Ordering::Relaxed);
    dress(app, window)
}

fn dress(app: &App, window: &WebviewWindow) -> Result<()> {
    let wanted = wanted(app);
    if wanted.on {
        if !active() {
            window::save_main(app, window);
            ACTIVE.store(true, Ordering::Relaxed);
            window.unmaximize()?;
            window.set_resizable(false)?;
            window.set_maximizable(false)?;
            window.set_shadow(false)?;
            window::set_material(window, window::Material::None);
            fit(window)?;
        }
        window.set_always_on_top(wanted.on_top)?;
    } else if active() {
        ACTIVE.store(false, Ordering::Relaxed);
        cut(window, Vec::new());
        window.set_always_on_top(false)?;
        window.set_resizable(true)?;
        window.set_maximizable(true)?;
        window.set_shadow(true)?;
        window::place_main(app, window);
        window::set_material(window, app.material());
    }
    Ok(())
}

/// Fills the screen the window is on, up to the taskbar. Screens come and go,
/// so this also runs whenever the panels appear.
pub fn fit(window: &WebviewWindow) -> Result<()> {
    if let Some(screen) = window.current_monitor()?.or(window.primary_monitor()?) {
        let area = screen.work_area();
        window.set_position(area.position)?;
        window.set_size(area.size)?;
    }
    Ok(())
}

/// Asks Windows for the key. An empty one gives it back.
pub fn hold_key(handle: &AppHandle, key: &str) -> Result<()> {
    let new = if key.is_empty() { None } else { Some(parse(key)?) };
    let mut held = KEY.lock();
    if *held == new {
        return Ok(());
    }
    let keys = handle.global_shortcut();
    if let Some(old) = held.take() {
        let _ = keys.unregister(old);
    }
    if let Some(new) = new {
        keys.register(new).map_err(|e| {
            tracing::debug!("toggle key: {e}");
            Error::Invalid("Another program already uses this key. Choose a different one.".into())
        })?;
        *held = Some(new);
    }
    Ok(())
}

/// Only keys nobody needs for writing may be taken from every other program.
fn parse(key: &str) -> Result<Shortcut> {
    let unusable = || Error::Invalid("This key cannot be used. Add Ctrl or Alt, or take one like F8.".into());
    let shortcut: Shortcut = key.parse().map_err(|_| unusable())?;
    let name = shortcut.key.to_string();
    let special = matches!(name.as_str(), "Insert" | "Pause" | "ScrollLock")
        || name.strip_prefix('F').is_some_and(|n| n.parse::<u8>().is_ok());
    let held = shortcut.mods.intersects(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER);
    if held || special { Ok(shortcut) } else { Err(unusable()) }
}

/// Left, top, width, height and corner radius, as the page measures them.
pub type Shape = [f64; 5];

/// Shows only what lies in one of the shapes. None at all means everything.
pub fn shape(window: &WebviewWindow, shapes: Vec<Shape>) -> Result<()> {
    if !active() {
        return Ok(());
    }
    if shapes.len() > MOST_SHAPES || shapes.iter().flatten().any(|v| !v.is_finite() || v.abs() > 100_000.0) {
        return Err(Error::Invalid("these are not shapes".into()));
    }
    let scale = window.scale_factor()?;
    cut(window, shapes.into_iter().map(|s| s.map(|v| (v * scale).round() as i32)).collect());
    Ok(())
}

#[cfg(windows)]
fn cut(window: &WebviewWindow, shapes: Vec<[i32; 5]>) {
    use windows_sys::Win32::Graphics::Gdi::{
        CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, RGN_OR, SetWindowRgn,
    };
    window::with_hwnd(window, move |hwnd| {
        // SAFETY: the window exists. Every region made here is deleted here,
        // except the last, which belongs to Windows once it accepted it.
        unsafe {
            if shapes.is_empty() {
                SetWindowRgn(hwnd, std::ptr::null_mut(), 1);
                return;
            }
            let all = CreateRectRgn(0, 0, 0, 0);
            for [x, y, w, h, r] in shapes {
                let one = CreateRoundRectRgn(x, y, x + w + 1, y + h + 1, r * 2, r * 2);
                CombineRgn(all, all, one, RGN_OR);
                DeleteObject(one);
            }
            if SetWindowRgn(hwnd, all, 1) == 0 {
                DeleteObject(all);
            }
        }
    });
}

#[cfg(not(windows))]
fn cut(_: &WebviewWindow, _: Vec<[i32; 5]>) {}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_the_settings() {
        let off = Wanted { on: false, on_top: true, key: String::new() };
        assert_eq!(read(&json!({})), off);
        assert_eq!(read(&json!({ "interface": "glass", "islands": { "key": 5 } })), off);
        let on = json!({ "interface": "islands", "islands": { "key": "F8", "onTop": false } });
        assert_eq!(read(&on), Wanted { on: true, on_top: false, key: "F8".into() });
    }

    #[test]
    fn takes_only_keys_that_are_not_for_writing() {
        for good in ["F8", "Control+Alt+KeyU", "Alt+Backquote", "Super+KeyM", "Insert", "Shift+F2"] {
            assert!(parse(good).is_ok(), "{good}");
        }
        for bad in ["KeyA", "Shift+KeyA", "Space", "Enter", "Digit4", "", "nonsense"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }
}
