//! Язык видимого текста (ADR-011, ADR-039): на каком из языков пользователя написана переписка
//! или документ рядом с местом ввода. Вызовов ОС нет.
//!
//! Правило в четырёх шагах.
//! 1. Разбор. Ссылки, почта, пути, упоминания, метки, числа, имена из кода пропускаются
//!    (`exceptions`). Остальное режется на слова.
//! 2. Письменность. Побеждает письменность, у которой не меньше `script_pct` % букв. Короткая
//!    латинская вставка в строке другой письменности («скинь link на zoom») считается буквами
//!    этой строки: в русской и украинской переписке латинские слова — обычное дело.
//! 3. Язык. Если у письменности один язык пользователя — это он. Если несколько (русский и
//!    украинский), очки получают слова, возможные только в одном из них: по буквам алфавита
//!    (ы, э, ъ, ё против і, ї, є, ґ), по списку частых слов (`own_words`) и по словарю.
//!    Язык назван, когда он опережает соперника втрое.
//! 4. Близость. Строки идут от ближайшей к месту ввода. Сначала судится ближняя часть
//!    (`near_letters` букв): если она ясна, дальний текст ответ не меняет. Если ближней части
//!    для решения мало, судится весь текст, и ответ принимается, только когда ближняя часть
//!    не склоняется к другому языку. В обоих случаях ответа нет, если в самых близких
//!    `head_letters` буквах ведёт другой язык (у другой письменности больше половины букв
//!    либо у другого языка больше очков).
//!
//! Для текста, распознанного с экрана, есть строгая проверка (`detect_screen`): язык
//! называется, только если его словарь знает достаточную долю слов. Иначе латинский мусор,
//! который выдаёт распознаватель без кириллицы, сошёл бы за английский.
//!
//! Лучше не ответить, чем ошибиться: при любом сомнении язык не называется (FR-14, ADR-011).
//! Замеры и ворота — `crates/sim/tests/langdetect.rs`, таблица — `ls-sim --bin langdetect`.
//!
//! Конфиденциальность: текст приходит сюда только на время вызова и нигде не сохраняется;
//! наружу уходит код языка и числа (NFR-06).

use crate::classifier::Classifier;
use crate::diag::Reason;
use crate::exceptions;

mod words;
use words::{RU_OWN, UK_OWN};

/// Почему язык определён или не определён.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Язык определён с явным перевесом.
    Clear,
    /// Букв меньше порога.
    FewLetters,
    /// Письменность или язык не перевешивает: текст смешанный.
    Mixed,
    /// Текст не на языках пользователя: письменность, которой нет среди них, либо (при
    /// строгой проверке, `Options::min_known_pct`) слова, которых нет в словаре языка.
    Foreign,
}

impl Outcome {
    /// Код для журнала диагностики.
    pub fn code(self) -> &'static str {
        match self {
            Outcome::Clear => "clear",
            Outcome::FewLetters => "few_letters",
            Outcome::Mixed => "mixed",
            Outcome::Foreign => "foreign",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detection {
    /// Код языка («en», «ru», «uk»); `None` — не определён.
    pub lang: Option<String>,
    /// Сколько букв учтено во всём тексте (без ссылок, чисел и прочего пропущенного).
    pub letters: u32,
    pub outcome: Outcome,
    /// Сколько процентов букв в словах ведущего языка приходится на слова, известные его
    /// словарю (подробно — `Options::min_known_pct`). 0 — ведущего языка нет либо у него нет
    /// словаря.
    pub known_pct: u8,
    /// Состав текста в числах: по ним в журнале причин видно, почему язык не назван.
    pub shape: Shape,
    /// Язык, на который указывает основная часть текста, когда ответа нет только потому, что
    /// самые близкие к месту ввода буквы с ним спорят (`Outcome::Mixed`). В остальных случаях
    /// `None`. По нему видно, в чью пользу можно решить спор, если ближайшие буквы окажутся
    /// невидимыми для человека.
    pub leaning: Option<String>,
}

/// Состав прочитанного текста: только числа, текста в нём нет (NFR-06). Три части текста —
/// самые близкие к месту ввода буквы (`Options::head_letters`), ближняя часть
/// (`Options::near_letters`) и весь текст; письменность считается так же, как при решении
/// (латинская вставка в строке другой письменности — буквы этой строки).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Shape {
    /// Доли латиницы и кириллицы в процентах букв: самые близкие буквы, ближняя часть, весь
    /// текст (по два числа на часть).
    pub pct: [u8; 6],
    /// Очки языков одной письменности (русский против украинского): лучший и второй в
    /// ближней части, лучший и второй во всём тексте. Нули — соперников нет.
    pub scores: [u32; 4],
}

/// Письменность языка: от неё зависит первый шаг (латиница или кириллица).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Script {
    Latin,
    Cyrillic,
}

/// Письменность по коду языка; `None` — язык детектору неизвестен.
pub fn script_of(lang: &str) -> Option<Script> {
    match lang {
        "ru" | "uk" | "be" | "bg" | "sr" | "mk" | "kk" => Some(Script::Cyrillic),
        "en" | "de" | "fr" | "es" | "it" | "pt" | "pl" | "nl" | "cs" | "sv" | "tr" | "ro"
        | "hu" | "da" | "fi" | "nb" | "sk" | "lt" | "lv" | "et" | "hr" | "sl" => {
            Some(Script::Latin)
        }
        _ => None,
    }
}

/// Настройки определения. Значения по умолчанию подобраны на корпусах; менять их можно только
/// вместе с прогоном `ls-sim --bin langdetect` и воротами `crates/sim/tests/langdetect.rs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// Меньше стольких букв ответа нет.
    pub min_letters: u32,
    /// Строгая проверка для текста, распознанного с экрана: язык называется, только если не
    /// меньше стольких процентов букв приходится на слова из его словаря. Считаются слова
    /// ведущей письменности от трёх букв; имена из кода и слова с цифрами внутри («KaK»,
    /// «npu6em») считаются неизвестными. 0 — без проверки.
    pub min_known_pct: u8,
    /// Ближняя часть: сколько ближайших к месту ввода букв судится в первую очередь.
    pub near_letters: u32,
    /// Самые близкие буквы: если они ясно указывают на другой язык, ответа нет.
    pub head_letters: u32,
    /// Доля букв главной письменности в процентах, ниже которой текст считается смешанным.
    pub script_pct: u8,
}

impl Options {
    /// Чистый текст: из поля ввода или отданный программой.
    pub fn text(min_letters: u32) -> Options {
        Options {
            min_letters,
            min_known_pct: 0,
            near_letters: NEAR_LETTERS,
            head_letters: HEAD_LETTERS,
            script_pct: SCRIPT_PCT,
        }
    }

    /// Текст, распознанный с экрана: распознаватель без нужного языка выдаёт мусор, и без
    /// проверки по словарю мусор из латинских букв сошёл бы за английский.
    pub fn ocr(min_letters: u32) -> Options {
        Options {
            min_known_pct: OCR_KNOWN_PCT,
            ..Options::text(min_letters)
        }
    }
}

/// Ближняя часть текста, буквы: примерно пять–десять последних сообщений переписки.
pub const NEAR_LETTERS: u32 = 250;
/// Самые близкие буквы: два-три последних сообщения.
pub const HEAD_LETTERS: u32 = 80;
/// Доля букв главной письменности, %.
pub const SCRIPT_PCT: u8 = 65;
/// Порог известных слов для распознанного текста, %.
pub const OCR_KNOWN_PCT: u8 = 50;
/// Слова короче в долю известных не идут: из двух латинских букв словом окажется что угодно.
const KNOWN_WORD: u32 = 3;
/// Дальше стольких букв текст не читается: время вызова ограничено.
const MAX_LETTERS: u32 = 4000;
/// Латинская вставка не длиннее стольких слов подряд считается частью строки.
const INSERT_WORDS: usize = 3;

/// Вес слова с буквой, которой нет в алфавите другого языка.
const W_LETTER: u32 = 2;
/// Вес слова из списка `own_words`; слово из одной буквы («и», «с», «з», «й») весит вдвое
/// меньше: такой буквой бывает инициал, пометка или обрывок слова.
const W_OWN: u32 = 2;
const W_OWN_LETTER: u32 = 1;
/// Вес слова, которое есть в словаре только одного языка.
const W_DICT: u32 = 1;
/// Сколько очков нужно языку, если у соперника их нет вовсе.
const SCORE_ALONE: u32 = 2;
/// Сколько очков нужно языку, если у соперника они есть, …
const SCORE_MIN: u32 = 3;
/// … и во сколько раз он должен соперника опережать.
const SCORE_RATIO: u32 = 3;

/// Языков пользователя учитывается не больше, чем разрядов в маске.
const MAX_LANGS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Latin,
    Cyrillic,
    /// Любая другая письменность (греческая, иероглифы, арабская…).
    Other,
}

const KINDS: [Kind; 3] = [Kind::Latin, Kind::Cyrillic, Kind::Other];

fn kind_of_char(c: char) -> Option<Kind> {
    match c {
        'a'..='z' | 'A'..='Z' | '\u{00C0}'..='\u{024F}' => Some(Kind::Latin),
        '\u{0400}'..='\u{052F}' => Some(Kind::Cyrillic),
        _ if c.is_alphabetic() => Some(Kind::Other),
        _ => None,
    }
}

fn kind_of_script(s: Script) -> Kind {
    match s {
        Script::Latin => Kind::Latin,
        Script::Cyrillic => Kind::Cyrillic,
    }
}

/// Может ли строчная буква стоять в слове языка. Для языков без таблицы годится любая буква:
/// по алфавиту их от соседей не отличить.
fn in_alphabet(lang: &str, c: char) -> bool {
    match lang {
        "ru" => matches!(c, 'а'..='я' | 'ё'),
        "uk" => matches!(c, 'а'..='я' | 'і' | 'ї' | 'є' | 'ґ') && !matches!(c, 'ы' | 'э' | 'ъ'),
        "be" => matches!(c, 'а'..='я' | 'і' | 'ў' | 'ё') && !matches!(c, 'и' | 'щ' | 'ъ'),
        "bg" => matches!(c, 'а'..='я') && !matches!(c, 'ы' | 'э'),
        _ => true,
    }
}

/// Частые слова языка, которых нет в близком языке той же письменности, хотя словарь близкого
/// языка их содержит: словари собраны из субтитров, и в украинском словаре много русских слов
/// (почти с русской частотой), а в русском есть украинские. Списки нужны для пары «русский —
/// украинский»; слова с буквами ы, э, ъ, ё и і, ї, є, ґ в них не входят (их отличает алфавит).
/// Отсортированы для поиска.
///
/// Собраны из словарей (`ls_sim::langeval::own_word_list`, пример `langwords`) и проверяются
/// тестом `crates/sim/tests/langdetect.rs`.
pub fn own_words(lang: &str) -> &'static [&'static str] {
    match lang {
        "ru" => RU_OWN,
        "uk" => UK_OWN,
        _ => &[],
    }
}

fn is_own(lang: &str, word: &str) -> bool {
    own_words(lang).binary_search(&word).is_ok()
}

/// Слово текста: только числа и признаки, самого слова здесь нет.
#[derive(Debug, Clone, Copy)]
struct Word {
    letters: u32,
    kind: Kind,
    /// Латинская вставка в строке другой письменности: буквы считаются, язык — нет.
    insert: bool,
    /// Имя из кода или буквы вперемешку с цифрами («userId», «v2», «npu6em»): в счёт букв и
    /// языка не идёт, но при строгой проверке считается неизвестным словом — в мусоре
    /// распознавания таких токенов много.
    odd: bool,
    /// Языки пользователя (разряд — место в `langs`), в алфавит которых слово укладывается.
    fits: u16,
    /// Языки, в списке `own_words` которых слово есть.
    own: u16,
    /// Языки, в словаре которых слово есть.
    dict: u16,
}

fn is_apostrophe(c: char) -> bool {
    matches!(c, '\'' | '’' | 'ʼ' | '`')
}

/// Что делать с токеном (куском строки между пробелами).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Skip {
    /// Обычные слова.
    No,
    /// Ссылка, почта, путь, упоминание, метка, число: языком текста не считается.
    Quiet,
    /// Имя из кода или буквы вперемешку с цифрами: не считается, но запоминается (`Word::odd`).
    Odd,
}

fn skip(token: &str) -> Skip {
    let code_sign = |c: char| {
        matches!(
            c,
            '=' | '<' | '>' | '{' | '}' | '[' | ']' | '|' | '$' | '^' | '*' | '~' | '+' | '(' | ')'
        )
    };
    let special = |c: char| {
        c.is_ascii_digit()
            || c.is_uppercase()
            || code_sign(c)
            || matches!(c, '/' | '\\' | '@' | '#' | '_' | '.' | ':')
    };
    if !token.chars().any(special) {
        return Skip::No;
    }
    // Скобки и кавычки по краям — обычная пунктуация: «(привет)», «"hello"».
    let t = token.trim_matches(|c: char| {
        matches!(
            c,
            '(' | ')' | '"' | '«' | '»' | '“' | '”' | '„' | ',' | '!' | '?' | ';'
        )
    });
    let t = t.trim_end_matches(['.', ':', '…']);
    if t.is_empty() {
        return Skip::Quiet;
    }
    match exceptions::check(t) {
        Some(Reason::HasDigits | Reason::Identifier) => Skip::Odd,
        Some(_) => Skip::Quiet,
        None if exceptions::is_camel(t) => Skip::Odd,
        None if t.contains("::") || t.chars().any(code_sign) => Skip::Quiet,
        None => Skip::No,
    }
}

struct Reader<'a> {
    langs: &'a [String],
    scripts: Vec<Option<Kind>>,
    classifier: &'a Classifier,
    words: Vec<Word>,
    letters: u32,
    buf: String,
}

impl Reader<'_> {
    fn line(&mut self, line: &str) {
        let start = self.words.len();
        for token in line.split_whitespace() {
            match skip(token) {
                Skip::No => {}
                Skip::Quiet => continue,
                Skip::Odd => {
                    self.odd(token);
                    continue;
                }
            }
            let mut chars = token.chars().peekable();
            while let Some(c) = chars.next() {
                if c.is_alphabetic() {
                    self.buf.extend(c.to_lowercase());
                } else if is_apostrophe(c)
                    && !self.buf.is_empty()
                    && chars.peek().is_some_and(|n| n.is_alphabetic())
                {
                    self.buf.push('\'');
                } else {
                    self.word();
                }
            }
            self.word();
        }
        self.inserts(start);
    }

    /// Запомнить токен, похожий на имя из кода: только число букв и их письменность.
    fn odd(&mut self, token: &str) {
        let mut by_kind = [0u32; 3];
        for k in token.chars().filter_map(kind_of_char) {
            by_kind[k as usize] += 1;
        }
        let letters: u32 = by_kind.iter().sum();
        if letters >= 2 {
            self.words.push(Word {
                letters,
                kind: lead_of(&by_kind),
                insert: false,
                odd: true,
                fits: 0,
                own: 0,
                dict: 0,
            });
        }
    }

    /// Закончить слово, накопленное в `buf`.
    fn word(&mut self) {
        if self.buf.is_empty() {
            return;
        }
        let (mut by_kind, mut latin_i) = ([0u32; 3], 0u32);
        for c in self.buf.chars() {
            if let Some(k) = kind_of_char(c) {
                by_kind[k as usize] += 1;
                latin_i += u32::from(matches!(c, 'i' | 'ï'));
            }
        }
        let [lat, cyr, other] = by_kind;
        let letters = lat + cyr + other;
        let kind = if cyr > 0 && lat > 0 && lat == latin_i && other == 0 {
            // Латинская i в кириллическом слове: так пишут украинскую «і» с русской раскладки,
            // и так её читает распознаватель без украинского языка.
            self.buf = self.buf.replace('i', "і").replace('ï', "ї");
            Kind::Cyrillic
        } else if letters == lat {
            Kind::Latin
        } else if letters == cyr {
            Kind::Cyrillic
        } else if letters == other {
            Kind::Other
        } else {
            // Буквы разных письменностей в одном слове («PR'а», «email'ом»): не считается.
            self.buf.clear();
            return;
        };
        let (mut fits, mut own, mut dict) = (0u16, 0u16, 0u16);
        for (i, lang) in self.langs.iter().enumerate().take(MAX_LANGS) {
            if self.scripts[i] != Some(kind)
                || !self.buf.chars().all(|c| c == '\'' || in_alphabet(lang, c))
            {
                continue;
            }
            fits |= 1 << i;
            if is_own(lang, &self.buf) {
                own |= 1 << i;
            }
            if letters >= 2 && self.classifier.is_word(lang, &self.buf) {
                dict |= 1 << i;
            }
        }
        self.words.push(Word {
            letters,
            kind,
            insert: false,
            odd: false,
            fits,
            own,
            dict,
        });
        self.letters += letters;
        self.buf.clear();
    }

    /// Латинские вставки в строке, слова которой начинаются с `start`: если не меньше трети
    /// букв строки — другая письменность, то латинские слова числом до `INSERT_WORDS` подряд,
    /// стоящие рядом с её словом, считаются буквами этой письменности.
    fn inserts(&mut self, start: usize) {
        let line = &mut self.words[start..];
        let letters = |line: &[Word], latin: bool| -> u32 {
            line.iter()
                .filter(|w| !w.odd && (w.kind == Kind::Latin) == latin)
                .map(|w| w.letters)
                .sum()
        };
        let (latin, non_latin) = (letters(line, true), letters(line, false));
        if latin == 0 || non_latin * 2 < latin {
            return;
        }
        let mut i = 0;
        while i < line.len() {
            if line[i].kind != Kind::Latin {
                i += 1;
                continue;
            }
            let mut end = i;
            while end < line.len() && line[end].kind == Kind::Latin {
                end += 1;
            }
            let host = if i > 0 {
                Some(line[i - 1].kind)
            } else {
                line.get(end).map(|w| w.kind)
            };
            if let (true, Some(kind)) = (end - i <= INSERT_WORDS, host) {
                for w in &mut line[i..end] {
                    w.kind = kind;
                    w.insert = true;
                }
            }
            i = end;
        }
    }
}

/// Письменность, у которой больше всего букв.
fn lead_of(by_kind: &[u32; 3]) -> Kind {
    let mut lead = Kind::Latin;
    for k in KINDS {
        if by_kind[k as usize] > by_kind[lead as usize] {
            lead = k;
        }
    }
    lead
}

/// Итог суждения о части текста.
struct Verdict {
    outcome: Outcome,
    /// Место языка в `langs`.
    lang: Option<usize>,
    /// Письменность, у которой больше всего букв, и её буквы.
    lead: Kind,
    lead_letters: u32,
    letters: u32,
    scores: [u32; MAX_LANGS],
    known_pct: u8,
    /// Буквы по письменностям.
    by_kind: [u32; 3],
}

impl Verdict {
    /// Доли латиницы и кириллицы в процентах.
    fn pct(&self) -> [u8; 2] {
        [Kind::Latin, Kind::Cyrillic].map(|k| {
            (u64::from(self.by_kind[k as usize]) * 100)
                .checked_div(u64::from(self.letters))
                .unwrap_or(0) as u8
        })
    }

    /// Очки лучшего языка и второго за ним.
    fn top_scores(&self) -> [u32; 2] {
        let (mut best, mut second) = (0u32, 0u32);
        for s in self.scores {
            if s > best {
                second = best;
                best = s;
            } else if s > second {
                second = s;
            }
        }
        [best, second]
    }
}

fn judge(words: &[Word], scripts: &[Option<Kind>], has_dict: u16, script_pct: u8) -> Verdict {
    let mut by_kind = [0u32; 3];
    for w in words.iter().filter(|w| !w.odd) {
        by_kind[w.kind as usize] += w.letters;
    }
    let letters: u32 = by_kind.iter().sum();
    let lead = lead_of(&by_kind);
    let mut v = Verdict {
        outcome: Outcome::Mixed,
        lang: None,
        lead,
        lead_letters: by_kind[lead as usize],
        letters,
        scores: [0; MAX_LANGS],
        known_pct: 0,
        by_kind,
    };
    let mut cands = 0u16;
    for (i, s) in scripts.iter().enumerate().take(MAX_LANGS) {
        if *s == Some(lead) {
            cands |= 1 << i;
        }
    }
    if cands.count_ones() > 1 {
        // Несколько языков одной письменности: очки получают слова, возможные только в одном.
        // Очки считаются и для смешанного текста: по ним видно, куда он склоняется.
        for w in words
            .iter()
            .filter(|w| w.kind == lead && !w.insert && !w.odd)
        {
            let fits = w.fits & cands;
            let own = w.own & fits;
            let (owner, weight) = if fits.count_ones() == 1 {
                (fits, W_LETTER)
            } else if own.count_ones() == 1 {
                (own, if w.letters == 1 { W_OWN_LETTER } else { W_OWN })
            } else if (w.dict & fits).count_ones() == 1 && own == 0 {
                (w.dict & fits, W_DICT)
            } else {
                continue;
            };
            v.scores[owner.trailing_zeros() as usize] += weight;
        }
    }
    if letters == 0 || u64::from(v.lead_letters) * 100 < u64::from(letters) * u64::from(script_pct)
    {
        return v;
    }
    if cands == 0 {
        v.outcome = Outcome::Foreign;
        return v;
    }
    if cands.count_ones() == 1 {
        v.lang = Some(cands.trailing_zeros() as usize);
    } else {
        let (mut best, mut best_at, mut second) = (0u32, 0usize, 0u32);
        for i in (0..MAX_LANGS).filter(|i| cands & (1 << i) != 0) {
            if v.scores[i] > best {
                second = best;
                best = v.scores[i];
                best_at = i;
            } else if v.scores[i] > second {
                second = v.scores[i];
            }
        }
        let clear = if second == 0 {
            best >= SCORE_ALONE
        } else {
            best >= SCORE_MIN && best >= second * SCORE_RATIO
        };
        if clear {
            v.lang = Some(best_at);
        }
    }
    if let Some(i) = v.lang {
        v.outcome = Outcome::Clear;
        if has_dict & (1 << i) != 0 {
            // Счёт по словам от `KNOWN_WORD` букв; если таких нет («it is ok») — по словам от
            // двух букв.
            let (mut long, mut short) = ((0u64, 0u64), (0u64, 0u64));
            for w in words
                .iter()
                .filter(|w| w.kind == lead && !w.insert && w.letters >= 2)
            {
                let sum = if w.letters >= KNOWN_WORD {
                    &mut long
                } else {
                    &mut short
                };
                sum.1 += u64::from(w.letters);
                if !w.odd && (w.dict | w.own) & (1 << i) != 0 {
                    sum.0 += u64::from(w.letters);
                }
            }
            let (known, all) = if long.1 > 0 { long } else { short };
            v.known_pct = (known * 100).checked_div(all).unwrap_or(0) as u8;
        }
    }
    v
}

/// Сколько слов от начала нужно взять, чтобы набралось `letters` букв.
fn prefix(words: &[Word], letters: u32) -> usize {
    let mut seen = 0u32;
    for (i, w) in words.iter().enumerate() {
        if !w.odd {
            seen += w.letters;
        }
        if seen >= letters {
            return i + 1;
        }
    }
    words.len()
}

/// Определить язык текста. `lines` — строки от ближайшей к месту ввода к дальним; `langs` —
/// языки пользователя (включённые раскладки); `min_letters` — меньше стольких букв ответа нет.
/// Для текста, распознанного с экрана, — `detect_screen`.
pub fn detect<'a>(
    lines: impl IntoIterator<Item = &'a str>,
    langs: &[String],
    classifier: &Classifier,
    min_letters: u32,
) -> Detection {
    detect_with(lines, langs, classifier, &Options::text(min_letters))
}

/// То же для текста, распознанного с экрана (`Options::ocr`): язык называется, только если
/// его словарь знает достаточную долю слов; иначе ответ — `Outcome::Foreign`.
pub fn detect_screen<'a>(
    lines: impl IntoIterator<Item = &'a str>,
    langs: &[String],
    classifier: &Classifier,
    min_letters: u32,
) -> Detection {
    detect_with(lines, langs, classifier, &Options::ocr(min_letters))
}

/// То же с настройками.
pub fn detect_with<'a>(
    lines: impl IntoIterator<Item = &'a str>,
    langs: &[String],
    classifier: &Classifier,
    options: &Options,
) -> Detection {
    let scripts: Vec<Option<Kind>> = langs
        .iter()
        .map(|l| script_of(l).map(kind_of_script))
        .collect();
    let mut has_dict = 0u16;
    for (i, lang) in langs.iter().enumerate().take(MAX_LANGS) {
        if classifier.has_language(lang) {
            has_dict |= 1 << i;
        }
    }
    let mut reader = Reader {
        langs,
        scripts,
        classifier,
        words: Vec::new(),
        letters: 0,
        buf: String::new(),
    };
    for line in lines {
        reader.line(line);
        if reader.letters >= MAX_LETTERS {
            break;
        }
    }
    let (words, scripts, letters) = (reader.words, reader.scripts, reader.letters);
    let min_letters = options.min_letters.max(1);
    let judge = |len: usize| judge(&words[..len], &scripts, has_dict, options.script_pct);
    let near_len = prefix(&words, options.near_letters.max(min_letters));
    let head_len = prefix(&words, options.head_letters.max(min_letters));
    let near = judge(near_len);
    let shape = {
        let (head, all) = (judge(head_len), judge(words.len()));
        let (h, n, a) = (head.pct(), near.pct(), all.pct());
        let (ns, als) = (near.top_scores(), all.top_scores());
        Shape {
            pct: [h[0], h[1], n[0], n[1], a[0], a[1]],
            scores: [ns[0], ns[1], als[0], als[1]],
        }
    };
    let answer = |lang: Option<usize>, outcome, known_pct| Detection {
        lang: lang.map(|i| langs[i].clone()),
        letters,
        outcome,
        known_pct,
        shape,
        leaning: None,
    };
    if letters < min_letters {
        return answer(None, Outcome::FewLetters, 0);
    }
    let (verdict, len) = if near_len == words.len() || near.outcome != Outcome::Mixed {
        (near, near_len)
    } else {
        let all = judge(words.len());
        match all.lang {
            Some(lang) if !leans_away(&near, all.lead, lang) => (all, words.len()),
            _ => (near, near_len),
        }
    };
    let Some(lang) = verdict.lang else {
        return answer(None, verdict.outcome, 0);
    };
    if head_len < len {
        let head = judge(head_len);
        if leans_away(&head, verdict.lead, lang) {
            return Detection {
                leaning: Some(langs[lang].clone()),
                ..answer(None, Outcome::Mixed, verdict.known_pct)
            };
        }
    }
    if options.min_known_pct > 0
        && has_dict & (1 << lang) != 0
        && verdict.known_pct < options.min_known_pct
    {
        return answer(None, Outcome::Foreign, verdict.known_pct);
    }
    answer(Some(lang), Outcome::Clear, verdict.known_pct)
}

/// Часть текста склоняется не к языку `lang` письменности `kind`: в ней ведёт другая
/// письменность либо другой язык набрал больше очков.
fn leans_away(part: &Verdict, kind: Kind, lang: usize) -> bool {
    part.lead != kind
        || part.lead_letters * 2 < part.letters
        || part.scores.iter().any(|s| *s > part.scores[lang])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn langs() -> Vec<String> {
        ["en", "ru", "uk"].iter().map(|s| s.to_string()).collect()
    }

    fn lang_of(text: &str) -> Option<String> {
        detect(
            text.lines(),
            &langs(),
            &crate::classifier::tests::tiny(),
            40,
        )
        .lang
    }

    #[test]
    fn latin_text_is_english() {
        assert_eq!(
            lang_of("Hello, are we still meeting tomorrow at ten? Yes, see you then."),
            Some("en".into())
        );
    }

    #[test]
    fn distinctive_letters_split_russian_and_ukrainian() {
        assert_eq!(
            lang_of("Привет, это ты вчера звонил? Мы были на объекте, всё в порядке."),
            Some("ru".into())
        );
        assert_eq!(
            lang_of("Привіт, це ти вчора дзвонив? Ми були на об'єкті, усе гаразд, дякую."),
            Some("uk".into())
        );
    }

    #[test]
    fn short_text_gives_no_answer() {
        let d = detect(["Привет"], &langs(), &crate::classifier::tests::tiny(), 40);
        assert_eq!((d.lang, d.outcome), (None, Outcome::FewLetters));
    }

    #[test]
    fn half_and_half_is_mixed() {
        let d = detect(
            [
                "hello world this is a test message",
                "привет мир это проверка сообщения",
            ],
            &langs(),
            &crate::classifier::tests::tiny(),
            40,
        );
        assert_eq!((d.lang, d.outcome), (None, Outcome::Mixed));
    }

    #[test]
    fn script_without_user_language_is_foreign() {
        let only_en = vec!["en".to_string()];
        let d = detect(
            ["Привет, это ты вчера звонил? Мы были на объекте, всё в порядке."],
            &only_en,
            &crate::classifier::tests::tiny(),
            40,
        );
        assert_eq!((d.lang, d.outcome), (None, Outcome::Foreign));
    }

    #[test]
    fn shape_shows_the_scripts_of_each_part() {
        // Ближе всего к полю английские строки, дальше русская переписка: язык не назван, и по
        // числам видно почему.
        let d = detect(
            [EN[0], EN[1], RU[0], RU[1], RU[2], RU[3]],
            &langs(),
            &crate::classifier::tests::tiny(),
            40,
        );
        assert_eq!((d.lang.clone(), d.outcome), (None, Outcome::Mixed));
        let [head_lat, head_cyr, _, _, all_lat, all_cyr] = d.shape.pct;
        assert_eq!((head_lat, head_cyr), (100, 0));
        assert!(all_cyr > 50 && all_lat > 20, "{:?}", d.shape);
        // Чисто русский текст: кириллица везде, очки у русского.
        let d = detect(RU, &langs(), &crate::classifier::tests::tiny(), 40);
        assert_eq!(d.shape.pct, [0, 100, 0, 100, 0, 100]);
        assert!(d.shape.scores[2] > d.shape.scores[3], "{:?}", d.shape);
    }

    fn of(lines: &[&str]) -> (Option<String>, Outcome) {
        let d = detect(
            lines.iter().copied(),
            &langs(),
            &crate::classifier::tests::tiny(),
            40,
        );
        (d.lang, d.outcome)
    }

    const RU: [&str; 4] = [
        "Привет, это ты вчера звонил? Мы были на объекте, всё в порядке.",
        "Сегодня было очень много работы, поэтому вернулись поздно.",
        "Объясни, пожалуйста, ещё раз, где мы встречаемся и когда.",
        "Если что, я буду после обеда, только напиши мне заранее.",
    ];
    const UK: [&str; 4] = [
        "Привіт, це ти вчора дзвонив? Ми були на об'єкті, усе гаразд.",
        "Сьогодні було дуже багато роботи, тому повернулися пізно.",
        "Поясни, будь ласка, ще раз, де ми зустрічаємося і коли.",
        "Якщо що, я буду після обіду, тільки напиши мені заздалегідь.",
    ];
    const EN: [&str; 4] = [
        "Hello, are we still meeting tomorrow at ten? Yes, see you then.",
        "Please bring the documents, we need to sign them today.",
        "Great, thanks for the quick answer, I will be there on time.",
        "Could you please send me the report before our meeting tomorrow?",
    ];

    #[test]
    fn links_mail_paths_and_code_are_not_text() {
        let d = detect(
            [
                "Привет, это ты вчера звонил? Мы были на объекте.",
                "https://example.com/some/long/english/looking/path user@example.com",
                "C:\\Users\\name\\report.txt @username #hashtag getUserName snake_case_name v2",
            ],
            &langs(),
            &crate::classifier::tests::tiny(),
            30,
        );
        assert_eq!(d.lang.as_deref(), Some("ru"));
        // Учтены только буквы первой строки.
        assert_eq!(d.letters, 37);
    }

    #[test]
    fn latin_words_inside_cyrillic_lines_do_not_flip_the_answer() {
        assert_eq!(
            of(&[
                "скинь мне link на zoom, пожалуйста",
                "это наш новый release, ты его видел?",
                "да, сделаю commit и push ближе к вечеру",
            ])
            .0,
            Some("ru".into())
        );
        // Целые строки на другом языке вставками не считаются.
        assert_eq!(
            of(&["это наш новый release, ты его видел?", RU[1], EN[0], EN[1]]),
            (None, Outcome::Mixed)
        );
    }

    #[test]
    fn russian_and_ukrainian_together_are_mixed() {
        assert_eq!(of(&[RU[0], UK[0]]), (None, Outcome::Mixed));
        assert_eq!(of(&[UK[1], RU[1]]), (None, Outcome::Mixed));
    }

    #[test]
    fn latin_i_in_cyrillic_words_is_ukrainian() {
        assert_eq!(
            of(&["Привiт, це ти вчора дзвонив? Ми були на мiсцi, усе гаразд, дякую."]).0,
            Some("uk".into())
        );
    }

    #[test]
    fn near_text_wins_over_far_text() {
        // Ближние строки (их больше 250 букв) на одном языке, дальние — на другом.
        let mut lines: Vec<&str> = Vec::new();
        lines.extend(RU);
        lines.extend(RU);
        lines.extend(EN);
        lines.extend(EN);
        lines.extend(EN);
        assert_eq!(of(&lines).0, Some("ru".into()));
        let mut lines: Vec<&str> = Vec::new();
        lines.extend(UK);
        lines.extend(UK);
        lines.extend(RU);
        lines.extend(RU);
        lines.extend(RU);
        assert_eq!(of(&lines).0, Some("uk".into()));
    }

    #[test]
    fn nearest_lines_in_another_language_block_the_answer() {
        // Ближайшее сообщение (больше половины самых близких 80 букв) — на другом языке.
        let mut lines: Vec<&str> = vec![EN[0]];
        lines.extend(RU);
        lines.extend(RU);
        assert_eq!(of(&lines), (None, Outcome::Mixed));
        let mut lines: Vec<&str> = vec![UK[0], UK[1]];
        lines.extend(RU);
        lines.extend(RU);
        assert_eq!(of(&lines), (None, Outcome::Mixed));
        // Короткая реплика на другом языке ответу не мешает.
        let mut lines: Vec<&str> = vec!["ok, thanks"];
        lines.extend(RU);
        assert_eq!(of(&lines).0, Some("ru".into()));
    }

    #[test]
    fn mixed_answer_tells_which_language_the_rest_points_to() {
        let c = crate::classifier::tests::tiny();
        let leaning = |lines: &[&str]| {
            let d = detect(lines.iter().copied(), &langs(), &c, 40);
            (d.lang, d.outcome, d.leaning)
        };
        // Ближайшее сообщение английское, остальная переписка русская: ответа нет, но видно,
        // что основная часть текста русская.
        let mut lines: Vec<&str> = vec![EN[0]];
        lines.extend(RU);
        lines.extend(RU);
        assert_eq!(
            leaning(&lines),
            (None, Outcome::Mixed, Some("ru".to_string()))
        );
        // Ясный ответ и смесь без ведущего языка указания не несут.
        assert_eq!(leaning(&RU).2, None);
        assert_eq!(
            leaning(&[RU[0], EN[0], RU[1], EN[1]]),
            (None, Outcome::Mixed, None)
        );
    }

    #[test]
    fn other_scripts_are_foreign() {
        assert_eq!(
            of(&["Καλημέρα, τι κάνεις σήμερα; Θα βρεθούμε αύριο το πρωί στο γραφείο."]),
            (None, Outcome::Foreign)
        );
    }

    #[test]
    fn screen_text_needs_known_words() {
        let c = crate::classifier::tests::tiny();
        // Кириллица, прочитанная распознавателем без кириллицы.
        let junk = [
            "npubem, eto tbi byepa sBoHun? mbl 6binu ha o6bekme, bce b nopagke.",
            "cerogha 6bino oyehb mhoro pa6otbi, noetomy bephynucb no3gho.",
        ];
        assert_eq!(detect(junk, &langs(), &c, 40).lang, Some("en".into()));
        let d = detect_screen(junk, &langs(), &c, 40);
        assert_eq!((d.lang, d.outcome), (None, Outcome::Foreign));
        assert!(d.known_pct < 10, "{}", d.known_pct);
        // Слова из словаря проходят.
        let d = detect_screen(
            ["Hello, hello! Let the react hello the react, let the hello react."],
            &langs(),
            &c,
            40,
        );
        assert_eq!((d.lang.as_deref(), d.known_pct), (Some("en"), 100));
        // Языку без словаря проверка не мешает.
        let de = vec!["de".to_string(), "ru".to_string()];
        let d = detect_screen(
            ["Guten Morgen, wie geht es dir heute? Bis morgen."],
            &de,
            &c,
            30,
        );
        assert_eq!(d.lang.as_deref(), Some("de"));
    }

    #[test]
    fn own_word_lists_are_sorted_and_fit_the_alphabet() {
        for lang in ["ru", "uk"] {
            let list = own_words(lang);
            assert!(list.windows(2).all(|w| w[0] < w[1]), "{lang}: порядок");
            for w in list {
                assert!(w.chars().all(|c| in_alphabet(lang, c)), "{lang}: {w}");
            }
        }
        for w in own_words("ru") {
            assert!(!is_own("uk", w), "слово в обоих списках: {w}");
        }
    }
}
