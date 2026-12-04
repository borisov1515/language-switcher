//! Встроенные словари EN/RU/UA и построение классификатора. Источник и лицензия данных —
//! `data/README.md`. Словари собираются командой `cargo run --release -p ls-langdata --bin build-dicts`.

use ls_core::classifier::{Classifier, LangModel, Thresholds};
use std::sync::OnceLock;

pub const LANGS: [&str; 3] = ["en", "ru", "uk"];

fn parts(lang: &str) -> Option<(&'static [u8], &'static [u8])> {
    Some(match lang {
        "ru" => (
            include_bytes!("../data/ru.fst").as_slice(),
            include_bytes!("../data/ru.ngram").as_slice(),
        ),
        "uk" => (
            include_bytes!("../data/uk.fst").as_slice(),
            include_bytes!("../data/uk.ngram").as_slice(),
        ),
        "en" => (
            include_bytes!("../data/en.fst").as_slice(),
            include_bytes!("../data/en.ngram").as_slice(),
        ),
        _ => return None,
    })
}

/// Модель языка из встроенных данных.
pub fn model(lang: &str) -> Option<LangModel> {
    let (fst, ngram) = parts(lang)?;
    LangModel::from_parts(fst, ngram)
}

/// Слова языка по убыванию частоты (при равенстве — по алфавиту).
pub fn rows(lang: &str) -> &'static [(String, u64)] {
    static CACHE: OnceLock<Vec<Vec<(String, u64)>>> = OnceLock::new();
    let all = CACHE.get_or_init(|| {
        LANGS
            .iter()
            .map(|l| {
                let mut v = model(l).map(|m| m.entries()).unwrap_or_default();
                v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                v
            })
            .collect()
    });
    match LANGS.iter().position(|l| *l == lang) {
        Some(i) => &all[i],
        None => &[],
    }
}

/// Классификатор по всем словам.
pub fn builtin_classifier() -> Classifier {
    let mut c = Classifier::new(Thresholds::default());
    for l in LANGS {
        if let Some(m) = model(l) {
            c.add_language(l, m);
        }
    }
    c
}

/// Классификатор по подмножеству слов (место по частоте → брать ли). Нужен, чтобы оставить
/// часть слов «невиданными» и честно измерить поведение на словах вне словаря.
pub fn classifier_with(keep: impl Fn(usize) -> bool, th: Thresholds) -> Classifier {
    let mut c = Classifier::new(th);
    for l in LANGS {
        let subset: Vec<(String, u64)> = rows(l)
            .iter()
            .enumerate()
            .filter(|(i, _)| keep(*i))
            .map(|(_, r)| r.clone())
            .collect();
        c.add_language(l, LangModel::from_counts(&subset));
    }
    c
}
