//! Замер определения языка видимого текста (`ls_core::langdetect`, функция 2, ADR-011).
//!
//! Текст — сообщения переписки, по одному в строке. «Окно» — несколько сообщений подряд, как
//! их видит человек над полем ввода; детектору они отдаются от ближайшего (последнего) к
//! дальним. Считается: в скольких окнах язык назван, в скольких назван неверно.
//!
//! Всё детерминировано: случайные числа — от собственного генератора с заданным зерном.

use ls_core::classifier::Classifier;
use ls_core::langdetect::{detect_with, Detection, Options, Outcome};

/// Генератор случайных чисел (SplitMix64): одинаковое зерно — одинаковый ряд.
#[derive(Debug, Clone)]
pub struct Rng(pub u64);

impl Rng {
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Число от 0 до `n` (не включая `n`).
    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n.max(1) as u64) as usize
    }

    /// Событие с вероятностью `p`.
    pub fn chance(&mut self, p: f64) -> bool {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64 <= p
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

/// Сообщения из `<папка>/<язык>.txt`: пустые строки и строки с `#` пропускаются.
pub fn load(dir: &str, lang: &str) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(format!("{dir}/{lang}.txt")) else {
        return Vec::new();
    };
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect()
}

/// Буквы в строке. Счёт свой, не детектора: окно собирается независимо от него. Не считаются
/// только куски со знаками ссылок, почты, путей и с цифрами: буквы адреса — не текст.
pub fn letters(s: &str) -> u32 {
    s.split_whitespace()
        .filter(|t| !t.chars().any(|c| c.is_numeric() || "/\\@#_".contains(c)))
        .map(|t| t.chars().filter(|c| c.is_alphabetic()).count() as u32)
        .sum()
}

/// Окна: от каждого сообщения берутся следующие подряд, пока не наберётся `target` букв.
/// В окне строки стоят от ближайшей (последней) к дальним. Окон не больше `max` — равномерно
/// по тексту.
pub fn windows(msgs: &[String], target: u32, max: usize) -> Vec<Vec<&str>> {
    let mut all = Vec::new();
    for start in 0..msgs.len() {
        let (mut n, mut end) = (0u32, start);
        while end < msgs.len() && n < target {
            n += letters(&msgs[end]);
            end += 1;
        }
        if n < target {
            break;
        }
        let mut w: Vec<&str> = msgs[start..end].iter().map(String::as_str).collect();
        w.reverse();
        all.push(w);
    }
    let step = all.len().div_ceil(max.max(1)).max(1);
    all.into_iter().step_by(step).collect()
}

/// Счёт по окнам одного языка.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tally {
    pub total: u32,
    pub right: u32,
    pub wrong: u32,
    pub few: u32,
    pub mixed: u32,
    pub foreign: u32,
    /// `known_pct` каждого окна, где детектор его посчитал (язык назван либо отклонён строгой
    /// проверкой).
    pub known: Vec<u8>,
    /// Первые окна с неверным ответом: «ответ: текст окна».
    pub samples: Vec<String>,
}

impl Tally {
    pub fn add(&mut self, d: &Detection, expect: &str) {
        self.total += 1;
        match (&d.lang, d.outcome) {
            (Some(l), _) => {
                if l == expect {
                    self.right += 1;
                } else {
                    self.wrong += 1;
                }
                self.known.push(d.known_pct);
            }
            (None, Outcome::FewLetters) => self.few += 1,
            (None, Outcome::Foreign) => {
                self.foreign += 1;
                self.known.push(d.known_pct);
            }
            (None, _) => self.mixed += 1,
        }
    }

    fn pct(&self, n: u32) -> f64 {
        if self.total == 0 {
            0.0
        } else {
            100.0 * f64::from(n) / f64::from(self.total)
        }
    }

    /// Язык назван (верно или нет), % окон.
    pub fn answered(&self) -> f64 {
        self.pct(self.right + self.wrong)
    }

    /// Язык назван верно, % окон.
    pub fn right_pct(&self) -> f64 {
        self.pct(self.right)
    }

    /// Язык назван неверно, % окон.
    pub fn wrong_pct(&self) -> f64 {
        self.pct(self.wrong)
    }

    /// Доля известных слов, ниже которой лежит `q` (от 0 до 1) окон: 0.5 — медиана.
    pub fn known_at(&self, q: f64) -> u8 {
        let mut v = self.known.clone();
        v.sort_unstable();
        match v.len() {
            0 => 0,
            n => v[((n - 1) as f64 * q).round() as usize],
        }
    }
}

fn lang_list(langs: &[&str]) -> Vec<String> {
    langs.iter().map(|s| s.to_string()).collect()
}

/// Окна одного языка: сообщения `msgs` на языке `lang`, языки пользователя `langs`.
/// `change` — что сделать со строкой перед детектором (например, испортить как распознаватель).
#[allow(clippy::too_many_arguments)]
pub fn single(
    c: &Classifier,
    msgs: &[String],
    lang: &str,
    langs: &[&str],
    target: u32,
    options: &Options,
    max: usize,
    mut change: impl FnMut(&str) -> String,
) -> Tally {
    let langs = lang_list(langs);
    let mut t = Tally::default();
    for w in windows(msgs, target, max) {
        let lines: Vec<String> = w.iter().map(|l| change(l)).collect();
        let d = detect_with(lines.iter().map(String::as_str), &langs, c, options);
        t.add(&d, lang);
        if let Some(l) = d
            .lang
            .as_deref()
            .filter(|l| *l != lang && t.samples.len() < 5)
        {
            t.samples.push(format!("{l}: {}", lines.join(" ⏎ ")));
        }
    }
    t
}

/// Счёт по окнам из двух языков.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MixTally {
    pub total: u32,
    /// Назван язык ближней части.
    pub near: u32,
    /// Назван язык дальней части.
    pub far: u32,
    /// Назван третий язык.
    pub other: u32,
    /// Первые окна, где назван дальний или третий язык: «ответ: текст окна».
    pub samples: Vec<String>,
}

impl MixTally {
    fn pct(&self, n: u32) -> f64 {
        if self.total == 0 {
            0.0
        } else {
            100.0 * f64::from(n) / f64::from(self.total)
        }
    }
    pub fn near_pct(&self) -> f64 {
        self.pct(self.near)
    }
    pub fn far_pct(&self) -> f64 {
        self.pct(self.far)
    }
    pub fn other_pct(&self) -> f64 {
        self.pct(self.other)
    }
    pub fn none_pct(&self) -> f64 {
        self.pct(self.total - self.near - self.far - self.other)
    }
}

/// Окна из двух языков: ближняя часть — `near_letters` букв языка `near`, за ней дальняя —
/// `far_letters` букв языка `far`.
#[allow(clippy::too_many_arguments)]
pub fn mixed(
    c: &Classifier,
    near: (&str, &[String]),
    far: (&str, &[String]),
    langs: &[&str],
    near_letters: u32,
    far_letters: u32,
    options: &Options,
    max: usize,
) -> MixTally {
    let langs = lang_list(langs);
    let near_w = windows(near.1, near_letters, max);
    let far_w = windows(far.1, far_letters, usize::MAX);
    let mut t = MixTally::default();
    if far_w.is_empty() {
        return t;
    }
    for (i, n) in near_w.iter().enumerate() {
        // Дальняя часть берётся с шагом, взаимно простым с числом окон: пары не повторяются.
        let f = &far_w[(i * 7 + 3) % far_w.len()];
        let d = detect_with(n.iter().chain(f.iter()).copied(), &langs, c, options);
        t.total += 1;
        match d.lang.as_deref() {
            Some(l) if l == near.0 => t.near += 1,
            Some(l) if l == far.0 => t.far += 1,
            Some(_) => t.other += 1,
            None => {}
        }
        if let Some(l) = d
            .lang
            .as_deref()
            .filter(|l| *l != near.0 && t.samples.len() < 3)
        {
            t.samples
                .push(format!("{l}: {} ⏎⏎ {}", n.join(" ⏎ "), f.join(" ⏎ ")));
        }
    }
    t
}

/// Переписка двух людей на разных языках: сообщения идут через одно, ближайшее — на языке
/// `near`. В окне не меньше `target` букв. В счёте `near` — назван язык ближайшего сообщения,
/// `far` — язык собеседника.
pub fn interleaved(
    c: &Classifier,
    near: (&str, &[String]),
    far: (&str, &[String]),
    langs: &[&str],
    target: u32,
    options: &Options,
    max: usize,
) -> MixTally {
    let langs = lang_list(langs);
    let mut t = MixTally::default();
    let count = near.1.len().min(far.1.len());
    let step = count.div_ceil(max.max(1)).max(1);
    for start in (0..count).step_by(step) {
        let (mut lines, mut n, mut i) = (Vec::new(), 0u32, start);
        while n < target && i < count {
            for m in [&near.1[i], &far.1[i]] {
                n += letters(m);
                lines.push(m.as_str());
            }
            i += 1;
        }
        if n < target {
            break;
        }
        let d = detect_with(lines.iter().copied(), &langs, c, options);
        t.total += 1;
        match d.lang.as_deref() {
            Some(l) if l == near.0 => t.near += 1,
            Some(l) if l == far.0 => t.far += 1,
            Some(_) => t.other += 1,
            None => {}
        }
        if let Some(l) = d.lang.as_deref().filter(|_| t.samples.len() < 3) {
            t.samples.push(format!("{l}: {}", lines.join(" ⏎ ")));
        }
    }
    t
}

/// Похожие по начертанию кириллические буквы: чем распознаватель заменяет букву при ошибке.
const LOOKALIKE: &[(char, &[char])] = &[
    ('и', &['н', 'й', 'п']),
    ('н', &['и', 'п']),
    ('п', &['л', 'н']),
    ('л', &['п']),
    ('о', &['с', 'а']),
    ('с', &['о', 'е']),
    ('е', &['с', 'о']),
    ('ш', &['щ', 'и']),
    ('щ', &['ш']),
    ('ь', &['ъ', 'б']),
    ('г', &['т', 'п']),
    ('т', &['г']),
    ('й', &['и']),
    ('в', &['б', 'з']),
    ('б', &['в', 'о']),
    ('ц', &['щ', 'и']),
    ('ч', &['у']),
    ('у', &['ч']),
    ('д', &['л']),
    ('з', &['э', 'в']),
    ('я', &['л']),
    ('к', &['х']),
    ('ы', &['м']),
];

/// Чем распознаватель без украинского языка заменяет украинские буквы.
const UK_LETTER: &[(char, &[&str])] = &[
    ('і', &["i", "1", "l", "ї", "и", "!"]),
    ('ї', &["і", "i", "й", "Г"]),
    ('є', &["е", "с", "e", "э"]),
    ('ґ', &["г", "r"]),
];

/// Текст, как его прочёл бы с экрана распознаватель с кириллицей, но без украинского языка
/// (ADR-011: украинский читается русским распознавателем, верных слов 63–71 %). Доля `share`
/// слов портится: украинская буква заменяется похожим знаком, буква заменяется похожей,
/// выпадает, слово рвётся пробелом или склеивается со следующим. В словах с украинскими
/// буквами чаще всего страдают именно они.
pub fn degrade(line: &str, rng: &mut Rng, share: f64) -> String {
    let mut out = String::with_capacity(line.len() + 8);
    let mut glue = false;
    for word in line.split_whitespace() {
        if !out.is_empty() && !glue {
            out.push(' ');
        }
        glue = false;
        let cs: Vec<char> = word.chars().collect();
        let cyr = cs.iter().any(|c| ('\u{0400}'..='\u{04FF}').contains(c));
        if !cyr || !rng.chance(share) {
            out.push_str(word);
            continue;
        }
        let uk: Vec<usize> = (0..cs.len())
            .filter(|i| {
                UK_LETTER
                    .iter()
                    .any(|(c, _)| cs[*i].to_lowercase().next() == Some(*c))
            })
            .collect();
        let mode = rng.below(10);
        if !uk.is_empty() && mode < 7 {
            let at = *rng.pick(&uk);
            let low = cs[at].to_lowercase().next().unwrap_or(cs[at]);
            let subs = UK_LETTER.iter().find(|(c, _)| *c == low).map(|(_, s)| *s);
            for (i, c) in cs.iter().enumerate() {
                match subs {
                    Some(s) if i == at => out.push_str(rng.pick(s)),
                    _ => out.push(*c),
                }
            }
            continue;
        }
        let at = rng.below(cs.len());
        match mode % 4 {
            // Буква заменена похожей.
            0 | 1 => {
                for (i, c) in cs.iter().enumerate() {
                    let low = c.to_lowercase().next().unwrap_or(*c);
                    match LOOKALIKE.iter().find(|(l, _)| *l == low) {
                        Some((_, subs)) if i == at => out.push(*rng.pick(subs)),
                        _ => out.push(*c),
                    }
                }
            }
            // Буква выпала.
            2 => out.extend(
                cs.iter()
                    .enumerate()
                    .filter(|(i, _)| *i != at || cs.len() == 1)
                    .map(|(_, c)| *c),
            ),
            // Слово разорвано пробелом или склеено со следующим.
            _ => {
                if cs.len() >= 4 && rng.chance(0.5) {
                    let cut = 1 + rng.below(cs.len() - 1);
                    out.extend(&cs[..cut]);
                    out.push(' ');
                    out.extend(&cs[cut..]);
                } else {
                    out.push_str(word);
                    glue = true;
                }
            }
        }
    }
    out
}

/// Латинские знаки, которыми распознаватель без кириллицы передаёт кириллические буквы.
const LATIN_JUNK: &[(char, &[&str])] = &[
    ('а', &["a"]),
    ('б', &["6", "b", "G"]),
    ('в', &["B", "b"]),
    ('г', &["r", "f"]),
    ('д', &["A", "n", "g"]),
    ('е', &["e"]),
    ('ё', &["e"]),
    ('ж', &["x", "K", "m"]),
    ('з', &["3", "s"]),
    ('и', &["u", "n"]),
    ('й', &["u", "n"]),
    ('к', &["k", "K"]),
    ('л', &["n", "J"]),
    ('м', &["M", "m"]),
    ('н', &["H", "h"]),
    ('о', &["o"]),
    ('п', &["n"]),
    ('р', &["p"]),
    ('с', &["c"]),
    ('т', &["T", "m", "t"]),
    ('у', &["y"]),
    ('ф', &["cp", "o"]),
    ('х', &["x"]),
    ('ц', &["u", "L"]),
    ('ч', &["4", "y"]),
    ('ш', &["w", "LU"]),
    ('щ', &["w", "LL"]),
    ('ъ', &["b"]),
    ('ы', &["bl", "bi"]),
    ('ь', &["b"]),
    ('э', &["3", "e"]),
    ('ю', &["10", "o"]),
    ('я', &["R", "a"]),
    ('і', &["i"]),
    ('ї', &["i"]),
    ('є', &["e", "c"]),
    ('ґ', &["r"]),
];

/// Текст, как его прочёл бы распознаватель без кириллицы (ADR-011: английский распознаватель
/// кириллицу не читает, верных слов 0 %): каждая кириллическая буква заменена латинским
/// знаком, похожим по начертанию.
pub fn junk_latin(line: &str, rng: &mut Rng) -> String {
    let mut out = String::with_capacity(line.len());
    for c in line.chars() {
        let low = c.to_lowercase().next().unwrap_or(c);
        match LATIN_JUNK.iter().find(|(l, _)| *l == low) {
            Some((_, subs)) => out.push_str(rng.pick(subs)),
            None => out.push(c),
        }
    }
    out
}

/// Русские слова, которых нет в украинском языке, хотя украинский словарь их содержит почти
/// с той же частотой (он собран из субтитров, где много русской речи): по частотам их не
/// отличить от общих слов, поэтому список составлен вручную по первым четырём сотням слов
/// русского словаря. Слова, которые в украинском тоже есть («да», «от», «уже», «том», «потом»,
/// «город»), сюда не входят. Буквы-слова «и», «с», «к» и украинские «з», «й» словарь не знает
/// вовсе (в нём слова от двух букв).
const MANUAL: &[(&str, &[&str])] = &[
    (
        "ru",
        &[
            "и",
            "с",
            "к",
            "что",
            "как",
            "он",
            "его",
            "из",
            "но",
            "мне",
            "нет",
            "меня",
            "она",
            "тебя",
            "если",
            "они",
            "когда",
            "или",
            "только",
            "есть",
            "после",
            "время",
            "их",
            "здесь",
            "может",
            "хорошо",
            "где",
            "со",
            "вот",
            "будет",
            "очень",
            "кто",
            "чем",
            "почему",
            "могу",
            "еще",
            "ему",
            "сейчас",
            "лет",
            "нужно",
            "ничего",
            "больше",
            "мой",
            "человек",
            "потому",
            "теперь",
            "знаешь",
            "даже",
            "более",
            "него",
            "ли",
            "тогда",
            "ни",
            "должен",
            "всего",
            "сказал",
            "можно",
            "тоже",
            "им",
            "никогда",
            "вместе",
            "всех",
            "место",
            "чего",
            "конечно",
            "несколько",
            "своей",
            "сегодня",
            "жизни",
            "всегда",
            "сказать",
            "жизнь",
            "дело",
            "лучше",
            "много",
            "сделать",
            "времени",
            "сюда",
            "ней",
            "значит",
            "которая",
            "часть",
            "около",
            "лишь",
            "хотел",
            "такой",
            "получил",
            "делать",
            "отец",
            "своего",
            "находится",
            "второй",
            "твой",
            "должна",
            "слишком",
            "такое",
            "человека",
            "ведь",
            "немного",
            "мог",
            "именно",
            "снова",
            "хотя",
            "кроме",
            "зачем",
            "имеет",
            "имя",
            "куда",
            "могут",
            "работу",
            "другие",
            "никто",
            "смерти",
            "всем",
            "кажется",
            "почти",
            "мои",
            "сколько",
            "тех",
            "деньги",
            "две",
            "хочет",
            "домой",
            "видел",
            "стоит",
            "другой",
            "детей",
            "например",
            "говорил",
            "такие",
            "говорит",
            "парень",
            "месте",
            "фильм",
            "будем",
            "самом",
            "должно",
            "большой",
            "начал",
            "совсем",
            "будут",
            "дней",
            "знал",
            "случае",
            "вчера",
            "наверное",
            "вообще",
            "кстати",
            "нужен",
            "нужна",
            "будешь",
            "хочешь",
            "вопрос",
            "ответ",
            "работа",
            "себя",
            "понял",
        ],
    ),
    ("uk", &["з", "й"]),
];

/// Сколько слов брать в список из словаря и во сколько раз слово должно быть чаще в своём
/// словаре, чем в чужом.
pub const OWN_TOP: usize = 400;
pub const OWN_RATIO: f64 = 300.0;

/// Буквы, общие для русского и украинского алфавитов.
fn common_letter(c: char) -> bool {
    matches!(c, 'а'..='я') && !matches!(c, 'ы' | 'э' | 'ъ')
}

/// Список `ls_core::langdetect::own_words` для пары «русский — украинский», собранный заново
/// из встроенных словарей: слова от трёх букв из общих букв, которые есть в обоих словарях,
/// но в словаре `lang` встречаются чаще не меньше чем в `ratio` раз, — первые `top` по частоте;
/// к ним добавлен список `MANUAL`. Отсортирован.
pub fn own_word_list(lang: &str, top: usize, ratio: f64) -> Vec<String> {
    let other = match lang {
        "ru" => "uk",
        "uk" => "ru",
        _ => return Vec::new(),
    };
    let (mine, theirs) = (ls_langdata::rows(lang), ls_langdata::rows(other));
    let total = |rows: &[(String, u64)]| rows.iter().map(|r| r.1 as f64).sum::<f64>();
    let (mine_total, theirs_total) = (total(mine), total(theirs));
    let theirs: std::collections::HashMap<&str, u64> =
        theirs.iter().map(|(w, n)| (w.as_str(), *n)).collect();
    let mut list: Vec<String> = mine
        .iter()
        .filter(|(w, _)| w.chars().count() >= 3 && w.chars().all(common_letter))
        .filter(|(w, n)| {
            theirs
                .get(w.as_str())
                .is_some_and(|m| (*n as f64 / mine_total) >= ratio * (*m as f64 / theirs_total))
        })
        .take(top)
        .map(|(w, _)| w.clone())
        .collect();
    if let Some((_, manual)) = MANUAL.iter().find(|(l, _)| *l == lang) {
        list.extend(manual.iter().map(|w| w.to_string()));
    }
    list.sort();
    list.dedup();
    list
}
