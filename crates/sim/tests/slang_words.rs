//! Слова переписки (`ls_core::slang`): каждое слово списка, набранное в раскладке другой
//! письменности, исправляется само, одним словом. Исключения перечислены поимённо: на тех же
//! клавишах стоит слово включённой раскладки. В своей раскладке слова списка не трогаются.

use ls_sim::ls_core::slang::words;
use ls_sim::stream::plain;
use ls_sim::Sim;
use std::sync::{Arc, OnceLock};

fn classifier() -> Arc<ls_sim::ls_core::classifier::Classifier> {
    static C: OnceLock<Arc<ls_sim::ls_core::classifier::Classifier>> = OnceLock::new();
    C.get_or_init(|| Arc::new(ls_langdata::builtin_classifier()))
        .clone()
}

/// (язык слова, включённая раскладка, слово): на тех же клавишах стоит слово включённой
/// раскладки, поэтому слово остаётся как набрано.
const COLLISIONS: &[(&str, &str, &str)] = &[
    // «щас» и `ofc` — оба слова переписки.
    ("en", "ru", "ofc"),
    ("en", "uk", "ofc"),
    ("ru", "en", "щас"),
    ("uk", "en", "щас"),
    // Слово или принятое сокращение другого языка: `dna`, `vcr`, `nsc`, `nbc`, `sps`.
    ("ru", "en", "втф"),
    ("ru", "en", "мск"),
    ("ru", "en", "тыс"),
    ("uk", "en", "тис"),
    ("uk", "en", "ізі"),
    // Мусор частотного словаря («ики», «швл»), по частоте не отличимый от редкого слова.
    ("en", "ru", "brb"),
    ("en", "uk", "idk"),
];

fn run(word: &str, lang: &str, layout: &str) -> String {
    let mut s = Sim::new(classifier(), layout);
    s.ctl.config.layouts = [layout, lang]
        .iter()
        .map(|l| ls_sim::ls_core::types::LayoutId(l.to_string()))
        .collect();
    s.type_as(word, lang);
    s.type_as(" ", lang);
    s.doc.trim_end().to_string()
}

#[test]
fn every_slang_word_is_fixed_in_a_foreign_script_layout() {
    let mut bad = Vec::new();
    for (lang, layouts) in [
        ("en", vec!["ru", "uk"]),
        ("ru", vec!["en"]),
        ("uk", vec!["en"]),
    ] {
        for layout in layouts {
            for w in words(lang) {
                if COLLISIONS.contains(&(lang, layout, w)) {
                    continue;
                }
                if plain(w, lang, layout).as_deref() == Some(*w) {
                    continue;
                }
                let got = run(w, lang, layout);
                if got != *w {
                    bad.push(format!("{lang} при {layout}: {w} → {got}"));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} слов: {bad:#?}", bad.len());
}

#[test]
fn listed_collisions_are_real() {
    // Исключение, которое перестало быть нужным, из списка убирается.
    let stale: Vec<_> = COLLISIONS
        .iter()
        .filter(|(lang, layout, w)| run(w, lang, layout) == *w)
        .collect();
    assert!(stale.is_empty(), "{stale:#?}");
}

#[test]
fn slang_words_typed_in_their_own_layout_are_never_touched() {
    let mut bad = Vec::new();
    for lang in ["en", "ru", "uk"] {
        for other in ["en", "ru", "uk"] {
            if other == lang {
                continue;
            }
            for w in words(lang) {
                let mut s = Sim::new(classifier(), lang);
                s.ctl.config.layouts = [lang, other]
                    .iter()
                    .map(|l| ls_sim::ls_core::types::LayoutId(l.to_string()))
                    .collect();
                s.type_as(w, lang);
                s.type_as(" ", lang);
                if s.doc.trim_end() != *w {
                    bad.push(format!("{lang} при второй {other}: {w} → {:?}", s.doc));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} слов: {bad:#?}", bad.len());
}
