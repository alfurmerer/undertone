//! The main window and the mini-player.
//!
//! Windows are created when needed and destroyed when closed. A web view
//! costs far more memory than the rest of the app, so while only the tray
//! icon is left, none exists.

use crate::app::App;
use crate::error::Result;
use crate::library::state;
use crate::system::{is_own_page, islands, open_outside};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tauri::webview::NewWindowResponse;
use tauri::window::{Color, Effect, EffectsBuilder};
use tauri::{
    AppHandle, LogicalSize, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    WindowEvent,
};

pub const MAIN: &str = "main";
pub const MINI: &str = "mini";
const FIRST_SIZE: (f64, f64) = (1180.0, 760.0);

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Placement {
    x: i32,
    y: i32,
    #[serde(default)]
    width: u32,
    #[serde(default)]
    height: u32,
    #[serde(default)]
    maximized: bool,
}

/// What shows through the window's background.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Material {
    #[default]
    None,
    Mica,
    Acrylic,
}

fn app(handle: &AppHandle) -> Arc<App> {
    handle.state::<Arc<App>>().inner().clone()
}

/// Whether the saved spot is still on a connected screen.
fn is_visible(window: &WebviewWindow, p: &Placement) -> bool {
    window.available_monitors().unwrap_or_default().iter().any(|m| {
        let (at, size) = (m.position(), m.size());
        p.x + 80 > at.x
            && p.x + 40 < at.x + size.width as i32
            && p.y + 20 > at.y
            && p.y + 40 < at.y + size.height as i32
    })
}

fn show(window: &WebviewWindow) {
    let _ = window.unminimize();
    if window.label() == MAIN && islands::active() {
        let _ = islands::fit(window);
    }
    let _ = window.show();
    let _ = window.set_focus();
}

/// Shows the main window, creating it if it was closed.
pub fn open_main(handle: &AppHandle) {
    if let Some(window) = handle.get_webview_window(MAIN) {
        return show(&window);
    }
    let handle = handle.clone();
    // Building a window inside an event handler deadlocks on Windows.
    std::thread::spawn(move || {
        if let Err(e) = create_main(&handle) {
            tracing::error!("could not open the window: {e}");
        }
    });
}

/// What both windows have in common. They share one browser, which only starts
/// if they ask for the same.
fn web_view<'a>(handle: &'a AppHandle, label: &str, page: &str) -> WebviewWindowBuilder<'a, tauri::Wry, AppHandle> {
    let builder = WebviewWindowBuilder::new(handle, label, WebviewUrl::App(page.into()));
    // Tauri's own choices, and: media keys belong to the queue, also while a
    // source's own player has the song.
    #[cfg(windows)]
    let builder = builder.additional_browser_args(
        "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,HardwareMediaKeyHandling \
         --autoplay-policy=no-user-gesture-required",
    );
    builder
}

pub fn create_main(handle: &AppHandle) -> Result<()> {
    let app = app(handle);
    let outside = handle.clone();
    let window = web_view(handle, MAIN, "index.html")
        .title("Undertone")
        .inner_size(FIRST_SIZE.0, FIRST_SIZE.1)
        .min_inner_size(720.0, 480.0)
        .decorations(false)
        .shadow(true)
        .transparent(true)
        // Hidden until the page has drawn itself, which avoids a white flash.
        .visible(false)
        .on_navigation(is_own_page)
        .on_new_window(move |url, _| {
            open_outside(&outside, &url);
            NewWindowResponse::Deny
        })
        .center()
        .build()?;
    place_main(&app, &window);
    #[cfg(windows)]
    glass::attach(&window, false);
    set_material(&window, app.material());
    islands::dress_new(&app, &window)?;

    let events = window.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::CloseRequested { .. } => save_main(&app, &events),
        WindowEvent::Resized(_) => {
            let minimized = events.is_minimized().unwrap_or(false);
            app.player.set_minimized(minimized);
            if minimized && app.settings.get().general.minimize_to_tray {
                let _ = events.destroy();
            }
        }
        WindowEvent::Destroyed => app.window_closed(MAIN),
        _ => {}
    });
    Ok(())
}

/// Puts the main window where it was last time.
pub fn place_main(app: &App, window: &WebviewWindow) {
    let saved: Option<Placement> = state::get(&app.db, "window.main");
    if let Some(p) = saved.filter(|p| is_visible(window, p)) {
        let _ = window.set_size(PhysicalSize::new(p.width.max(400), p.height.max(300)));
        let _ = window.set_position(PhysicalPosition::new(p.x, p.y));
        if p.maximized {
            let _ = window.maximize();
        }
    } else {
        let _ = window.set_size(LogicalSize::new(FIRST_SIZE.0, FIRST_SIZE.1));
        let _ = window.center();
    }
}

pub fn save_main(app: &App, window: &WebviewWindow) {
    // Floating panels fill the screen; that is no size to come back to.
    if islands::active() || window.is_minimized().unwrap_or(true) {
        return;
    }
    let maximized = window.is_maximized().unwrap_or(false);
    let previous: Option<Placement> = state::get(&app.db, "window.main");
    let current = window.outer_position().ok().zip(window.inner_size().ok()).map(|(at, size)| Placement {
        x: at.x,
        y: at.y,
        width: size.width,
        height: size.height,
        maximized,
    });
    // Keep the size to return to when a maximised window is restored.
    let placement = match (maximized, previous) {
        (true, Some(previous)) => Some(Placement { maximized, ..previous }),
        _ => current,
    };
    if let Some(placement) = placement {
        let _ = state::set(&app.db, "window.main", &placement);
    }
}

pub fn toggle_mini(handle: &AppHandle) {
    match handle.get_webview_window(MINI) {
        Some(window) => {
            let _ = window.close();
        }
        None => open_mini(handle),
    }
}

pub fn open_mini(handle: &AppHandle) {
    if let Some(window) = handle.get_webview_window(MINI) {
        return show(&window);
    }
    let handle = handle.clone();
    std::thread::spawn(move || {
        if let Err(e) = create_mini(&handle) {
            tracing::error!("could not open the mini player: {e}");
        }
    });
}

fn create_mini(handle: &AppHandle) -> Result<()> {
    let app = app(handle);
    // The page sets the real size as soon as it knows its style.
    let window = web_view(handle, MINI, "mini.html")
        .title("Undertone mini player")
        .inner_size(360.0, 96.0)
        .decorations(false)
        .shadow(false)
        .transparent(true)
        .resizable(false)
        .maximizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .on_navigation(is_own_page)
        .build()?;
    #[cfg(windows)]
    glass::attach(&window, true);

    let events = window.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::CloseRequested { .. } => save_mini(&app, &events),
        WindowEvent::Destroyed => app.window_closed(MINI),
        _ => {}
    });
    Ok(())
}

pub fn save_mini(app: &App, window: &WebviewWindow) {
    if let Ok(at) = window.outer_position() {
        let p = Placement { x: at.x, y: at.y, width: 0, height: 0, maximized: false };
        let _ = state::set(&app.db, "window.mini", &p);
    }
}

/// Sizes the mini-player for its style and shows it. `glass` blurs the
/// desktop behind it, which only suits styles that fill their window.
pub fn layout_mini(window: &WebviewWindow, width: f64, height: f64, glass: bool, on_top: bool) -> Result<()> {
    let app = app(window.app_handle());
    let (width, height) = (width.clamp(60.0, 800.0), height.clamp(40.0, 800.0));
    let first = !window.is_visible().unwrap_or(false);
    let before = (window.outer_position()?, window.outer_size()?);
    window.set_shadow(glass)?;
    set_material(window, if glass { Material::Acrylic } else { Material::None });
    window.set_always_on_top(on_top)?;
    window.set_size(LogicalSize::new(width, height))?;

    let scale = window.scale_factor()?;
    let size = PhysicalSize::new((width * scale) as i32, (height * scale) as i32);
    let saved: Option<Placement> = state::get(&app.db, "window.mini");
    let mut at = match saved.filter(|_| first) {
        Some(p) => PhysicalPosition::new(p.x, p.y),
        None if first => PhysicalPosition::new(i32::MAX / 2, i32::MAX / 2),
        // A style change grows from the bottom right, where it usually sits.
        None => PhysicalPosition::new(
            before.0.x + before.1.width as i32 - size.width,
            before.0.y + before.1.height as i32 - size.height,
        ),
    };
    let monitors = window.available_monitors()?;
    let home = monitors
        .iter()
        .find(|m| {
            let (p, s) = (m.position(), m.size());
            (p.x..p.x + s.width as i32).contains(&at.x) && (p.y..p.y + s.height as i32).contains(&at.y)
        })
        .cloned()
        .or(window.primary_monitor()?);
    if let Some(m) = home {
        let (area, margin) = (m.work_area(), (16.0 * m.scale_factor()) as i32);
        let limit = |v: i32, start: i32, length: u32, own: i32| {
            v.clamp(start + margin, (start + length as i32 - own - margin).max(start + margin))
        };
        at.x = limit(at.x, area.position.x, area.size.width, size.width);
        at.y = limit(at.y, area.position.y, area.size.height, size.height);
    }
    window.set_position(at)?;
    window.show()?;
    #[cfg(windows)]
    glass::clear(window);
    Ok(())
}

pub fn set_material(window: &WebviewWindow, material: Material) {
    let effect = match material {
        Material::None => None,
        Material::Mica => Some(Effect::Mica),
        Material::Acrylic => Some(Effect::Acrylic),
    };
    let config = effect.map(|e| EffectsBuilder::new().effect(e).color(Color(12, 17, 20, 90)).build());
    if let Err(e) = window.set_effects(config) {
        tracing::debug!("window material: {e}");
    }
    #[cfg(windows)]
    glass::clear(window);
}

#[cfg(windows)]
pub use glass::with_hwnd;

#[cfg(windows)]
mod glass {
    use tauri::WebviewWindow;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        BLACK_BRUSH, FillRect, GetStockObject, HDC, RDW_ERASE, RDW_ERASENOW, RDW_INVALIDATE, RDW_NOCHILDREN,
        RedrawWindow,
    };
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClientRect, WM_ERASEBKGND, WM_NCACTIVATE, WM_NCDESTROY,
    };

    const SUBCLASS: usize = 0x554e44;

    /// Prepares a window for glass. `always_active` keeps the blur when the
    /// window loses focus; Windows would turn it into a flat colour, and the
    /// mini-player rarely has focus.
    pub fn attach(window: &WebviewWindow, always_active: bool) {
        with_hwnd(window, move |hwnd| {
            // SAFETY: the window exists, and `proc` removes itself with it.
            unsafe { SetWindowSubclass(hwnd, Some(proc), SUBCLASS, always_active as usize) };
        });
    }

    /// Wipes whatever Windows painted under the page. Glass shows it.
    pub fn clear(window: &WebviewWindow) {
        with_hwnd(window, |hwnd| {
            let how = RDW_INVALIDATE | RDW_ERASE | RDW_ERASENOW | RDW_NOCHILDREN;
            // SAFETY: a plain request to repaint an existing window.
            unsafe { RedrawWindow(hwnd, std::ptr::null(), std::ptr::null_mut(), how) };
        });
    }

    /// Window calls are only safe from the thread that owns the window.
    pub fn with_hwnd(window: &WebviewWindow, run: impl FnOnce(HWND) + Send + 'static) {
        let Ok(hwnd) = window.hwnd() else { return };
        let hwnd = hwnd.0 as isize;
        let _ = window.run_on_main_thread(move || run(hwnd as HWND));
    }

    unsafe extern "system" fn proc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        always_active: usize,
    ) -> LRESULT {
        // SAFETY: called by Windows with a valid window and its own arguments.
        unsafe {
            match message {
                WM_NCACTIVATE if always_active != 0 => DefSubclassProc(hwnd, message, 1, -1),
                WM_ERASEBKGND => {
                    let mut area: RECT = std::mem::zeroed();
                    GetClientRect(hwnd, &mut area);
                    // Black without alpha is "nothing here" to the compositor.
                    FillRect(wparam as HDC, &area, GetStockObject(BLACK_BRUSH));
                    1
                }
                WM_NCDESTROY => {
                    RemoveWindowSubclass(hwnd, Some(proc), SUBCLASS);
                    DefSubclassProc(hwnd, message, wparam, lparam)
                }
                _ => DefSubclassProc(hwnd, message, wparam, lparam),
            }
        }
    }
}
