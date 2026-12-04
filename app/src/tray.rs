//! Значок в области уведомлений: настройки, пауза, выход.

use crate::ui;
use ls_settings::Model;
use std::sync::Arc;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Wry};

/// То, что нужно обновлять снаружи при смене настроек.
pub struct Tray {
    pub auto_item: CheckMenuItem<Wry>,
    _icon: tauri::tray::TrayIcon<Wry>,
}

impl Tray {
    /// Галочка «Автоматика включена» должна совпадать с настройкой паузы.
    pub fn show_paused(&self, paused: bool) {
        let _ = self.auto_item.set_checked(!paused);
    }
}

pub fn build(app: &AppHandle, model: &Arc<Model>) -> tauri::Result<Tray> {
    let settings = MenuItem::with_id(app, "settings", "Настройки…", true, None::<&str>)?;
    let auto_item = CheckMenuItem::with_id(
        app,
        "auto",
        "Автоматика включена",
        true,
        !model.store().get().paused,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &settings,
            &auto_item,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;
    let model = model.clone();
    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("Language Switcher")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "settings" => ui::open_settings(app),
            // Само переключение произойдёт в `Model`, галочку и плашку обновит координатор.
            "auto" => {
                let _ = model.toggle_pause();
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                ui::open_settings(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    Ok(Tray {
        auto_item,
        _icon: builder.build(app)?,
    })
}
