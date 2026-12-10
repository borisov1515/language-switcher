//! Первые сценарии L1. Каждый — один человеческий сценарий, ожидание читается по полю ввода.

use ls_sim::ls_core::controller::Action;
use ls_sim::ls_core::diag::Reason;
use ls_sim::ls_core::layouts::{scan, BuiltinLayouts};
use ls_sim::ls_core::types::{InputEvent, KeyPos, LayoutId, Modifiers};
use ls_sim::Sim;
use std::sync::Arc;

fn sim(start: &str) -> Sim {
    Sim::new(Arc::new(ls_langdata::builtin_classifier()), start)
}

/// Симулятор без исправления по началу слова (ADR-038): для сценариев, которые проверяют
/// механику исправления на разделителе. Так по-прежнему исправляются короткие слова и слова,
/// раскладка которых по началу не ясна. Раннее исправление проверяется в `tests/early.rs`.
fn sim_late(start: &str) -> Sim {
    let mut s = sim(start);
    s.ctl.config.fix_early = false;
    s
}

/// Отмена по Backspace (ADR-010) включена в настройках. По умолчанию она выключена, и
/// отменяет только горячая клавиша.
fn bs_undo(mut s: Sim) -> Sim {
    s.ctl.config.undo_with_backspace = true;
    s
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
    let mut s = bs_undo(sim("en"));
    s.type_as("привет ", "ru");
    s.backspace();
    assert_eq!(s.doc, "ghbdtn ");
    assert_eq!(s.layout.0, "en");
    assert!(matches!(s.actions.last(), Some(Action::Undo { .. })));
}

#[test]
fn fr12_word_is_remembered_after_undo() {
    let mut s = bs_undo(sim("en"));
    s.type_as("привет ", "ru");
    s.backspace();
    // тот же текст ещё раз в том же приложении
    s.type_as("ghbdtn ", "en");
    assert_eq!(s.doc, "ghbdtn ghbdtn ");
}

#[test]
fn fr13_undo_unavailable_after_click() {
    let mut s = bs_undo(sim("en"));
    s.type_as("привет ", "ru");
    s.click();
    s.backspace();
    // Backspace отработал как обычно: стёрт ровно один символ.
    assert_eq!(s.doc, "привет");
    assert_eq!(s.layout.0, "ru");
}

#[test]
fn fr13_undo_unavailable_after_other_key() {
    let mut s = bs_undo(sim("en"));
    s.type_as("привет ", "ru");
    s.type_as("а", "ru");
    s.backspace();
    assert_eq!(s.doc, "привет ");
}

#[test]
fn fr13_undo_unavailable_after_focus_change() {
    let mut s = bs_undo(sim("en"));
    s.type_as("привет ", "ru");
    s.change_field("chrome");
    s.doc = "xy".into();
    s.backspace();
    assert_eq!(s.doc, "x");
}

#[test]
fn undo_expires_after_ttl() {
    let mut s = bs_undo(sim("en"));
    s.type_as("привет ", "ru");
    s.wait(11_000);
    s.backspace();
    assert_eq!(s.doc, "привет");
}

#[test]
fn manual_layout_choice_protects_the_next_word_only() {
    // ADR-009 (редакция 6 декабря): слово после ручного переключения не трогаем, а дальше
    // исправления работают. Иначе одно Alt+Shift выключало бы программу в чате на весь день.
    let mut s = sim("ru");
    s.user_switches_layout("en");
    s.type_as("привет ", "ru");
    assert_eq!(s.doc, "ghbdtn ");
    assert!(
        s.ctl.manual_lock(),
        "для функции 2 выбор помнится до смены поля"
    );
    assert!(!s.ctl.manual_word());
    s.type_as("привет ", "ru");
    assert_eq!(s.doc, "ghbdtn привет ");
    assert_eq!(s.layout.0, "ru");
}

#[test]
fn manual_switch_in_the_middle_of_a_word_protects_that_word() {
    let mut s = sim("en");
    s.type_as("при", "ru");
    s.user_switches_layout("ru");
    s.type_as("вет ", "ru");
    assert_eq!(s.doc, "ghbвет ", "человек сам чинит слово: не мешаем");
    s.user_switches_layout("en");
    s.type_as(" ", "ru");
    s.type_as("спасибо ", "ru");
    assert_eq!(
        s.doc, "ghbвет  cgfcb,j ",
        "первое слово после переключения не трогаем"
    );
    s.type_as("привет ", "ru");
    assert_eq!(s.doc, "ghbвет  cgfcb,j привет ");
}

#[test]
fn manually_switched_word_is_not_fixed_together_with_the_next_one() {
    let mut s = sim("ru");
    s.user_switches_layout("en");
    s.type_as("d ", "en");
    s.type_as("привет ", "ru");
    assert_eq!(s.doc, "d привет ");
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
fn late_news_of_another_field_keeps_the_word_and_ends_the_manual_choice() {
    let mut s = sim("ru");
    s.user_switches_layout("en");
    s.type_as("при", "ru");
    s.field_entered();
    s.type_as("вет ", "ru");
    assert_eq!(s.doc, "привет ");
    assert!(!s.ctl.manual_lock());
}

#[test]
fn mouse_click_mid_word_cancels_correction() {
    let mut s = sim_late("en");
    s.type_as("прив", "ru");
    s.click();
    s.type_as("ет ", "ru");
    assert_eq!(s.doc, "ghbdtn ");
}

#[test]
fn chord_resets_word() {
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
    let mut s = bs_undo(sim("en"));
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
    let mut s = bs_undo(sim("en"));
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

/// Клавиши раскладки `meant` поданы ядру напрямую, мимо «исполнителя»: так ведёт себя платформа,
/// которая не задержала ввод на время перенабора. Возвращает действия ядра.
fn leak(s: &mut Sim, text: &str, meant: &str) -> Vec<Action> {
    let meant = LayoutId(meant.to_string());
    let mut out = Vec::new();
    for ch in text.chars() {
        let (pos, mods) = match ch {
            ' ' => (
                KeyPos {
                    scan: scan::SPACE,
                    extended: false,
                },
                Modifiers::default(),
            ),
            c => BuiltinLayouts::reverse(&meant, c).unwrap(),
        };
        s.now += 60;
        let ev = InputEvent::KeyDown {
            pos,
            mods,
            at: s.now,
            injected_by_us: false,
        };
        out.extend(s.ctl.handle(ev, s.field.as_ref()));
    }
    out
}

#[test]
fn retype_action_carries_original_keys_and_target_layout() {
    let mut s = sim_late("en");
    s.type_as("привет ", "ru");
    let Some(Action::Correct {
        backspaces,
        set_layout,
        keys,
        after,
        text,
        after_text,
    }) = s.actions.last()
    else {
        panic!("нет исправления");
    };
    assert_eq!(*backspaces, 6);
    assert_eq!(set_layout.0, "ru");
    assert_eq!(keys.len(), 6);
    assert_eq!(after.pos.scan, scan::SPACE);
    assert_eq!(text, "привет");
    assert_eq!(*after_text, None);
    // Знак препинания: та же клавиша, в новой раскладке она даёт запятую.
    let mut s = sim_late("en");
    s.type_as("привет,", "ru");
    let Some(Action::Correct { after_text, .. }) = s.actions.last() else {
        panic!("нет исправления");
    };
    assert_eq!(after_text.as_deref(), Some(","));
}

#[test]
fn retype_undo_carries_original_keys_and_layout() {
    let mut s = bs_undo(sim("en"));
    s.type_as("привет ", "ru");
    s.backspace();
    let Some(Action::Undo {
        backspaces,
        set_layout,
        keys,
        text,
    }) = s.actions.last()
    else {
        panic!("нет отмены");
    };
    assert_eq!(*backspaces, 7);
    assert_eq!(set_layout.0, "en");
    assert_eq!(keys.len(), 7);
    assert_eq!(text, "ghbdtn ");
}

#[test]
fn retype_no_second_action_before_retype_done() {
    let mut s = sim_late("en");
    s.hold_retype = true;
    s.type_as("привет ", "ru");
    assert_eq!(s.actions.len(), 1);
    assert!(s.ctl.retype_pending());
    // Платформа не задержала клавиши: слово, которое иначе было бы исправлено, не трогаем.
    assert!(leak(&mut s, "hello ", "en").is_empty());
    assert_eq!(s.ctl.diag().last().unwrap().reason, Reason::RetypePending);
    // После RetypeDone исправления снова идут.
    s.release_retype();
    assert!(!s.ctl.retype_pending());
    assert_eq!(leak(&mut s, "hello ", "en").len(), 1);
}

#[test]
fn retype_no_undo_before_retype_done() {
    let mut s = bs_undo(sim_late("en"));
    s.hold_retype = true;
    s.type_as("привет ", "ru");
    s.now += 60;
    let bs = InputEvent::KeyDown {
        pos: KeyPos {
            scan: scan::BACKSPACE,
            extended: false,
        },
        mods: Modifiers::default(),
        at: s.now,
        injected_by_us: false,
    };
    assert_eq!(s.ctl.handle(bs.clone(), s.field.as_ref()), None);
    // Отмена для этого исправления больше недоступна и после конца перенабора.
    s.release_retype();
    assert_eq!(s.ctl.handle(bs, s.field.as_ref()), None);
}

#[test]
fn retype_context_answer_waits_for_retype_done() {
    let mut s = sim_late("en");
    s.hold_retype = true;
    s.type_as("привет ", "ru");
    let g = s.ctl.generation();
    assert!(!s.ctl.accepts_context_answer(g));
    s.release_retype();
    assert!(s.ctl.accepts_context_answer(g));
}

#[test]
fn retype_guard_expires_if_done_never_comes() {
    let mut s = sim_late("en");
    s.hold_retype = true;
    s.type_as("привет ", "ru");
    s.now += s.ctl.config.retype_timeout_ms + 1;
    assert_eq!(leak(&mut s, "hello ", "en").len(), 1);
}

#[test]
fn retype_failed_drops_undo() {
    let mut s = bs_undo(sim_late("en"));
    s.hold_retype = true;
    s.type_as("привет ", "ru");
    assert_eq!(s.ctl.window_languages(s.field.as_ref()), ["ru"]);
    s.now += 20;
    let failed = InputEvent::RetypeDone {
        completed: false,
        at: s.now,
    };
    assert_eq!(s.ctl.handle(failed, s.field.as_ref()), None);
    assert!(!s.ctl.retype_pending());
    // Слово в память окна не идёт, Backspace — обычная клавиша.
    assert!(s.ctl.window_languages(s.field.as_ref()).is_empty());
    s.now += 60;
    let bs = InputEvent::KeyDown {
        pos: KeyPos {
            scan: scan::BACKSPACE,
            extended: false,
        },
        mods: Modifiers::default(),
        at: s.now,
        injected_by_us: false,
    };
    assert_eq!(s.ctl.handle(bs, s.field.as_ref()), None);
}

#[test]
fn fr12_hotkey_undoes_the_correction_without_typing_anything() {
    let mut s = sim("en");
    s.type_as("привет ", "ru");
    assert_eq!(s.doc, "привет ");
    s.hotkey_undo();
    assert_eq!(s.doc, "ghbdtn ");
    assert_eq!(s.layout.0, "en");
    // Второе нажатие ничего не делает: отменять больше нечего.
    s.hotkey_undo();
    assert_eq!(s.doc, "ghbdtn ");
}

#[test]
fn fr13_hotkey_undo_is_unavailable_after_another_key() {
    let mut s = sim("en");
    s.type_as("привет ", "ru");
    s.type_as("а", "ru");
    s.hotkey_undo();
    assert_eq!(s.doc, "привет а");
}

#[test]
fn fr12_by_default_backspace_after_a_fix_is_a_plain_key() {
    // Решение владельца от 10 декабря: Backspace нажимают постоянно, отменять им нельзя.
    let mut s = sim("en");
    s.type_as("привет ", "ru");
    s.backspace();
    assert_eq!(s.doc, "привет");
    assert_eq!(s.layout.0, "ru");
}

#[test]
fn fr12_backspace_undo_can_be_switched_off_and_hotkey_still_works() {
    let mut s = sim("en");
    s.ctl.config.undo_with_backspace = false;
    s.type_as("привет ", "ru");
    s.backspace();
    assert_eq!(
        s.doc, "привет",
        "Backspace стёр один символ, как без программы"
    );
    assert_eq!(s.layout.0, "ru");
    // Backspace — обычная клавиша: после него отмена недоступна (FR-13).
    s.hotkey_undo();
    assert_eq!(s.doc, "привет");

    let mut s = sim("en");
    s.ctl.config.undo_with_backspace = false;
    s.type_as("привет ", "ru");
    s.hotkey_undo();
    assert_eq!(s.doc, "ghbdtn ");
}

// --- Короткие слова (ADR-034) и примеры владельца от 6 декабря ---

#[test]
fn owner_example_hi_typed_in_russian_layout() {
    let mut s = sim("ru");
    s.type_as("hi ", "en");
    assert_eq!(
        s.doc, "hi ",
        "«рш» — не слово, хотя и есть в словаре субтитров"
    );
    assert_eq!(s.layout.0, "en");
}

#[test]
fn owner_example_tak_nu_typed_in_english_layout() {
    let mut s = sim("en");
    s.type_as("так ну ", "ru");
    assert_eq!(s.doc, "так ну ");
    // И «ну» само по себе: `ye` — не слово.
    let mut s = sim("en");
    s.type_as("ну ", "ru");
    assert_eq!(s.doc, "ну ");
    assert_eq!(s.layout.0, "ru");
}

#[test]
fn owner_example_my_name_is_typed_in_russian_layout() {
    let mut s = sim("ru");
    s.type_as("my name is Vova ", "en");
    assert_eq!(s.doc, "my name is Vova ");
}

#[test]
fn mixed_phrase_with_latin_word_inside() {
    let mut s = sim("ru");
    s.type_as("скинь ", "ru");
    s.type_as("pdf ", "en");
    s.type_as("в чат ", "ru");
    assert_eq!(s.doc, "скинь pdf в чат ");
    assert_eq!(s.layout.0, "ru");
}

#[test]
fn single_letter_word_is_fixed_together_with_the_next_word() {
    let mut s = sim("en");
    s.type_as("Я ", "ru");
    assert_eq!(
        s.doc, "Z ",
        "одна латинская буква сама по себе не исправляется"
    );
    s.type_as("дома ", "ru");
    assert_eq!(s.doc, "Я дома ");
    assert_eq!(s.layout.0, "ru");
    let fixes: Vec<Reason> = s.ctl.diag().records().map(|r| r.reason).collect();
    assert!(fixes.contains(&Reason::CorrectedWithNext), "{fixes:?}");
}

#[test]
fn several_short_words_are_fixed_together_with_the_next_word() {
    let mut s = sim("en");
    s.type_as("я в офисе ", "ru");
    assert_eq!(s.doc, "я в офисе ");
    let mut s = sim("en");
    s.type_as("И, я тут ", "ru");
    assert_eq!(s.doc, "И, я тут ");
}

#[test]
fn real_english_short_word_before_a_fixed_word_is_left_alone() {
    // `a`, `I`, `to` — слова; `ok`, `pdf` — сокращения: перед русским словом в EN они остаются.
    for head in ["a", "I", "to", "ok", "pdf"] {
        let mut s = sim("en");
        s.type_as(head, "en");
        s.type_as(" ", "en");
        s.type_as("привет ", "ru");
        assert_eq!(s.doc, format!("{head} привет "));
    }
}

#[test]
fn short_word_is_not_fixed_with_the_next_one_after_click_or_backspace() {
    let mut s = bs_undo(sim("en"));
    s.type_as("я ", "ru");
    s.click();
    s.type_as("дома ", "ru");
    assert_eq!(
        s.doc, "z дома ",
        "после щелчка мышью неизвестно, что стоит перед кареткой"
    );
    let mut s = sim("en");
    s.type_as("я ", "ru");
    s.backspace();
    s.type_as(" ", "ru");
    s.type_as("дома ", "ru");
    assert_eq!(s.doc, "z дома ");
    let mut s = sim("en");
    s.type_as("я  ", "ru");
    s.type_as("дома ", "ru");
    assert_eq!(
        s.doc, "z  дома ",
        "два пробела: между словами уже не один пробел"
    );
}

#[test]
fn undo_of_a_fix_with_the_previous_word_restores_both() {
    let mut s = bs_undo(sim("en"));
    s.type_as("я дома ", "ru");
    assert_eq!(s.doc, "я дома ");
    s.backspace();
    assert_eq!(s.doc, "z ljvf ");
    assert_eq!(s.layout.0, "en");
}

#[test]
fn short_abbreviation_followed_by_russian_word() {
    let mut s = sim("en");
    s.type_as("мы уже тут ", "ru");
    assert_eq!(
        s.doc, "мы уже тут ",
        "`vs` перед словом в чужой раскладке — это «мы»"
    );
    let mut s = sim("en");
    s.type_as("React vs Vue ", "en");
    assert_eq!(s.doc, "React vs Vue ");
}

#[test]
fn two_letter_non_word_inside_steady_english_text_is_left_alone() {
    let mut s = sim("en");
    s.type_as("this is some text ye ", "en");
    assert_eq!(s.doc, "this is some text ye ");
    // Но если за ним идёт слово в чужой раскладке, исправляются оба.
    let mut s = sim("en");
    s.type_as("this is some text ", "en");
    s.type_as("ну что ", "ru");
    assert_eq!(s.doc, "this is some text ну что ");
}

#[test]
fn single_latin_letter_is_fixed_at_once_when_the_window_is_russian() {
    let mut s = sim("ru");
    s.type_as("сделай там ", "ru");
    s.type_as("commit ", "en");
    assert_eq!(s.layout.0, "en");
    s.type_as("и ", "ru");
    assert_eq!(s.doc, "сделай там commit и ");
    assert_eq!(s.layout.0, "ru");
}

#[test]
fn chat_words_ok_and_shcha() {
    let mut s = sim("en");
    s.type_as("ок ", "ru");
    assert_eq!(s.doc, "ок ");
    let mut s = sim("ru");
    s.type_as("ща приду ", "ru");
    assert_eq!(
        s.doc, "ща приду ",
        "`of` на тех же клавишах не перевешивает «ща»"
    );
}

#[test]
fn camel_case_brand_typed_in_russian_layout() {
    let mut s = sim("ru");
    s.type_as("iPhone ", "en");
    assert_eq!(s.doc, "iPhone ");
    // Настоящий идентификатор в EN остаётся идентификатором.
    let mut s = sim("en");
    s.type_as("userId ", "en");
    assert_eq!(s.doc, "userId ");
}

fn sim_with(start: &str, layouts: &[&str]) -> Sim {
    let mut s = sim(start);
    s.ctl.config.layouts = layouts.iter().map(|l| LayoutId(l.to_string())).collect();
    s
}

#[test]
fn russian_abbreviation_with_e_is_not_turned_into_ukrainian() {
    // «э» на клавише украинского «є». В русском тексте это сокращение или междометие.
    let mut s = sim_with("ru", &["en", "ru", "uk"]);
    s.type_as("в 5 веке до н. э. было так ", "ru");
    assert_eq!(s.doc, "в 5 веке до н. э. было так ");
    assert_eq!(s.layout.0, "ru");
    let mut s = sim_with("ru", &["en", "ru", "uk"]);
    s.type_as("это э как сказать ", "ru");
    assert_eq!(s.doc, "это э как сказать ");
}

#[test]
fn ukrainian_single_letter_typed_in_russian_layout() {
    // «і» — одно из самых частых украинских слов, «ы» в русском словом не бывает.
    let mut s = sim_with("ru", &["en", "uk", "ru"]);
    s.type_as("і я тут ", "uk");
    assert_eq!(s.doc, "і я тут ");
    assert_eq!(s.layout.0, "uk");
    // Посреди ровного русского текста буква остаётся.
    let mut s = sim_with("ru", &["en", "ru", "uk"]);
    s.type_as("вот эта буква ы тут ", "ru");
    assert_eq!(s.doc, "вот эта буква ы тут ");
    // «є» вместо «э» — когда в окне уже пишут по-украински.
    let mut s = sim_with("uk", &["en", "uk", "ru"]);
    s.type_as("дякую тобі дуже ", "uk");
    s.force_layout("ru");
    s.type_as("є ", "uk");
    assert_eq!(s.doc, "дякую тобі дуже є ");
}

#[test]
fn initials_and_rare_words_are_left_alone() {
    // «Ф» на клавише `a`, «Ш» — на `I`: с точкой после буквы это инициал.
    let mut s = sim_with("ru", &["en", "ru"]);
    s.type_as("Ф. М. Достоевский ", "ru");
    assert_eq!(s.doc, "Ф. М. Достоевский ");
    let mut s = sim_with("uk", &["en", "uk"]);
    s.type_as("Ш. Руставелі ", "uk");
    assert_eq!(s.doc, "Ш. Руставелі ");
    // Редкое настоящее слово не уступает редкому латинскому на тех же клавишах.
    for word in ["шит", "зги"] {
        let mut s = sim_with("ru", &["en", "ru"]);
        s.type_as(&format!("{word} "), "ru");
        assert_eq!(s.doc, format!("{word} "));
    }
    // А буква с пробелом после неё — слово.
    let mut s = sim_with("ru", &["en", "ru"]);
    s.type_as("a cat ", "en");
    assert_eq!(s.doc, "a cat ");
}

#[test]
fn units_after_a_number_are_left_alone() {
    // «шт» стоит на клавишах `in`, «гр» — на `uh`. После числа это единицы измерения.
    for msg in ["купи 2 шт ", "купи 200 гр сыра ", "нужно 5 шт и 3 кг "] {
        let mut s = sim_with("ru", &["en", "ru"]);
        s.type_as(msg, "ru");
        assert_eq!(s.doc, msg);
        assert_eq!(s.layout.0, "ru");
    }
    // Английское слово после числа исправляется вместе со следующим словом.
    let mut s = sim_with("ru", &["en", "ru"]);
    s.type_as("5 in the morning ", "en");
    assert_eq!(s.doc, "5 in the morning ");
}

#[test]
fn shcha_before_a_fixed_word_and_gy() {
    // `of` — настоящее английское слово, но перед русским словом это «ща».
    let mut s = sim_with("en", &["en", "ru"]);
    s.type_as("ща приду ", "ru");
    assert_eq!(s.doc, "ща приду ");
    // В обратную сторону «ща» остаётся: «ща commit сделаю» пишут чаще, чем «of» первым словом.
    let mut s = sim_with("ru", &["en", "ru"]);
    s.type_as("ща ", "ru");
    s.type_as("commit ", "en");
    assert_eq!(s.doc, "ща commit ");
    let mut s = sim_with("ru", &["en", "ru"]);
    s.type_as("гы ", "ru");
    assert_eq!(s.doc, "гы ");
}
