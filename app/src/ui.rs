//! Окно настроек и команды, которые оно вызывает. Вся логика в `ls_settings::Model`.

use ls_settings::{Flag, HotkeyAction, Model, UiState};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder};

pub const WINDOW: &str = "settings";

type Shared<'a> = State<'a, Arc<Model>>;

static LOAD_PROBLEM: Mutex<Option<String>> = Mutex::new(None);

/// То, что окно показывает о самой программе: что не запустилось и чем кончился прошлый запуск.
#[derive(Clone, Default, serde::Serialize)]
pub struct Health {
    /// Части программы, которые не запустились: готовые фразы для человека.
    pub problems: Vec<String>,
    /// Прошлый запуск закончился сбоем (запись о нём перенесена в журнал).
    pub crashed_last_time: bool,
    /// Файл журнала работы; `None` — журнал не ведётся.
    pub journal_path: Option<String>,
}

static HEALTH: Mutex<Health> = Mutex::new(Health {
    problems: Vec::new(),
    crashed_last_time: false,
    journal_path: None,
});

fn health() -> std::sync::MutexGuard<'static, Health> {
    HEALTH.lock().unwrap_or_else(|e| e.into_inner())
}

/// Часть программы не запустилась: окно и значок в трее скажут об этом.
pub fn report_problem(text: String) {
    health().problems.push(text);
}

pub fn problems() -> Vec<String> {
    health().problems.clone()
}

pub fn remember_crash() {
    health().crashed_last_time = true;
}

pub fn remember_journal(path: Option<&std::path::Path>) {
    health().journal_path = path.map(|p| p.display().to_string());
}

/// Файл настроек не прочитан и заменён значениями по умолчанию: сказать об этом в окне.
pub fn remember_load_problem(why: &str) {
    *LOAD_PROBLEM.lock().unwrap_or_else(|e| e.into_inner()) = Some(why.to_string());
}

/// Открыть окно настроек или вынести уже открытое вперёд.
pub fn open_settings(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(WINDOW) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let model = app.state::<Arc<Model>>().inner().clone();
    let built = WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::App("index.html".into()))
        .title("Typoglot — настройки")
        .inner_size(560.0, 760.0)
        .min_inner_size(440.0, 520.0)
        .center()
        .build();
    if let Ok(window) = built {
        window.on_window_event(move |event| {
            if matches!(event, tauri::WindowEvent::Destroyed) {
                // Новые клавиатуры, которые человек увидел, больше не «новые».
                let _ = model.acknowledge_layouts();
            }
        });
    }
}

#[derive(Clone, serde::Serialize)]
pub struct Snapshot {
    #[serde(flatten)]
    state: UiState,
    /// Если не пусто — файл настроек был испорчен: окно предупреждает и объясняет.
    load_problem: Option<String>,
    #[serde(flatten)]
    health: Health,
    /// Обновления: версия программы и что известно о новой (ADR-045).
    update: ls_settings::update::UpdateView,
    /// Лицензия (ADR-046).
    license: ls_settings::license::LicenseView,
}

pub fn snapshot(model: &Model) -> Snapshot {
    Snapshot {
        state: model.state(),
        load_problem: LOAD_PROBLEM
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone(),
        health: health().clone(),
        update: crate::update::view(),
        license: crate::license::view(),
    }
}

#[tauri::command]
pub fn get_state(model: Shared) -> Snapshot {
    snapshot(&model)
}

#[tauri::command]
pub fn set_layout_enabled(model: Shared, key: String, enabled: bool) -> Result<Snapshot, String> {
    model.set_layout_enabled(&key, enabled)?;
    Ok(snapshot(&model))
}

#[tauri::command]
pub fn move_layout(model: Shared, key: String, delta: i32) -> Result<Snapshot, String> {
    model.move_layout(&key, delta)?;
    Ok(snapshot(&model))
}

#[tauri::command]
pub fn set_flag(model: Shared, flag: Flag, value: bool) -> Result<Snapshot, String> {
    model.set_flag(flag, value)?;
    Ok(snapshot(&model))
}

#[tauri::command]
pub fn set_hotkey(
    model: Shared,
    action: HotkeyAction,
    text: Option<String>,
) -> Result<Snapshot, String> {
    model.set_hotkey(action, text.as_deref())?;
    Ok(snapshot(&model))
}

#[tauri::command]
pub fn add_excluded_app(model: Shared, name: String) -> Result<Snapshot, String> {
    model.add_excluded_app(&name)?;
    Ok(snapshot(&model))
}

#[tauri::command]
pub fn remove_excluded_app(model: Shared, name: String) -> Result<Snapshot, String> {
    model.remove_excluded_app(&name)?;
    Ok(snapshot(&model))
}

#[tauri::command]
pub fn set_autostart(model: Shared, enabled: bool) -> Result<Snapshot, String> {
    model.set_autostart(enabled)?;
    Ok(snapshot(&model))
}

#[tauri::command]
pub fn running_apps() -> Vec<String> {
    crate::platform::running_apps()
}
