//! Черновой замер (не часть программы): можно ли понять по первым буквам слова, что оно
//! набирается не в той раскладке, и как часто такая догадка ошибается.
//!
//! Запуск: cargo run --release -p ls-sim --example prefix -- <имя>=<папка> [...]
//! В папке — `ru.txt`, `uk.txt`, `en.txt`. LS_MAX — сколько строк брать из файла.
//!
//! Правило «ясно по началу»: набрано k букв (k ≥ kmin), в текущей раскладке слов с таким
//! началом в словаре нет (доля ≤ cur_max), а в другой раскладке слова с таким началом
//! занимают долю ≥ cand_min.

use ls_core::layouts::BuiltinLayouts;
use ls_core::ports::LayoutCatalog;
use ls_core::types::LayoutId;
use std::collections::BTreeMap;

struct Dict {
    words: Vec<String>,
    cum: Vec<f64>,
}

impl Dict {
    fn new(lang: &str, hold: usize) -> Self {
        let m = ls_langdata::model(lang).expect("модель");
        let total = m.total() as f64;
        let mut e: Vec<(String, u64)> = ls_langdata::rows(lang)
            .iter()
            .enumerate()
            .filter(|(i, _)| hold == 0 || i % hold != 0)
            .map(|(_, r)| r.clone())
            .collect();
        e.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
        let mut cum = Vec::with_capacity(e.len() + 1);
        let mut s = 0.0;
        cum.push(0.0);
        for (_, c) in &e {
            s += *c as f64 / total;
            cum.push(s);
        }
        Dict {
            words: e.into_iter().map(|(w, _)| w).collect(),
            cum,
        }
    }

    /// Доля словаря (по частоте) у слов с таким началом.
    fn mass(&self, prefix: &str) -> f64 {
        let p = prefix.replace('ё', "е");
        let lo = self.words.partition_point(|w| w.as_bytes() < p.as_bytes());
        let hi = self.words.partition_point(|w| {
            w.as_bytes() < p.as_bytes() || w.as_bytes().starts_with(p.as_bytes())
        });
        self.cum[hi] - self.cum[lo]
    }
}

fn key_text(c: char, meant: &str, layout: &str) -> Option<String> {
    let (m, l) = (LayoutId(meant.into()), LayoutId(layout.into()));
    let (pos, mods) = BuiltinLayouts::reverse(&m, c)?;
    BuiltinLayouts.translate(&l, pos, mods)
}

/// Соседняя клавиша в том же ряду, дающая букву.
fn neighbour(c: char, meant: &str, step: i32) -> Option<char> {
    let m = LayoutId(meant.into());
    let (mut pos, mods) = BuiltinLayouts::reverse(&m, c)?;
    pos.scan = (pos.scan as i32 + step) as u16;
    let s = BuiltinLayouts.translate(&m, pos, mods)?;
    let ch = s.chars().next()?;
    ch.is_alphabetic().then_some(ch)
}

/// Ведущая цепочка букв токена (как человек её набирает до первого знака или цифры).
fn run_of(tok: &str) -> Vec<char> {
    tok.chars()
        .skip_while(|c| !c.is_alphabetic())
        .take_while(|c| c.is_alphabetic())
        .collect()
}

fn typo(run: &[char], meant: &str, seed: &mut u64) -> Vec<char> {
    let mut next = || {
        *seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (*seed >> 33) as usize
    };
    let n = run.len();
    if n < 2 {
        return run.to_vec();
    }
    let i = next() % n;
    let mut v = run.to_vec();
    match next() % 4 {
        0 => {
            v.remove(i);
        }
        1 => v.insert(i, run[i]),
        2 => {
            let j = i.min(n - 2);
            v.swap(j, j + 1);
        }
        _ => {
            let step = if next() % 2 == 0 { 1 } else { -1 };
            match neighbour(run[i], meant, step).or_else(|| neighbour(run[i], meant, -step)) {
                Some(c) => v[i] = c,
                None => {
                    let j = i.min(n - 2);
                    v.swap(j, j + 1);
                }
            }
        }
    }
    v
}

#[derive(Clone, Copy)]
struct Rule {
    kmin: usize,
    cand_min: f64,
    cur_max: f64,
}

/// На какой букве сработает раннее переключение из `layout` в `other` (None — не сработает).
fn fire(
    run: &[char],
    meant: &str,
    layout: &str,
    other: &str,
    d: &BTreeMap<&str, Dict>,
    r: Rule,
) -> Option<usize> {
    let mut cur = String::new();
    let mut cand = String::new();
    for (i, c) in run.iter().enumerate() {
        if i > 0 && c.is_uppercase() {
            return None;
        }
        let a = key_text(*c, meant, layout)?;
        let b = key_text(*c, meant, other)?;
        cur.push_str(&a.to_lowercase());
        cand.push_str(&b.to_lowercase());
        let k = i + 1;
        if k < r.kmin {
            continue;
        }
        if !cand.chars().all(|c| c.is_alphabetic()) {
            return None;
        }
        if d[other].mass(&cand) >= r.cand_min && d[layout].mass(&cur) <= r.cur_max {
            return Some(k);
        }
    }
    None
}

#[derive(Default, Clone)]
struct Acc {
    n: u64,
    fired: u64,
    letters: u64,
    seen: u64,
    by_k: [u64; 8],
    ex: BTreeMap<String, u64>,
}

impl Acc {
    fn add(&mut self, run: &[char], k: Option<usize>) {
        self.n += 1;
        self.letters += run.len() as u64;
        match k {
            Some(k) => {
                self.fired += 1;
                self.seen += k as u64;
                self.by_k[k.min(7)] += 1;
                *self.ex.entry(run.iter().collect()).or_insert(0) += 1;
            }
            None => self.seen += run.len() as u64,
        }
    }
    fn pct(&self) -> f64 {
        if self.n == 0 {
            0.0
        } else {
            100.0 * self.fired as f64 / self.n as f64
        }
    }
    fn top(&self, n: usize) -> String {
        let mut v: Vec<_> = self.ex.iter().collect();
        v.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        v.iter()
            .take(n)
            .map(|(w, c)| format!("{w}×{c}"))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn load(dir: &str, lang: &str, max: usize) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(format!("{dir}/{lang}.txt")) else {
        return Vec::new();
    };
    let all: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(ls_sim::stream::normalize)
        .collect();
    let step = (all.len() / max.max(1)).max(1);
    all.into_iter().step_by(step).take(max).collect()
}

fn main() {
    let max: usize = std::env::var("LS_MAX")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3000);
    let show: usize = std::env::var("LS_SHOW")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let minlen: usize = std::env::var("LS_MINLEN")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    let hold: usize = std::env::var("LS_HOLD")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let d: BTreeMap<&str, Dict> = ls_langdata::LANGS
        .iter()
        .map(|l| (*l, Dict::new(l, hold)))
        .collect();
    let rules = [
        Rule {
            kmin: 3,
            cand_min: 1e-5,
            cur_max: 0.0,
        },
        Rule {
            kmin: 3,
            cand_min: 1e-4,
            cur_max: 0.0,
        },
        Rule {
            kmin: 4,
            cand_min: 1e-5,
            cur_max: 0.0,
        },
        Rule {
            kmin: 4,
            cand_min: 1e-4,
            cur_max: 0.0,
        },
        Rule {
            kmin: 3,
            cand_min: 1e-5,
            cur_max: 1e-8,
        },
        Rule {
            kmin: 3,
            cand_min: 1e-5,
            cur_max: 1e-7,
        },
        Rule {
            kmin: 4,
            cand_min: 1e-5,
            cur_max: 1e-7,
        },
        Rule {
            kmin: 5,
            cand_min: 1e-5,
            cur_max: 0.0,
        },
    ];
    if hold > 0 {
        // Слова, которых программа «не знает»: каждое hold-е слово словаря убрано из него.
        println!("| слова вне словаря | включена другая | правило | слов | ложно переключено на полуслове, % | примеры |");
        println!("|---|---|---|---|---|---|");
        for lang in ls_langdata::LANGS {
            let others: Vec<&str> = if lang == "en" {
                vec!["ru", "uk"]
            } else {
                vec!["en"]
            };
            for other in others {
                for r in rules {
                    let mut a = Acc::default();
                    for (i, (w, _)) in ls_langdata::rows(lang).iter().enumerate() {
                        if i % hold != 0 {
                            continue;
                        }
                        let run = run_of(w);
                        if run.len() < 3 || run.len() != w.chars().count() {
                            continue;
                        }
                        a.add(&run, fire(&run, lang, lang, other, &d, r));
                    }
                    println!(
                        "| {lang} | {other} | {}, {:e}, {:e} | {} | {:.3} | {} |",
                        r.kmin,
                        r.cand_min,
                        r.cur_max,
                        a.n,
                        a.pct(),
                        a.top(12)
                    );
                }
            }
        }
        return;
    }
    println!("| тексты | слово | включена | правило (k≥, начало в другой ≥, в своей ≤) | слов | переключено на полуслове, % | на 3-й / 4-й / 5-й / 6-й+ букве | чужих букв на экране, % от нынешнего | то же с опечаткой: переключено, % |");
    println!("|---|---|---|---|---|---|---|---|---|");
    for arg in std::env::args().skip(1) {
        let (name, dir) = arg.split_once('=').unwrap_or(("тексты", arg.as_str()));
        for lang in ls_langdata::LANGS {
            let msgs = load(dir, lang, max);
            if msgs.is_empty() {
                continue;
            }
            let others: Vec<&str> = if lang == "en" {
                vec!["ru", "uk"]
            } else {
                vec!["en"]
            };
            for other in others {
                for r in rules {
                    // 0: слово набрано не в той раскладке; 1: слово в своей раскладке.
                    let mut acc = [Acc::default(), Acc::default()];
                    let mut acc_t = [Acc::default(), Acc::default()];
                    let mut seed = 12345u64;
                    for m in &msgs {
                        for tok in m.split_whitespace() {
                            let run = run_of(tok);
                            // Только слова языка текста (латиница внутри русского текста — отдельно).
                            if run.len() < minlen
                                || !run.iter().all(|c| key_text(*c, lang, lang).is_some())
                                || ls_sim::stream::word_lang(tok, lang) != lang
                            {
                                continue;
                            }
                            let t = typo(&run, lang, &mut seed);
                            for (i, layout) in [other, lang].into_iter().enumerate() {
                                let to = if i == 0 { lang } else { other };
                                acc[i].add(&run, fire(&run, lang, layout, to, &d, r));
                                acc_t[i].add(&t, fire(&t, lang, layout, to, &d, r));
                            }
                        }
                    }
                    let rule = format!("{}, {:e}, {:e}", r.kmin, r.cand_min, r.cur_max);
                    for i in 0..2 {
                        let a = &acc[i];
                        let (what, on) = if i == 0 {
                            ("не в той", other)
                        } else {
                            ("в своей", lang)
                        };
                        let late: u64 = a.by_k[6..].iter().sum();
                        println!(
                            "| {name} | {lang}, {what} | {on} | {rule} | {} | {:.3} | {} / {} / {} / {} | {:.1} | {:.3} |",
                            a.n,
                            a.pct(),
                            a.by_k[3],
                            a.by_k[4],
                            a.by_k[5],
                            late,
                            100.0 * a.seen as f64 / a.letters.max(1) as f64,
                            acc_t[i].pct(),
                        );
                        if show > 0 && i == 1 {
                            println!("<!-- ложные, без опечаток: {} -->", a.top(show));
                            println!("<!-- ложные, с опечаткой: {} -->", acc_t[i].top(show));
                        }
                    }
                }
            }
        }
    }
}
