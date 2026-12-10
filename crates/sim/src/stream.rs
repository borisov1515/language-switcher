//! Набор «как в жизни» (уровень L1): человек пишет сообщения подряд в одно поле и сам раскладку
//! не переключает. Каждое слово он набирает клавишами своего языка (латинское слово — клавишами
//! EN, кириллическое — клавишами языка текста), а включена та раскладка, которую оставило
//! предыдущее слово. Так набирают те, кто полагается на программу, и именно так видны пропуски
//! коротких слов и слов посреди смешанной фразы, которых не видно при проверке по одному слову.
//!
//! Результат каждого слова читается из поля симулятора.

use crate::Sim;
use ls_core::classifier::Classifier;
use ls_core::diag::Reason;
use ls_core::layouts::BuiltinLayouts;
use ls_core::types::LayoutId;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Привести текст к тому, что набирается с клавиатуры: «ёлочки», длинные тире, типографские
/// апострофы и многоточие заменяются на то, что есть на клавишах.
pub fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '«' | '»' | '“' | '”' | '„' => out.push('"'),
            '’' | '‘' | 'ʼ' => out.push('\''),
            '—' | '–' | '‑' => out.push('-'),
            '…' => out.push_str("..."),
            '\u{a0}' => out.push(' '),
            _ => out.push(c),
        }
    }
    out
}

/// Язык, клавишами которого человек набирает слово: есть латинская буква — EN, иначе язык текста.
pub fn word_lang<'a>(tok: &str, text_lang: &'a str) -> &'a str {
    if tok.chars().any(|c| c.is_ascii_alphabetic()) {
        "en"
    } else {
        text_lang
    }
}

/// Что дадут клавиши `tok` (задуманного в `meant`) при раскладке `layout`.
pub fn plain(tok: &str, meant: &str, layout: &str) -> Option<String> {
    let (m, l) = (LayoutId(meant.into()), LayoutId(layout.into()));
    let mut s = String::new();
    for c in tok.chars() {
        let (pos, mods) = BuiltinLayouts::reverse(&m, c)?;
        use ls_core::ports::LayoutCatalog;
        s.push_str(&BuiltinLayouts.translate(&l, pos, mods)?);
    }
    Some(s)
}

/// Можно ли набрать сообщение: каждое слово — клавишами своего языка. Слова только из знаков
/// и цифр набираются в любой раскладке, но их знаки на разных клавишах; такие сообщения берём,
/// только если знаки есть во всех трёх раскладках на одной клавише (проще — пропускаем).
pub fn typeable_message(text: &str, text_lang: &str) -> bool {
    text.split_whitespace().all(|t| {
        let l = word_lang(t, text_lang);
        crate::eval::typeable(t, l)
    })
}

/// Длина слова в буквах для разбивки метрик: 1, 2, 3, 4+.
fn bucket(tok: &str) -> usize {
    tok.chars().filter(|c| c.is_alphabetic()).count().min(4)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// Слово уже в нужной раскладке: проверяем, что его не тронули.
    Right,
    /// Слово набрано в чужой раскладке: его надо исправить.
    Wrong,
}

#[derive(Debug, Default, Clone)]
pub struct Cell {
    pub total: u32,
    /// В поле то, что задумано.
    pub ok: u32,
    /// Слово в чужой раскладке так и осталось.
    pub missed: u32,
    /// В поле не то, что задумано, и не то, что набрано (или правильное слово испорчено).
    pub spoiled: u32,
    /// Слово исправлено по началу, не дожидаясь разделителя (ADR-038).
    pub early: u32,
    /// Из них в поле в итоге то, что задумано.
    pub early_ok: u32,
    /// Из исправленных по началу: слово перенабрано ещё раз на своём разделителе.
    pub early_twice: u32,
}

impl Cell {
    fn add(&mut self, o: &Cell) {
        self.total += o.total;
        self.ok += o.ok;
        self.missed += o.missed;
        self.spoiled += o.spoiled;
        self.early += o.early;
        self.early_ok += o.early_ok;
        self.early_twice += o.early_twice;
    }
    pub fn pct(&self, n: u32) -> f64 {
        if self.total == 0 {
            0.0
        } else {
            100.0 * n as f64 / self.total as f64
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct Report {
    pub messages: u32,
    /// Сообщения, в которых все слова верны.
    pub messages_ok: u32,
    /// (вид слова, длина 1..4, первое слово сообщения) → счёт.
    pub cells: BTreeMap<(Kind, usize, bool), Cell>,
    /// На какой по счёту клавише слова сработало исправление по началу → сколько раз.
    pub early_at: BTreeMap<usize, u32>,
    /// Слова в своей раскладке, тронутые исправлением по началу: (задумано, получено) → раз.
    pub touched: BTreeMap<(String, String), u32>,
    /// Слова в чужой раскладке, исправленные по началу, но не в то, что задумано:
    /// (задумано, получено) → раз.
    pub early_bad: BTreeMap<(String, String), u32>,
    /// (задумано, получено, причина) → сколько раз.
    pub misses: BTreeMap<(String, String, String), u32>,
    /// Из них испорченное: в поле не то, что задумано, и не то, что дали бы клавиши без
    /// программы. (задумано, получено, причина) → сколько раз.
    pub spoiled: BTreeMap<(String, String, String), u32>,
    /// Сообщения с ошибками: задумано и что оказалось в поле (не больше `BAD_MAX`).
    pub bad: Vec<(String, String)>,
}

const BAD_MAX: usize = 500;

impl Report {
    pub fn sum(&self, f: impl Fn(Kind, usize, bool) -> bool) -> Cell {
        let mut c = Cell::default();
        for ((k, l, first), v) in &self.cells {
            if f(*k, *l, *first) {
                c.add(v);
            }
        }
        c
    }

    pub fn merge(&mut self, o: &Report) {
        self.messages += o.messages;
        self.messages_ok += o.messages_ok;
        for (k, v) in &o.cells {
            self.cells.entry(*k).or_default().add(v);
        }
        for (k, v) in &o.early_at {
            *self.early_at.entry(*k).or_insert(0) += v;
        }
        for (k, v) in &o.touched {
            *self.touched.entry(k.clone()).or_insert(0) += v;
        }
        for (k, v) in &o.early_bad {
            *self.early_bad.entry(k.clone()).or_insert(0) += v;
        }
        for (k, v) in &o.misses {
            *self.misses.entry(k.clone()).or_insert(0) += v;
        }
        for (k, v) in &o.spoiled {
            *self.spoiled.entry(k.clone()).or_insert(0) += v;
        }
        self.bad.extend(
            o.bad
                .iter()
                .take(BAD_MAX - self.bad.len().min(BAD_MAX))
                .cloned(),
        );
    }

    pub fn top_misses(&self, n: usize) -> Vec<(&(String, String, String), u32)> {
        let mut v: Vec<_> = self.misses.iter().map(|(k, c)| (k, *c)).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        v.truncate(n);
        v
    }
}

/// С какой раскладки начинается каждое сообщение.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start<'a> {
    /// Какая осталась от прошлого сообщения (живая переписка в одном поле).
    Carry,
    /// Перед каждым сообщением включается эта раскладка (не человеком): худший случай для
    /// первого слова.
    Force(&'a str),
}

/// Набрать сообщения подряд в одно поле. `layouts` — раскладки, включённые в автоматике, по
/// приоритету. `first` — раскладка в поле до первого сообщения.
pub fn run(
    c: &Arc<Classifier>,
    messages: &[String],
    text_lang: &str,
    layouts: &[&str],
    first: &str,
    start: Start,
) -> Report {
    run_in(
        "notepad", false, c, messages, text_lang, layouts, first, start,
    )
}

/// То же в программе `app` (имя файла без «.exe»); `strict` — программа внесена в список со
/// строгим порогом (`Config::strict_apps`).
#[allow(clippy::too_many_arguments)]
pub fn run_in(
    app: &str,
    strict: bool,
    c: &Arc<Classifier>,
    messages: &[String],
    text_lang: &str,
    layouts: &[&str],
    first: &str,
    start: Start,
) -> Report {
    let mut s = Sim::new(c.clone(), first);
    if app != "notepad" {
        s.change_field(app);
    }
    s.ctl.config.layouts = layouts.iter().map(|l| LayoutId(l.to_string())).collect();
    if strict {
        s.ctl.config.strict_apps = vec![app.to_string()];
    }
    let mut rep = Report::default();
    for msg in messages {
        if let Start::Force(l) = start {
            if s.layout.0 != l {
                s.force_layout(l);
            }
        }
        s.doc.clear();
        let toks: Vec<&str> = msg.split_whitespace().collect();
        // Что дали бы клавиши каждого слова без программы и почему слово оставлено или изменено.
        let mut typed: Vec<Option<String>> = Vec::new();
        let mut why: Vec<String> = Vec::new();
        // На какой клавише слово исправлено по началу (если исправлено) и перенабрано ли оно
        // после этого ещё раз до конца своего разделителя.
        let mut early: Vec<Option<usize>> = Vec::new();
        let mut twice: Vec<bool> = Vec::new();
        for (i, tok) in toks.iter().enumerate() {
            let meant = word_lang(tok, text_lang);
            typed.push(plain(tok, meant, &s.layout.0));
            let sep = if i + 1 == toks.len() { "\n" } else { " " };
            let seen = s.ctl.diag().total();
            s.type_as(tok, meant);
            s.type_as(sep, meant);
            early.push(
                s.ctl
                    .diag()
                    .since(seen)
                    .find(|r| r.reason == Reason::CorrectedEarly)
                    .map(|r| r.keys),
            );
            twice.push(
                s.ctl
                    .diag()
                    .since(seen)
                    .skip_while(|r| r.reason != Reason::CorrectedEarly)
                    .skip(1)
                    .any(|r| r.reason.is_correction()),
            );
            why.push(
                s.ctl
                    .diag()
                    .last()
                    .map(|r| format!("{:?}", r.reason))
                    .unwrap_or_default(),
            );
        }
        // Слово может быть исправлено позже, вместе со следующим (ADR-034), поэтому результат
        // читается из поля после всего сообщения.
        let got: Vec<&str> = s.doc.split_whitespace().collect();
        let aligned = got.len() == toks.len();
        let mut all_ok = aligned;
        for (i, tok) in toks.iter().enumerate() {
            let kind = match &typed[i] {
                Some(t) if t == tok => Kind::Right,
                _ => Kind::Wrong,
            };
            let g = if aligned { got[i] } else { "" };
            let mut cell = Cell {
                total: 1,
                ..Cell::default()
            };
            if let Some(keys) = early[i] {
                cell.early = 1;
                cell.early_ok = u32::from(g == *tok);
                cell.early_twice = u32::from(twice[i]);
                *rep.early_at.entry(keys).or_insert(0) += 1;
                let list = match kind {
                    Kind::Right => Some(&mut rep.touched),
                    Kind::Wrong if g != *tok => Some(&mut rep.early_bad),
                    Kind::Wrong => None,
                };
                if let Some(list) = list {
                    *list.entry((tok.to_string(), g.to_string())).or_insert(0) += 1;
                }
            }
            if g == *tok {
                cell.ok = 1;
            } else {
                all_ok = false;
                if kind == Kind::Wrong && typed[i].as_deref() == Some(g) {
                    cell.missed = 1;
                } else {
                    cell.spoiled = 1;
                    *rep.spoiled
                        .entry((tok.to_string(), g.to_string(), why[i].clone()))
                        .or_insert(0) += 1;
                }
                *rep.misses
                    .entry((tok.to_string(), g.to_string(), why[i].clone()))
                    .or_insert(0) += 1;
            }
            rep.cells
                .entry((kind, bucket(tok), i == 0))
                .or_default()
                .add(&cell);
        }
        if !all_ok && rep.bad.len() < BAD_MAX {
            rep.bad.push((msg.clone(), s.doc.trim_end().to_string()));
        }
        rep.messages += 1;
        rep.messages_ok += u32::from(all_ok);
    }
    rep
}
