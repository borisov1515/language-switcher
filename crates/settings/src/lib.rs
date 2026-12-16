//! Настройки Typoglot: файл, список языков, горячие клавиши, программы-исключения,
//! автозапуск и расчёт плашки раскладки. Здесь нет вызовов ОС (как и в ядре, ADR-021):
//! платформенный слой подключает их через порты, окно настроек — через `Model`.

pub mod apps;
pub mod autostart;
pub mod badge;
pub mod hotkey;
pub mod layouts;
pub mod license;
pub mod model;
pub mod service;
pub mod store;
pub mod update;

pub use autostart::{Autostart, AutostartState};
pub use hotkey::{Hotkey, Key};
pub use layouts::{InstalledLayout, LayoutRow, SavedLayout};
pub use model::{HotkeyAction, Hotkeys, Settings};
pub use service::{Flag, Model, UiState};
pub use store::SettingsStore;
