//! Классификатор слова (ADR-007): словарь + частота, символьные n-граммы, правила.
//! Принцип «лучше пропустить, чем испортить»: любое сомнение — `Keep`.

use crate::diag::Reason;
use crate::exceptions;
use crate::ngram::NgramModel;
use crate::types::LayoutId;
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};

/// Данные одного языка: словарь «слово → счёт» в виде FST (ADR-007) и n-граммная модель.
#[derive(Clone)]
pub struct LangModel {
    words: fst::Map<Cow<'static, [u8]>>,
    total: f64,
    ngram: NgramModel,
}

impl std::fmt::Debug for LangModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "LangModel({} слов)", self.words.len())
    }
}

/// Вес слова при обучении n-грамм: редкие и частые слова сближаются, чтобы модель описывала
/// «как выглядят слова языка», а не только самые частые.
pub fn ngram_weight(count: u64) -> f64 {
    (1.0 + count as f64).ln()
}

impl LangModel {
    /// Из списка «слово, счёт» в любом порядке. Повторы слова складываются.
    pub fn from_counts(counts: &[(String, u64)]) -> Self {
        let mut merged: BTreeMap<String, u64> = BTreeMap::new();
        for (w, c) in counts {
            *merged.entry(w.to_lowercase()).or_insert(0) += *c;
        }
        let ngram = NgramModel::train(merged.iter().map(|(w, c)| (w.as_str(), ngram_weight(*c))));
        let total = merged.values().sum::<u64>() as f64;
        let map = fst::Map::from_iter(merged.iter().map(|(w, c)| (w.as_bytes(), *c)))
            .expect("ключи отсортированы и уникальны");
        LangModel {
            words: map.map_data(Cow::Owned).expect("тот же FST"),
            total: total.max(1.0),
            ngram,
        }
    }

    /// Из готовых двоичных данных: FST словаря «слово → счёт» и n-граммная модель.
    pub fn from_parts(fst_bytes: &'static [u8], ngram_bytes: &[u8]) -> Option<Self> {
        use fst::Streamer;
        let words = fst::Map::new(Cow::Borrowed(fst_bytes)).ok()?;
        let mut total = 0u64;
        let mut stream = words.stream();
        while let Some((_, c)) = stream.next() {
            total += c;
        }
        Some(LangModel {
            words,
            total: (total as f64).max(1.0),
            ngram: NgramModel::from_bytes(ngram_bytes)?,
        })
    }

    /// Все слова со счётами, в алфавитном порядке.
    pub fn entries(&self) -> Vec<(String, u64)> {
        use fst::Streamer;
        let mut out = Vec::with_capacity(self.words.len());
        let mut stream = self.words.stream();
        while let Some((k, c)) = stream.next() {
            if let Ok(w) = std::str::from_utf8(k) {
                out.push((w.to_string(), c));
            }
        }
        out
    }

    /// Двоичный FST словаря (для сохранения на диск).
    pub fn fst_bytes(&self) -> &[u8] {
        self.words.as_fst().as_bytes()
    }

    pub fn ngram(&self) -> &NgramModel {
        &self.ngram
    }

    pub fn total(&self) -> u64 {
        self.total as u64
    }

    /// Относительная частота слова (строчными буквами). «ё» в словарях обычно записана как «е».
    pub fn freq(&self, word: &str) -> Option<f64> {
        let count = self.words.get(word).or_else(|| {
            word.contains('ё')
                .then(|| self.words.get(word.replace('ё', "е")))
                .flatten()
        })?;
        Some(count as f64 / self.total)
    }

    /// Частота с учётом составных слов и сокращений с апострофом, которых в словаре нет целиком:
    /// «что-то» — оба слова известны; «don't», «Bush's» — известна основа, а хвост из списка.
    /// Возвращается частота самой редкой части.
    pub fn lookup(&self, word: &str) -> Option<f64> {
        if let Some(f) = self.freq(word) {
            return Some(f);
        }
        if word.contains('-') {
            return word
                .split('-')
                .map(|p| if p.is_empty() { None } else { self.lookup(p) })
                .try_fold(f64::INFINITY, |acc, f| f.map(|f| acc.min(f)));
        }
        const TAILS: &[&str] = &["s", "t", "m", "d", "ll", "re", "ve"];
        let (head, tail) = word.rsplit_once('\'')?;
        if TAILS.contains(&tail) && head.is_ascii() {
            return self.freq(head);
        }
        None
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
    /// Кандидат учитывается, только если его относительная частота не ниже этой: в хвосте
    /// словарей много имён и опечаток, которые годятся как «текущее слово», но не как цель.
    pub cand_min_freq: f64,
    /// Слова из 2 букв исправляются, только если их относительная частота не ниже этой.
    pub short_min_freq: f64,
    /// Слова из 3 букв исправляются, только если их относительная частота не ниже этой.
    pub short3_min_freq: f64,
    /// Одна буква со знаком («a,», «я.») считается словом, если буква не реже этого.
    pub single_letter_freq: f64,
    /// Слово из заглавных букв не длиннее этого считается сокращением и не исправляется.
    pub abbreviation_max_len: usize,
    /// Кириллическое слово заглавными исправляется только в слово не реже этого.
    pub abbreviation_cand_min_freq: f64,
    /// Слово из 2 букв, а текущая строка тоже есть в словаре: кандидат должен быть частотнее
    /// во столько раз.
    pub ratio_short: f64,
    /// То же для слов от 3 букв.
    pub ratio_cur_is_word: f64,
    /// Два кандидата-слова: если частоты ближе, чем в столько раз, — «неоднозначно».
    pub ambiguity_ratio: f64,
    /// Кандидат — слово словаря, а текущей строки в словаре нет: n-грамм-оценка кандидата должна
    /// превосходить оценку текущей строки на столько. Отдельно для смены письменности
    /// (латиница ↔ кириллица) и для RU↔UA, где модели близки и разрыв мал.
    pub dict_gap_cross_script: f64,
    pub dict_gap_same_script: f64,
    /// Кандидату с относительной частотой не ниже этой разрыв не нужен: частое слово само по
    /// себе сильное свидетельство.
    pub gap_free_freq: f64,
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
            cand_min_freq: 0.0,
            short_min_freq: 1e-4,
            short3_min_freq: 1e-6,
            single_letter_freq: 1e-3,
            abbreviation_max_len: 5,
            abbreviation_cand_min_freq: 1e-5,
            ratio_short: 200.0,
            ratio_cur_is_word: 200.0,
            ambiguity_ratio: 50.0,
            dict_gap_cross_script: 0.5,
            dict_gap_same_script: 0.0,
            gap_free_freq: 1e-6,
            strict_factor: 10.0,
            ngram_min_len: 4,
            ngram_cand_min: -2.6,
            ngram_cur_max: -3.2,
            ngram_gap: 1.0,
        }
    }
}

/// Короткие латинские сокращения, которые человек набирает намеренно; их кириллический вид
/// иногда совпадает с частым словом (`db` → «ви», `vs` → «мы»). Не исправляются никогда.
const PROTECTED_SHORT: &[&str] = &[
    "ai", "am", "api", "app", "cc", "cm", "cpu", "css", "cv", "db", "dev", "dns", "eu", "gb",
    "gif", "git", "gpu", "hd", "hp", "hr", "id", "io", "ip", "js", "kb", "kg", "km", "mb", "ml",
    "mm", "ms", "npm", "ok", "os", "pc", "pdf", "pm", "png", "pr", "ps", "py", "qa", "ram", "rs",
    "sd", "sql", "src", "ssh", "tmp", "ts", "tv", "ui", "uk", "url", "us", "usb", "ux", "vm", "vs",
];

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

#[derive(Debug, Clone)]
pub struct Classifier {
    models: HashMap<String, LangModel>,
    pub thresholds: Thresholds,
    /// Если клавиши дают слово в двух языках одной письменности (RU и UA), а включена третья
    /// раскладка, исправлять и выбирать первую по порядку предпочтения: язык последних слов
    /// в этом окне, затем приоритет из настроек (ADR-024).
    /// `false` — такие слова не трогать (FR-07 в строгом виде).
    pub prefer_recent: bool,
}

impl Default for Classifier {
    fn default() -> Self {
        Classifier::new(Thresholds::default())
    }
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
            prefer_recent: true,
        }
    }

    pub fn add_language(&mut self, lang: &str, model: LangModel) {
        self.models.insert(lang.to_string(), model);
    }

    pub fn has_language(&self, lang: &str) -> bool {
        self.models.contains_key(lang)
    }

    /// Является ли строка (со знаками по краям) словом языка `lang`.
    pub fn is_word(&self, lang: &str, text: &str) -> bool {
        let core = core_of(text).to_lowercase();
        core.chars().count() >= 2
            && self
                .models
                .get(lang)
                .is_some_and(|m| m.lookup(&core).is_some())
    }

    /// `cur` — что человек видит сейчас. `cands` — те же клавиши в других включённых раскладках,
    /// в порядке предпочтения (обычно — по давности использования). `strict` — строгий режим.
    pub fn decide(&self, cur: &Candidate, cands: &[Candidate], strict: bool) -> Verdict {
        let th = &self.thresholds;
        let soft = match exceptions::check_soft(&cur.text) {
            Some((r, true)) => Some(r),
            Some((r, false)) => return Verdict::Keep(r),
            None => None,
        };
        let k = if strict { th.strict_factor } else { 1.0 };
        let cur_chars: Vec<char> = cur.text.chars().collect();
        let cur_model = cur.lang.as_deref().and_then(|l| self.models.get(l));

        // Слово текущей строки в привычном виде: буквы, перед ними — скобки и кавычки, после —
        // знаки препинания. `,ed` и `;t` таким словом не считаются: это «був» и «же».
        // Квадратных и фигурных скобок в списках нет: на этих клавишах «х», «ъ», «ї».
        const OPENERS: &[char] = &['(', '"', '\'', '«', '“'];
        const CLOSERS: &[char] = &['.', ',', '!', '?', ';', ':', ')', '"', '\'', '»', '”', '…'];
        let whole = cur
            .text
            .trim_start_matches(OPENERS)
            .trim_end_matches(CLOSERS);
        let whole_len = whole.chars().count();
        let natural = whole_len > 0
            && whole
                .chars()
                .all(|c| c.is_alphabetic() || c == '\'' || c == '-')
            && whole.chars().any(char::is_alphabetic);
        // Одни знаки («...», «?!», «->»). Словом они бывают, только если целиком набраны
        // клавишами кириллических букв (`]]` → «її») и слово частое.
        let only_signs = !cur.text.chars().any(char::is_alphabetic);
        if only_signs
            && !cur
                .text
                .chars()
                .all(|c| matches!(c, ';' | '\'' | '[' | ']' | '`' | '{' | '}' | '"' | '~'))
        {
            return Verdict::Keep(Reason::TooShort);
        }
        if natural && whole_len == 1 {
            // Инициал («W.») или однобуквенное слово («a,», «я.»).
            let known = cur_model
                .and_then(|m| m.lookup(&whole.to_lowercase()))
                .is_some_and(|f| f >= th.single_letter_freq);
            if known || whole.chars().all(char::is_uppercase) {
                return Verdict::Keep(Reason::CurrentIsWord);
            }
        }
        // Короткое слово заглавными буквами. Латинское — почти всегда сокращение (API, NJ), его не
        // трогаем. Кириллическое исправляем только в частое слово («ТЩЕ» → NOT, но не «ОФЗ» → JAP).
        let abbreviation = natural
            && (2..=th.abbreviation_max_len).contains(&whole_len)
            && whole.chars().all(|c| c.is_uppercase() || c == '-');
        if abbreviation && is_latin(whole) {
            return Verdict::Keep(Reason::Abbreviation);
        }
        let cand_floor = if abbreviation {
            th.abbreviation_cand_min_freq
        } else {
            th.cand_min_freq
        };
        if natural && PROTECTED_SHORT.contains(&whole.to_lowercase().as_str()) {
            return Verdict::Keep(Reason::CurrentIsWord);
        }
        let whole_freq = (natural && whole_len >= 2)
            .then(|| cur_model.and_then(|m| m.lookup(&whole.to_lowercase())))
            .flatten();

        struct Info {
            idx: usize,
            len: usize,
            text: String,
            latin: bool,
            freq: Option<f64>,
            score: f64,
            /// Текущая строка на тех же клавишах, что и слово кандидата.
            cur_freq: Option<f64>,
            cur_score: Option<f64>,
            cur_latin: bool,
        }
        let mut infos = Vec::new();
        let mut identifier = false;
        for (idx, c) in cands.iter().enumerate() {
            let Some(model) = c.lang.as_deref().and_then(|l| self.models.get(l)) else {
                continue;
            };
            // Те же буквы в другой раскладке — это не исправление, а только смена языка (FR-07).
            if c.text.to_lowercase() == cur.text.to_lowercase() {
                continue;
            }
            let chars: Vec<char> = c.text.chars().collect();
            let (Some(from), Some(to)) = (
                chars.iter().position(|ch| ch.is_alphabetic()),
                chars.iter().rposition(|ch| ch.is_alphabetic()),
            ) else {
                continue;
            };
            let core: String = chars[from..=to].iter().collect();
            // Клавиши слова кандидата в текущей раскладке: `;t` для «же», `let` для «дую.».
            let span: String = if chars.len() == cur_chars.len() {
                cur_chars[from..=to].iter().collect()
            } else {
                core_of(&cur.text).to_string()
            };
            if exceptions::is_camel(&core) || exceptions::is_camel(&span) {
                identifier = true;
                continue;
            }
            let core = core.to_lowercase();
            let span = span.to_lowercase();
            // Текущая строка — словарное слово, а кандидат получается из неё только отбрасыванием
            // букв в знаки («шею» → `it.`): верим текущей.
            if whole_freq.is_some() && core.chars().count() < whole_len {
                continue;
            }
            let inner = core_of(&span);
            if PROTECTED_SHORT.contains(&inner) {
                return Verdict::Keep(Reason::CurrentIsWord);
            }
            let cur_freq = [cur_model.and_then(|m| m.lookup(&span)), whole_freq]
                .into_iter()
                .flatten()
                .reduce(f64::max);
            infos.push(Info {
                idx,
                len: core.chars().count(),
                latin: is_latin(&core),
                freq: model.lookup(&core).filter(|f| *f >= cand_floor),
                score: model.score(&core),
                cur_freq,
                cur_score: cur_model.map(|m| m.score(&span)),
                cur_latin: is_latin(inner),
                text: core,
            });
        }
        if infos.is_empty() {
            return Verdict::Keep(if identifier {
                Reason::Identifier
            } else {
                Reason::NoCandidate
            });
        }
        if infos.iter().all(|i| i.len < 2) {
            return Verdict::Keep(Reason::TooShort);
        }
        let keep_soft = |v: Verdict, len: usize| match v {
            Verdict::Switch { .. } if soft.is_some() && len < 4 => {
                Verdict::Keep(soft.unwrap_or(Reason::NotConfident))
            }
            v => v,
        };

        // Путь 1: кандидат — слово словаря.
        let mut eligible: Vec<(&Info, f64)> = Vec::new();
        for i in &infos {
            let Some(f) = i.freq else { continue };
            if i.len < 2 || (strict && i.len < 4) {
                continue;
            }
            if only_signs && f < th.short_min_freq {
                continue;
            }
            if i.len == 3 && f < th.short3_min_freq {
                continue;
            }
            let ok = match (i.len, i.cur_freq) {
                (2, None) => f >= th.short_min_freq,
                (2, Some(fu)) => f >= th.short_min_freq && f / fu >= th.ratio_short,
                (_, Some(fu)) => f / fu >= th.ratio_cur_is_word * k,
                (_, None) => {
                    let gap = if i.latin != i.cur_latin {
                        th.dict_gap_cross_script
                    } else {
                        th.dict_gap_same_script
                    };
                    f >= th.gap_free_freq || i.cur_score.is_none_or(|s| i.score - s >= gap)
                }
            };
            if ok {
                eligible.push((i, f));
            }
        }
        if !eligible.is_empty() {
            eligible.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.idx.cmp(&b.0.idx)));
            let (best, best_f) = eligible[0];
            // Соперники: другие словарные кандидаты с близкой частотой.
            let rivals: Vec<&Info> = infos
                .iter()
                .filter(|i| {
                    i.idx != best.idx && i.freq.is_some_and(|f| best_f / f < th.ambiguity_ratio)
                })
                .collect();
            if rivals.is_empty() {
                return keep_soft(
                    Verdict::Switch {
                        candidate: best.idx,
                        reason: Reason::CorrectedByDictionary,
                    },
                    best.len,
                );
            }
            let first = rivals.iter().map(|r| r.idx).chain([best.idx]).min();
            let pick = first.unwrap_or(best.idx);
            // Те же буквы в двух языках (обычно RU и UA): текст исправления один и тот же,
            // вопрос только в раскладке — берём первую по порядку предпочтения.
            if self.prefer_recent && rivals.iter().all(|r| r.text == best.text) {
                return keep_soft(
                    Verdict::Switch {
                        candidate: pick,
                        reason: Reason::CorrectedSharedWord,
                    },
                    best.len,
                );
            }
            // Разные слова RU и UA на одних клавишах («команды» и «команді»), а включена
            // латиница: берём язык, которым человек пользовался последним.
            if self.prefer_recent
                && !strict
                && best.latin != best.cur_latin
                && rivals.iter().all(|r| r.latin == best.latin)
            {
                return keep_soft(
                    Verdict::Switch {
                        candidate: pick,
                        reason: Reason::CorrectedByPreference,
                    },
                    best.len,
                );
            }
            return Verdict::Keep(Reason::Ambiguous);
        }
        if infos.iter().any(|i| i.cur_freq.is_some()) {
            return Verdict::Keep(Reason::CurrentIsWord);
        }
        if let Some(r) = soft {
            return Verdict::Keep(r);
        }
        if infos.iter().any(|i| i.freq.is_some()) {
            return Verdict::Keep(Reason::NotConfident);
        }

        // Путь 2: слова нет в словаре, но по n-граммам оно похоже на слово, а текущая строка — нет.
        if strict {
            return Verdict::Keep(Reason::NotConfident);
        }
        let mut ok: Vec<&Info> = infos
            .iter()
            .filter(|i| {
                i.len >= th.ngram_min_len
                    && i.score >= th.ngram_cand_min
                    && i.cur_score
                        .is_some_and(|cs| cs <= th.ngram_cur_max && i.score - cs >= th.ngram_gap)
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
            [a, b, ..]
                if a.text == b.text
                    || (self.prefer_recent && a.latin == b.latin && a.latin != a.cur_latin) =>
            {
                Verdict::Switch {
                    candidate: a.idx.min(b.idx),
                    reason: Reason::CorrectedByNgram,
                }
            }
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
            ("мыло", 60),
            ("мы", 4000),
            ("же", 3500),
            ("дую", 5),
        ]
        .iter()
        .map(|(w, c)| (w.to_string(), *c))
        .collect();
        let en: Vec<(String, u64)> = [
            ("hello", 1000u64),
            ("the", 9000),
            ("let", 3000),
            ("react", 50),
            ("ye", 2),
        ]
        .iter()
        .map(|(w, c)| (w.to_string(), *c))
        .collect();
        let uk: Vec<(String, u64)> = [
            ("привіт", 1000u64),
            ("дякую", 800),
            ("не", 5000),
            ("мило", 70),
        ]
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
    fn shared_ru_uk_word_goes_to_preferred_layout() {
        let c = tiny();
        let v = c.decide(
            &cand("en", "yt"),
            &[cand("uk", "не"), cand("ru", "не")],
            false,
        );
        assert_eq!(
            v,
            Verdict::Switch {
                candidate: 0,
                reason: Reason::CorrectedSharedWord
            }
        );
    }

    #[test]
    fn same_letters_as_current_is_not_a_correction() {
        let c = tiny();
        let v = c.decide(
            &cand("ru", "не"),
            &[cand("uk", "не"), cand("en", "yt")],
            false,
        );
        assert!(matches!(v, Verdict::Keep(_)));
    }

    #[test]
    fn different_ru_and_uk_words_follow_preference_or_stay() {
        let mut c = tiny();
        let cur = cand("en", "vskj");
        let cands = [cand("uk", "мило"), cand("ru", "мыло")];
        assert_eq!(
            c.decide(&cur, &cands, false),
            Verdict::Switch {
                candidate: 0,
                reason: Reason::CorrectedByPreference
            }
        );
        c.prefer_recent = false;
        assert_eq!(
            c.decide(&cur, &cands, false),
            Verdict::Keep(Reason::Ambiguous)
        );
    }

    #[test]
    fn protected_abbreviation_is_kept() {
        let c = tiny();
        let v = c.decide(&cand("en", "vs"), &[cand("ru", "мы")], false);
        assert_eq!(v, Verdict::Keep(Reason::CurrentIsWord));
    }

    #[test]
    fn sign_keys_inside_short_word() {
        let c = tiny();
        let v = c.decide(&cand("en", ";t"), &[cand("ru", "же")], false);
        assert!(matches!(v, Verdict::Switch { .. }));
    }

    #[test]
    fn word_with_trailing_dot_is_still_a_word() {
        let c = tiny();
        let v = c.decide(&cand("en", "the."), &[cand("ru", "еруж")], false);
        assert!(matches!(v, Verdict::Keep(_)));
        let v = c.decide(&cand("en", "let."), &[cand("ru", "дую")], false);
        assert_eq!(v, Verdict::Keep(Reason::CurrentIsWord));
    }

    #[test]
    fn quoted_russian_word_is_not_a_mention() {
        let c = tiny();
        let v = c.decide(&cand("en", "@ghbdtn"), &[cand("ru", "\"привет")], false);
        assert!(matches!(v, Verdict::Switch { .. }));
        let v = c.decide(&cand("en", "@anna"), &[cand("ru", "\"фттф")], false);
        assert_eq!(v, Verdict::Keep(Reason::MentionOrHashtag));
    }

    #[test]
    fn strips_edge_punctuation() {
        let c = tiny();
        let v = c.decide(&cand("en", "ghbdtn/"), &[cand("ru", "привет.")], false);
        assert!(matches!(v, Verdict::Switch { .. }));
    }
}
