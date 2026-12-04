//! Классификатор слова (ADR-007): словарь + частота, символьные n-граммы, правила.
//! Принцип «лучше пропустить, чем испортить»: любое сомнение — `Keep`.

use crate::diag::Reason;
use crate::exceptions;
use crate::ngram::NgramModel;
use crate::types::LayoutId;
use std::collections::HashMap;

/// Данные одного языка: словарь с относительными частотами и n-граммная модель.
#[derive(Debug, Clone)]
pub struct LangModel {
    /// слово (строчное) → (относительная частота, место по частоте с 0)
    words: HashMap<String, (f64, u32)>,
    ngram: NgramModel,
}

impl LangModel {
    /// `counts` — слова по убыванию частоты.
    pub fn from_counts(counts: &[(String, u64)]) -> Self {
        let total: f64 = counts.iter().map(|(_, c)| *c as f64).sum::<f64>().max(1.0);
        let mut words = HashMap::with_capacity(counts.len());
        for (i, (w, c)) in counts.iter().enumerate() {
            words
                .entry(w.to_lowercase())
                .or_insert((*c as f64 / total, i as u32));
        }
        let ngram = NgramModel::train(
            counts
                .iter()
                .map(|(w, c)| (w.as_str(), (1.0 + *c as f64).ln())),
        );
        LangModel { words, ngram }
    }

    pub fn freq(&self, word: &str) -> Option<(f64, u32)> {
        self.words.get(word).copied()
    }

    pub fn score(&self, word: &str) -> f64 {
        self.ngram.score(word)
    }

    pub fn len(&self) -> usize {
        self.words.len()
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }
}

/// Пороги. Меняются только с прогоном корпусов и публикацией метрик (правило проекта).
#[derive(Debug, Clone)]
pub struct Thresholds {
    /// Слова из 2 букв исправляются, только если они в первых N по частоте.
    pub short_rank: u32,
    /// Если текущая строка тоже словарное слово: кандидат должен быть частотнее во столько раз.
    pub ratio_cur_is_word: f64,
    /// Два кандидата-слова: если частоты ближе, чем в столько раз, — «неоднозначно».
    pub ambiguity_ratio: f64,
    /// Кандидат — слово словаря, а текущей строки в словаре нет: n-грамм-оценка кандидата должна
    /// превосходить оценку текущей строки на столько. Отдельно для смены письменности
    /// (латиница ↔ кириллица) и для RU↔UA, где модели близки и разрыв мал.
    pub dict_gap_cross_script: f64,
    pub dict_gap_same_script: f64,
    /// Множитель к порогам в строгом режиме (редакторы кода, ручная блокировка).
    pub strict_factor: f64,
    /// n-граммный путь: минимальная длина и пороги (средний ln-вероятности на символ).
    pub ngram_min_len: usize,
    pub ngram_cand_min: f64,
    pub ngram_cur_max: f64,
    pub ngram_gap: f64,
}

impl Default for Thresholds {
    fn default() -> Self {
        Thresholds {
            short_rank: 300,
            ratio_cur_is_word: 200.0,
            dict_gap_cross_script: 0.5,
            dict_gap_same_script: 0.0,
            ambiguity_ratio: 50.0,
            strict_factor: 10.0,
            ngram_min_len: 6,
            ngram_cand_min: -1.9,
            ngram_cur_max: -3.4,
            ngram_gap: 1.6,
        }
    }
}

/// Строка слова в одной из раскладок.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub layout: LayoutId,
    /// Код языка раскладки; `None` — модели нет.
    pub lang: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    Keep(Reason),
    /// Индекс в списке кандидатов.
    Switch {
        candidate: usize,
        reason: Reason,
    },
}

#[derive(Debug, Clone, Default)]
pub struct Classifier {
    models: HashMap<String, LangModel>,
    pub thresholds: Thresholds,
}

fn is_latin(s: &str) -> bool {
    s.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
}

/// Слово без знаков по краям: «привет,» → «привет». Апостроф внутри остаётся.
pub fn core_of(s: &str) -> &str {
    s.trim_matches(|c: char| !c.is_alphabetic())
}

impl Classifier {
    pub fn new(thresholds: Thresholds) -> Self {
        Classifier {
            models: HashMap::new(),
            thresholds,
        }
    }

    pub fn add_language(&mut self, lang: &str, model: LangModel) {
        self.models.insert(lang.to_string(), model);
    }

    pub fn has_language(&self, lang: &str) -> bool {
        self.models.contains_key(lang)
    }

    /// `cur` — что человек видит сейчас. `cands` — то же нажатие в других включённых раскладках.
    pub fn decide(&self, cur: &Candidate, cands: &[Candidate], strict: bool) -> Verdict {
        let th = &self.thresholds;
        if let Some(r) = exceptions::check(&cur.text) {
            return Verdict::Keep(r);
        }
        let k = if strict { th.strict_factor } else { 1.0 };

        let cur_core = core_of(&cur.text).to_lowercase();
        let cur_model = cur.lang.as_deref().and_then(|l| self.models.get(l));
        let cur_freq = cur_model.and_then(|m| m.freq(&cur_core)).map(|x| x.0);
        let cur_score = cur_model.map(|m| m.score(&cur_core));
        let cur_latin = is_latin(&cur_core);

        struct Info {
            idx: usize,
            len: usize,
            text: String,
            latin: bool,
            freq: Option<(f64, u32)>,
            score: f64,
        }
        let mut infos = Vec::new();
        let mut any_long = false;
        for (idx, c) in cands.iter().enumerate() {
            let Some(model) = c.lang.as_deref().and_then(|l| self.models.get(l)) else {
                continue;
            };
            if exceptions::is_camel(&c.text) {
                continue;
            }
            // Те же буквы в другой раскладке — это не исправление, а только смена языка.
            if c.text.to_lowercase() == cur.text.to_lowercase() {
                continue;
            }
            let core = core_of(&c.text).to_lowercase();
            let len = core.chars().count();
            if len >= 2 {
                any_long = true;
            }
            infos.push(Info {
                idx,
                len,
                latin: is_latin(&core),
                text: core.clone(),
                freq: model.freq(&core),
                score: model.score(&core),
            });
        }
        if infos.is_empty() {
            return Verdict::Keep(Reason::NoCandidate);
        }
        if !any_long || core_of(&cur.text).chars().count() < 2 {
            return Verdict::Keep(Reason::TooShort);
        }

        // Путь 1: кандидат — слово словаря.
        let mut eligible: Vec<(usize, f64)> = Vec::new();
        let mut any_dict = false;
        for i in &infos {
            let Some((f, rank)) = i.freq else { continue };
            any_dict = true;
            if i.len < 2 || (i.len == 2 && (rank >= th.short_rank || strict)) {
                continue;
            }
            if strict && i.len < 4 {
                continue;
            }
            match cur_freq {
                None => {
                    let gap = if i.latin != cur_latin {
                        th.dict_gap_cross_script
                    } else {
                        th.dict_gap_same_script
                    };
                    if i.len >= 3 && cur_score.is_some_and(|s| i.score - s < gap) {
                        continue;
                    }
                }
                Some(fu) => {
                    if i.len < 3 || f / fu < th.ratio_cur_is_word * k {
                        continue;
                    }
                }
            }
            eligible.push((i.idx, f));
        }
        if !eligible.is_empty() {
            eligible.sort_by(|a, b| b.1.total_cmp(&a.1));
            if eligible.len() > 1 && eligible[0].1 / eligible[1].1 < th.ambiguity_ratio {
                return Verdict::Keep(Reason::Ambiguous);
            }
            // Те же буквы в двух языках: какая раскладка нужна, неизвестно.
            let text_of = |idx: usize| infos.iter().find(|i| i.idx == idx).map(|i| i.text.clone());
            if eligible.len() > 1 && text_of(eligible[0].0) == text_of(eligible[1].0) {
                return Verdict::Keep(Reason::Ambiguous);
            }
            // Другой кандидат — тоже слово, но «не прошёл» порог: считаем неоднозначным.
            let best = eligible[0];
            let best_text = infos
                .iter()
                .find(|i| i.idx == best.0)
                .map(|i| i.text.as_str());
            let blocked = infos.iter().any(|i| {
                i.idx != best.0
                    && i.freq.is_some_and(|(f, _)| {
                        f > 0.0
                            && (best.1 / f < th.ambiguity_ratio
                                || Some(i.text.as_str()) == best_text)
                    })
            });
            if blocked {
                return Verdict::Keep(Reason::Ambiguous);
            }
            return Verdict::Switch {
                candidate: best.0,
                reason: Reason::CorrectedByDictionary,
            };
        }
        if cur_freq.is_some() {
            return Verdict::Keep(Reason::CurrentIsWord);
        }
        if any_dict {
            return Verdict::Keep(Reason::NotConfident);
        }

        // Путь 2: слова нет в словаре, но по n-граммам оно похоже на слово, а текущая строка — нет.
        if strict {
            return Verdict::Keep(Reason::NotConfident);
        }
        let Some(cs) = cur_score else {
            return Verdict::Keep(Reason::NotConfident);
        };
        let mut ok: Vec<&Info> = infos
            .iter()
            .filter(|i| {
                i.len >= th.ngram_min_len
                    && i.score >= th.ngram_cand_min
                    && cs <= th.ngram_cur_max
                    && i.score - cs >= th.ngram_gap
            })
            .collect();
        ok.sort_by(|a, b| b.score.total_cmp(&a.score));
        match ok.as_slice() {
            [] => Verdict::Keep(Reason::NotConfident),
            [one] => Verdict::Switch {
                candidate: one.idx,
                reason: Reason::CorrectedByNgram,
            },
            [a, b, ..] if a.score - b.score >= 0.4 => Verdict::Switch {
                candidate: a.idx,
                reason: Reason::CorrectedByNgram,
            },
            _ => Verdict::Keep(Reason::Ambiguous),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn tiny() -> Classifier {
        let ru: Vec<(String, u64)> = [
            ("привет", 1000u64),
            ("спасибо", 900),
            ("не", 5000),
            ("да", 3000),
            ("мир", 800),
            ("пример", 300),
            ("первый", 250),
            ("правда", 280),
            ("приветствие", 100),
        ]
        .iter()
        .map(|(w, c)| (w.to_string(), *c))
        .collect();
        let en: Vec<(String, u64)> = [("hello", 1000u64), ("the", 9000), ("react", 50), ("ye", 2)]
            .iter()
            .map(|(w, c)| (w.to_string(), *c))
            .collect();
        let uk: Vec<(String, u64)> = [("привіт", 1000u64), ("дякую", 800), ("не", 5000)]
            .iter()
            .map(|(w, c)| (w.to_string(), *c))
            .collect();
        let mut c = Classifier::default();
        c.add_language("ru", LangModel::from_counts(&ru));
        c.add_language("en", LangModel::from_counts(&en));
        c.add_language("uk", LangModel::from_counts(&uk));
        c
    }

    fn cand(l: &str, t: &str) -> Candidate {
        Candidate {
            layout: LayoutId(l.into()),
            lang: Some(l.into()),
            text: t.into(),
        }
    }

    #[test]
    fn switches_on_dictionary_hit() {
        let c = tiny();
        let v = c.decide(&cand("en", "ghbdtn"), &[cand("ru", "привет")], false);
        assert_eq!(
            v,
            Verdict::Switch {
                candidate: 0,
                reason: Reason::CorrectedByDictionary
            }
        );
    }

    #[test]
    fn keeps_when_unknown() {
        let c = tiny();
        let v = c.decide(&cand("en", "kubectl"), &[cand("ru", "лгиусед")], false);
        assert!(matches!(v, Verdict::Keep(_)));
    }

    #[test]
    fn keeps_identifier() {
        let c = tiny();
        let v = c.decide(&cand("en", "userId"), &[cand("ru", "гыукШв")], false);
        assert_eq!(v, Verdict::Keep(Reason::Identifier));
    }

    #[test]
    fn ru_uk_tie_keeps_current() {
        let c = tiny();
        let v = c.decide(
            &cand("en", "ytl"),
            &[cand("ru", "не"), cand("uk", "не")],
            false,
        );
        assert!(matches!(v, Verdict::Keep(_)));
    }

    #[test]
    fn strips_edge_punctuation() {
        let c = tiny();
        let v = c.decide(&cand("en", "ghbdtn/"), &[cand("ru", "привет.")], false);
        assert!(matches!(v, Verdict::Switch { .. }));
    }
}
