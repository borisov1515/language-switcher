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
    /// Первая строка меню: работает программа или нет. Нажать её нельзя.
    status_item: MenuItem<Wry>,
    icon: tauri::tray::TrayIcon<Wry>,
}

const WORKS: &str = "Typoglot работает";

/// Подпись для меню и подсказки значка: что не запустилось. Windows обрезает подсказку
/// значка на 127 знаках, поэтому подпись короткая, а подробности в окне настроек.
pub fn status_text(problems: &[String]) -> String {
    match problems.len() {
        0 => WORKS.to_string(),
        _ => "Typoglot не работает: откройте настройки".to_string(),
    }
}

impl Tray {
    /// Галочка «Автоматика включена» должна совпадать с настройкой паузы.
    pub fn show_paused(&self, paused: bool) {
        let _ = self.auto_item.set_checked(!paused);
    }

    /// Часть программы не запустилась: значок и меню говорят об этом, а не молчат.
    pub fn show_problems(&self, problems: &[String]) {
        let text = status_text(problems);
        let _ = self.status_item.set_text(&text);
        let _ = self.icon.set_tooltip(Some(&text));
    }
}

pub fn build(app: &AppHandle, model: &Arc<Model>) -> tauri::Result<Tray> {
    let status_item = MenuItem::with_id(app, "status", WORKS, false, None::<&str>)?;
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
            &status_item,
            &PredefinedMenuItem::separator(app)?,
            &settings,
            &auto_item,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;
    let model = model.clone();
    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip(WORKS)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "settings" => ui::open_settings(app),
            // Само переключение произойдёт в `Model`, галочку и плашку обновит координатор.
            "auto" => {
                let _ = model.toggle_pause();
            }
            "quit" => {
                // Сначала запись в журнал, что человек сам выбрал «Выход».
                crate::coordinator::shutdown("quit");
                app.exit(0)
            }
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
        status_item,
        icon: builder.build(app)?,
    })
}
