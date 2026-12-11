//! Слова переписки (`ls_core::slang`) и то, что стоит на их клавишах в другой раскладке:
//! печатает пары, где вторая строка есть в словаре своего языка, с её частотой.
//! По этой таблице выбиралась частота слов переписки (`classifier::SLANG_FLOOR`).
use ls_sim::ls_core::slang::words;
use ls_sim::stream::plain;

fn main() {
    println!("| язык | слово | его частота в словаре | раскладка | на тех же клавишах | частота |");
    println!("|---|---|---|---|---|---|");
    for lang in ls_langdata::LANGS {
        let own = ls_langdata::model(lang).unwrap();
        for other in ls_langdata::LANGS {
            if other == lang {
                continue;
            }
            let m = ls_langdata::model(other).unwrap();
            for w in words(lang) {
                let Some(img) = plain(w, lang, other) else {
                    continue;
                };
                if img == *w {
                    continue;
                }
                let core = img.trim_matches(|c: char| !c.is_alphabetic());
                if let Some(f) = m.lookup(&img).or_else(|| m.lookup(core)) {
                    println!(
                        "| {lang} | {w} | {:?} | {other} | {img} | {f:.2e} |",
                        own.lookup(w).map(|f| format!("{f:.2e}"))
                    );
                }
            }
        }
    }
}
