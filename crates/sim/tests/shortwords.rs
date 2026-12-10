//! Списки коротких слов (ADR-034): каждое слово списка, набранное в чужой раскладке, должно
//! исправляться — само или вместе со следующим словом. Исключения перечислены поимённо:
//! это настоящие совпадения, где на тех же клавишах стоит слово или сокращение другого языка.

use ls_sim::ls_core::shortwords::{double, single};
use ls_sim::stream::plain;
use ls_sim::Sim;
use std::sync::{Arc, OnceLock};

fn classifier() -> Arc<ls_sim::ls_core::classifier::Classifier> {
    static C: OnceLock<Arc<ls_sim::ls_core::classifier::Classifier>> = OnceLock::new();
    C.get_or_init(|| Arc::new(ls_langdata::builtin_classifier()))
        .clone()
}

/// Слово, за которым следует несомненное слово того же языка.
fn tail(lang: &str) -> &'static str {
    match lang {
        "ru" => "сегодня",
        "uk" => "сьогодні",
        _ => "tomorrow",
    }
}

/// (язык слова, включённая раскладка, слово): на тех же клавишах стоит слово включённой
/// раскладки, поэтому слово остаётся как набрано.
const COLLISIONS: &[(&str, &str, &str)] = &[
    // «ща» и `of`, «гы» и `us`: в русской раскладке остаются слова переписки. Наоборот, `of`
    // перед русским словом исправляется вместе с ним.
    ("en", "ru", "of"),
    ("en", "ru", "us"),
    // сокращения из списка защищённых без частого слова на тех же клавишах
    ("ru", "en", "ем"), // tv
];

fn run(word: &str, lang: &str, layout: &str, with_tail: bool) -> String {
    let mut s = Sim::new(classifier(), layout);
    s.ctl.config.layouts = [layout, lang]
        .iter()
        .map(|l| ls_sim::ls_core::types::LayoutId(l.to_string()))
        .collect();
    s.type_as(word, lang);
    s.type_as(" ", lang);
    if with_tail {
        s.type_as(tail(lang), lang);
        s.type_as(" ", lang);
    }
    s.doc.split(' ').next().unwrap_or_default().to_string()
}

#[test]
fn every_two_letter_word_is_fixed_in_a_foreign_script_layout() {
    let mut bad = Vec::new();
    for (lang, layouts) in [
        ("en", ["ru", "uk"]),
        ("ru", ["en", "en"]),
        ("uk", ["en", "en"]),
    ] {
        for layout in layouts {
            for w in double(lang) {
                if COLLISIONS.contains(&(lang, layout, w)) {
                    continue;
                }
                if plain(w, lang, layout).as_deref() == Some(*w) {
                    continue;
                }
                // Само по себе или, на худой конец, вместе со следующим словом.
                let got = run(w, lang, layout, true);
                if got != *w {
                    bad.push(format!("{lang} при {layout}: {w} → {got}"));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn frequent_two_letter_words_are_fixed_on_their_own() {
    // Самые частые слова: исправляются без помощи следующего слова, даже одним сообщением.
    let cases = [
        (
            "ru",
            "en",
            "не на ты он из но вы да за от же до бы то их ну со об ни им ок го оч мб хз пж",
        ),
        (
            "uk",
            "en",
            "не на що до та це за ти як ми ні то ну ще чи же те бо ці ок го мб хз пж хв",
        ),
        (
            "en",
            "ru",
            "to in it is on he as we at me by be my no do an so up if or go oh hi ty im jk",
        ),
        (
            "en",
            "uk",
            "to in it is on he as we at me by be my no do an so up if or go oh hi ty im jk",
        ),
    ];
    let mut bad = Vec::new();
    for (lang, layout, words) in cases {
        for w in words.split(' ') {
            let got = run(w, lang, layout, false);
            if got != w {
                bad.push(format!("{lang} при {layout}: {w} → {got}"));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn single_letter_words_are_fixed_with_the_next_word() {
    let mut bad = Vec::new();
    for (lang, layout) in [("ru", "en"), ("uk", "en"), ("en", "ru"), ("en", "uk")] {
        for w in single(lang) {
            for word in [w.to_string(), w.to_uppercase()] {
                let got = run(&word, lang, layout, true);
                if got != word {
                    bad.push(format!("{lang} при {layout}: {word} → {got}"));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn short_words_typed_in_their_own_layout_are_never_touched() {
    let mut bad = Vec::new();
    for lang in ["en", "ru", "uk"] {
        for other in ["en", "ru", "uk"] {
            if other == lang {
                continue;
            }
            for w in single(lang).iter().chain(double(lang)) {
                for word in [w.to_string(), w.to_uppercase()] {
                    let mut s = Sim::new(classifier(), lang);
                    s.type_as(&word, lang);
                    s.type_as(" ", lang);
                    s.type_as(tail(lang), lang);
                    s.type_as(" ", lang);
                    let want = format!("{word} {} ", tail(lang));
                    if s.doc != want {
                        bad.push(format!("{lang}: {want:?} → {:?}", s.doc));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
