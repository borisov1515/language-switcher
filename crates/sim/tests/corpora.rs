//! Ворота L0: метрики на корпусах, построенных из словарей (portal/testing.html).
//! Каждое слово набирается через симулятор и контроллер. Каждое пятое слово словаря убрано из
//! классификатора; здесь проверяются оставшиеся. Пороги — нижняя граница, ниже которой сборка
//! красная: поднимать можно свободно, опускать — только с публикацией метрик на портале.
//! Полные числа и метрики на реальных текстах: `cargo run --release -p ls-sim --bin metrics`.

use ls_sim::eval::*;
use ls_sim::ls_core::classifier::{Classifier, Thresholds};
use std::sync::{Arc, OnceLock};

/// Берётся каждое 40-е слово: тест идёт секунды, а не минуты.
const STEP: usize = 40;

fn held() -> Arc<Classifier> {
    static C: OnceLock<Arc<Classifier>> = OnceLock::new();
    C.get_or_init(|| {
        Arc::new(ls_langdata::classifier_with(
            |i| !is_unseen(i),
            Thresholds::default(),
        ))
    })
    .clone()
}

fn text_ok(a: &str, b: &str) -> f64 {
    layout_errors(&held(), a, b, false, Ctx::Other, STEP).text_ok()
}

#[test]
fn recall_between_cyrillic_and_latin() {
    assert!(text_ok("ru", "en") >= 0.95, "RU при включённой EN");
    assert!(text_ok("uk", "en") >= 0.95, "UA при включённой EN");
    assert!(text_ok("en", "ru") >= 0.94, "EN при включённой RU");
    assert!(text_ok("en", "uk") >= 0.94, "EN при включённой UA");
}

#[test]
fn recall_between_ru_and_ua() {
    assert!(text_ok("ru", "uk") >= 0.83, "RU при включённой UA");
    assert!(text_ok("uk", "ru") >= 0.92, "UA при включённой RU");
}

#[test]
fn layout_is_right_when_window_has_text_in_that_language() {
    for (a, b) in [("ru", "en"), ("uk", "en")] {
        let t = layout_errors(&held(), a, b, false, Ctx::Same, STEP);
        assert!(t.exact_rate() >= 0.955, "{a}→{b}: {t:?}");
        assert!(t.pct(t.wrong) < 0.2, "{a}→{b}: {t:?}");
    }
}

#[test]
fn spoiled_words_are_rare_even_with_other_language_in_window() {
    for (a, b) in PAIRS {
        let t = layout_errors(&held(), a, b, false, Ctx::Other, STEP);
        assert!(t.pct(t.wrong) < 1.5, "{a}→{b}: {t:?}");
    }
}

#[test]
fn control_false_fixes_below_tenth_of_percent() {
    for l in ls_langdata::LANGS {
        let (total, bad) = control(&held(), l, false, 8);
        assert!((bad as f64) / (total as f64) < 0.001, "{l}: {bad}/{total}");
    }
}

#[test]
fn exceptions_and_tech_words_are_never_touched() {
    let ex = exception_tokens();
    assert_eq!(untouched_in_en(&held(), ex.iter().map(String::as_str)).1, 0);
    assert_eq!(untouched_in_en(&held(), TECH_WORDS.iter().copied()).1, 0);
}

#[test]
fn words_shared_by_ru_and_ua_get_their_text_fixed() {
    let [same, _] = ambiguous_ru_uk(&held(), 4);
    assert!(same.0 > 500);
    assert!(same.1 as f64 / same.0 as f64 >= 0.9, "{same:?}");
}
