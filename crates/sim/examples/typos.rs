//! Слова с опечатками в наборе «как в жизни» (см. `ls_sim::stream` и `ls_sim::typos`): тот же
//! текст набирается дважды, как есть и с одной опечаткой в каждом слове от четырёх букв.
//! Печатает в Markdown, сколько слов от четырёх букв исправлено в чужой раскладке и сколько
//! испорчено в своей, и что чаще всего портится.
//!
//! typos <папка с ru.txt uk.txt en.txt> [ещё папки…]
//! LS_MAX — сколько сообщений брать из файла (по умолчанию 3000, равномерно по файлу).
//! LS_SEED — зерно опечаток (по умолчанию 1). LS_SHOW — сколько примеров печатать (15).
use ls_sim::stream::*;
use ls_sim::typos::with_typos;
use std::sync::Arc;

fn env(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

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
        "ru" => vec![vec!["en", "ru"], vec!["en", "ru", "uk"]],
        "uk" => vec![vec!["en", "uk"], vec!["en", "ru", "uk"]],
        _ => vec![vec!["en", "ru"], vec!["en", "ru", "uk"]],
    }
}

fn main() {
    ls_sim::check_armed(std::env::var("LS_CHECK").is_ok());
    let (max, show) = (env("LS_MAX", 3000), env("LS_SHOW", 15));
    let seed = env("LS_SEED", 1) as u64;
    let c = Arc::new(ls_sim::measured_classifier());
    println!("| тексты | язык | раскладки (по приоритету) | начало | слов от 4 букв в чужой раскладке | исправлено: без опечаток, % | с опечаткой, % | слов от 4 букв в своей раскладке | испорчено: без опечаток, % | с опечаткой, % | из них тронуто по началу слова |");
    println!("|---|---|---|---|---|---|---|---|---|---|---|");
    let mut lists = Vec::new();
    for dir in std::env::args().skip(1) {
        let name = std::path::Path::new(&dir)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        for lang in ls_langdata::LANGS {
            let clean = load(&dir, lang, max);
            if clean.is_empty() {
                continue;
            }
            let mut s = seed;
            let dirty: Vec<String> = clean.iter().map(|m| with_typos(m, lang, &mut s)).collect();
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
                    let a = run(&c, &clean, lang, &set, first, st);
                    let b = run(&c, &dirty, lang, &set, first, st);
                    let long = |r: &Report, k: Kind| r.sum(|x, l, _| x == k && l >= 4);
                    let (aw, bw) = (long(&a, Kind::Wrong), long(&b, Kind::Wrong));
                    let (ar, br) = (long(&a, Kind::Right), long(&b, Kind::Right));
                    let st_name = match st {
                        Start::Force(l) => format!("каждое с {}", l.to_uppercase()),
                        Start::Carry => "подряд".to_string(),
                    };
                    let set_name = set
                        .iter()
                        .map(|l| l.to_uppercase())
                        .collect::<Vec<_>>()
                        .join("+");
                    println!(
                        "| {name} | {} | {set_name} | {st_name} | {} → {} | {:.1} | {:.1} | {} → {} | {:.3} | {:.3} | {} |",
                        lang.to_uppercase(),
                        aw.total,
                        bw.total,
                        aw.pct(aw.ok),
                        bw.pct(bw.ok),
                        ar.total,
                        br.total,
                        ar.pct(ar.spoiled),
                        br.pct(br.spoiled),
                        b.touched.values().sum::<u32>(),
                    );
                    lists.push((
                        format!("{name}, {}, {set_name}, {st_name}", lang.to_uppercase()),
                        b,
                    ));
                }
            }
        }
    }
    for (title, r) in &lists {
        let mut spoiled: Vec<_> = r
            .spoiled
            .iter()
            .filter(|((want, _, _), _)| want.chars().filter(|c| c.is_alphabetic()).count() >= 4)
            .collect();
        if spoiled.is_empty() {
            continue;
        }
        spoiled.sort_by_key(|x| std::cmp::Reverse(*x.1));
        println!("\n#### С опечаткой, в поле не то, что набрано, и не то, что задумано: {title}\n");
        println!("| набрано (с опечаткой) | в поле | причина | раз |");
        println!("|---|---|---|---|");
        for ((want, got, why), n) in spoiled.iter().take(show) {
            println!("| `{want}` | `{got}` | {why} | {n} |");
        }
    }
}
