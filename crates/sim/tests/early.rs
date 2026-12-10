//! Исправление по началу слова, не дожидаясь разделителя (ADR-038).

use ls_sim::ls_core::controller::Action;
use ls_sim::ls_core::types::LayoutId;
use ls_sim::Sim;
use std::sync::{Arc, OnceLock};

fn classifier() -> Arc<ls_sim::ls_core::classifier::Classifier> {
    static C: OnceLock<Arc<ls_sim::ls_core::classifier::Classifier>> = OnceLock::new();
    C.get_or_init(|| Arc::new(ls_langdata::builtin_classifier()))
        .clone()
}

/// Две раскладки: EN и RU.
fn en_ru(start: &str) -> Sim {
    let mut s = Sim::new(classifier(), start);
    s.ctl.config.layouts.retain(|l| l.0 != "uk");
    s
}

/// Отмена по Backspace (ADR-010) включена в настройках. По умолчанию она выключена, и
/// отменяет только горячая клавиша.
fn bs_undo(mut s: Sim) -> Sim {
    s.ctl.config.undo_with_backspace = true;
    s
}

fn layouts(s: &mut Sim, order: &[&str]) {
    s.ctl.config.layouts = order.iter().map(|l| LayoutId(l.to_string())).collect();
}

#[test]
fn russian_word_is_fixed_on_the_fourth_letter() {
    let mut s = en_ru("en");
    s.type_as("прив", "ru");
    assert_eq!(s.doc, "прив");
    assert_eq!(s.layout.0, "ru");
}

fn early_fixes(s: &Sim) -> usize {
    s.actions
        .iter()
        .filter(|a| matches!(a, Action::Correct { after_text: Some(t), .. } if t.chars().all(char::is_alphabetic)))
        .count()
}

#[test]
fn rest_of_the_word_is_typed_in_the_new_layout() {
    let mut s = en_ru("en");
    s.type_as("привет ", "ru");
    assert_eq!(s.doc, "привет ");
    assert_eq!(s.layout.0, "ru");
    assert_eq!(
        s.actions.len(),
        1,
        "одно исправление, второго на пробеле нет"
    );
    assert_eq!(early_fixes(&s), 1);
}

#[test]
fn english_word_in_russian_layout_is_fixed_early() {
    let mut s = en_ru("ru");
    s.type_as("worl", "en");
    assert_eq!(s.doc, "worl");
    assert_eq!(s.layout.0, "en");
    s.type_as("d ", "en");
    assert_eq!(s.doc, "world ");
}

#[test]
fn start_that_looks_plausible_here_waits_for_the_separator() {
    // «рудд» в русском словаре нет, но по сочетаниям букв это правдоподобное русское начало:
    // словарь и сочетания не согласны, раннего исправления нет.
    let mut s = en_ru("ru");
    s.type_as("hell", "en");
    assert_eq!(s.doc, "рудд");
    s.type_as("o ", "en");
    assert_eq!(s.doc, "hello ");
    assert_eq!(s.layout.0, "en");
}

#[test]
fn text_in_its_own_layout_is_not_touched() {
    let mut s = en_ru("en");
    s.type_as("hello world, this is a test of typing ", "en");
    assert_eq!(s.doc, "hello world, this is a test of typing ");
    assert!(s.actions.is_empty());
    let mut s = en_ru("ru");
    s.type_as("привет мир, это проверка набора текста ", "ru");
    assert_eq!(s.doc, "привет мир, это проверка набора текста ");
    assert!(s.actions.is_empty());
}

#[test]
fn three_letter_start_waits() {
    let mut s = en_ru("en");
    s.type_as("мир", "ru");
    assert_eq!(
        s.doc, "vbh",
        "три буквы без невозможного сочетания ждут разделителя"
    );
    s.type_as(" ", "ru");
    assert_eq!(s.doc, "мир ");
}

#[test]
fn backspace_after_early_fix_deletes_one_letter() {
    let mut s = bs_undo(en_ru("en"));
    s.type_as("прив", "ru");
    s.backspace();
    assert_eq!(s.doc, "при");
    assert_eq!(s.layout.0, "ru");
    s.type_as("вет ", "ru");
    assert_eq!(s.doc, "привет ");
    assert_eq!(s.actions.len(), 1);
}

#[test]
fn hotkey_undoes_early_fix_in_the_middle_of_the_word() {
    let mut s = en_ru("en");
    s.type_as("прив", "ru");
    s.hotkey_undo();
    assert_eq!(s.doc, "ghbd");
    assert_eq!(s.layout.0, "en");
    // До конца слова исправлений нет.
    s.type_as("ет ", "ru");
    assert_eq!(s.doc, "ghbdtn ");
    assert_eq!(s.layout.0, "en");
    // И это слово в этой программе больше не исправляется: ни по началу, ни на пробеле.
    s.type_as("привет ", "ru");
    assert_eq!(s.doc, "ghbdtn ghbdtn ");
}

#[test]
fn hotkey_after_more_letters_restores_the_whole_start() {
    let mut s = en_ru("en");
    s.type_as("приве", "ru");
    s.hotkey_undo();
    assert_eq!(s.doc, "ghbdt");
    assert_eq!(s.layout.0, "en");
}

#[test]
fn backspace_after_separator_undoes_the_whole_word() {
    let mut s = bs_undo(en_ru("en"));
    s.type_as("привет ", "ru");
    s.backspace();
    assert_eq!(s.doc, "ghbdtn ");
    assert_eq!(s.layout.0, "en");
    // Слово запомнено: при повторе не исправляется.
    s.type_as("привет ", "ru");
    assert_eq!(s.doc, "ghbdtn ghbdtn ");
}

#[test]
fn backspace_undo_switched_off_leaves_plain_backspace() {
    let mut s = en_ru("en");
    s.ctl.config.undo_with_backspace = false;
    s.type_as("привет ", "ru");
    s.backspace();
    assert_eq!(s.doc, "привет");
    assert_eq!(s.layout.0, "ru");
}

#[test]
fn undo_of_early_fix_expires_with_the_next_word() {
    let mut s = en_ru("en");
    s.type_as("привет м", "ru");
    s.hotkey_undo();
    assert_eq!(s.doc, "привет м");
}

#[test]
fn ukrainian_word_is_fixed_again_on_the_separator() {
    // Начало «прив» подходит и русской, и украинской; первой по порядку идёт русская.
    let mut s = bs_undo(Sim::new(classifier(), "en"));
    layouts(&mut s, &["en", "ru", "uk"]);
    s.type_as("прив", "uk");
    assert_eq!(s.doc, "прив");
    assert_eq!(s.layout.0, "ru");
    s.type_as("іт ", "uk");
    assert_eq!(s.doc, "привіт ");
    assert_eq!(s.layout.0, "uk");
    // Отмена возвращает то, что человек набрал сам.
    s.backspace();
    assert_eq!(s.doc, "ghbdsn ");
    assert_eq!(s.layout.0, "en");
}

#[test]
fn priority_chooses_ukrainian_for_a_shared_start() {
    let mut s = Sim::new(classifier(), "en");
    layouts(&mut s, &["uk", "ru", "en"]);
    s.type_as("прив", "uk");
    assert_eq!(s.layout.0, "uk");
    s.type_as("іт ", "uk");
    assert_eq!(s.doc, "привіт ");
    assert_eq!(s.actions.len(), 1);
}

#[test]
fn short_word_before_is_fixed_together_with_the_start() {
    let mut s = bs_undo(en_ru("en"));
    s.type_as("я прив", "ru");
    assert_eq!(s.doc, "я прив");
    s.type_as("ет ", "ru");
    assert_eq!(s.doc, "я привет ");
    s.backspace();
    assert_eq!(s.doc, "z ghbdtn ");
}

#[test]
fn password_field_is_never_fixed_early() {
    let mut s = en_ru("en");
    s.field.as_mut().unwrap().is_password = true;
    s.type_as("привет", "ru");
    assert_eq!(s.doc, "ghbdtn");
}

#[test]
fn word_after_manual_switch_is_not_fixed_early() {
    let mut s = en_ru("ru");
    s.user_switches_layout("en");
    s.type_as("привет", "ru");
    assert_eq!(s.doc, "ghbdtn");
}

#[test]
fn setting_switches_early_fix_off() {
    let mut s = en_ru("en");
    s.ctl.config.fix_early = false;
    s.type_as("привет", "ru");
    assert_eq!(s.doc, "ghbdtn");
    s.type_as(" ", "ru");
    assert_eq!(s.doc, "привет ");
}

#[test]
fn capital_inside_typed_in_wrong_layout_comes_out_right() {
    let mut s = en_ru("ru");
    s.type_as("worldMap ", "en");
    assert_eq!(s.doc, "worldMap ");
    assert_eq!(s.layout.0, "en");
}

#[test]
fn keys_pressed_during_early_retype_follow_it() {
    let mut s = en_ru("en");
    s.hold_retype = true;
    s.type_as("привет ", "ru");
    assert_eq!(s.doc, "прив", "остальные клавиши ждут конца перенабора");
    s.release_retype();
    assert_eq!(s.doc, "привет ");
    assert_eq!(s.actions.len(), 1);
}

#[test]
fn click_in_the_middle_forgets_the_early_fix() {
    let mut s = en_ru("en");
    s.type_as("прив", "ru");
    s.click();
    s.hotkey_undo();
    assert_eq!(s.doc, "прив", "после щелчка отменять нечего");
    s.type_as("ет ", "ru");
    assert_eq!(s.doc, "привет ");
}

#[test]
fn start_with_a_sign_key_is_fixed() {
    // «себя» в латинской раскладке — `ct,z`.
    let mut s = en_ru("en");
    s.type_as("себя", "ru");
    assert_eq!(s.doc, "себя");
    assert_eq!(s.layout.0, "ru");
}

#[test]
fn word_followed_by_a_sign_is_not_fixed_early() {
    let mut s = en_ru("en");
    s.type_as("end` rf; the; ", "en");
    assert_eq!(s.doc, "end` rf; the; ");
    assert!(s.actions.is_empty());
}

#[test]
fn early_fix_is_logged_without_text() {
    use ls_sim::ls_core::diag::Reason;
    let mut s = en_ru("en");
    s.type_as("прив", "ru");
    let last = *s.ctl.diag().last().unwrap();
    assert_eq!(last.reason, Reason::CorrectedEarly);
    assert_eq!(last.keys, 4);
}

#[test]
fn short_word_before_follows_the_second_fix() {
    // Начало «вече» отдано украинской (она первая по порядку), а «к» по-украински не слово и
    // вместе с началом не исправляется. Слово оказалось русским: на пробеле исправляются оба.
    let mut s = bs_undo(Sim::new(classifier(), "en"));
    layouts(&mut s, &["en", "uk", "ru"]);
    s.type_as("к вечеру ", "ru");
    assert_eq!(s.doc, "к вечеру ");
    assert_eq!(s.layout.0, "ru");
    s.backspace();
    assert_eq!(s.doc, "r dtxthe ");
    assert_eq!(s.layout.0, "en");
}

#[test]
fn early_fixed_word_of_two_languages_does_not_set_the_window_language() {
    // «напиши» есть и в русском, и в украинском: выбор сделан по приоритету, а не по слову,
    // поэтому язык окна оно не подкрепляет (как и при исправлении на разделителе).
    let mut s = Sim::new(classifier(), "en");
    layouts(&mut s, &["en", "ru", "uk"]);
    s.type_as("напиши ", "ru");
    assert_eq!(s.doc, "напиши ");
    assert_eq!(early_fixes(&s), 1);
    assert!(s.ctl.window_languages(s.field.as_ref()).is_empty());
}

#[test]
fn early_fixed_word_of_one_language_sets_the_window_language() {
    let mut s = en_ru("en");
    s.type_as("привет ", "ru");
    assert_eq!(s.ctl.window_languages(s.field.as_ref()), ["ru"]);
}

#[test]
fn undo_of_early_fixed_word_forgets_its_language() {
    let mut s = bs_undo(en_ru("en"));
    s.type_as("привет ", "ru");
    s.backspace();
    assert_eq!(s.doc, "ghbdtn ");
    assert!(s.ctl.window_languages(s.field.as_ref()).is_empty());
}

#[test]
fn early_fix_that_missed_its_key_leaves_the_word_for_the_separator() {
    // Четвёртая буква проскочила в программу раньше, чем перехват узнал, что её надо задержать:
    // в поле ничего не тронуто, слово исправляется на пробеле, как раньше.
    let mut s = en_ru("en");
    s.type_as("при", "ru");
    s.late = true;
    s.type_as("в", "ru");
    s.late = false;
    assert_eq!(s.doc, "ghbd");
    assert_eq!(s.layout.0, "en");
    s.type_as("ет", "ru");
    assert_eq!(s.doc, "ghbdtn", "второй попытки посреди слова нет");
    s.type_as(" ", "ru");
    assert_eq!(s.doc, "привет ");
    assert_eq!(s.layout.0, "ru");
}

#[test]
fn short_word_before_survives_an_early_fix_that_missed_its_key() {
    let mut s = en_ru("en");
    s.type_as("я при", "ru");
    s.late = true;
    s.type_as("в", "ru");
    s.late = false;
    s.type_as("ет ", "ru");
    assert_eq!(s.doc, "я привет ");
}

#[test]
fn fix_that_missed_its_separator_does_not_confuse_the_layout() {
    // Пробел проскочил в программу раньше, чем его успели задержать: слово остаётся как
    // набрано, раскладка в программе прежняя, и ядро это знает — следующее слово исправляется.
    let mut s = en_ru("en");
    s.ctl.config.fix_early = false;
    s.type_as("привет", "ru");
    s.late = true;
    s.type_as(" ", "ru");
    s.late = false;
    assert_eq!(s.doc, "ghbdtn ");
    assert_eq!(s.ctl.current_layout().unwrap().0, "en");
    s.type_as("привет ", "ru");
    assert_eq!(s.doc, "ghbdtn привет ");
}

#[test]
fn sign_before_a_word_in_its_own_layout_is_not_taken_for_a_letter() {
    // Знак перед словом в английской раскладке (скобка, кавычка, двоеточие) на русской
    // клавиатуре — буква: «<» — «Б», «:» — «Ж». Слово после знака набрано верно, и по началу
    // «знак и буквы» раскладку менять нельзя (прогон на текстах 8 декабря: «<ekrapels@…»
    // становилось «Булкфзуді…», «:type» — «Жензу»).
    for word in ["<ekrapels@esaibos.com> ", "<skush@swbell.net> ", ":type "] {
        for other in [["en", "ru"], ["en", "uk"]] {
            let mut s = Sim::new(classifier(), "en");
            layouts(&mut s, &other);
            s.type_as(word, "en");
            assert_eq!(s.doc, word, "раскладки {other:?}");
            assert_eq!(s.layout.0, "en");
        }
    }
}

#[test]
fn word_that_starts_with_a_sign_key_waits_for_the_separator() {
    // «было» в английской раскладке начинается с запятой: `,skj`. По началу со знаком решать
    // нельзя (см. выше), поэтому слово исправляется на пробеле, как раньше.
    let mut s = en_ru("en");
    s.type_as("было", "ru");
    assert_eq!(s.doc, ",skj");
    s.type_as(" ", "ru");
    assert_eq!(s.doc, "было ");
    assert_eq!(s.layout.0, "ru");
}

#[test]
fn russian_word_in_ukrainian_layout_is_not_taken_for_english() {
    // «утешай» набрано русскими клавишами при украинской раскладке: буквы те же. В украинском
    // словаре такого начала нет, а латиницей эти клавиши дают `ente…` (enter). Но слово
    // объясняет соседняя раскладка той же письменности: это решается на разделителе (ADR-024),
    // а не по началу (прогон на текстах 8 декабря: «утешай» становилось `entifq`).
    let mut s = Sim::new(classifier(), "uk");
    layouts(&mut s, &["en", "ru", "uk"]);
    s.type_as("утешай ", "ru");
    assert_eq!(s.doc, "утешай ");
    assert_eq!(early_fixes(&s), 0);
}

#[test]
fn rare_russian_name_in_ukrainian_layout_is_not_taken_for_english() {
    // «Иудушки» при украинской раскладке: слов с таким началом нет ни в украинском, ни в русском
    // словаре, а по украинским сочетаниям букв начало «иуд» почти невозможно. По русским оно
    // обычное, и русская раскладка включена: перевес латиницы по одним сочетаниям букв меряется
    // против лучшей из раскладок той же письменности (прогон на текстах 8 декабря: «Иудушки»
    // становилось `Beleirb`).
    let mut s = Sim::new(classifier(), "uk");
    layouts(&mut s, &["en", "ru", "uk"]);
    s.type_as("Иудушки ", "ru");
    assert_eq!(s.doc, "Иудушки ");
    assert_eq!(early_fixes(&s), 0);
}

#[test]
fn russian_word_with_a_typo_in_ukrainian_layout_is_not_taken_for_english() {
    // «ищвечный» (опечатка в «извечный») при украинской раскладке: в том же прогоне слово
    // становилось `bodtxysq` на третьей букве.
    let mut s = Sim::new(classifier(), "uk");
    layouts(&mut s, &["en", "ru", "uk"]);
    s.type_as("ищвечный", "ru");
    assert_eq!(early_fixes(&s), 0);
    assert_eq!(s.doc, "ищвечній");
}

#[test]
fn early_fix_of_a_russian_word_is_not_retyped_again_on_the_space() {
    // Прогон в ВМ 9 декабря, набор «чередование»: «наверное» исправлялось на третьей букве, а на
    // пробеле перенабиралось целиком ещё раз (188 мс), хотя буквы в поле уже были верные.
    let mut s = Sim::new(classifier(), "en");
    layouts(&mut s, &["en", "ru", "uk"]);
    s.type_as("наверное ", "ru");
    assert_eq!(s.doc, "наверное ");
    assert_eq!(s.layout.0, "ru");
    assert_eq!(s.actions.len(), 1, "{:?}", s.actions);
}
