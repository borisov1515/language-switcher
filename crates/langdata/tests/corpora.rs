//! Ворота L0: метрики корпусов (portal/testing.html). Пороги здесь — нижняя граница, ниже
//! которой сборка красная. Подниматься они могут свободно, опускаться — только с публикацией метрик.

use ls_core::classifier::Thresholds;
use ls_langdata::eval::*;

fn classifier() -> ls_core::classifier::Classifier {
    ls_langdata::classifier_with(|i| !is_unseen(i), Thresholds::default())
}

fn recall(a: &str, b: &str) -> f64 {
    layout_errors(&classifier(), a, b, false, false).recall()
}

#[test]
fn recall_en_ru_ua() {
    assert!(recall("ru", "en") >= 0.95, "RU набрано в EN");
    assert!(recall("en", "ru") >= 0.97, "EN набрано в RU");
    assert!(recall("uk", "en") >= 0.93, "UA набрано в EN");
    assert!(recall("en", "uk") >= 0.95, "EN набрано в UA");
}

#[test]
fn recall_ru_ua() {
    assert!(recall("ru", "uk") >= 0.85);
    assert!(recall("uk", "ru") >= 0.85);
}

#[test]
fn wrong_target_is_rare() {
    let c = classifier();
    for (a, b) in [("ru", "en"), ("uk", "en"), ("ru", "uk"), ("uk", "ru")] {
        let t = layout_errors(&c, a, b, false, false);
        assert!(
            (t.wrong_target as f64) / (t.total as f64) < 0.002,
            "{a}→{b}: {t:?}"
        );
    }
}

#[test]
fn control_false_fixes_below_tenth_of_percent() {
    let c = classifier();
    for l in ls_langdata::LANGS {
        let (total, bad) = control(&c, l, false);
        assert!((bad as f64) / (total as f64) < 0.001, "{l}: {bad}/{total}");
    }
}

#[test]
fn exceptions_are_never_touched() {
    let c = classifier();
    assert_eq!(exceptions_false_fixes(&c).1, 0);
    assert_eq!(tech_false_fixes(&c).1, 0);
}

#[test]
fn identical_letters_in_ru_and_ua_are_not_switched() {
    let ((total, switched), _) = ambiguous_ru_uk(&classifier());
    assert!(total > 100);
    assert_eq!(switched, 0);
}

#[test]
fn cgfcb_and_lzre_examples() {
    use ls_core::classifier::Verdict;
    let c = ls_langdata::builtin_classifier();
    for (w, from) in [("спасибо", "ru"), ("дякую", "uk"), ("привіт", "uk")] {
        let (v, cands) = decide_for(&c, w, from, "en", false);
        match v {
            Verdict::Switch { candidate, .. } => assert_eq!(cands[candidate].text, w),
            other => panic!("{w}: {other:?}"),
        }
    }
}
