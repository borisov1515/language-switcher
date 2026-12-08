//! Набор «как в жизни»: сообщения подряд в одно поле, раскладку человек не переключает
//! (см. `ls_sim::stream`). Печатает метрики в Markdown.
//!
//! Запуск: cargo run --release -p ls-sim --bin stream -- <папка с текстами> [ещё папки…]
//! В папке — `ru.txt`, `uk.txt`, `en.txt` (по сообщению в строке; латинские слова внутри
//! русского и украинского текста набираются клавишами EN). Строки, начинающиеся с `#`, и пустые
//! пропускаются. LS_MAX — сколько сообщений брать из файла (по умолчанию 3000, равномерно по
//! файлу). LS_MISSES — сколько частых промахов показать (по умолчанию 25). LS_APP — программа,
//! в которой идёт набор (по умолчанию notepad). LS_STRICT=1 — считать эту программу внесённой
//! в список со строгим порогом (`Config::strict_apps`; до 6 декабря в нём были `code` и `cursor`).

use ls_sim::stream::*;
use std::sync::Arc;

fn load(dir: &str, lang: &str, max: usize) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(format!("{dir}/{lang}.txt")) else {
        return Vec::new();
    };
    let all: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(normalize)
        .filter(|l| {
            let n = l.split_whitespace().count();
            (1..=30).contains(&n) && typeable_message(l, lang)
        })
        .collect();
    let step = (all.len() / max.max(1)).max(1);
    all.into_iter().step_by(step).take(max).collect()
}

fn sets(lang: &str) -> Vec<Vec<&'static str>> {
    match lang {
        "ru" => vec![
            vec!["en", "ru"],
            vec!["en", "ru", "uk"],
            vec!["en", "uk", "ru"],
        ],
        "uk" => vec![
            vec!["en", "uk"],
            vec!["en", "uk", "ru"],
            vec!["en", "ru", "uk"],
        ],
        _ => vec![vec!["en", "ru"], vec!["en", "uk"], vec!["en", "ru", "uk"]],
    }
}

fn main() {
    // Сверка списка `armed` на каждой клавише нужна тестам, а не замеру (LS_CHECK=1 включает).
    ls_sim::check_armed(std::env::var("LS_CHECK").is_ok());
    let max: usize = std::env::var("LS_MAX")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3000);
    let nmiss: usize = std::env::var("LS_MISSES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(25);
    let app = std::env::var("LS_APP").unwrap_or_else(|_| "notepad".into());
    let strict = std::env::var("LS_STRICT").is_ok_and(|v| v == "1");
    let c = Arc::new(ls_langdata::builtin_classifier());
    let dirs: Vec<String> = std::env::args().skip(1).collect();
    println!("| тексты | язык | раскладки (по приоритету) | начало | сообщений | слов в чужой раскладке | исправлено, % | осталось, % | испорчено, % | из них 1–3 буквы: исправлено, % | первое слово: исправлено, % | слов в своей раскладке | испорчено, % | сообщения без ошибок, % |");
    println!("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|");
    let mut misses = Vec::new();
    // Строки второй таблицы: исправление по началу слова (ADR-038).
    let mut early_rows = Vec::new();
    for dir in &dirs {
        let name = std::path::Path::new(dir)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        for lang in ls_langdata::LANGS {
            let msgs = load(dir, lang, max);
            if msgs.is_empty() {
                continue;
            }
            for set in sets(lang) {
                let mut starts: Vec<Start> = set
                    .iter()
                    .filter(|l| **l != lang)
                    .map(|l| Start::Force(l))
                    .collect();
                starts.push(Start::Carry);
                for st in starts {
                    let first = match st {
                        Start::Force(l) => l,
                        Start::Carry => lang,
                    };
                    let r = run_in(&app, strict, &c, &msgs, lang, &set, first, st);
                    let wrong = r.sum(|k, _, _| k == Kind::Wrong);
                    let short = r.sum(|k, l, _| k == Kind::Wrong && l <= 3);
                    let firstw = r.sum(|k, _, f| k == Kind::Wrong && f);
                    let right = r.sum(|k, _, _| k == Kind::Right);
                    let st_name = match st {
                        Start::Force(l) => format!("каждое с {}", l.to_uppercase()),
                        Start::Carry => "подряд".to_string(),
                    };
                    println!(
                        "| {name} | {} | {} | {st_name} | {} | {} | {:.1} | {:.1} | {:.2} | {:.1} (из {}) | {:.1} (из {}) | {} | {:.3} | {:.1} |",
                        lang.to_uppercase(),
                        set.iter().map(|l| l.to_uppercase()).collect::<Vec<_>>().join("+"),
                        r.messages,
                        wrong.total,
                        wrong.pct(wrong.ok),
                        wrong.pct(wrong.missed),
                        wrong.pct(wrong.spoiled),
                        short.pct(short.ok),
                        short.total,
                        firstw.pct(firstw.ok),
                        firstw.total,
                        right.total,
                        right.pct(right.spoiled),
                        100.0 * r.messages_ok as f64 / r.messages.max(1) as f64,
                    );
                    let long = r.sum(|k, l, _| k == Kind::Wrong && l >= 4);
                    let at = |f: fn(usize) -> bool| -> u32 {
                        r.early_at
                            .iter()
                            .filter(|(k, _)| f(**k))
                            .map(|(_, n)| n)
                            .sum()
                    };
                    early_rows.push(format!(
                        "| {name} | {} | {} | {st_name} | {} | {:.1} | {:.1} | {} / {} / {} | {} | {} |",
                        lang.to_uppercase(),
                        set.iter().map(|l| l.to_uppercase()).collect::<Vec<_>>().join("+"),
                        long.total,
                        long.pct(long.early),
                        long.pct(long.ok),
                        at(|k| k <= 3),
                        at(|k| k == 4),
                        at(|k| k >= 5),
                        wrong.early - wrong.early_ok,
                        right.early,
                    ));
                    let carry = std::env::var("LS_CARRY").is_ok();
                    if (st != Start::Carry) != carry
                        && set.len() == 3
                        && sets(lang).iter().find(|x| x.len() == 3) == Some(&set)
                    {
                        misses.push((format!("{name}, {}, {st_name}", lang.to_uppercase()), r));
                    }
                }
            }
        }
    }
    println!("\n#### Исправление по началу слова, не дожидаясь разделителя (ADR-038)\n");
    println!("| тексты | язык | раскладки (по приоритету) | начало | слов в чужой раскладке из 4+ букв | исправлено до разделителя, % | исправлено всего, % | на 3-й / 4-й / 5-й и дальше клавише, раз | исправлено по началу, а в поле не то, слов | слов в своей раскладке, тронутых по началу |");
    println!("|---|---|---|---|---|---|---|---|---|---|");
    for row in &early_rows {
        println!("{row}");
    }
    for (title, r) in &misses {
        if !r.touched.is_empty() {
            println!("\nСлова в своей раскладке, тронутые по началу ({title}):\n");
            for ((want, got), n) in &r.touched {
                println!("- `{want}` → `{got}` ({n})");
            }
        }
        if !r.early_bad.is_empty() {
            println!("\nИсправлено по началу, а в поле не то ({title}):\n");
            for ((want, got), n) in &r.early_bad {
                println!("- `{want}` → `{got}` ({n})");
            }
        }
    }
    for (title, r) in misses {
        println!("\n#### Частые промахи: {title}\n");
        let mut by_reason: std::collections::BTreeMap<&str, u32> = Default::default();
        for ((_, _, why), n) in &r.misses {
            *by_reason.entry(why.as_str()).or_insert(0) += n;
        }
        let mut by_reason: Vec<_> = by_reason.into_iter().collect();
        by_reason.sort_by_key(|x| std::cmp::Reverse(x.1));
        println!(
            "По причинам: {}.\n",
            by_reason
                .iter()
                .map(|(w, n)| format!("{w} {n}"))
                .collect::<Vec<_>>()
                .join(", ")
        );
        println!("| задумано | в поле | причина | раз |\n|---|---|---|---|");
        for ((want, got, why), n) in r.top_misses(nmiss) {
            println!("| `{want}` | `{got}` | {why} | {n} |");
        }
        if std::env::var("LS_SHOW").is_ok() {
            println!("\nСообщения с ошибками:\n");
            for (want, got) in &r.bad {
                println!("- `{want}` → `{got}`");
            }
        }
    }
}
