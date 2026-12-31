//! The icon next to the clock.

use crate::app::App;
use crate::system::window;
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

const ID: &str = "main";

pub fn create(handle: &AppHandle) -> tauri::Result<()> {
    let item = |id: &str, text: &str| MenuItem::with_id(handle, id, text, true, None::<&str>);
    let line = PredefinedMenuItem::separator(handle)?;
    let menu = Menu::with_items(
        handle,
        &[
            &item("toggle", "Play or pause")?,
            &item("next", "Next track")?,
            &item("previous", "Previous track")?,
            &line,
            &item("mini", "Mini player")?,
            &item("open", "Open Undertone")?,
            &item("quit", "Quit")?,
        ],
    )?;
    let mut tray = TrayIconBuilder::with_id(ID)
        .tooltip("Undertone")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|handle, event| {
            let app = handle.state::<Arc<App>>();
            match event.id().as_ref() {
                "toggle" => app.player.toggle(),
                "next" => app.player.next(),
                "previous" => app.player.previous(),
                "mini" => window::toggle_mini(handle),
                "open" => window::open_main(handle),
                "quit" => app.quit(),
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left, button_state: MouseButtonState::Up, ..
            } = event
            {
                window::open_main(tray.app_handle());
            }
        });
    if let Some(icon) = handle.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(handle)?;
    Ok(())
}

pub fn set_tooltip(handle: &AppHandle, text: &str) {
    if let Some(tray) = handle.tray_by_id(ID) {
        // Windows cuts tooltips off at 127 characters.
        let text: String = text.chars().take(120).collect();
        let _ = tray.set_tooltip(Some(text));
    }
}
