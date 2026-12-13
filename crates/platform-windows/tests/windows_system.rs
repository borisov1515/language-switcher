//! Проверки каталога клавиатур, автозапуска и горячих клавиш на настоящем Windows.
#![cfg(windows)]

use ls_platform_windows::autostart::RegistryAutostart;
use ls_platform_windows::hotkeys::HotkeyService;
use ls_platform_windows::{apps, keyboards};
use ls_settings::{Autostart, AutostartState, Hotkey, HotkeyAction, Hotkeys};
use std::sync::mpsc::channel;
use std::time::Duration;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
    VIRTUAL_KEY,
};

#[test]
fn installed_keyboards_are_listed_with_language_and_stable_keys() {
    let list = keyboards::installed();
    assert!(!list.is_empty(), "система не отдала ни одной клавиатуры");
    for l in &list {
        assert!(!l.key.is_empty() && !l.name.is_empty(), "{l:?}");
        assert_eq!(l.id.0.len(), 8, "идентификатор раскладки — 8 цифр: {l:?}");
    }
    assert!(
        list.iter().any(|l| l.lang == "en"),
        "нет английской клавиатуры: {list:?}"
    );
    let keys: Vec<_> = list.iter().map(|l| l.key.clone()).collect();
    let mut dedup = keys.clone();
    dedup.sort();
    dedup.dedup();
    assert_eq!(keys.len(), dedup.len(), "ключи не должны повторяться");
    // Повторный вызов даёт тот же список: ключи устойчивы.
    assert_eq!(
        keys,
        keyboards::installed()
            .into_iter()
            .map(|l| l.key)
            .collect::<Vec<_>>()
    );
}

#[test]
fn well_known_layouts_get_readable_names() {
    // US-раскладка есть на любой Windows; для неё должна находиться запись в реестре.
    let us = keyboards::describe(0x0409_0409);
    assert_eq!(us.key, "00000409");
    assert_eq!(us.lang, "en");
    assert!(!us.name.starts_with("Раскладка "), "имя не найдено: {us:?}");
    let ru = keyboards::describe(0x0419_0419);
    assert_eq!((ru.key.as_str(), ru.lang.as_str()), ("00000419", "ru"));
    let uk = keyboards::describe(0x0422_0422);
    assert_eq!((uk.key.as_str(), uk.lang.as_str()), ("00000422", "uk"));
}

#[test]
fn active_layout_can_be_read_when_a_window_has_focus() {
    // В сеансе без окна в фокусе значения нет; главное — вызов не падает.
    if let Some(a) = keyboards::active_layout() {
        assert!(!a.lang.is_empty(), "{a:?}");
    }
}

#[test]
fn running_apps_lists_only_executable_names() {
    for name in apps::running() {
        assert!(
            !name.contains('\\') && !name.to_lowercase().ends_with(".exe"),
            "{name}"
        );
    }
}

#[test]
fn autostart_roundtrip_uses_the_run_key_and_cleans_up() {
    let name = format!("TypoglotTest{}", std::process::id());
    let exe = std::env::current_exe().unwrap();
    let auto = RegistryAutostart::new(&name, &exe);
    // Путь тестовой программы в CI латинский; если нет — проверяем отказ.
    let latin = exe.to_str().is_some_and(str::is_ascii);
    if !latin {
        assert!(matches!(auto.state(), AutostartState::Unavailable(_)));
        assert!(auto.set(true).is_err());
        return;
    }
    assert_eq!(auto.state(), AutostartState::Disabled);
    auto.set(true).unwrap();
    assert_eq!(auto.state(), AutostartState::Enabled);
    // Программу «перенесли»: запись со старым путём не считается включённой.
    let moved = RegistryAutostart::new(&name, exe.with_file_name("moved.exe"));
    assert_eq!(moved.state(), AutostartState::Disabled);
    auto.set(false).unwrap();
    assert_eq!(auto.state(), AutostartState::Disabled);
    auto.set(false).unwrap();
}

#[test]
fn legacy_autostart_value_is_removed() {
    let name = format!("TypoglotLegacyTest{}", std::process::id());
    let exe = std::env::current_exe().unwrap();
    if !exe.to_str().is_some_and(str::is_ascii) {
        return;
    }
    let legacy = RegistryAutostart::new(&name, &exe);
    legacy.set(true).unwrap();
    assert_eq!(legacy.state(), AutostartState::Enabled);
    RegistryAutostart::remove_legacy(&name);
    assert_eq!(legacy.state(), AutostartState::Disabled);
    // Повторно и без записи — не ошибка.
    RegistryAutostart::remove_legacy(&name);
}

fn hk(text: &str) -> Hotkey {
    Hotkey::parse(text).unwrap()
}

fn only(action: HotkeyAction, text: &str) -> Hotkeys {
    let mut h = Hotkeys {
        toggle_pause: None,
        undo: None,
        force_fix: None,
        mark: None,
    };
    h.set(action, Some(hk(text)));
    h
}

#[test]
fn hotkey_registration_reports_conflicts() {
    let first = HotkeyService::start(|_| {}).unwrap();
    let second = HotkeyService::start(|_| {}).unwrap();
    let combo = "Ctrl+Alt+Shift+F10";
    let r1 = first.apply(only(HotkeyAction::TogglePause, combo)).unwrap();
    assert!(r1[0].1.is_ok(), "{r1:?}");
    let r2 = second.apply(only(HotkeyAction::Undo, combo)).unwrap();
    assert!(
        r2[0].1.is_err(),
        "занятое сочетание должно дать ошибку: {r2:?}"
    );
    // После снятия сочетание снова свободно.
    first
        .apply(only(HotkeyAction::TogglePause, "Ctrl+Alt+Shift+F9"))
        .unwrap();
    let r3 = second.apply(only(HotkeyAction::Undo, combo)).unwrap();
    assert!(r3[0].1.is_ok(), "{r3:?}");
}

fn key_event(vk: u16, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                ..Default::default()
            },
        },
    }
}

#[test]
fn hotkey_press_reaches_the_callback() {
    let (tx, rx) = channel();
    let service = HotkeyService::start(move |a| {
        let _ = tx.send(a);
    })
    .unwrap();
    let r = service
        .apply(only(HotkeyAction::ForceFix, "Ctrl+Alt+Shift+F8"))
        .unwrap();
    assert!(r[0].1.is_ok(), "{r:?}");
    let seq = [
        key_event(0x11, false),
        key_event(0x12, false),
        key_event(0x10, false),
        key_event(0x77, false),
        key_event(0x77, true),
        key_event(0x10, true),
        key_event(0x12, true),
        key_event(0x11, true),
    ];
    let sent = unsafe { SendInput(&seq, std::mem::size_of::<INPUT>() as i32) };
    assert_eq!(
        sent as usize,
        seq.len(),
        "SendInput не принят: нужен сеанс с рабочим столом"
    );
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(3)),
        Ok(HotkeyAction::ForceFix)
    );
}
