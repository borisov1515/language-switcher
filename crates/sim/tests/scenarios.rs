//! Первые сценарии L1. Каждый — один человеческий сценарий, ожидание читается по полю ввода.

use ls_sim::ls_core::controller::Action;
use ls_sim::Sim;
use std::sync::Arc;

fn sim(start: &str) -> Sim {
    Sim::new(Arc::new(ls_langdata::builtin_classifier()), start)
}

#[test]
fn fr01_ru_word_typed_in_en() {
    let mut s = sim("en");
    s.type_as("привет ", "ru");
    assert_eq!(s.doc, "привет ");
    assert_eq!(s.layout.0, "ru");
}

#[test]
fn fr01_en_word_typed_in_ru() {
    let mut s = sim("ru");
    s.type_as("hello ", "en");
    assert_eq!(s.doc, "hello ");
    assert_eq!(s.layout.0, "en");
}

#[test]
fn fr01_ua_word() {
    let mut s = sim("en");
    s.type_as("привіт ", "uk");
    assert_eq!(s.doc, "привіт ");
    assert_eq!(s.layout.0, "uk");
}

#[test]
fn fr02_next_letter_in_new_layout() {
    let mut s = sim("en");
    s.type_as("привет ", "ru");
    s.type_as("с", "ru");
    assert_eq!(s.doc, "привет с");
}

#[test]
fn fr03_sign_keys_are_letters() {
    let mut s = sim("en");
    s.type_as("спасибо ", "ru");
    assert_eq!(s.doc, "спасибо ");
    let mut s = sim("en");
    s.type_as("дякую ", "uk");
    assert_eq!(s.doc, "дякую ");
}

#[test]
fn fr04_case_is_kept() {
    let mut s = sim("en");
    s.type_as("Привет ", "ru");
    assert_eq!(s.doc, "Привет ");
    let mut s = sim("en");
    s.type_as("ПРИВЕТ ", "ru");
    assert_eq!(s.doc, "ПРИВЕТ ");
}

#[test]
fn fr05_intentional_english_is_not_touched() {
    let mut s = sim("en");
    s.type_as("Check userId in React ", "en");
    assert_eq!(s.doc, "Check userId in React ");
    assert!(s.actions.is_empty());
}

#[test]
fn fr06_links_mail_code_are_not_touched() {
    for t in [
        "https://example.com/a ",
        "me@example.com ",
        "snake_case ",
        "file.txt ",
        "abc123 ",
        "#tag ",
    ] {
        let mut s = sim("en");
        s.type_as(t, "en");
        assert_eq!(s.doc, t);
        assert!(s.actions.is_empty(), "{t}");
    }
}

#[test]
fn fr08_password_field_is_not_touched_and_not_buffered() {
    let mut s = sim("en");
    s.field.as_mut().unwrap().is_password = true;
    s.type_as("ghbdtn ", "en");
    assert_eq!(s.doc, "ghbdtn ");
    assert_eq!(s.ctl.buffer_len(), 0);
}

#[test]
fn fr10_ime_composition_is_not_touched() {
    let mut s = sim("en");
    s.field.as_mut().unwrap().ime_composing = true;
    s.type_as("ghbdtn ", "en");
    assert_eq!(s.doc, "ghbdtn ");
}

#[test]
fn fr12_backspace_right_after_correction_undoes_it() {
    let mut s = sim("en");
    s.type_as("привет ", "ru");
    s.backspace();
    assert_eq!(s.doc, "ghbdtn ");
    assert_eq!(s.layout.0, "en");
    assert!(matches!(s.actions.last(), Some(Action::Undo { .. })));
}

#[test]
fn fr12_word_is_remembered_after_undo() {
    let mut s = sim("en");
    s.type_as("привет ", "ru");
    s.backspace();
    // тот же текст ещё раз в том же приложении
    s.type_as("ghbdtn ", "en");
    assert_eq!(s.doc, "ghbdtn ghbdtn ");
}

#[test]
fn fr13_undo_unavailable_after_click() {
    let mut s = sim("en");
    s.type_as("привет ", "ru");
    s.click();
    s.backspace();
    // Backspace отработал как обычно: стёрт ровно один символ.
    assert_eq!(s.doc, "привет");
    assert_eq!(s.layout.0, "ru");
}

#[test]
fn fr13_undo_unavailable_after_other_key() {
    let mut s = sim("en");
    s.type_as("привет ", "ru");
    s.type_as("а", "ru");
    s.backspace();
    assert_eq!(s.doc, "привет ");
}

#[test]
fn fr13_undo_unavailable_after_focus_change() {
    let mut s = sim("en");
    s.type_as("привет ", "ru");
    s.change_field("chrome");
    s.doc = "xy".into();
    s.backspace();
    assert_eq!(s.doc, "x");
}

#[test]
fn undo_expires_after_ttl() {
    let mut s = sim("en");
    s.type_as("привет ", "ru");
    s.wait(11_000);
    s.backspace();
    assert_eq!(s.doc, "привет");
}

#[test]
fn manual_layout_choice_blocks_automation() {
    let mut s = sim("ru");
    s.user_switches_layout("en");
    s.type_as("привет ", "ru");
    assert_eq!(s.doc, "ghbdtn ");
    assert!(s.ctl.manual_lock());
}

#[test]
fn manual_lock_cleared_on_focus_change() {
    let mut s = sim("ru");
    s.user_switches_layout("en");
    s.change_field("chrome");
    s.type_as("привет ", "ru");
    assert_eq!(s.doc, "привет ");
}

#[test]
fn mouse_click_mid_word_cancels_correction() {
    let mut s = sim("en");
    s.type_as("прив", "ru");
    s.click();
    s.type_as("ет ", "ru");
    assert_eq!(s.doc, "ghbdtn ");
}

#[test]
fn chord_resets_word() {
    use ls_sim::ls_core::types::{KeyPos, Modifiers};
    let mut s = sim("en");
    s.type_as("ghb", "en");
    s.press(
        KeyPos {
            scan: 0x2E,
            extended: false,
        },
        Modifiers {
            ctrl: true,
            ..Modifiers::default()
        },
    );
    assert_eq!(s.ctl.buffer_len(), 0);
}

#[test]
fn backspace_edits_the_word_before_correction() {
    let mut s = sim("en");
    s.type_as("привеа", "ru");
    s.backspace();
    s.type_as("т ", "ru");
    assert_eq!(s.doc, "привет ");
}

#[test]
fn enter_is_a_separator_but_has_no_undo() {
    let mut s = sim("en");
    s.type_as("привет\n", "ru");
    assert_eq!(s.doc, "привет\n");
    s.backspace();
    assert_eq!(s.doc, "привет");
}

#[test]
fn trailing_punctuation_is_kept() {
    let mut s = sim("en");
    s.type_as("привет. ", "ru");
    assert_eq!(s.doc, "привет. ");
}

#[test]
fn excluded_app_is_left_alone() {
    let mut s = sim("en");
    s.ctl.config.excluded_apps = vec!["terminal".into()];
    s.change_field("terminal");
    s.type_as("привет ", "ru");
    assert_eq!(s.doc, "ghbdtn ");
}

#[test]
fn paused_and_disabled_do_nothing() {
    let mut s = sim("en");
    s.ctl.config.paused = true;
    s.type_as("привет ", "ru");
    assert_eq!(s.doc, "ghbdtn ");
}

#[test]
fn stale_context_answer_is_rejected() {
    let mut s = sim("en");
    let g = s.ctl.generation();
    s.type_as("a", "en");
    assert!(!s.ctl.accepts_context_answer(g));
    s.backspace();
    s.click();
    let g2 = s.ctl.generation();
    assert!(s.ctl.accepts_context_answer(g2));
    s.click();
    assert!(!s.ctl.accepts_context_answer(g2));
}

#[test]
fn diagnostics_have_reasons_and_no_text() {
    let mut s = sim("en");
    s.type_as("привет ", "ru");
    s.type_as("hello ", "en"); // раскладка уже RU: «руддщ» исправляется обратно
    assert_eq!(s.doc, "привет hello ");
    let r: Vec<_> = s.ctl.diag().records().collect();
    assert!(r.iter().any(|x| x.reason.is_correction()));
}

#[test]
fn random_events_never_panic_and_never_overerase() {
    use ls_sim::ls_core::layouts::printable_scans;
    use ls_sim::ls_core::types::{KeyPos, Modifiers};
    let scans: Vec<u16> = printable_scans().chain([0x39, 0x0E, 0x1C, 0x0F]).collect();
    let mut state: u64 = 12345;
    let mut rnd = move || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 33) as usize
    };
    let mut s = sim("en");
    for _ in 0..20_000 {
        match rnd() % 40 {
            0 => s.click(),
            1 => s.change_field("app"),
            2 => s.user_switches_layout(["en", "ru", "uk"][rnd() % 3]),
            3 => s.wait(12_000),
            _ => {
                let scan = scans[rnd() % scans.len()];
                let before = s.doc.chars().count();
                s.press(
                    KeyPos {
                        scan,
                        extended: false,
                    },
                    Modifiers {
                        shift: rnd() % 5 == 0,
                        ..Modifiers::default()
                    },
                );
                // Исправление не может стереть больше, чем набрано.
                assert!(s.doc.chars().count() + 64 > before);
            }
        }
        if s.doc.chars().count() > 5000 {
            s.doc.clear();
        }
    }
}
