//! Всё, что зависит от ОС. На Windows — настоящие вызовы; на других системах заглушки, чтобы
//! код окна и трея собирался (платформенный слой macOS — веха M7).

use ls_platform_windows::diaglog;
pub use ls_platform_windows::diaglog::PrevEnd;
use ls_settings::badge::{ActiveLayout, BadgeContent, BadgeStyle};
use ls_settings::{Autostart, Hotkeys, InstalledLayout, Model};
use std::path::PathBuf;
use std::sync::Arc;

pub use ls_settings::HotkeyAction;

/// Папка данных программы. До переименования (ADR-029) называлась `LanguageSwitcher`.
const DATA_DIR: &str = "Typoglot";
const LEGACY_DATA_DIR: &str = "LanguageSwitcher";

fn data_base() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
}

/// Файл настроек: `%LOCALAPPDATA%\Typoglot\settings.json` (путь только латиницей, ADR-019).
/// Если его ещё нет, а есть файл под рабочим именем, копирует старый файл на новое место:
/// настройки, в том числе включённый автозапуск, переживают переименование.
pub fn settings_path() -> PathBuf {
    let base = data_base();
    let path = base.join(DATA_DIR).join("settings.json");
    migrate_legacy_settings(&base.join(LEGACY_DATA_DIR).join("settings.json"), &path);
    path
}

/// Файл лицензии (ADR-046): `%LOCALAPPDATA%\Typoglot\license.json`.
pub fn license_path() -> PathBuf {
    data_base().join(DATA_DIR).join("license.json")
}

/// Журнал работы, который программа ведёт сама (ADR-016):
/// `%LOCALAPPDATA%\Typoglot\journal\typoglot.jsonl`. В нём только коды и числа, текста нет.
pub fn journal_path() -> PathBuf {
    data_base()
        .join(DATA_DIR)
        .join("journal")
        .join("typoglot.jsonl")
}

/// Где и как вести журнал в этом запуске.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalPlan {
    pub path: PathBuf,
    /// Файл с пределом размера и одним прошлым файлом; `false` — журнал для опытов, заданный
    /// ключом запуска: один файл без предела.
    pub rotating: bool,
}

/// Журнал по настройке и ключам запуска. Ключ `--diag-log <путь>` (или переменная
/// `LS_DIAG_LOG`) задаёт свой файл и действует, даже если журнал выключен в настройках:
/// так запускают стенды. `None` — журнал не ведётся.
pub fn journal_plan(enabled: bool) -> Option<JournalPlan> {
    journal_plan_from(diag_log_path(), enabled, journal_path())
}

fn journal_plan_from(key: Option<PathBuf>, enabled: bool, own: PathBuf) -> Option<JournalPlan> {
    match key {
        Some(path) => Some(JournalPlan {
            path,
            rotating: false,
        }),
        None => enabled.then_some(JournalPlan {
            path: own,
            rotating: true,
        }),
    }
}

/// Чем закончился прошлый запуск, по журналу. Вызывать до запуска исправления набора: оно
/// начинает писать в тот же файл.
pub fn previous_end(plan: Option<&JournalPlan>) -> PrevEnd {
    plan.map_or(PrevEnd::First, |p| diaglog::previous_end(&p.path))
}

/// Записывать сбои программы рядом с журналом (место в коде и время, без текста). Журнала
/// нет — записей о сбоях тоже нет.
pub fn record_crashes(plan: Option<&JournalPlan>) {
    ls_platform_windows::crash::record(
        plan.map(|p| diaglog::crash_path(&p.path)),
        env!("CARGO_PKG_VERSION"),
    );
}

/// Копирует, а не переносит: старый файл остаётся, если что-то пойдёт не так.
fn migrate_legacy_settings(legacy: &std::path::Path, path: &std::path::Path) {
    if path.exists() || !legacy.is_file() {
        return;
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::copy(legacy, path);
}

#[cfg(windows)]
mod imp {
    use super::*;
    use ls_platform_windows::autostart::RegistryAutostart;
    use ls_platform_windows::badge::BadgeWindow;
    use ls_platform_windows::engine::{Chord, EngineConfig};
    use ls_platform_windows::hotkeys::HotkeyService;
    use ls_platform_windows::service::{Journal, TypingService};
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
        // Запись автозапуска под рабочим именем больше не нужна: если автозапуск был включён,
        // настройки перенесены, и repair_autostart заведёт запись под новым именем.
        RegistryAutostart::remove_legacy(RegistryAutostart::LEGACY_VALUE_NAME);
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

        /// Что сделать, когда Windows завершает сеанс (выключение, выход из системы).
        pub fn on_session_end(&self, f: impl Fn() + Send + 'static) {
            self.0.on_session_end(f);
        }
    }

    fn journal(plan: Option<JournalPlan>) -> Option<Journal> {
        plan.map(|p| {
            if p.rotating {
                Journal::rotating(p.path)
            } else {
                Journal::plain(p.path)
            }
        })
    }

    /// Настройки для потока контроллера: решения ядра и горячие клавиши, нажатия которых ядру
    /// не показываются.
    fn engine_config(model: &Model) -> EngineConfig {
        let mut cfg = EngineConfig::new(model.controller_config());
        let settings = model.store().get();
        // Язык до первой буквы (функция 2, FR-21: включается отдельно от исправления набора).
        cfg.chat.enabled = settings.chat_language;
        let hotkeys = settings.hotkeys;
        cfg.hotkeys = HotkeyAction::ALL
            .into_iter()
            .filter(|a| a.wired())
            .filter_map(|a| hotkeys.get(a))
            .map(|hk| Chord {
                vk: hk.key.windows_vk() as u8,
                ctrl: hk.ctrl,
                alt: hk.alt,
                shift: hk.shift,
                win: hk.win,
            })
            .collect();
        cfg
    }

    /// Исправление слов, набранных не в той раскладке (функция 1), и язык до первой буквы
    /// (функция 2): обе работают в одном потоке контроллера.
    pub struct Typing(TypingService);

    impl Typing {
        /// `plan` — журнал работы (коды причин без текста); `None` — не вести.
        pub fn start(model: &Model, plan: Option<JournalPlan>) -> Result<Typing, String> {
            let classifier = Arc::new(ls_langdata::builtin_classifier());
            TypingService::start_with(classifier, engine_config(model), journal(plan)).map(Typing)
        }

        /// Горячая клавиша «сейчас сработало неправильно»: отметка в журнале работы.
        pub fn mark(&self) {
            self.0.mark();
        }

        /// Шаг другой части программы в журнал работы: только постоянные коды.
        pub fn note(&self, ev: &'static str, what: &'static str) {
            self.0.note(ev, what);
        }

        /// Журнал включён или выключен в настройках: действует сразу.
        pub fn set_journal(&self, plan: Option<JournalPlan>) {
            self.0.set_journal(journal(plan));
        }

        /// Завершить работу, записав в журнал причину (`quit`, `session_end`, `exit`).
        pub fn shutdown(&self, why: &'static str) {
            self.0.shutdown(why);
        }

        /// Настройки изменились: применить без перезапуска (FR-21).
        pub fn apply(&self, model: &Model) {
            self.0.configure(engine_config(model));
        }

        /// Горячая клавиша «Отменить исправление».
        pub fn undo(&self) {
            self.0.undo_hotkey();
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

    /// Исправление набора есть только в Windows (платформенный слой macOS — веха M7).
    pub struct Typing;

    impl Typing {
        pub fn start(_model: &Model, _plan: Option<JournalPlan>) -> Result<Typing, String> {
            Err("исправление набора есть только в Windows".into())
        }

        pub fn apply(&self, _model: &Model) {}

        pub fn mark(&self) {}

        pub fn note(&self, _ev: &'static str, _what: &'static str) {}

        pub fn set_journal(&self, _plan: Option<JournalPlan>) {}

        pub fn shutdown(&self, _why: &'static str) {}

        pub fn undo(&self) {}
    }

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

        pub fn on_session_end(&self, _f: impl Fn() + Send + 'static) {}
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

/// Свой файл журнала для опытов и стендов: ключ запуска `--diag-log <путь>` или переменная
/// `LS_DIAG_LOG`. В журнале только коды причин, длина слова, имя программы и время (ADR-016).
fn diag_log_path() -> Option<PathBuf> {
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        if a == "--diag-log" {
            return args.next().map(PathBuf::from);
        }
    }
    std::env::var_os("LS_DIAG_LOG").map(PathBuf::from)
}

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

#[cfg(test)]
mod tests {
    use super::{journal_plan_from, migrate_legacy_settings, JournalPlan};
    use std::path::PathBuf;

    #[test]
    fn journal_follows_the_setting_and_the_launch_key_wins() {
        let own = PathBuf::from("data/Typoglot/journal/typoglot.jsonl");
        assert_eq!(
            journal_plan_from(None, true, own.clone()),
            Some(JournalPlan {
                path: own.clone(),
                rotating: true
            })
        );
        assert_eq!(journal_plan_from(None, false, own.clone()), None);
        // Стенд задаёт свой файл: он ведётся целиком и при выключенной настройке.
        for enabled in [true, false] {
            assert_eq!(
                journal_plan_from(Some("stand.jsonl".into()), enabled, own.clone()),
                Some(JournalPlan {
                    path: "stand.jsonl".into(),
                    rotating: false
                })
            );
        }
    }

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("typoglot-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn legacy_settings_are_copied_once() {
        let dir = temp_dir("migrate");
        let legacy = dir.join("LanguageSwitcher").join("settings.json");
        let path = dir.join("Typoglot").join("settings.json");
        std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        std::fs::write(&legacy, "{\"autostart\":true}").unwrap();

        migrate_legacy_settings(&legacy, &path);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "{\"autostart\":true}"
        );
        assert!(legacy.exists(), "старый файл остаётся на месте");

        // Новый файл уже есть: старый его не перезаписывает.
        std::fs::write(&path, "{}").unwrap();
        migrate_legacy_settings(&legacy, &path);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nothing_to_migrate() {
        let dir = temp_dir("fresh");
        let path = dir.join("Typoglot").join("settings.json");
        migrate_legacy_settings(&dir.join("LanguageSwitcher").join("settings.json"), &path);
        assert!(!path.exists());
    }
}
