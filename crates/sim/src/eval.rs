//! Корпуса и метрики (portal/testing.html, уровни L0–L1). Каждое слово «набирается» клавишами
//! через симулятор и контроллер, результат читается из поля ввода — так же, как в системных тестах.

use crate::Sim;
use ls_core::classifier::Classifier;
use ls_core::diag::Reason;
use ls_core::layouts::BuiltinLayouts;
use ls_core::types::LayoutId;
use ls_langdata::{rows, LANGS};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Каждое пятое слово по частоте не попадает в словарь классификатора («невиданные»).
pub fn is_unseen(idx: usize) -> bool {
    idx % 5 == 4
}

/// Можно ли набрать строку клавишами раскладки `lang`.
pub fn typeable(text: &str, lang: &str) -> bool {
    let l = LayoutId(lang.to_string());
    text.chars()
        .all(|c| BuiltinLayouts::reverse(&l, c).is_some())
}

fn third(a: &str, b: &str) -> &'static str {
    LANGS
        .iter()
        .find(|l| **l != a && **l != b)
        .copied()
        .unwrap_or("en")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Текст и раскладка такие, как хотел человек.
    Exact,
    /// Текст верный, но включена другая раскладка с теми же буквами (RU вместо UA и наоборот).
    TextOnly,
    /// Ничего не тронуто.
    Untouched,
    /// Текст изменён, но не на задуманный.
    Wrong,
}

/// Что было набрано в окне до проверяемого слова (ADR-024).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ctx {
    /// Ничего: решает приоритет из настроек (EN, RU, UA).
    None,
    /// Слово на задуманном языке.
    Same,
    /// Слово на третьем языке (для RU при EN — украинское): худший случай.
    Other,
}

fn seed_word(lang: &str) -> &'static str {
    match lang {
        "ru" => "привет ",
        "uk" => "привіт ",
        _ => "hello ",
    }
}

/// Набрать `token` (задуман в раскладке `meant`) при включённой `current` и вернуть исход.
/// Порядок языков из настроек для прогона (по умолчанию — порядок каталога: en, ru, uk).
pub static PRIORITY: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();

pub fn type_token(
    c: &Arc<Classifier>,
    token: &str,
    meant: &str,
    current: &str,
    ctx: Ctx,
) -> (Outcome, Option<Reason>) {
    let mut s = Sim::new(c.clone(), current);
    if let Some(order) = PRIORITY.get() {
        s.ctl.config.layouts = order
            .iter()
            .map(|l| ls_core::types::LayoutId(l.clone()))
            .collect();
    }
    let seed = match ctx {
        Ctx::None => None,
        Ctx::Same => Some(meant),
        Ctx::Other => Some(third(meant, current)),
    };
    if let Some(lang) = seed.filter(|_| meant != current) {
        s.force_layout(lang);
        s.type_as(seed_word(lang), lang);
        s.force_layout(current);
    }
    let before = s.doc.clone();
    let typed_plain = {
        let mut p = Sim::new(Arc::new(Classifier::default()), current);
        p.type_as(token, meant);
        p.doc
    };
    s.type_as(token, meant);
    s.type_as(" ", meant);
    let reason = s.ctl.diag().last().map(|r| r.reason);
    let outcome = if s.doc == format!("{before}{token} ") {
        if s.layout.0 == meant || meant == current {
            Outcome::Exact
        } else {
            Outcome::TextOnly
        }
    } else if s.doc == format!("{before}{typed_plain} ") {
        Outcome::Untouched
    } else {
        Outcome::Wrong
    };
    (outcome, reason)
}

#[derive(Debug, Default, Clone)]
pub struct Tally {
    pub total: u32,
    pub exact: u32,
    pub text_only: u32,
    pub untouched: u32,
    pub wrong: u32,
    pub reasons: BTreeMap<String, u32>,
}

impl Tally {
    pub fn add(&mut self, r: (Outcome, Option<Reason>)) {
        self.total += 1;
        match r.0 {
            Outcome::Exact => self.exact += 1,
            Outcome::TextOnly => self.text_only += 1,
            Outcome::Wrong => self.wrong += 1,
            Outcome::Untouched => {
                self.untouched += 1;
                if let Some(x) = r.1 {
                    *self.reasons.entry(format!("{x:?}")).or_insert(0) += 1;
                }
            }
        }
    }
    pub fn pct(&self, n: u32) -> f64 {
        100.0 * n as f64 / self.total.max(1) as f64
    }
    /// Доля слов, где текст стал верным (раскладка могла оказаться соседней кириллической).
    pub fn text_ok(&self) -> f64 {
        (self.exact + self.text_only) as f64 / self.total.max(1) as f64
    }
    pub fn exact_rate(&self) -> f64 {
        self.exact as f64 / self.total.max(1) as f64
    }
}

/// Корпус «ошибки раскладки»: слова языка `a`, набранные при раскладке `b`.
/// `step` — брать каждое N-е слово (для скорости в тестах).
pub fn layout_errors(
    c: &Arc<Classifier>,
    a: &str,
    b: &str,
    unseen: bool,
    ctx: Ctx,
    step: usize,
) -> Tally {
    let mut t = Tally::default();
    for (i, (w, _)) in rows(a).iter().enumerate() {
        if is_unseen(i) != unseen || (i / 5) % step != 0 || w.chars().count() < 2 {
            continue;
        }
        if !typeable(w, a) {
            continue;
        }
        // Слово выглядит одинаково в обеих раскладках — исправлять нечего.
        if same_in_both(w, a, b) {
            continue;
        }
        t.add(type_token(c, w, a, b, ctx));
    }
    t
}

fn same_in_both(word: &str, a: &str, b: &str) -> bool {
    let mut p = Sim::new(Arc::new(Classifier::default()), b);
    p.type_as(word, a);
    p.doc == word
}

/// Контроль: правильные слова в правильной раскладке. Возвращает (всего, изменено).
pub fn control(c: &Arc<Classifier>, lang: &str, unseen: bool, step: usize) -> (u32, u32) {
    let (mut total, mut bad) = (0, 0);
    for (i, (w, _)) in rows(lang).iter().enumerate() {
        if is_unseen(i) != unseen || (i / 5) % step != 0 || !typeable(w, lang) {
            continue;
        }
        total += 1;
        if type_token(c, w, lang, lang, Ctx::None).0 != Outcome::Exact {
            bad += 1;
        }
    }
    (total, bad)
}

/// Исключения: ссылки, почта, пути, идентификаторы, хэштеги, файлы, слова с цифрами.
pub fn exception_tokens() -> Vec<String> {
    let en = rows("en");
    let mut out = Vec::new();
    for pair in en.chunks(2).take(2500) {
        let a = &pair[0].0;
        let b = pair.get(1).map_or("x", |p| p.0.as_str());
        if a.contains('\'') || b.contains('\'') {
            continue;
        }
        let cap = format!("{}{}", b[..1].to_uppercase(), &b[1..]);
        out.push(format!("https://{a}.com/{b}"));
        out.push(format!("{a}@{b}.org"));
        out.push(format!("{a}{cap}"));
        out.push(format!("{a}_{b}"));
        out.push(format!("/usr/{a}/{b}"));
        out.push(format!("#{a}"));
        out.push(format!("@{a}"));
        out.push(format!("{a}.txt"));
        out.push(format!("{a}{}", (a.len() * 7) % 100 + 1));
        out.push(format!("www.{a}.{}", &b[..b.len().min(2)]));
    }
    out
}

/// Технические слова, которых может не быть в словарях: должны остаться как есть.
pub const TECH_WORDS: &[&str] = &[
    "kubectl",
    "nginx",
    "tokio",
    "serde",
    "clippy",
    "rustfmt",
    "docker",
    "redis",
    "postgres",
    "webpack",
    "eslint",
    "pytest",
    "numpy",
    "pandas",
    "sqlite",
    "github",
    "gitlab",
    "localhost",
    "bash",
    "zsh",
    "sudo",
    "grep",
    "chmod",
    "npm",
    "pnpm",
    "cargo",
    "rustc",
    "wasm",
    "json",
    "yaml",
    "toml",
    "regex",
    "async",
    "await",
    "struct",
    "enum",
    "impl",
    "mutex",
    "tauri",
    "electron",
    "vscode",
    "cursor",
    "telegram",
    "whatsapp",
    "chatgpt",
    "openai",
    "anthropic",
];

/// (всего, изменено) для набора английских токенов, набранных в EN.
pub fn untouched_in_en<'a>(
    c: &Arc<Classifier>,
    tokens: impl IntoIterator<Item = &'a str>,
) -> (u32, u32) {
    let (mut total, mut bad) = (0, 0);
    for t in tokens {
        if !typeable(t, "en") {
            continue;
        }
        total += 1;
        if type_token(c, t, "en", "en", Ctx::None).0 != Outcome::Exact {
            bad += 1;
        }
    }
    (total, bad)
}

/// Слова, которые одними и теми же клавишами дают слова и в RU, и в UA (при текущей EN).
/// Возвращает по группам «одинаковые буквы» и «разные слова»: (всего, текст исправлен, тронуто).
pub fn ambiguous_ru_uk(c: &Arc<Classifier>, step: usize) -> [(u32, u32, u32); 2] {
    let seen = |lang: &str| -> Vec<&'static str> {
        rows(lang)
            .iter()
            .enumerate()
            .filter(|(i, _)| !is_unseen(*i))
            .map(|(_, (w, _))| w.as_str())
            .collect()
    };
    let uk: std::collections::HashSet<&str> = seen("uk").into_iter().collect();
    let mut out = [(0, 0, 0); 2];
    for (n, w) in seen("ru").into_iter().enumerate() {
        if n % step != 0 || w.chars().count() < 2 || !typeable(w, "ru") {
            continue;
        }
        let mut p = Sim::new(Arc::new(Classifier::default()), "uk");
        p.type_as(w, "ru");
        if !uk.contains(p.doc.as_str()) {
            continue;
        }
        let g = usize::from(p.doc != w);
        let r = type_token(c, w, "ru", "en", Ctx::Other).0;
        out[g].0 += 1;
        out[g].1 += u32::from(matches!(r, Outcome::Exact | Outcome::TextOnly));
        out[g].2 += u32::from(r != Outcome::Untouched);
    }
    out
}

/// Токены реального текста: слова с прилегающими знаками, как их набирает человек.
pub fn tokens(text: &str) -> impl Iterator<Item = &str> {
    text.split_whitespace()
}

fn letters(s: &str) -> usize {
    s.chars().filter(|c| c.is_alphabetic()).count()
}

/// Реальный текст языка `lang`, набранный в своей раскладке: (токенов, изменено).
pub fn text_control(c: &Arc<Classifier>, text: &str, lang: &str) -> (u32, u32) {
    let (mut total, mut bad) = (0, 0);
    for t in tokens(text) {
        if !typeable(t, lang) {
            continue;
        }
        total += 1;
        if type_token(c, t, lang, lang, Ctx::None).0 != Outcome::Exact {
            bad += 1;
        }
    }
    (total, bad)
}

/// Реальный текст языка `a`, каждый токен набран при раскладке `b`.
pub fn text_errors(c: &Arc<Classifier>, text: &str, a: &str, b: &str, ctx: Ctx) -> Tally {
    let mut t = Tally::default();
    for tok in tokens(text) {
        if !typeable(tok, a) || letters(tok) < 2 || tok.chars().any(|ch| ch.is_ascii_digit()) {
            continue;
        }
        if same_in_both(tok, a, b) {
            continue;
        }
        t.add(type_token(c, tok, a, b, ctx));
    }
    t
}

pub const PAIRS: [(&str, &str); 6] = [
    ("ru", "en"),
    ("en", "ru"),
    ("uk", "en"),
    ("en", "uk"),
    ("ru", "uk"),
    ("uk", "ru"),
];

/// Самые частые токены текста с неверным исходом, с причиной или результатом: для разбора.
/// При `a == b` это ложные исправления правильного текста.
pub fn top_misses(
    c: &Arc<Classifier>,
    text: &str,
    a: &str,
    b: &str,
    n: usize,
) -> Vec<(String, String, u32)> {
    let mut counts: BTreeMap<(String, String), u32> = BTreeMap::new();
    for tok in tokens(text) {
        if !typeable(tok, a) {
            continue;
        }
        if a != b
            && (letters(tok) < 2
                || tok.chars().any(|ch| ch.is_ascii_digit())
                || same_in_both(tok, a, b))
        {
            continue;
        }
        let (o, r) = type_token(c, tok, a, b, Ctx::Other);
        if o == Outcome::Exact || (a != b && o == Outcome::TextOnly) {
            continue;
        }
        let why = match (o, r) {
            (Outcome::Untouched, Some(r)) => format!("{r:?}"),
            _ => {
                let mut s = Sim::new(c.clone(), b);
                s.type_as(tok, a);
                s.type_as(" ", a);
                format!("СТАЛО {:?}", s.doc.trim_end())
            }
        };
        *counts.entry((tok.to_string(), why)).or_insert(0) += 1;
    }
    let mut v: Vec<_> = counts.into_iter().map(|((t, w), k)| (t, w, k)).collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.2));
    v.truncate(n);
    v
}
