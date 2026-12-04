//! Всё, что зависит от ОС. На Windows — настоящие вызовы; на других системах заглушки, чтобы
//! код окна и трея собирался (платформенный слой macOS — веха M7).

use ls_settings::badge::{ActiveLayout, BadgeContent, BadgeStyle};
use ls_settings::{Autostart, Hotkeys, InstalledLayout};
use std::path::PathBuf;
use std::sync::Arc;

pub use ls_settings::HotkeyAction;

/// Файл настроек: `%LOCALAPPDATA%\LanguageSwitcher\settings.json` (путь только латиницей, ADR-019).
pub fn settings_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("LanguageSwitcher").join("settings.json")
}

#[cfg(windows)]
mod imp {
    use super::*;
    use ls_platform_windows::autostart::RegistryAutostart;
    use ls_platform_windows::badge::BadgeWindow;
    use ls_platform_windows::hotkeys::HotkeyService;
    use ls_platform_windows::{apps, dpi, keyboards};

    pub fn init_process() {
        dpi::enable_per_monitor_v2();
    }

    pub fn installed_layouts() -> Vec<InstalledLayout> {
        keyboards::installed()
    }

    pub fn active_layout() -> Option<ActiveLayout> {
        keyboards::active_layout()
    }

    pub fn running_apps() -> Vec<String> {
        apps::running()
    }

    pub fn autostart() -> Arc<dyn Autostart> {
        match RegistryAutostart::for_current_exe() {
            Ok(a) => Arc::new(a),
            Err(why) => Arc::new(super::Unavailable(why)),
        }
    }

    pub struct Badge(BadgeWindow);

    impl Badge {
        pub fn start() -> Result<Badge, String> {
            BadgeWindow::spawn(BadgeStyle::default()).map(Badge)
        }

        pub fn show(&self, content: BadgeContent) {
            self.0.set_content(content);
        }
    }

    pub struct HotkeyRegistry(HotkeyService);

    impl HotkeyRegistry {
        pub fn start(on_action: impl Fn(HotkeyAction) + Send + 'static) -> Result<Self, String> {
            HotkeyService::start(on_action).map(HotkeyRegistry)
        }

        /// Зарегистрировать сочетания; вернуть, какие не удалось и почему.
        pub fn apply(&self, hotkeys: Hotkeys) -> Vec<(HotkeyAction, String)> {
            match self.0.apply(hotkeys) {
                Ok(results) => results
                    .into_iter()
                    .filter_map(|(a, r)| r.err().map(|e| (a, e)))
                    .collect(),
                Err(why) => HotkeyAction::ALL
                    .into_iter()
                    .map(|a| (a, why.clone()))
                    .collect(),
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub fn init_process() {}

    pub fn installed_layouts() -> Vec<InstalledLayout> {
        Vec::new()
    }

    pub fn active_layout() -> Option<ActiveLayout> {
        None
    }

    pub fn running_apps() -> Vec<String> {
        Vec::new()
    }

    pub fn autostart() -> Arc<dyn Autostart> {
        Arc::new(super::Unavailable(
            "автозапуск есть только в Windows".into(),
        ))
    }

    pub struct Badge;

    impl Badge {
        pub fn start() -> Result<Badge, String> {
            let _ = BadgeStyle::default();
            Ok(Badge)
        }

        pub fn show(&self, _content: BadgeContent) {}
    }

    pub struct HotkeyRegistry;

    impl HotkeyRegistry {
        pub fn start(_on_action: impl Fn(HotkeyAction) + Send + 'static) -> Result<Self, String> {
            Ok(HotkeyRegistry)
        }

        pub fn apply(&self, _hotkeys: Hotkeys) -> Vec<(HotkeyAction, String)> {
            Vec::new()
        }
    }
}

pub use imp::*;

/// Автозапуск недоступен: причина показывается в окне.
struct Unavailable(String);

impl Autostart for Unavailable {
    fn state(&self) -> ls_settings::AutostartState {
        ls_settings::AutostartState::Unavailable(self.0.clone())
    }

    fn set(&self, _enabled: bool) -> Result<(), String> {
        Err(self.0.clone())
    }
}
