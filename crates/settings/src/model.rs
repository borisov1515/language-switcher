//! Файл настроек. Хранятся только выбор человека и имена программ: ни текста, ни нажатых
//! клавиш (NFR-06).

use crate::apps;
use crate::hotkey::{Hotkey, Key};
use crate::layouts::SavedLayout;
use serde::{Deserialize, Deserializer, Serialize};

/// Версия 2 (10 декабря 2026): отмена по Backspace выключена по умолчанию.
pub const SETTINGS_VERSION: u32 = 2;

/// Действия, которые можно повесить на горячую клавишу.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HotkeyAction {
    /// Включить или выключить автоматику.
    TogglePause,
    /// Отменить последнее исправление (ADR-010).
    Undo,
    /// Исправить слово у каретки принудительно.
    ForceFix,
    /// Отметить в журнале работы момент «сейчас программа сработала неправильно» (ADR-016):
    /// по отметке находят соседние записи о решениях. Текста в отметке нет.
    Mark,
}

impl HotkeyAction {
    pub const ALL: [HotkeyAction; 4] = [
        HotkeyAction::TogglePause,
        HotkeyAction::Undo,
        HotkeyAction::ForceFix,
        HotkeyAction::Mark,
    ];

    /// Подключено ли действие к работе программы. Пауза, отмена и отметка в журнале работают;
    /// принудительное исправление сохраняется, но не регистрируется в системе, чтобы не отнимать
    /// у программ клавишу без пользы.
    pub fn wired(self) -> bool {
        matches!(
            self,
            HotkeyAction::TogglePause | HotkeyAction::Undo | HotkeyAction::Mark
        )
    }

    pub fn title(self) -> &'static str {
        match self {
            HotkeyAction::TogglePause => "Пауза автоматики",
            HotkeyAction::Undo => "Отменить исправление",
            HotkeyAction::ForceFix => "Исправить принудительно",
            HotkeyAction::Mark => "Отметить: сейчас сработало неправильно",
        }
    }
}

/// Лишняя или испорченная запись в файле не должна ломать остальные настройки: непонятная
/// клавиша читается как «не назначена», о чём предупреждает `Settings::warnings`.
fn lenient_hotkey<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Hotkey>, D::Error> {
    let raw = Option::<String>::deserialize(d)?;
    Ok(raw.and_then(|s| Hotkey::parse(&s).ok()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkeys {
    #[serde(deserialize_with = "lenient_hotkey")]
    pub toggle_pause: Option<Hotkey>,
    #[serde(deserialize_with = "lenient_hotkey")]
    pub undo: Option<Hotkey>,
    #[serde(deserialize_with = "lenient_hotkey")]
    pub force_fix: Option<Hotkey>,
    #[serde(deserialize_with = "lenient_hotkey")]
    pub mark: Option<Hotkey>,
}

impl Default for Hotkeys {
    /// Отмена — Pause (ADR-010). Остальные сочетания редкие, чтобы не отнимать у программ
    /// привычные.
    fn default() -> Self {
        let ctrl_alt_shift = |c| Hotkey {
            ctrl: true,
            alt: true,
            shift: true,
            win: false,
            key: Key::Letter(c),
        };
        Hotkeys {
            toggle_pause: Some(ctrl_alt_shift('P')),
            undo: Some(Hotkey::new(Key::Pause)),
            force_fix: Some(ctrl_alt_shift('F')),
            mark: Some(ctrl_alt_shift('M')),
        }
    }
}

impl Hotkeys {
    pub fn get(&self, action: HotkeyAction) -> Option<Hotkey> {
        match action {
            HotkeyAction::TogglePause => self.toggle_pause,
            HotkeyAction::Undo => self.undo,
            HotkeyAction::ForceFix => self.force_fix,
            HotkeyAction::Mark => self.mark,
        }
    }

    pub fn set(&mut self, action: HotkeyAction, hk: Option<Hotkey>) {
        match action {
            HotkeyAction::TogglePause => self.toggle_pause = hk,
            HotkeyAction::Undo => self.undo = hk,
            HotkeyAction::ForceFix => self.force_fix = hk,
            HotkeyAction::Mark => self.mark = hk,
        }
    }

    /// Какое действие уже занимает сочетание (кроме `except`).
    pub fn owner_of(&self, hk: Hotkey, except: HotkeyAction) -> Option<HotkeyAction> {
        HotkeyAction::ALL
            .into_iter()
            .find(|a| *a != except && self.get(*a) == Some(hk))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    /// Раскладки: порядок — приоритет, `enabled` — участвует в автоматике.
    pub layouts: Vec<SavedLayout>,
    /// Функция 1: исправлять слова, набранные не в той раскладке.
    pub fix_typing: bool,
    /// Функция 2: включать язык чата до первой буквы.
    pub chat_language: bool,
    /// Backspace сразу после исправления отменяет его (ADR-010). По умолчанию выключено:
    /// отмена остаётся на горячей клавише.
    pub undo_with_backspace: bool,
    /// Исправлять слово по его началу, не дожидаясь пробела, когда начало не оставляет
    /// сомнений (ADR-038).
    pub fix_early: bool,
    /// Исправлять очевидное, даже если человек выбрал раскладку вручную (ADR-009).
    pub fix_obvious_when_locked: bool,
    pub paused: bool,
    pub hide_badge: bool,
    /// Вести журнал работы без текста (ADR-016): когда запущена, какие решения приняла, почему
    /// остановилась. По умолчанию включён; файл лежит рядом с настройками.
    pub journal: bool,
    /// Проверять, не вышла ли новая версия (ADR-045). Раз в сутки программа читает с сайта один
    /// файл с номером версии; ставит обновление только сам человек.
    pub updates: bool,
    pub autostart: bool,
    pub hotkeys: Hotkeys,
    /// Программы без автоматики: имя файла без «.exe», строчными.
    pub excluded_apps: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            version: SETTINGS_VERSION,
            layouts: Vec::new(),
            fix_typing: true,
            chat_language: true,
            undo_with_backspace: false,
            fix_early: true,
            fix_obvious_when_locked: false,
            paused: false,
            hide_badge: false,
            journal: true,
            updates: true,
            autostart: false,
            hotkeys: Hotkeys::default(),
            excluded_apps: Vec::new(),
        }
    }
}

impl Settings {
    /// Разобрать файл. Неизвестные поля игнорируются, отсутствующие берутся по умолчанию.
    pub fn from_json(text: &str) -> Result<Settings, String> {
        let mut s: Settings = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if s.version > SETTINGS_VERSION {
            return Err(format!(
                "файл настроек новее программы (версия {}, умею {SETTINGS_VERSION})",
                s.version
            ));
        }
        if s.version < 2 {
            // До версии 2 отмена по Backspace была включена по умолчанию и попадала в файл не
            // по выбору человека. Кому она нужна, включит её в настройках заново.
            s.undo_with_backspace = false;
        }
        s.normalize();
        Ok(s)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("настройки всегда сериализуются") + "\n"
    }

    /// Привести к каноническому виду и убрать противоречия.
    pub fn normalize(&mut self) {
        self.version = SETTINGS_VERSION;
        self.excluded_apps = apps::canonical(&self.excluded_apps);
        // Одно сочетание на два действия: оставляем у первого по списку.
        for (i, a) in HotkeyAction::ALL.iter().enumerate() {
            if let Some(hk) = self.hotkeys.get(*a) {
                if HotkeyAction::ALL[..i]
                    .iter()
                    .any(|b| self.hotkeys.get(*b) == Some(hk))
                {
                    self.hotkeys.set(*a, None);
                }
            }
        }
        let mut seen = Vec::new();
        self.layouts.retain(|l| {
            let dup = seen.contains(&l.key);
            seen.push(l.key.clone());
            !dup
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_roundtrip_through_json() {
        let s = Settings::default();
        assert_eq!(Settings::from_json(&s.to_json()).unwrap(), s);
    }

    #[test]
    fn backspace_undo_is_off_by_default_and_the_undo_hotkey_stays() {
        let s = Settings::default();
        assert!(!s.undo_with_backspace);
        assert_eq!(s.hotkeys.undo.unwrap().to_string(), "Pause");
        assert!(!Settings::from_json("{}").unwrap().undo_with_backspace);
    }

    #[test]
    fn file_of_version_1_gets_backspace_undo_switched_off() {
        // В версии 1 отмена по Backspace была включена по умолчанию и записывалась в файл.
        let s = Settings::from_json(r#"{"version": 1, "undo_with_backspace": true}"#).unwrap();
        assert!(!s.undo_with_backspace);
        assert_eq!(s.version, SETTINGS_VERSION);
    }

    #[test]
    fn file_of_version_2_keeps_backspace_undo_switched_on_by_the_owner() {
        let s = Settings::from_json(r#"{"version": 2, "undo_with_backspace": true}"#).unwrap();
        assert!(s.undo_with_backspace);
    }

    #[test]
    fn default_hotkeys_are_valid_and_distinct() {
        let h = Hotkeys::default();
        let all: Vec<_> = HotkeyAction::ALL
            .iter()
            .map(|a| h.get(*a).unwrap())
            .collect();
        for hk in &all {
            hk.validate().unwrap();
        }
        for (i, a) in all.iter().enumerate() {
            assert!(!all[i + 1..].contains(a));
        }
        assert_eq!(h.undo.unwrap().to_string(), "Pause");
    }

    #[test]
    fn missing_fields_take_defaults_and_unknown_are_ignored() {
        let s = Settings::from_json(r#"{"hide_badge": true, "future_option": 5}"#).unwrap();
        assert!(s.hide_badge && s.fix_typing && s.chat_language);
        assert!(s.journal, "в старом файле настроек журнала нет: он включён");
        assert!(
            s.updates,
            "проверки обновлений в старом файле нет: она включена"
        );
        assert_eq!(s.hotkeys, Hotkeys::default());
    }

    #[test]
    fn broken_hotkey_does_not_lose_other_settings() {
        let s = Settings::from_json(
            r#"{"paused": true, "hotkeys": {"undo": "Ctrl+", "toggle_pause": "Ctrl+Alt+F9"}}"#,
        )
        .unwrap();
        assert!(s.paused);
        assert_eq!(s.hotkeys.undo, None);
        assert_eq!(s.hotkeys.toggle_pause, Hotkey::parse("Ctrl+Alt+F9").ok());
        assert_eq!(s.hotkeys.force_fix, Hotkeys::default().force_fix);
        // Файл настроек старше отметки «сработало неправильно»: клавиша берётся по умолчанию.
        assert_eq!(s.hotkeys.mark, Hotkey::parse("Ctrl+Alt+Shift+M").ok());
        assert!(HotkeyAction::Mark.wired());
    }

    #[test]
    fn duplicated_hotkey_is_dropped_from_the_later_action() {
        let s = Settings::from_json(
            r#"{"hotkeys": {"toggle_pause": "Ctrl+Alt+F9", "undo": "Ctrl+Alt+F9"}}"#,
        )
        .unwrap();
        assert!(s.hotkeys.toggle_pause.is_some());
        assert_eq!(s.hotkeys.undo, None);
    }

    #[test]
    fn newer_file_is_refused_not_overwritten() {
        assert!(Settings::from_json(r#"{"version": 99}"#).is_err());
        assert!(Settings::from_json("не json").is_err());
    }

    #[test]
    fn app_list_is_normalized_on_load() {
        let s = Settings::from_json(r#"{"excluded_apps": ["Zoom.exe", "zoom", "", "A"]}"#).unwrap();
        assert_eq!(s.excluded_apps, ["a", "zoom"]);
    }
}
