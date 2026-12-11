//! Контроль «правильные слова в своей раскладке»: печатает слова словаря, которые программа
//! изменила или после которых сменила раскладку (те, что считает `metrics` в столбце
//! «изменено»), по одному в строке, с итогом в поле. Нужен, чтобы сравнить две сборки построчно: `control_dump > a.txt` на каждой и `diff`.
use ls_sim::eval::{type_token, Ctx, Outcome};
use ls_sim::Sim;
use std::sync::Arc;

fn main() {
    ls_sim::check_armed(std::env::var("LS_CHECK").is_ok());
    // LS_HELD=1 — словарь без каждого пятого слова, как в первой части `metrics`.
    let c = Arc::new(if std::env::var("LS_HELD").is_ok() {
        ls_langdata::classifier_with(|i| !ls_sim::eval::is_unseen(i), Default::default())
    } else {
        ls_sim::measured_classifier()
    });
    // control_dump <язык> <файл> — то же для токенов текста (вторая часть `metrics`).
    let a: Vec<String> = std::env::args().collect();
    if let [_, lang, file] = a.as_slice() {
        let text = std::fs::read_to_string(file).expect("файл с текстом");
        for t in ls_sim::eval::tokens(&text) {
            if !ls_sim::eval::typeable(t, lang) {
                continue;
            }
            let (outcome, reason) = type_token(&c, t, lang, lang, Ctx::None);
            if outcome != Outcome::Exact {
                let mut s = Sim::new(c.clone(), lang);
                s.type_as(t, lang);
                s.type_as(" ", lang);
                println!(
                    "{lang} {t} -> {} [{}] {outcome:?} {reason:?}",
                    s.doc.trim_end(),
                    s.layout.0
                );
            }
        }
        return;
    }
    for lang in ls_langdata::LANGS {
        let m = ls_langdata::model(lang).unwrap();
        for (w, _) in m.entries() {
            if !ls_sim::eval::typeable(&w, lang) {
                continue;
            }
            let (outcome, reason) = type_token(&c, &w, lang, lang, Ctx::None);
            if outcome != Outcome::Exact {
                let mut s = Sim::new(c.clone(), lang);
                s.type_as(&w, lang);
                s.type_as(" ", lang);
                println!(
                    "{lang} {w} -> {} [{}] {outcome:?} {reason:?}",
                    s.doc.trim_end(),
                    s.layout.0
                );
            }
        }
    }
}
