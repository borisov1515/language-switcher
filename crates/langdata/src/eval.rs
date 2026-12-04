//! Генераторы корпусов и метрики классификатора (testing.html, уровень L0).
//! Корпуса строятся из словарей автоматически: слово → позиции клавиш → строка в чужой раскладке.

use crate::{rows, LANGS};
use ls_core::classifier::{Candidate, Classifier, Verdict};
use ls_core::layouts::BuiltinLayouts;
use ls_core::ports::LayoutCatalog;
use ls_core::types::LayoutId;

/// Каждое пятое слово по частоте не попадает в словарь классификатора («невиданные»).
pub fn is_unseen(idx: usize) -> bool {
    idx % 5 == 4
}

pub fn layout(lang: &str) -> LayoutId {
    LayoutId(lang.to_string())
}

/// Строка, которую увидит человек, если нажал клавиши слова `word` (раскладка `from`) при
/// включённой раскладке `to`.
pub fn mistype(word: &str, from: &str, to: &str) -> Option<String> {
    let cat = BuiltinLayouts;
    let (f, t) = (layout(from), layout(to));
    let mut out = String::new();
    for ch in word.chars() {
        let (pos, mods) = BuiltinLayouts::reverse(&f, ch)?;
        out.push_str(&cat.translate(&t, pos, mods)?);
    }
    Some(out)
}

/// Решение классификатора для строки `typed`, набранной при раскладке `cur_lang`,
/// с кандидатами во всех остальных раскладках по тем же клавишам. `keys_of` — исходные клавиши.
pub fn decide_for(
    c: &Classifier,
    word: &str,
    intended: &str,
    cur_lang: &str,
    strict: bool,
) -> (Verdict, Vec<Candidate>) {
    let typed = mistype(word, intended, cur_lang).unwrap_or_default();
    let cur = Candidate {
        layout: layout(cur_lang),
        lang: Some(cur_lang.to_string()),
        text: typed,
    };
    let cands: Vec<Candidate> = LANGS
        .iter()
        .filter(|l| **l != cur_lang)
        .filter_map(|l| {
            Some(Candidate {
                layout: layout(l),
                lang: Some(l.to_string()),
                text: mistype(word, intended, l)?,
            })
        })
        .collect();
    (c.decide(&cur, &cands, strict), cands)
}

#[derive(Debug, Default, Clone)]
pub struct Tally {
    pub total: u32,
    pub fixed: u32,
    pub missed: u32,
    pub wrong_target: u32,
    pub reasons: std::collections::BTreeMap<String, u32>,
}

impl Tally {
    pub fn recall(&self) -> f64 {
        if self.total == 0 {
            return 0.0;
        }
        self.fixed as f64 / self.total as f64
    }
}

/// Корпус «ошибки раскладки»: слово языка `a`, набранное в раскладке `b`.
pub fn layout_errors(c: &Classifier, a: &str, b: &str, unseen: bool, strict: bool) -> Tally {
    let mut t = Tally::default();
    for (i, (w, _)) in rows(a).iter().enumerate() {
        if is_unseen(i) != unseen || w.chars().count() < 2 {
            continue;
        }
        let Some(typed) = mistype(w, a, b) else {
            continue;
        };
        if typed == *w {
            continue; // слово одинаково в обеих раскладках — исправлять нечего
        }
        t.total += 1;
        match decide_for(c, w, a, b, strict).0 {
            Verdict::Switch { candidate, .. } => {
                let (_, cands) = decide_for(c, w, a, b, strict);
                if cands[candidate].layout.0 == a && cands[candidate].text.to_lowercase() == *w {
                    t.fixed += 1;
                } else {
                    t.wrong_target += 1;
                }
            }
            Verdict::Keep(r) => {
                t.missed += 1;
                *t.reasons.entry(format!("{r:?}")).or_insert(0) += 1;
            }
        }
    }
    t
}

/// Контроль: правильные слова в правильной раскладке; любое исправление — ложное.
pub fn control(c: &Classifier, lang: &str, unseen: bool) -> (u32, u32) {
    let (mut total, mut false_fix) = (0, 0);
    for (i, (w, _)) in rows(lang).iter().enumerate() {
        if is_unseen(i) != unseen {
            continue;
        }
        total += 1;
        if matches!(
            decide_for(c, w, lang, lang, false).0,
            Verdict::Switch { .. }
        ) {
            false_fix += 1;
        }
    }
    (total, false_fix)
}

/// Неоднозначные RU/UA при текущей EN. Для клавиш, которые в обеих раскладках дают слова
/// словаря, считаем: (одинаковые буквы: всего, смен), (разные слова: всего, смен).
/// Для первой группы допустимо 0 смен: какая раскладка нужна, неизвестно (FR-07).
pub fn ambiguous_ru_uk(c: &Classifier) -> ((u32, u32), (u32, u32)) {
    let seen = |lang: &str| -> Vec<String> {
        rows(lang)
            .into_iter()
            .enumerate()
            .filter(|(i, _)| !is_unseen(*i))
            .map(|(_, (w, _))| w)
            .collect()
    };
    let uk: std::collections::HashSet<String> = seen("uk").into_iter().collect();
    let (mut same, mut same_sw, mut diff, mut diff_sw) = (0, 0, 0, 0);
    for w in seen("ru") {
        let Some(as_uk) = mistype(&w, "ru", "uk") else {
            continue;
        };
        if !uk.contains(&as_uk) || w.chars().count() < 2 {
            continue;
        }
        let sw = matches!(
            decide_for(c, &w, "ru", "en", false).0,
            Verdict::Switch { .. }
        );
        if as_uk == w {
            same += 1;
            same_sw += u32::from(sw);
        } else {
            diff += 1;
            diff_sw += u32::from(sw);
        }
    }
    ((same, same_sw), (diff, diff_sw))
}

/// Исключения: ссылки, почта, пути, идентификаторы, хэштеги, файлы, слова с цифрами.
pub fn exception_tokens() -> Vec<String> {
    let en = rows("en");
    let mut out = Vec::new();
    for pair in en.chunks(2).take(2500) {
        let a = &pair[0].0;
        let b = pair.get(1).map_or("x", |p| p.0.as_str());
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

/// Рукописный список технических слов, которых нет в словарях: должны остаться как есть.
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

pub fn exceptions_false_fixes(c: &Classifier) -> (u32, u32) {
    let (mut total, mut bad) = (0, 0);
    for t in exception_tokens() {
        let mut cands = Vec::new();
        for l in ["ru", "uk"] {
            let mut s = String::new();
            let mut ok = true;
            for ch in t.chars() {
                match BuiltinLayouts::reverse(&layout("en"), ch)
                    .and_then(|(p, m)| BuiltinLayouts.translate(&layout(l), p, m))
                {
                    Some(x) => s.push_str(&x),
                    None => ok = false,
                }
            }
            if ok {
                cands.push(Candidate {
                    layout: layout(l),
                    lang: Some(l.into()),
                    text: s,
                });
            }
        }
        let cur = Candidate {
            layout: layout("en"),
            lang: Some("en".into()),
            text: t,
        };
        total += 1;
        if matches!(c.decide(&cur, &cands, false), Verdict::Switch { .. }) {
            bad += 1;
        }
    }
    (total, bad)
}

pub fn tech_false_fixes(c: &Classifier) -> (u32, u32) {
    let mut bad = 0;
    for w in TECH_WORDS {
        if matches!(
            decide_for(c, w, "en", "en", false).0,
            Verdict::Switch { .. }
        ) {
            bad += 1;
        }
    }
    (TECH_WORDS.len() as u32, bad)
}

/// Таблица метрик в Markdown для портала.
pub fn report(c: &Classifier) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    let pairs = [
        ("en", "ru"),
        ("ru", "en"),
        ("en", "uk"),
        ("uk", "en"),
        ("ru", "uk"),
        ("uk", "ru"),
    ];
    let _ = writeln!(
        s,
        "### Ошибки раскладки (слово языка A набрано в раскладке B)\n"
    );
    let _ = writeln!(
        s,
        "| A → B | слова | исправлено, % | не тронуто, % | не туда, % | невиданные слова: исправлено, % |"
    );
    let _ = writeln!(s, "|---|---|---|---|---|---|");
    for (a, b) in pairs {
        let seen = layout_errors(c, a, b, false, false);
        let un = layout_errors(c, a, b, true, false);
        let p = |x: u32, t: u32| 100.0 * x as f64 / t.max(1) as f64;
        let _ = writeln!(
            s,
            "| {a}→{b} | {} | {:.1} | {:.1} | {:.2} | {:.1} (из {}) |",
            seen.total,
            p(seen.fixed, seen.total),
            p(seen.missed, seen.total),
            p(seen.wrong_target, seen.total),
            p(un.fixed, un.total),
            un.total
        );
    }
    let _ = writeln!(s, "\nПричины «не тронуто» (видимые слова):\n");
    for (a, b) in pairs {
        let seen = layout_errors(c, a, b, false, false);
        let _ = writeln!(s, "- {a}→{b}: {:?}", seen.reasons);
    }
    let _ = writeln!(s, "\n### Контроль (правильный текст), ложные исправления\n");
    let _ = writeln!(
        s,
        "| язык | видимые слова | ложных | невиданные слова | ложных |"
    );
    let _ = writeln!(s, "|---|---|---|---|---|");
    for l in LANGS {
        let a = control(c, l, false);
        let b = control(c, l, true);
        let _ = writeln!(s, "| {l} | {} | {} | {} | {} |", a.0, a.1, b.0, b.1);
    }
    let (t, b) = exceptions_false_fixes(c);
    let _ = writeln!(
        s,
        "\nИсключения (ссылки, почта, идентификаторы…): {t} токенов, исправлено {b}."
    );
    let (t, b) = tech_false_fixes(c);
    let _ = writeln!(
        s,
        "Технические слова вне словаря: {t} слов, исправлено {b}."
    );
    let (same, diff) = ambiguous_ru_uk(c);
    let _ = writeln!(
        s,
        "Неоднозначные RU/UA при текущей EN: одинаковые буквы — {} слов, смен {}; разные слова — {} слов, смен {}.",
        same.0, same.1, diff.0, diff.1
    );
    s
}
