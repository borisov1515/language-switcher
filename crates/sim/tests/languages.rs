//! Особенности языков (ADR-040): русский и украинский на одних клавишах, невозможные сочетания
//! букв, римские числа. Каждый сценарий — один человеческий случай, ожидание читается по полю.

use ls_sim::ls_core::classifier::Candidate;
use ls_sim::ls_core::diag::Reason;
use ls_sim::ls_core::types::LayoutId;
use ls_sim::Sim;
use std::sync::Arc;

/// Поле с раскладкой `start`; включены английская, она и вторая кириллическая.
fn sim(start: &str) -> Sim {
    let other = if start == "ru" { "uk" } else { "ru" };
    let mut s = Sim::new(Arc::new(ls_langdata::builtin_classifier()), start);
    s.ctl.config.layouts = ["en", start, other]
        .iter()
        .map(|l| LayoutId(l.to_string()))
        .collect();
    s
}

fn last_reason(s: &Sim) -> Option<Reason> {
    s.ctl.diag().last().map(|r| r.reason)
}

fn cand(lang: &str, text: &str) -> Candidate {
    Candidate {
        layout: LayoutId(lang.to_string()),
        lang: Some(lang.to_string()),
        text: text.to_string(),
    }
}

// --- Слова-близнецы: одни и те же буквы в русской и украинской раскладке ---

#[test]
fn russian_word_in_ukrainian_layout_is_not_turned_into_latin() {
    // Раньше «Идут» при украинской раскладке становилось `Blen`: в украинском словаре слова нет.
    for text in ["Идут дожди ", "ждут тебя ", "шею мою "] {
        let mut s = sim("uk");
        s.type_as(text, "ru");
        assert_eq!(s.doc, text);
    }
}

#[test]
fn rare_ukrainian_name_in_russian_layout_is_not_turned_into_latin() {
    // Редкое слово соседнего словаря сильнее строки, похожей на слово только по сочетаниям букв.
    let mut s = sim("ru");
    s.type_as("Бузук там ", "uk");
    assert_eq!(s.doc, "Бузук там ");
}

#[test]
fn junk_of_the_sibling_dictionary_does_not_block_a_latin_word() {
    // «игп» есть в русском словаре, «зва» — в обоих: латинское слово всё равно исправляется.
    let mut s = sim("uk");
    s.type_as("там ", "uk");
    s.type_as("bug ", "en");
    assert_eq!(s.doc, "там bug ");
    let mut s = sim("ru");
    s.type_as("скинь ", "ru");
    s.type_as("pdf ", "en");
    assert_eq!(s.doc, "скинь pdf ");
}

// --- Язык соседних слов решает спор русского и украинского ---

#[test]
fn neighbours_decide_between_russian_and_ukrainian() {
    // «была» при украинской раскладке — «біла», тоже слово. Два русских слова перед ним решают.
    let mut s = sim("uk");
    s.type_as("привет сегодня хорошая погода была ", "ru");
    assert_eq!(s.doc, "привет сегодня хорошая погода была ");
    assert_eq!(last_reason(&s), Some(Reason::CorrectedByContext));
    assert_eq!(s.layout.0, "ru");
}

#[test]
fn one_neighbour_is_not_enough() {
    let mut s = sim("uk");
    s.type_as("сегодня была ", "ru");
    assert_eq!(s.doc, "сегодня біла ");
    assert_eq!(s.layout.0, "uk");
}

#[test]
fn common_words_say_nothing_about_the_language() {
    // «там», «так», «не», «погода» есть в обоих языках: по ним язык не выбирается.
    let mut s = sim("uk");
    s.type_as("там так не погода была ", "ru");
    assert_eq!(s.doc, "там так не погода біла ");
}

#[test]
fn neighbours_of_the_previous_message_do_not_count() {
    // После Enter следующее сообщение может быть на другом языке.
    let mut s = sim("uk");
    s.type_as("привет сегодня хорошая погода\n", "ru");
    s.type_as("біла ", "uk");
    assert_eq!(s.doc, "привет сегодня хорошая погода\nбіла ");
}

#[test]
fn ukrainian_text_is_not_pulled_to_russian_by_its_own_words() {
    let text = "сьогодні дуже гарна біла хата ";
    let mut s = sim("uk");
    s.type_as(text, "uk");
    assert_eq!(s.doc, text);
    let text = "сегодня очень хорошая белая была ";
    let mut s = sim("ru");
    s.type_as(text, "ru");
    assert_eq!(s.doc, text);
}

#[test]
fn evident_language_of_a_word() {
    let c = ls_langdata::builtin_classifier();
    let lang = |cur: Candidate, other: Candidate| c.evident_language(&cur, &[other]);
    // Те же буквы, слово только русское.
    assert_eq!(
        lang(cand("uk", "привет"), cand("ru", "привет")).as_deref(),
        Some("ru")
    );
    assert_eq!(
        lang(cand("ru", "сьогодны"), cand("uk", "сьогодні")).as_deref(),
        None,
        "буквы другие: такое слово исправляется, а не записывается"
    );
    assert_eq!(
        lang(cand("uk", "сьогодні"), cand("ru", "сьогодны")).as_deref(),
        Some("uk")
    );
    // «очень» записано и в украинском словаре (в его источнике есть русские тексты): не ясно.
    assert_eq!(lang(cand("uk", "очень"), cand("ru", "очень")), None);
    // Общие слова и пары.
    assert_eq!(lang(cand("ru", "так"), cand("uk", "так")), None);
    // «ты» в десятки раз чаще, чем «ті»: при русской раскладке оно русское, а «ті» при
    // украинской может быть и недоисправленным «ты».
    assert_eq!(
        lang(cand("ru", "ты"), cand("uk", "ті")).as_deref(),
        Some("ru")
    );
    assert_eq!(lang(cand("uk", "ті"), cand("ru", "ты")), None);
    assert_eq!(lang(cand("uk", "біла"), cand("ru", "была")), None);
}

// --- Невозможные сочетания букв ---

#[test]
fn impossible_combination_moves_an_unknown_word_to_the_sibling_language() {
    // «жы» в русском не бывает; слова «жінкуватий» в словаре нет.
    let mut s = sim("ru");
    s.type_as("жінкуватий хлопець ", "uk");
    assert_eq!(s.doc, "жінкуватий хлопець ");
    assert_eq!(s.layout.0, "uk");
}

#[test]
fn yo_typed_on_the_ukrainian_apostrophe_key() {
    // «ещё» при украинской раскладке — «ещ'»: раньше выходило английское `to`.
    let mut s = sim("uk");
    s.type_as("я ещё тут ", "ru");
    assert_eq!(s.doc, "я ещё тут ");
    assert_eq!(s.layout.0, "ru");
}

#[test]
fn latin_abbreviation_is_not_respelled_in_the_sibling_language() {
    // «ГЫВ» (USD при русской раскладке) не становится «ГІВ».
    let mut s = sim("ru");
    s.type_as("курс ", "ru");
    s.type_as("USD ", "en");
    assert_ne!(s.doc, "курс ГІВ ");
}

// --- Римские числа ---

#[test]
fn roman_number_typed_in_cyrillic_layout() {
    let mut s = sim("ru");
    s.type_as("в ", "ru");
    s.type_as("XIX ", "en");
    assert_eq!(s.doc, "в XIX ");
    assert_eq!(last_reason(&s), Some(Reason::CorrectedNumeral));
    // Слово после числа продолжает текст на прежнем языке.
    s.type_as("веке было ", "ru");
    assert_eq!(s.doc, "в XIX веке было ");
    assert_eq!(s.layout.0, "ru");
}

#[test]
fn words_after_a_range_of_roman_numbers() {
    let mut s = sim("ru");
    s.type_as("в ", "ru");
    s.type_as("XIII -- XIV ", "en");
    s.type_as("вв. так ", "ru");
    assert_eq!(s.doc, "в XIII -- XIV вв. так ");
    let mut s = sim("ru");
    s.type_as("в ", "ru");
    s.type_as("XIX ", "en");
    s.type_as("и ", "ru");
    s.type_as("XX ", "en");
    s.type_as("веках ", "ru");
    assert_eq!(s.doc, "в XIX и XX веках ");
}

#[test]
fn cyrillic_capitals_that_are_not_numbers_stay() {
    // «ЧМ» — чемпионат мира, а не XV; одна буква числом не считается.
    for text in ["ЧМ по футболу ", "глава М закончена ", "ММ там "] {
        let mut s = sim("ru");
        s.type_as(text, "ru");
        assert_eq!(s.doc, text, "{text}");
    }
}

#[test]
fn roman_number_is_not_fixed_in_strict_mode() {
    let mut s = sim("ru");
    s.ctl.config.strict_apps = vec!["notepad".to_string()];
    s.type_as("в ", "ru");
    s.type_as("XIX ", "en");
    assert_eq!(s.doc, "в ЧШЧ ");
}
