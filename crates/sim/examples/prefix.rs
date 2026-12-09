//! Черновой замер (не часть программы): можно ли понять по первым буквам слова, что оно
//! набирается не в той раскладке, и как часто такая догадка ошибается.
//!
//! Запуск: cargo run --release -p ls-sim --example prefix -- <имя>=<папка> [...]
//! В папке — `ru.txt`, `uk.txt`, `en.txt`. LS_MAX — сколько строк брать из файла, LS_MINLEN —
//! наименьшая длина слова в буквах, LS_SHOW — сколько примеров ложных срабатываний показать,
//! LS_HOLD=n — вместо текстов проверить слова, убранные из словаря (каждое n-е).
//!
//! Признаки начала слова из k клавиш:
//! * доля словаря (по частоте) у слов с таким началом в текущей раскладке и в другой;
//! * сочетания букв (триграммы): самое редкое сочетание в текущей раскладке и в другой;
//! * перевес правдоподобия по триграммам: насколько начало вероятнее в другой раскладке.

use ls_core::layouts::BuiltinLayouts;
use ls_core::ports::LayoutCatalog;
use ls_core::types::LayoutId;
use std::collections::{BTreeMap, HashMap, HashSet};

struct Dict {
    words: Vec<String>,
    cum: Vec<f64>,
    tri: HashMap<[char; 3], f64>,
    ctx: HashMap<[char; 2], f64>,
    vocab: f64,
}

const K: f64 = 0.05;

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
        let mut tri = HashMap::new();
        let mut ctx = HashMap::new();
        let mut alphabet = HashSet::new();
        for (w, c) in &e {
            s += *c as f64 / total;
            cum.push(s);
            let weight = (1.0 + *c as f64).ln();
            let mut p = vec!['^', '^'];
            p.extend(w.chars());
            p.push('$');
            for ch in &p {
                alphabet.insert(*ch);
            }
            for t in p.windows(3) {
                *tri.entry([t[0], t[1], t[2]]).or_insert(0.0) += weight;
                *ctx.entry([t[0], t[1]]).or_insert(0.0) += weight;
            }
        }
        Dict {
            words: e.into_iter().map(|(w, _)| w).collect(),
            cum,
            tri,
            ctx,
            vocab: alphabet.len().max(1) as f64,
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

    /// Вес сочетания трёх символов в словаре и логарифм вероятности третьего после двух.
    fn tri(&self, t: [char; 3]) -> (f64, f64) {
        let c3 = self.tri.get(&t).copied().unwrap_or(0.0);
        let c2 = self.ctx.get(&[t[0], t[1]]).copied().unwrap_or(0.0);
        (c3, ((c3 + K) / (c2 + K * self.vocab)).ln())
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

/// Токен без знаков перед первой буквой; число букв в начале (длина «слова»).
fn split(tok: &str) -> (Vec<char>, usize) {
    let all: Vec<char> = tok.chars().skip_while(|c| !c.is_alphabetic()).collect();
    let letters = all.iter().take_while(|c| c.is_alphabetic()).count();
    (all, letters)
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

/// Признаки начала слова из k клавиш.
#[derive(Clone, Copy, Debug)]
struct Feat {
    k: usize,
    mass_cur: f64,
    mass_cand: f64,
    /// Самое редкое сочетание букв в текущей раскладке (вес в словаре).
    min_tri_cur: f64,
    /// Самое редкое сочетание букв в другой раскладке.
    min_tri_cand: f64,
    /// Перевес правдоподобия другой раскладки (натуральный логарифм).
    llr: f64,
}

/// Признаки по мере набора. Набор обрывается на клавише, которая не буква ни в одной из двух
/// раскладок (цифра, дефис), и на заглавной внутри слова. Клавиши знаков, которые в другой
/// раскладке буквы (`,` — «б», `;` — «ж»), набор не обрывают.
fn feats(
    run: &[char],
    meant: &str,
    layout: &str,
    other: &str,
    d: &BTreeMap<&str, Dict>,
) -> Vec<Feat> {
    let mut out = Vec::new();
    let (mut cur, mut cand) = (String::new(), String::new());
    let (mut pc, mut pd) = (['^', '^'], ['^', '^']);
    let (mut min_cur, mut min_cand, mut llr) = (f64::INFINITY, f64::INFINITY, 0.0);
    for (i, c) in run.iter().enumerate() {
        if i > 0 && c.is_uppercase() {
            break;
        }
        let (Some(a), Some(b)) = (key_text(*c, meant, layout), key_text(*c, meant, other)) else {
            break;
        };
        let (a, b) = (a.to_lowercase(), b.to_lowercase());
        let (Some(ac), Some(bc)) = (a.chars().next(), b.chars().next()) else {
            break;
        };
        // Клавиша, которая ни в одной из двух раскладок не буква, слово заканчивает.
        if !ac.is_alphabetic() && !bc.is_alphabetic() {
            break;
        }
        // LS_LETTERS=1: раннее правило смотрит только на клавиши, которые в текущей раскладке
        // буквы. LS_LETTERS=2: знаки внутри начала слова допустимы, но срабатывать можно
        // только на клавише, которая в текущей раскладке буква.
        let mode = std::env::var("LS_LETTERS").unwrap_or_default();
        if !ac.is_alphabetic() && mode == "1" {
            break;
        }
        let cur_letter = ac.is_alphabetic() || mode != "2";
        cur.push(ac);
        cand.push(bc);
        let (w1, l1) = d[layout].tri([pc[0], pc[1], ac]);
        let (w2, l2) = d[other].tri([pd[0], pd[1], bc]);
        min_cur = min_cur.min(w1);
        min_cand = min_cand.min(w2);
        llr += l2 - l1;
        pc = [pc[1], ac];
        pd = [pd[1], bc];
        if !cur_letter {
            continue;
        }
        out.push(Feat {
            k: i + 1,
            mass_cur: d[layout].mass(&cur),
            mass_cand: if cand.chars().all(|c| c.is_alphabetic()) {
                d[other].mass(&cand)
            } else {
                0.0
            },
            min_tri_cur: min_cur,
            min_tri_cand: min_cand,
            llr,
        });
    }
    out
}

type Test = fn(&Feat) -> bool;

/// Строгое правило по словарю: 4 буквы, в своей раскладке таких слов нет, в другой их много.
fn rule_a(f: &Feat) -> bool {
    f.k >= 4 && f.mass_cur == 0.0 && f.mass_cand >= 1e-4
}
/// То же, но смелее.
fn rule_b(f: &Feat) -> bool {
    f.k >= 4 && f.mass_cur == 0.0 && f.mass_cand >= 1e-5
}
/// Невозможное сочетание букв: в своей раскладке такого сочетания нет ни в одном слове,
/// в другой все сочетания обычные и слова с таким началом есть.
fn tri3(f: &Feat) -> bool {
    f.k >= 3 && f.min_tri_cur == 0.0 && f.min_tri_cand >= 50.0 && f.mass_cand >= 1e-4
}
fn tri2(f: &Feat) -> bool {
    f.k >= 2 && f.min_tri_cur == 0.0 && f.min_tri_cand >= 200.0 && f.mass_cand >= 1e-3
}
fn tri3_rare(f: &Feat) -> bool {
    f.k >= 3 && f.min_tri_cur <= 2.0 && f.min_tri_cand >= 50.0 && f.mass_cand >= 1e-4
}
/// Перевес правдоподобия по сочетаниям букв.
fn llr10(f: &Feat) -> bool {
    f.k >= 3 && f.llr >= 10.0 && f.mass_cand >= 1e-5
}
fn llr14(f: &Feat) -> bool {
    f.k >= 3 && f.llr >= 14.0 && f.mass_cand >= 1e-5
}
fn llr18(f: &Feat) -> bool {
    f.k >= 3 && f.llr >= 18.0 && f.mass_cand >= 1e-5
}
fn a_or_tri3(f: &Feat) -> bool {
    rule_a(f) || tri3(f)
}
fn a_or_tri2(f: &Feat) -> bool {
    rule_a(f) || tri3(f) || tri2(f)
}
/// Словарь и сочетания вместе: начало невозможно в своей раскладке по словарю, а смелый порог
/// для другой раскладки разрешён, только когда и сочетания букв говорят то же.
fn b_with_llr(f: &Feat) -> bool {
    rule_a(f) || tri3(f) || (rule_b(f) && f.llr >= 10.0)
}
fn b_with_llr_tri2(f: &Feat) -> bool {
    b_with_llr(f) || tri2(f)
}
fn a_and_llr(f: &Feat) -> bool {
    rule_a(f) && f.llr >= 6.0
}

fn c1(f: &Feat) -> bool {
    a_and_llr(f) || llr18(f)
}
fn t3_strong(f: &Feat) -> bool {
    f.k >= 3
        && f.min_tri_cur == 0.0
        && f.min_tri_cand >= 500.0
        && f.mass_cand >= 1e-3
        && f.llr >= 12.0
}
fn c2(f: &Feat) -> bool {
    a_and_llr(f) || t3_strong(f)
}
fn c3(f: &Feat) -> bool {
    a_and_llr(f) || t3_strong(f) || llr18(f)
}
fn c4(f: &Feat) -> bool {
    (rule_a(f) && f.llr >= 4.0) || (f.k >= 3 && f.llr >= 16.0 && f.mass_cand >= 1e-4)
}
fn c5(f: &Feat) -> bool {
    (rule_b(f) && f.llr >= 10.0) || llr18(f)
}
fn c6(f: &Feat) -> bool {
    f.k >= 4 && f.mass_cur == 0.0 && f.mass_cand >= 3e-5 && f.llr >= 8.0
}

const RULES: &[(&str, Test)] = &[
    ("C1: (A и перевес ≥ 6) или L18", c1),
    ("T3s: невозможное сочетание, строго", t3_strong),
    ("C2: (A и перевес ≥ 6) или T3s", c2),
    ("C3: (A и перевес ≥ 6) или T3s или L18", c3),
    ("C4: (A и перевес ≥ 4) или L16", c4),
    ("C5: (B и перевес ≥ 10) или L18", c5),
    ("C6: словарь 3e-5 и перевес ≥ 8", c6),
    ("A: словарь, 4 буквы, строго", rule_a),
    ("B: словарь, 4 буквы, смелее", rule_b),
    ("T3: невозможное сочетание, от 3 букв", tri3),
    ("T2: невозможное сочетание, от 2 букв", tri2),
    ("T3r: редкое сочетание (вес ≤ 2), от 3 букв", tri3_rare),
    ("L10: перевес сочетаний ≥ 10", llr10),
    ("L14: перевес сочетаний ≥ 14", llr14),
    ("L18: перевес сочетаний ≥ 18", llr18),
    ("A или T3", a_or_tri3),
    ("A или T3 или T2", a_or_tri2),
    ("A или T3 или (B и перевес ≥ 10)", b_with_llr),
    ("A или T3 или T2 или (B и перевес ≥ 10)", b_with_llr_tri2),
    ("A и перевес ≥ 6", a_and_llr),
];

fn fire(fs: &[Feat], t: Test) -> Option<usize> {
    fs.iter().find(|f| t(f)).map(|f| f.k)
}

#[derive(Default, Clone)]
struct Acc {
    n: u64,
    fired: u64,
    by_k: [u64; 8],
    ex: BTreeMap<String, u64>,
}

impl Acc {
    fn add(&mut self, run: &[char], k: Option<usize>, keep: bool) {
        self.n += 1;
        if let Some(k) = k {
            self.fired += 1;
            self.by_k[k.min(7)] += 1;
            if keep {
                *self.ex.entry(run.iter().collect()).or_insert(0) += 1;
            }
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

fn env(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn others(lang: &str) -> Vec<&'static str> {
    if lang == "en" {
        vec!["ru", "uk"]
    } else {
        vec!["en"]
    }
}

fn main() {
    let max = env("LS_MAX", 3000);
    let show = env("LS_SHOW", 0);
    let minlen = env("LS_MINLEN", 1);
    let hold = env("LS_HOLD", 0);
    let d: BTreeMap<&str, Dict> = ls_langdata::LANGS
        .iter()
        .map(|l| (*l, Dict::new(l, hold)))
        .collect();
    if hold > 0 {
        // Слова, которых программа «не знает»: каждое hold-е слово словаря убрано из него.
        println!("| слова вне словаря | включена другая | правило | слов | ложно переключено на полуслове, % | примеры |");
        println!("|---|---|---|---|---|---|");
        for lang in ls_langdata::LANGS {
            for other in others(lang) {
                let mut accs = vec![Acc::default(); RULES.len()];
                for (i, (w, _)) in ls_langdata::rows(lang).iter().enumerate() {
                    if i % hold != 0 {
                        continue;
                    }
                    let (run, letters) = split(w);
                    if letters < minlen.max(3) || letters != w.chars().count() {
                        continue;
                    }
                    let fs = feats(&run, lang, lang, other, &d);
                    for (a, (_, t)) in accs.iter_mut().zip(RULES) {
                        a.add(&run, fire(&fs, *t), true);
                    }
                }
                for (a, (name, _)) in accs.iter().zip(RULES) {
                    println!(
                        "| {lang} | {other} | {name} | {} | {:.3} | {} |",
                        a.n,
                        a.pct(),
                        a.top(show.max(8))
                    );
                }
            }
        }
        return;
    }
    println!("| тексты | слово | включена | правило | слов | переключено на полуслове, % | на 2-й / 3-й / 4-й / 5-й / 6-й+ букве | то же с опечаткой: переключено, % |");
    println!("|---|---|---|---|---|---|---|---|");
    for arg in std::env::args().skip(1) {
        let (name, dir) = arg.split_once('=').unwrap_or(("тексты", arg.as_str()));
        for lang in ls_langdata::LANGS {
            let msgs = load(dir, lang, max);
            if msgs.is_empty() {
                continue;
            }
            for other in others(lang) {
                // 0: слово набрано не в той раскладке; 1: слово в своей раскладке.
                let mut acc = vec![[Acc::default(), Acc::default()]; RULES.len()];
                let mut acc_t = acc.clone();
                let mut seed = 12345u64;
                for m in &msgs {
                    for tok in m.split_whitespace() {
                        let (run, letters) = split(tok);
                        // Только слова языка текста (латиница внутри русского текста — отдельно).
                        if letters < minlen
                            || !run[..letters]
                                .iter()
                                .all(|c| key_text(*c, lang, lang).is_some())
                            || ls_sim::stream::word_lang(tok, lang) != lang
                        {
                            continue;
                        }
                        let mut t = typo(&run[..letters], lang, &mut seed);
                        t.extend_from_slice(&run[letters..]);
                        for (i, layout) in [other, lang].into_iter().enumerate() {
                            let to = if i == 0 { lang } else { other };
                            let fs = feats(&run, lang, layout, to, &d);
                            let ft = feats(&t, lang, layout, to, &d);
                            for (j, (_, test)) in RULES.iter().enumerate() {
                                acc[j][i].add(&run, fire(&fs, *test), i == 1);
                                acc_t[j][i].add(&t, fire(&ft, *test), i == 1);
                            }
                        }
                    }
                }
                for (j, (rule, _)) in RULES.iter().enumerate() {
                    for i in 0..2 {
                        let a = &acc[j][i];
                        let (what, on) = if i == 0 {
                            ("не в той", other)
                        } else {
                            ("в своей", lang)
                        };
                        let late: u64 = a.by_k[6..].iter().sum();
                        println!(
                            "| {name} | {lang}, {what} | {on} | {rule} | {} | {:.3} | {} / {} / {} / {} / {} | {:.3} |",
                            a.n,
                            a.pct(),
                            a.by_k[2],
                            a.by_k[3],
                            a.by_k[4],
                            a.by_k[5],
                            late,
                            acc_t[j][i].pct(),
                        );
                        if show > 0 && i == 1 {
                            println!("<!-- ложные, без опечаток: {} -->", a.top(show));
                            println!("<!-- ложные, с опечаткой: {} -->", acc_t[j][i].top(show));
                        }
                    }
                }
            }
        }
    }
}
