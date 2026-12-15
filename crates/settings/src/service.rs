//! Модель окна настроек: всё, что окно может спросить и изменить. Окно (Tauri) только
//! передаёт вызовы сюда, поэтому логика проверяется тестами без окна и без Windows.

use crate::apps;
use crate::autostart::{exit_code, Autostart, AutostartState, SetupCommand};
use crate::hotkey::Hotkey;
use crate::layouts::{self, InstalledLayout, LayoutRow};
use crate::model::HotkeyAction;
use crate::store::SettingsStore;
use ls_core::controller::Config;
use ls_core::types::LayoutId;
use serde::Serialize;
use std::sync::{Arc, Mutex};

type DictCheck = dyn Fn(&str) -> bool + Send + Sync;

/// Простой флаг функции, который можно включить или выключить одной командой.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Flag {
    FixTyping,
    ChatLanguage,
    UndoWithBackspace,
    FixEarly,
    FixObviousWhenLocked,
    Paused,
    HideBadge,
    Journal,
    Updates,
}

#[derive(Debug, Clone, Serialize)]
pub struct HotkeyView {
    pub action: HotkeyAction,
    pub title: &'static str,
    /// Текущее сочетание, `None` — не назначено.
    pub value: Option<String>,
    pub default: Option<String>,
    /// Действие уже работает; иначе сочетание только сохраняется.
    pub wired: bool,
    /// Система не дала зарегистрировать сочетание: причина для человека.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UiState {
    pub layouts: Vec<LayoutRow>,
    pub fix_typing: bool,
    pub chat_language: bool,
    pub undo_with_backspace: bool,
    pub fix_early: bool,
    pub fix_obvious_when_locked: bool,
    pub paused: bool,
    pub hide_badge: bool,
    pub journal: bool,
    pub updates: bool,
    pub hotkeys: Vec<HotkeyView>,
    pub excluded_apps: Vec<String>,
    pub autostart: AutostartState,
    /// Где лежит файл настроек (для кнопки «Показать файл»).
    pub settings_path: String,
}

pub struct Model {
    store: Arc<SettingsStore>,
    installed: Mutex<Vec<InstalledLayout>>,
    has_dictionary: Arc<DictCheck>,
    autostart: Arc<dyn Autostart>,
    hotkey_problems: Mutex<Vec<(HotkeyAction, String)>>,
}

impl Model {
    pub fn new(
        store: Arc<SettingsStore>,
        installed: Vec<InstalledLayout>,
        has_dictionary: Arc<DictCheck>,
        autostart: Arc<dyn Autostart>,
    ) -> Self {
        Model {
            store,
            installed: Mutex::new(installed),
            has_dictionary,
            autostart,
            hotkey_problems: Mutex::new(Vec::new()),
        }
    }

    /// Платформа сообщает, какие сочетания не удалось зарегистрировать. `true`, если список
    /// изменился.
    pub fn set_hotkey_problems(&self, problems: Vec<(HotkeyAction, String)>) -> bool {
        let mut cur = self
            .hotkey_problems
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if *cur == problems {
            return false;
        }
        *cur = problems;
        true
    }

    pub fn store(&self) -> &Arc<SettingsStore> {
        &self.store
    }

    fn installed(&self) -> Vec<InstalledLayout> {
        self.installed
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Платформенный слой сообщает, что набор клавиатур в системе изменился. `true`, если список
    /// действительно другой.
    pub fn set_installed(&self, installed: Vec<InstalledLayout>) -> bool {
        let mut cur = self.installed.lock().unwrap_or_else(|e| e.into_inner());
        if *cur == installed {
            return false;
        }
        *cur = installed;
        true
    }

    fn reconcile(&self, saved: &[layouts::SavedLayout]) -> layouts::Reconciled {
        layouts::reconcile(saved, &self.installed(), &*self.has_dictionary)
    }

    /// Включённые раскладки по приоритету.
    pub fn enabled_layouts(&self) -> Vec<LayoutId> {
        self.reconcile(&self.store.get().layouts).enabled
    }

    /// Настройки для контроллера ядра.
    pub fn controller_config(&self) -> Config {
        let s = self.store.get();
        let mut c = Config::new(self.enabled_layouts());
        c.enabled = s.fix_typing;
        c.paused = s.paused;
        // Список человека дополняется программами, в которых исправление вредно всегда
        // (терминалы, удалённые рабочие столы, ADR-014).
        c.excluded_apps = apps::BUILTIN_EXCLUDED
            .iter()
            .map(|a| a.to_string())
            .chain(s.excluded_apps.iter().cloned())
            .collect();
        c.fix_obvious_when_locked = s.fix_obvious_when_locked;
        c.undo_with_backspace = s.undo_with_backspace;
        c.fix_early = s.fix_early;
        c
    }

    pub fn state(&self) -> UiState {
        let s = self.store.get();
        let rec = self.reconcile(&s.layouts);
        let defaults = crate::model::Hotkeys::default();
        let problems = self
            .hotkey_problems
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        UiState {
            layouts: rec.rows,
            fix_typing: s.fix_typing,
            chat_language: s.chat_language,
            undo_with_backspace: s.undo_with_backspace,
            fix_early: s.fix_early,
            fix_obvious_when_locked: s.fix_obvious_when_locked,
            paused: s.paused,
            hide_badge: s.hide_badge,
            journal: s.journal,
            updates: s.updates,
            hotkeys: HotkeyAction::ALL
                .iter()
                .map(|a| HotkeyView {
                    action: *a,
                    title: a.title(),
                    value: s.hotkeys.get(*a).map(|h| h.to_string()),
                    default: defaults.get(*a).map(|h| h.to_string()),
                    wired: a.wired(),
                    problem: problems
                        .iter()
                        .find(|(x, _)| x == a)
                        .map(|(_, p)| p.clone()),
                })
                .collect(),
            excluded_apps: s.excluded_apps.clone(),
            autostart: self.autostart.state(),
            settings_path: self.store.path().display().to_string(),
        }
    }

    /// Сохранить порядок и признаки, найденные в системе: после этого новые клавиатуры
    /// перестают считаться «новыми».
    pub fn acknowledge_layouts(&self) -> Result<(), String> {
        self.store
            .update(|s| {
                s.layouts = self.reconcile(&s.layouts).saved;
                Ok::<_, String>(())
            })
            .map(|_| ())
    }

    pub fn set_layout_enabled(&self, key: &str, enabled: bool) -> Result<UiState, String> {
        self.store.update(|s| {
            s.layouts = self.reconcile(&s.layouts).saved;
            if layouts::set_enabled(&mut s.layouts, key, enabled) {
                Ok(())
            } else {
                Err(format!("раскладка «{key}» не найдена"))
            }
        })?;
        Ok(self.state())
    }

    /// `delta` = -1 — выше (раньше в приоритете), +1 — ниже.
    pub fn move_layout(&self, key: &str, delta: i32) -> Result<UiState, String> {
        let installed = self.installed();
        let keys: Vec<&str> = installed.iter().map(|i| i.key.as_str()).collect();
        self.store.update(|s| {
            s.layouts = self.reconcile(&s.layouts).saved;
            // Двигаем среди видимых строк; на краю списка это не ошибка, просто ничего не меняется.
            layouts::move_layout(&mut s.layouts, &keys, key, delta);
            Ok::<_, String>(())
        })?;
        Ok(self.state())
    }

    pub fn set_flag(&self, flag: Flag, value: bool) -> Result<UiState, String> {
        self.store.update(|s| {
            match flag {
                Flag::FixTyping => s.fix_typing = value,
                Flag::ChatLanguage => s.chat_language = value,
                Flag::UndoWithBackspace => s.undo_with_backspace = value,
                Flag::FixEarly => s.fix_early = value,
                Flag::FixObviousWhenLocked => s.fix_obvious_when_locked = value,
                Flag::Paused => s.paused = value,
                Flag::HideBadge => s.hide_badge = value,
                Flag::Journal => s.journal = value,
                Flag::Updates => s.updates = value,
            }
            Ok::<_, String>(())
        })?;
        Ok(self.state())
    }

    pub fn toggle_pause(&self) -> Result<UiState, String> {
        let now = self.store.get().paused;
        self.set_flag(Flag::Paused, !now)
    }

    /// Назначить сочетание (`None` или пустая строка — снять).
    pub fn set_hotkey(&self, action: HotkeyAction, text: Option<&str>) -> Result<UiState, String> {
        let parsed = match text.map(str::trim).filter(|t| !t.is_empty()) {
            Some(t) => Some(Hotkey::parse(t)?),
            None => None,
        };
        self.store.update(|s| {
            if let Some(hk) = parsed {
                if let Some(other) = s.hotkeys.owner_of(hk, action) {
                    return Err(format!("«{hk}» уже занято: {}", other.title()));
                }
            }
            s.hotkeys.set(action, parsed);
            Ok::<_, String>(())
        })?;
        Ok(self.state())
    }

    pub fn add_excluded_app(&self, input: &str) -> Result<UiState, String> {
        self.store.update(|s| {
            apps::add_app(&mut s.excluded_apps, input)?;
            Ok::<_, String>(())
        })?;
        Ok(self.state())
    }

    pub fn remove_excluded_app(&self, input: &str) -> Result<UiState, String> {
        self.store.update(|s| {
            apps::remove_app(&mut s.excluded_apps, input);
            Ok::<_, String>(())
        })?;
        Ok(self.state())
    }

    /// Включить или выключить автозапуск. Сначала система, потом настройка: если реестр отказал,
    /// настройка остаётся прежней и человек видит причину.
    pub fn set_autostart(&self, enabled: bool) -> Result<UiState, String> {
        self.autostart.set(enabled)?;
        self.store.update(|s| {
            s.autostart = enabled;
            Ok::<_, String>(())
        })?;
        Ok(self.state())
    }

    /// Выполнить команду установщика (`--autostart on|off|query`) и вернуть код выхода
    /// (`autostart::exit_code`). Ответ на `query`: что человек выбрал раньше. Выбор в диспетчере
    /// задач («выключено») считается выбором «нет»; запись в реестре без файла настроек (копия,
    /// которую запускали до установщика) — выбором «да».
    pub fn run_setup_command(&self, command: SetupCommand) -> i32 {
        match command {
            SetupCommand::Set(enabled) => {
                // Файл пишется всегда: выбор «нет» при первой установке совпадает со значением
                // по умолчанию, и без файла следующая установка сочла бы, что выбора не было.
                match self
                    .set_autostart(enabled)
                    .and_then(|_| self.store.persist())
                {
                    Ok(()) => exit_code::OK,
                    Err(_) => exit_code::FAILED,
                }
            }
            SetupCommand::Query => match self.autostart.state() {
                AutostartState::BlockedBySystem(_) => exit_code::NOT_WANTED,
                AutostartState::Enabled => exit_code::WANTED,
                _ if self.store.get().autostart => exit_code::WANTED,
                _ if self.store.path().exists() => exit_code::NOT_WANTED,
                _ => exit_code::NEVER_SET,
            },
        }
    }

    /// При старте: если автозапуск включён в настройках, а запись в системе потерялась или
    /// указывает на старое место (программу перенесли или обновили), записать заново.
    pub fn repair_autostart(&self) {
        if self.store.get().autostart && self.autostart.state() == AutostartState::Disabled {
            let _ = self.autostart.set(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    struct FakeAutostart {
        on: AtomicBool,
        fail: AtomicBool,
    }

    impl Autostart for FakeAutostart {
        fn state(&self) -> AutostartState {
            if self.on.load(Ordering::SeqCst) {
                AutostartState::Enabled
            } else {
                AutostartState::Disabled
            }
        }
        fn set(&self, enabled: bool) -> Result<(), String> {
            if self.fail.load(Ordering::SeqCst) {
                return Err("реестр недоступен".into());
            }
            self.on.store(enabled, Ordering::SeqCst);
            Ok(())
        }
    }

    fn inst(key: &str, lang: &str) -> InstalledLayout {
        InstalledLayout {
            key: key.into(),
            id: LayoutId(format!("hkl-{key}")),
            lang: lang.into(),
            name: key.into(),
        }
    }

    fn model(tag: &str) -> (Model, Arc<FakeAutostart>) {
        let dir = std::env::temp_dir().join(format!("ls-model-test-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (store, _) = SettingsStore::open(dir.join("settings.json"));
        let auto = Arc::new(FakeAutostart {
            on: AtomicBool::new(false),
            fail: AtomicBool::new(false),
        });
        let m = Model::new(
            Arc::new(store),
            vec![
                inst("ru", "ru"),
                inst("en", "en"),
                inst("uk", "uk"),
                inst("de", "de"),
            ],
            Arc::new(|l| matches!(l, "en" | "ru" | "uk")),
            auto.clone(),
        );
        (m, auto)
    }

    fn order(st: &UiState) -> Vec<&str> {
        st.layouts.iter().map(|l| l.key.as_str()).collect()
    }

    #[test]
    fn first_state_lists_system_keyboards_en_ru_ua_first() {
        let (m, _) = model("first");
        let st = m.state();
        assert_eq!(order(&st), ["en", "ru", "uk", "de"]);
        assert_eq!(
            m.enabled_layouts(),
            [
                LayoutId("hkl-en".into()),
                LayoutId("hkl-ru".into()),
                LayoutId("hkl-uk".into())
            ]
        );
    }

    #[test]
    fn user_priority_goes_to_the_controller_config() {
        let (m, _) = model("prio");
        m.move_layout("uk", -1).unwrap(); // en, uk, ru, de
        m.set_layout_enabled("de", true).unwrap();
        m.set_layout_enabled("en", false).unwrap();
        let c = m.controller_config();
        let want: Vec<LayoutId> = ["uk", "ru", "de"]
            .iter()
            .map(|k| LayoutId(format!("hkl-{k}")))
            .collect();
        assert_eq!(c.layouts, want);
        assert!(c.enabled && !c.paused);
    }

    #[test]
    fn new_keyboard_appears_without_restart() {
        let (m, _) = model("hotplug");
        m.set_layout_enabled("ru", false).unwrap();
        let mut now = m.installed();
        now.push(inst("pl", "pl"));
        assert!(m.set_installed(now.clone()));
        assert!(!m.set_installed(now), "тот же список — не изменение");
        let st = m.state();
        let pl = st.layouts.iter().find(|l| l.key == "pl").unwrap();
        assert!(pl.is_new && !pl.enabled && !pl.has_dictionary);
        assert!(
            !st.layouts.iter().find(|l| l.key == "ru").unwrap().enabled,
            "выбор пользователя цел"
        );
        m.acknowledge_layouts().unwrap();
        assert!(!m.state().layouts.iter().any(|l| l.is_new));
    }

    #[test]
    fn flags_apply_immediately_and_notify_subscribers() {
        let (m, _) = model("flags");
        let rx = m.store().subscribe();
        m.set_flag(Flag::HideBadge, true).unwrap();
        assert!(rx.try_recv().unwrap().hide_badge);
        m.toggle_pause().unwrap();
        assert!(m.state().paused && m.controller_config().paused);
        m.set_flag(Flag::FixTyping, false).unwrap();
        assert!(!m.controller_config().enabled);
    }

    #[test]
    fn fixing_before_the_space_is_on_by_default_and_can_be_switched_off() {
        // ADR-038: исправление по началу слова, не дожидаясь пробела.
        let (m, _) = model("early");
        assert!(m.state().fix_early && m.controller_config().fix_early);
        let flag: Flag = serde_json::from_str("\"fix_early\"").unwrap();
        m.set_flag(flag, false).unwrap();
        assert!(!m.state().fix_early && !m.controller_config().fix_early);
    }

    #[test]
    fn settings_file_without_the_new_flag_keeps_fixing_before_the_space() {
        let s: crate::model::Settings = serde_json::from_str(r#"{"fix_typing":true}"#).unwrap();
        assert!(s.fix_early);
    }

    #[test]
    fn hotkey_validation_and_conflicts() {
        let (m, _) = model("hotkeys");
        assert!(m.set_hotkey(HotkeyAction::Undo, Some("A")).is_err());
        assert!(m.set_hotkey(HotkeyAction::Undo, Some("мусор")).is_err());
        let taken = m.state().hotkeys[0].value.clone().unwrap();
        let err = m.set_hotkey(HotkeyAction::Undo, Some(&taken)).unwrap_err();
        assert!(err.contains("уже занято"), "{err}");
        let st = m
            .set_hotkey(HotkeyAction::Undo, Some("ctrl+alt+u"))
            .unwrap();
        assert_eq!(st.hotkeys[1].value.as_deref(), Some("Ctrl+Alt+U"));
        let st = m.set_hotkey(HotkeyAction::Undo, Some("  ")).unwrap();
        assert_eq!(st.hotkeys[1].value, None, "пустая строка снимает сочетание");
    }

    #[test]
    fn hotkey_problems_are_shown_on_the_row() {
        let (m, _) = model("problems");
        assert!(m.set_hotkey_problems(vec![(HotkeyAction::TogglePause, "занято".into())]));
        assert!(!m.set_hotkey_problems(vec![(HotkeyAction::TogglePause, "занято".into())]));
        let st = m.state();
        assert_eq!(st.hotkeys[0].problem.as_deref(), Some("занято"));
        assert_eq!(st.hotkeys[1].problem, None);
        assert!(st.hotkeys[0].wired && st.hotkeys[1].wired && !st.hotkeys[2].wired);
    }

    #[test]
    fn excluded_apps_feed_the_controller() {
        let (m, _) = model("apps");
        m.add_excluded_app("C:\\Program Files\\Zoom\\Zoom.exe")
            .unwrap();
        m.add_excluded_app("Notepad").unwrap();
        assert!(m.add_excluded_app("").is_err());
        let excluded = m.controller_config().excluded_apps;
        assert!(excluded.ends_with(&["notepad".to_string(), "zoom".to_string()]));
        // Встроенный список (терминалы, удалённые столы) действует всегда, но в настройках и в
        // файле его нет.
        assert!(excluded.iter().any(|a| a == "windowsterminal"));
        assert_eq!(m.state().excluded_apps, ["notepad", "zoom"]);
        m.remove_excluded_app("zoom.exe").unwrap();
        assert_eq!(m.state().excluded_apps, ["notepad"]);
    }

    #[test]
    fn autostart_changes_system_first_and_reports_failure() {
        let (m, auto) = model("auto");
        assert_eq!(m.state().autostart, AutostartState::Disabled);
        m.set_autostart(true).unwrap();
        assert_eq!(m.state().autostart, AutostartState::Enabled);
        assert!(m.store().get().autostart);
        auto.fail.store(true, Ordering::SeqCst);
        assert!(m.set_autostart(false).unwrap_err().contains("реестр"));
        assert!(
            m.store().get().autostart,
            "при отказе системы настройка не меняется"
        );
    }

    #[test]
    fn installer_learns_the_earlier_choice_and_sets_a_new_one() {
        let (m, auto) = model("setup");
        // Первая установка: файла настроек нет, записи в системе нет.
        assert_eq!(
            m.run_setup_command(SetupCommand::Query),
            exit_code::NEVER_SET
        );
        // «Нет» при первой установке запоминается, хотя совпадает со значением по умолчанию.
        assert_eq!(m.run_setup_command(SetupCommand::Set(false)), exit_code::OK);
        assert!(m.store().path().exists());
        assert_eq!(
            m.run_setup_command(SetupCommand::Query),
            exit_code::NOT_WANTED
        );
        assert_eq!(m.run_setup_command(SetupCommand::Set(true)), exit_code::OK);
        assert_eq!(auto.state(), AutostartState::Enabled);
        assert_eq!(m.run_setup_command(SetupCommand::Query), exit_code::WANTED);
        // Удаление перед установкой стирает запись в системе, а настройка остаётся: это «да».
        auto.on.store(false, Ordering::SeqCst);
        assert_eq!(m.run_setup_command(SetupCommand::Query), exit_code::WANTED);
        // Система отказала: установщик получает ошибку, настройка не меняется.
        auto.fail.store(true, Ordering::SeqCst);
        assert_eq!(
            m.run_setup_command(SetupCommand::Set(false)),
            exit_code::FAILED
        );
        assert!(m.store().get().autostart);
    }

    #[test]
    fn registry_entry_without_settings_file_counts_as_chosen() {
        let (m, auto) = model("setup-legacy");
        auto.on.store(true, Ordering::SeqCst);
        assert_eq!(m.run_setup_command(SetupCommand::Query), exit_code::WANTED);
    }

    #[test]
    fn autostart_is_repaired_when_the_registry_entry_is_gone() {
        let (m, auto) = model("repair");
        m.set_autostart(true).unwrap();
        auto.on.store(false, Ordering::SeqCst);
        m.repair_autostart();
        assert_eq!(auto.state(), AutostartState::Enabled);
        // Если человек сам выключил автозапуск в нашей настройке, не включаем.
        m.set_autostart(false).unwrap();
        m.repair_autostart();
        assert_eq!(auto.state(), AutostartState::Disabled);
    }

    #[test]
    fn unknown_layout_key_is_an_error() {
        let (m, _) = model("unknown");
        assert!(m.set_layout_enabled("zz", true).is_err());
    }

    #[test]
    fn state_serializes_for_the_window() {
        let (m, _) = model("json");
        let v = serde_json::to_value(m.state()).unwrap();
        assert_eq!(v["layouts"][0]["label"], "EN");
        assert_eq!(v["autostart"]["status"], "disabled");
        assert_eq!(v["hotkeys"][1]["action"], "undo");
    }
}
