//! Собирает словари для `crates/langdata/data` из двух открытых источников частот слов:
//!
//! 1. FrequencyWords (hermitdave, 2018) — субтитры OpenSubtitles, разговорная речь.
//!    Файлы `ru_full.txt`, `uk_full.txt`, `en_full.txt`. Данные CC BY-SA 4.0.
//! 2. wikipedia-word-frequency (Илья Семёнов) — статьи Википедии, письменная речь.
//!    Файлы `ru_wiki.txt`, `uk_wiki.txt`, `en_wiki.txt` (в источнике: `ruwiki-2022-08-29.txt`,
//!    `ukwiki-2022-08-30.txt`, `enwiki-2023-04-13.txt`). Текст Википедии — CC BY-SA.
//!
//! Запуск: cargo run --release -p ls-langdata --bin build-dicts -- <папка со списками> <папка data>
//! Результат: `{ru,uk,en}.fst` (слово → частота на миллиард слов) и `{ru,uk,en}.ngram`.
//!
//! Частоты источников усредняются: субтитры знают «привет» и «спасибо», Википедия — «Київ» и
//! падежные формы. Украинские субтитры малы (5 млн слов) и наполовину русские, поэтому без
//! Википедии украинский словарь не годится.

use ls_core::classifier::LangModel;
use std::collections::HashMap;
use std::path::Path;

struct Spec {
    lang: &'static str,
    /// Минимальный счёт слова в субтитрах и в Википедии: ниже — в основном опечатки и чужие слова.
    min_subs: u64,
    min_wiki: u64,
    max_words: usize,
}

const SPECS: &[Spec] = &[
    Spec {
        lang: "ru",
        min_subs: 5,
        min_wiki: 30,
        max_words: 400_000,
    },
    Spec {
        lang: "uk",
        min_subs: 3,
        min_wiki: 20,
        max_words: 400_000,
    },
    Spec {
        lang: "en",
        min_subs: 10,
        min_wiki: 100,
        max_words: 250_000,
    },
];

/// Украинские субтитры содержат русскую речь. Слово без «і ї є ґ» убирается из украинских
/// субтитров, если в русских оно во столько раз частотнее (по относительной частоте) и его нет
/// в украинской Википедии.
const UK_RU_FACTOR: f64 = 0.3;

/// Частоты хранятся как число вхождений на столько слов текста.
const SCALE: f64 = 1e9;

fn is_word(lang: &str, w: &str) -> bool {
    let letter = |c: char| match lang {
        "ru" => matches!(c, 'а'..='я' | 'ё'),
        "uk" => matches!(c, 'а'..='щ' | 'ь' | 'ю' | 'я' | 'є' | 'і' | 'ї' | 'ґ'),
        _ => c.is_ascii_lowercase(),
    };
    let apostrophe_ok = lang != "ru";
    let cs: Vec<char> = w.chars().collect();
    if cs.is_empty() || cs.len() > 30 {
        return false;
    }
    cs.iter().enumerate().all(|(i, c)| {
        letter(*c)
            || (apostrophe_ok
                && *c == '\''
                && i > 0
                && i + 1 < cs.len()
                && letter(cs[i - 1])
                && letter(cs[i + 1]))
    })
}

fn load(path: &Path, lang: &str, min_count: u64) -> HashMap<String, u64> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut merged: HashMap<String, u64> = HashMap::new();
    for line in text.lines() {
        let Some((w, c)) = line.split_once(' ') else {
            continue;
        };
        let Ok(c) = c.trim().parse::<u64>() else {
            continue;
        };
        let w = w.to_lowercase().replace(['’', 'ʼ'], "'");
        if c >= min_count && is_word(lang, &w) {
            *merged.entry(w).or_insert(0) += c;
        }
    }
    merged
}

fn relative(counts: &HashMap<String, u64>) -> HashMap<&str, f64> {
    let total: f64 = counts.values().map(|c| *c as f64).sum::<f64>().max(1.0);
    counts
        .iter()
        .map(|(w, c)| (w.as_str(), *c as f64 / total))
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (src, dst) = match args.as_slice() {
        [_, s, d] => (Path::new(s), Path::new(d)),
        _ => {
            eprintln!("build-dicts <папка со списками> <папка data>");
            std::process::exit(2);
        }
    };
    let mut subs: HashMap<&str, HashMap<String, u64>> = HashMap::new();
    let mut wiki: HashMap<&str, HashMap<String, u64>> = HashMap::new();
    for s in SPECS {
        subs.insert(
            s.lang,
            load(
                &src.join(format!("{}_full.txt", s.lang)),
                s.lang,
                s.min_subs,
            ),
        );
        wiki.insert(
            s.lang,
            load(
                &src.join(format!("{}_wiki.txt", s.lang)),
                s.lang,
                s.min_wiki,
            ),
        );
    }

    // Русские слова в украинских субтитрах.
    let ru_rel = relative(&subs["ru"]);
    let uk_total: f64 = subs["uk"].values().map(|c| *c as f64).sum();
    let uk_clean: HashMap<String, u64> = subs["uk"]
        .iter()
        .filter(|(w, c)| {
            let uk_only = w
                .chars()
                .any(|ch| matches!(ch, 'і' | 'ї' | 'є' | 'ґ' | '\''));
            if uk_only || wiki["uk"].contains_key(w.as_str()) {
                return true;
            }
            match ru_rel.get(w.as_str()) {
                Some(r) => *r < UK_RU_FACTOR * (**c as f64 / uk_total),
                None => true,
            }
        })
        .map(|(w, c)| (w.clone(), *c))
        .collect();
    subs.insert("uk", uk_clean);

    std::fs::create_dir_all(dst).expect("папка data");
    for spec in SPECS {
        let (rs, rw) = (relative(&subs[spec.lang]), relative(&wiki[spec.lang]));
        let mut mixed: HashMap<&str, f64> = HashMap::new();
        for (w, r) in rs.iter().chain(rw.iter()) {
            *mixed.entry(w).or_insert(0.0) += r / 2.0;
        }
        let mut rows: Vec<(String, u64)> = mixed
            .into_iter()
            .map(|(w, r)| (w.to_string(), ((r * SCALE).round() as u64).max(1)))
            .collect();
        rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        rows.truncate(spec.max_words);
        let model = LangModel::from_counts(&rows);
        std::fs::write(dst.join(format!("{}.fst", spec.lang)), model.fst_bytes()).expect("fst");
        std::fs::write(
            dst.join(format!("{}.ngram", spec.lang)),
            model.ngram().to_bytes(),
        )
        .expect("ngram");
        println!(
            "{}: {} слов (субтитры {}, Википедия {}), FST {} КБ, n-граммы {} КБ",
            spec.lang,
            model.len(),
            subs[spec.lang].len(),
            wiki[spec.lang].len(),
            model.fst_bytes().len() / 1024,
            model.ngram().to_bytes().len() / 1024
        );
    }
}
