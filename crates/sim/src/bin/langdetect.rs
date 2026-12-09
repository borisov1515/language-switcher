//! Замер определения языка видимого текста (функция 2, ADR-011; см. `ls_sim::langeval`).
//! Печатает таблицы в Markdown.
//!
//! Запуск: cargo run --release -p ls-sim --bin langdetect -- [папка с текстами…]
//! Без папки берётся `tests/corpora/chat`. В папке — `ru.txt`, `uk.txt`, `en.txt`, по сообщению
//! (или предложению) в строке; пустые строки и строки с `#` пропускаются.
//! LS_MAX — сколько окон брать на случай (по умолчанию 2000, равномерно по тексту).
//! LS_MISSES=1 — показать под строкой таблицы первые окна с неверным ответом.

use ls_sim::langeval::*;
use ls_sim::ls_core::langdetect::{detect_with, Options};

const LANGS: [&str; 3] = ["en", "ru", "uk"];
const SEED: u64 = 20261209;

fn samples(list: &[String]) {
    if std::env::var("LS_MISSES").is_ok() {
        for s in list {
            println!("    неверно — {s}");
        }
    }
}

fn head(title: &str) {
    println!("\n### {title}\n");
    println!("| Случай | Окон | Язык назван, % | Неверно, % | Смешанный, % | Мало букв, % | Чужой, % | Известных слов, %: у 5 % окон меньше / медиана / у 5 % окон больше |");
    println!("|---|---|---|---|---|---|---|---|");
}

fn row(name: &str, t: &Tally) {
    let pct = |n: u32| 100.0 * f64::from(n) / f64::from(t.total.max(1));
    println!(
        "| {name} | {} | {:.1} | {:.2} | {:.1} | {:.1} | {:.1} | {} / {} / {} |",
        t.total,
        t.answered(),
        t.wrong_pct(),
        pct(t.mixed),
        pct(t.few),
        pct(t.foreign),
        t.known_at(0.05),
        t.known_at(0.5),
        t.known_at(0.95),
    );
    samples(&t.samples);
}

fn mix_head(title: &str, first: &str) {
    println!("\n### {title}\n");
    println!("| {first} | Окон | Назван ближний, % | Назван дальний, % | Назван третий, % | Не назван, % |");
    println!("|---|---|---|---|---|---|");
}

fn mix_row(name: &str, t: &MixTally) {
    println!(
        "| {name} | {} | {:.1} | {:.2} | {:.2} | {:.1} |",
        t.total,
        t.near_pct(),
        t.far_pct(),
        t.other_pct(),
        t.none_pct()
    );
    samples(&t.samples);
}

fn main() {
    let mut dirs: Vec<String> = std::env::args().skip(1).collect();
    if dirs.is_empty() {
        dirs.push("tests/corpora/chat".into());
    }
    let max: usize = std::env::var("LS_MAX")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2000);
    let c = ls_langdata::builtin_classifier();
    let same = |l: &str| l.to_string();

    for dir in &dirs {
        let texts: Vec<(&str, Vec<String>)> = LANGS
            .iter()
            .map(|l| (*l, load(dir, l)))
            .filter(|(_, m)| !m.is_empty())
            .collect();
        println!("\n## Тексты: `{dir}`\n");
        for (l, m) in &texts {
            let n: u32 = m.iter().map(|s| letters(s)).sum();
            println!("- {l}: сообщений {}, букв {n}", m.len());
        }
        let pairs = || {
            texts.iter().flat_map(|near| {
                texts
                    .iter()
                    .filter(move |far| far.0 != near.0)
                    .map(move |far| (near, far))
            })
        };

        head("Один язык в окне, языки пользователя en+ru+uk");
        for (lang, msgs) in &texts {
            for (target, min) in [(20, 20), (40, 40), (80, 40), (200, 40), (600, 40)] {
                let o = Options::text(min);
                let t = single(&c, msgs, lang, &LANGS, target, &o, max, same);
                row(&format!("{lang}, окно ≈{target} букв, порог {min}"), &t);
            }
        }

        head("Один язык в окне, два языка пользователя (решает письменность)");
        for (lang, msgs) in &texts {
            let set: &[&str] = match *lang {
                "uk" => &["en", "uk"],
                _ => &["en", "ru"],
            };
            let t = single(&c, msgs, lang, set, 40, &Options::text(40), max, same);
            row(&format!("{lang}, окно ≈40 букв, {}", set.join("+")), &t);
        }

        mix_head(
            "Два языка в окне: ближняя часть одного языка, дальняя — другого",
            "Ближний ← дальний, букв",
        );
        for (near_letters, far_letters) in [(60, 40), (130, 70), (260, 140), (130, 270), (260, 600)]
        {
            for (near, far) in pairs() {
                let t = mixed(
                    &c,
                    (near.0, &near.1),
                    (far.0, &far.1),
                    &LANGS,
                    near_letters,
                    far_letters,
                    &Options::text(40),
                    max,
                );
                mix_row(
                    &format!("{} ← {}, {near_letters} + {far_letters}", near.0, far.0),
                    &t,
                );
            }
        }

        mix_head(
            "Двое пишут на разных языках, сообщения через одно",
            "Ближайшее ← собеседник, букв в окне",
        );
        for target in [100, 300] {
            for (near, far) in pairs() {
                let t = interleaved(
                    &c,
                    (near.0, &near.1),
                    (far.0, &far.1),
                    &LANGS,
                    target,
                    &Options::text(40),
                    max,
                );
                mix_row(&format!("{} ← {}, ≈{target}", near.0, far.0), &t);
            }
        }

        println!("\n### Сколько ближних букв судить первыми (`near_letters`)\n");
        println!("Все шесть пар языков вместе; дальняя часть — 600 букв другого языка. В ячейке: назван ближний язык, % / назван дальний, %.\n");
        let near_parts = [80, 130, 180, 260, 400];
        println!(
            "| near_letters | {} |",
            near_parts.map(|n| format!("ближних {n}")).join(" | ")
        );
        println!("|---|{}", "---|".repeat(near_parts.len()));
        for near_letters in [120, 180, 250, 350, 500, 100_000] {
            let o = Options {
                near_letters,
                ..Options::text(40)
            };
            let cells = near_parts.map(|n| {
                let mut sum = MixTally::default();
                for (near, far) in pairs() {
                    let t = mixed(
                        &c,
                        (near.0, &near.1),
                        (far.0, &far.1),
                        &LANGS,
                        n,
                        600,
                        &o,
                        max,
                    );
                    sum.total += t.total;
                    sum.near += t.near;
                    sum.far += t.far;
                }
                format!("{:.1} / {:.2}", sum.near_pct(), sum.far_pct())
            });
            let name = if near_letters > 10_000 {
                "весь текст".to_string()
            } else {
                near_letters.to_string()
            };
            println!("| {name} | {} |", cells.join(" | "));
        }

        head("Текст с экрана: распознаватель без украинского языка (портится доля слов)");
        for (lang, msgs) in texts.iter().filter(|(l, _)| *l != "en") {
            for share in [0.3, 0.4] {
                for target in [40, 80, 200] {
                    for (name, o) in [("строго", Options::ocr(40)), ("обычно", Options::text(40))]
                    {
                        let mut rng = Rng(SEED);
                        let t = single(&c, msgs, lang, &LANGS, target, &o, max, |l| {
                            degrade(l, &mut rng, share)
                        });
                        let pct = share * 100.0;
                        row(
                            &format!("{lang}, испорчено {pct:.0} % слов, окно ≈{target}, {name}"),
                            &t,
                        );
                    }
                }
            }
        }

        head("Текст с экрана: распознаватель без кириллицы, латинский мусор (любой ответ неверен)");
        for (lang, msgs) in texts.iter().filter(|(l, _)| *l != "en") {
            for target in [40, 80, 200] {
                for (name, o) in [("строго", Options::ocr(40)), ("обычно", Options::text(40))]
                {
                    let mut rng = Rng(SEED);
                    let t = single(&c, msgs, "-", &LANGS, target, &o, max, |l| {
                        junk_latin(l, &mut rng)
                    });
                    row(&format!("мусор из {lang}, окно ≈{target}, {name}"), &t);
                }
            }
        }

        head("Чистый текст при строгой проверке (сколько ответов она отнимает)");
        for (lang, msgs) in &texts {
            for target in [40, 80, 200] {
                let t = single(&c, msgs, lang, &LANGS, target, &Options::ocr(40), max, same);
                row(&format!("{lang}, окно ≈{target}, строго"), &t);
            }
        }

        // Время одного вызова на тексте около 1500 знаков.
        let langs: Vec<String> = LANGS.iter().map(|s| s.to_string()).collect();
        println!("\n### Время вызова на тексте около 1500 знаков\n");
        println!("| Язык | Знаков | Вызовов | Среднее, мкс | Худшее, мкс |");
        println!("|---|---|---|---|---|");
        for (lang, msgs) in &texts {
            let mut lines: Vec<&str> = Vec::new();
            let mut chars = 0;
            for m in msgs.iter().rev() {
                if chars >= 1500 {
                    break;
                }
                chars += m.chars().count() + 1;
                lines.push(m);
            }
            let runs = 2000;
            let (mut total, mut worst) = (0u128, 0u128);
            for _ in 0..runs {
                let t = std::time::Instant::now();
                let d = detect_with(lines.iter().copied(), &langs, &c, &Options::ocr(40));
                let us = t.elapsed().as_micros();
                std::hint::black_box(d);
                total += us;
                worst = worst.max(us);
            }
            println!(
                "| {lang} | {chars} | {runs} | {} | {worst} |",
                total / runs as u128
            );
        }
    }
}
