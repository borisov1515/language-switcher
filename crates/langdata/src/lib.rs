//! Встроенные словари и построение классификатора. Данные — см. `data/README.md`.

pub mod eval;

use ls_core::classifier::{Classifier, LangModel, Thresholds};

const RU: &str = include_str!("../data/ru.tsv");
const UK: &str = include_str!("../data/uk.tsv");
const EN: &str = include_str!("../data/en.tsv");

/// Слова языка по убыванию частоты.
pub fn rows(lang: &str) -> Vec<(String, u64)> {
    let src = match lang {
        "ru" => RU,
        "uk" => UK,
        "en" => EN,
        _ => return Vec::new(),
    };
    src.lines()
        .filter_map(|l| {
            let (w, c) = l.split_once('\t')?;
            Some((w.to_string(), c.parse().ok()?))
        })
        .collect()
}

pub const LANGS: [&str; 3] = ["en", "ru", "uk"];

/// Классификатор по всем словам.
pub fn builtin_classifier() -> Classifier {
    classifier_with(|_| true, Thresholds::default())
}

/// Классификатор по подмножеству слов (индекс по частоте → брать ли). Нужен, чтобы оставить
/// часть слов «невиданными» и честно измерить n-граммный путь.
pub fn classifier_with(keep: impl Fn(usize) -> bool, th: Thresholds) -> Classifier {
    let mut c = Classifier::new(th);
    for l in LANGS {
        let rows: Vec<_> = rows(l)
            .into_iter()
            .enumerate()
            .filter(|(i, _)| keep(*i))
            .map(|(_, r)| r)
            .collect();
        c.add_language(l, LangModel::from_counts(&rows));
    }
    c
}
