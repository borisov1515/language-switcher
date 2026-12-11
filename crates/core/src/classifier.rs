//! Классификатор слова (ADR-007): словарь + частота, символьные n-граммы, правила.
//! Принцип «лучше пропустить, чем испортить»: любое сомнение — `Keep`.

use crate::diag::Reason;
use crate::exceptions;
use crate::ngram::NgramModel;
use crate::shortwords;
use crate::slang;
use crate::spelling;
use crate::types::LayoutId;
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};

/// Данные одного языка: словарь «слово → счёт» в виде FST (ADR-007) и n-граммная модель.
#[derive(Clone)]
pub struct LangModel {
    words: fst::Map<Cow<'static, [u8]>>,
    total: f64,
    ngram: NgramModel,
    /// Сумма счётов по началам слов (от 3 до 8 букв), под которыми в словаре не меньше
    /// `HEAVY_START` слов. Обход словаря для такого начала долгий, а спрашивают о началах после
    /// каждой нажатой клавиши (ADR-038).
    heavy: HashMap<Box<[u8]>, u64>,
}

const HEAVY_START: u32 = 32;
const HEAVY_CHARS: std::ops::RangeInclusive<usize> = 3..=8;

/// Один проход по словарю: общий счёт и таблица начал с большим числом слов.
fn survey(words: &fst::Map<Cow<'static, [u8]>>) -> (u64, HashMap<Box<[u8]>, u64>) {
    use fst::Streamer;
    let mut total = 0u64;
    let mut heavy = HashMap::new();
    // Для каждой длины начала: текущее начало, сумма счётов и число слов под ним.
    let mut open: Vec<(Vec<u8>, u64, u32)> = HEAVY_CHARS.map(|_| (Vec::new(), 0, 0)).collect();
    let mut close = |slot: &mut (Vec<u8>, u64, u32)| {
        if slot.2 >= HEAVY_START {
            heavy.insert(slot.0.as_slice().into(), slot.1);
        }
        slot.2 = 0;
    };
    let mut stream = words.stream();
    while let Some((key, count)) = stream.next() {
        total += count;
        // Байтовые границы первых букв слова (ключи словаря — UTF-8).
        let mut ends = key
            .iter()
            .enumerate()
            .filter(|(_, b)| (**b & 0xC0) != 0x80)
            .map(|(i, _)| i)
            .skip(1)
            .chain([key.len()]);
        let mut end = ends.nth(*HEAVY_CHARS.start() - 1);
        for slot in &mut open {
            match end {
                Some(e) if slot.2 > 0 && slot.0 == key[..e] => {
                    slot.1 += count;
                    slot.2 += 1;
                }
                Some(e) => {
                    close(slot);
                    *slot = (key[..e].to_vec(), count, 1);
                }
                None => close(slot),
            }
            end = ends.next();
        }
    }
    for slot in &mut open {
        close(slot);
    }
    (total, heavy)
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
        let map = fst::Map::from_iter(merged.iter().map(|(w, c)| (w.as_bytes(), *c)))
            .expect("ключи отсортированы и уникальны");
        let words = map.map_data(Cow::Owned).expect("тот же FST");
        let (total, heavy) = survey(&words);
        LangModel {
            words,
            total: (total as f64).max(1.0),
            ngram,
            heavy,
        }
    }

    /// Из готовых двоичных данных: FST словаря «слово → счёт» и n-граммная модель.
    pub fn from_parts(fst_bytes: &'static [u8], ngram_bytes: &[u8]) -> Option<Self> {
        let words = fst::Map::new(Cow::Borrowed(fst_bytes)).ok()?;
        let (total, heavy) = survey(&words);
        Some(LangModel {
            words,
            total: (total as f64).max(1.0),
            ngram: NgramModel::from_bytes(ngram_bytes)?,
            heavy,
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
        // Хвост `'t` бывает только после `n` (`don't`, `isn't`). На клавише апострофа в
        // кириллице стоят «э» и «є», и без этого опечатка «даэе» читалась как `lf't` (ADR-044).
        if TAILS.contains(&tail) && head.is_ascii() && (tail != "t" || head.ends_with('n')) {
            return self.freq(head);
        }
        None
    }

    pub fn score(&self, word: &str) -> f64 {
        self.ngram.score(word)
    }

    /// Есть ли в словаре хоть одно слово с таким началом (строчными буквами).
    pub fn has_prefix(&self, prefix: &str) -> bool {
        use fst::{IntoStreamer, Streamer};
        let p = prefix.replace('ё', "е");
        let mut stream = self.words.range().ge(p.as_bytes()).into_stream();
        stream
            .next()
            .is_some_and(|(k, _)| k.starts_with(p.as_bytes()))
    }

    /// Доля словаря (по частоте) у слов с таким началом. Счёт прекращается, как только доля
    /// достигла `enough`: точное значение выше порога не нужно.
    pub fn prefix_mass(&self, prefix: &str, enough: f64) -> f64 {
        use fst::{IntoStreamer, Streamer};
        let p = prefix.replace('ё', "е");
        if let Some(sum) = self.heavy.get(p.as_bytes()) {
            return *sum as f64 / self.total;
        }
        let mut stream = self.words.range().ge(p.as_bytes()).into_stream();
        let mut sum = 0u64;
        let need = enough * self.total;
        while let Some((k, c)) = stream.next() {
            if !k.starts_with(p.as_bytes()) {
                break;
            }
            sum += c;
            if sum as f64 >= need && sum > 0 {
                break;
            }
        }
        sum as f64 / self.total
    }

    /// Частота самого частого слова словаря на расстоянии одной опечатки от `word` (строчными
    /// буквами): пропущена буква, набрана лишняя, одна буква заменена другой или две соседние
    /// переставлены. Само слово соседом себе не считается. Словарь обходится по дереву, поэтому
    /// перебираются только те замены и вставки, с которых в нём что-то начинается.
    pub fn nearest(&self, word: &str) -> Option<f64> {
        use fst::raw::CompiledAddr;
        type State = (CompiledAddr, u64);
        let fst = self.words.as_fst();
        let chars: Vec<char> = word.chars().collect();
        let step = |(mut addr, mut out): State, c: char| -> Option<State> {
            let mut buf = [0u8; 4];
            for b in c.encode_utf8(&mut buf).bytes() {
                let node = fst.node(addr);
                let t = node.transition(node.find_input(b)?);
                addr = t.addr;
                out += t.out.value();
            }
            Some((addr, out))
        };
        // Счёт слова, которое получится, если дальше идти ровно по `rest`.
        let finish = |mut st: State, rest: &[char]| -> Option<u64> {
            for &c in rest {
                st = step(st, c)?;
            }
            let node = fst.node(st.0);
            node.is_final().then(|| st.1 + node.final_output().value())
        };
        // Все буквы, которыми в словаре можно продолжить из состояния (ключи — UTF-8).
        let letters = |from: State| -> Vec<(char, State)> {
            let mut out = Vec::new();
            let mut stack: Vec<(State, [u8; 4], usize)> = vec![(from, [0; 4], 0)];
            while let Some((st, bytes, n)) = stack.pop() {
                for t in fst.node(st.0).transitions() {
                    let mut bytes = bytes;
                    bytes[n] = t.inp;
                    let next = (t.addr, st.1 + t.out.value());
                    let width = match bytes[0] {
                        0x00..=0x7F => 1,
                        0xC0..=0xDF => 2,
                        0xE0..=0xEF => 3,
                        _ => 4,
                    };
                    if n + 1 < width {
                        stack.push((next, bytes, n + 1));
                    } else if let Some(c) = std::str::from_utf8(&bytes[..width])
                        .ok()
                        .and_then(|s| s.chars().next())
                    {
                        out.push((c, next));
                    }
                }
            }
            out
        };
        let mut best: Option<u64> = None;
        let mut take = |count: Option<u64>| best = best.max(count);
        let mut at = Some((fst.root().addr(), 0u64));
        for i in 0..=chars.len() {
            let Some(st) = at else { break };
            if i < chars.len() {
                // Лишняя буква: без неё.
                take(finish(st, &chars[i + 1..]));
                // Две соседние переставлены.
                if i + 1 < chars.len() && chars[i] != chars[i + 1] {
                    let swapped = step(st, chars[i + 1]).and_then(|s| step(s, chars[i]));
                    take(swapped.and_then(|s| finish(s, &chars[i + 2..])));
                }
            }
            for (c, next) in letters(st) {
                // Пропущена буква `c`.
                take(finish(next, &chars[i..]));
                // На месте буквы набрана другая.
                if i < chars.len() && c != chars[i] {
                    take(finish(next, &chars[i + 1..]));
                }
            }
            at = chars.get(i).and_then(|c| step(st, *c));
        }
        best.map(|count| count as f64 / self.total)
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
    /// Слово из трёх букв исправляется вместе со следующим словом (ADR-034), только если оно не
    /// реже этого. Для слов из одной-двух букв решает список коротких слов.
    pub retro_min_freq: f64,
    /// Текущая кириллическая строка есть в словаре, но реже этого, а латинский кандидат —
    /// сокращение из списка `shortwords::PROTECTED` (`pdf`, `api`): в хвосте словарей много
    /// мусора («зва»), и такой строке достаточно уступать кандидату в `ratio_cur_is_rare` раз.
    /// Для остальных кандидатов правило обычное (`ratio_cur_is_word`): иначе портились редкие
    /// настоящие слова («шит» → `ibn`, «зги» → `pub`).
    pub rare_cur_freq: f64,
    pub ratio_cur_is_rare: f64,
    /// Сокращение из списка защищённых исправляется вместе со следующим словом, только если на
    /// его клавишах слово не реже этого (`vs` → «мы»).
    pub retro_protected_min_freq: f64,
    /// Исправление по началу слова (ADR-038). Проверка начинается с такого числа клавиш.
    pub early_min_keys: usize,
    /// Путь «словарь»: клавиш не меньше этого, в текущей раскладке слов с таким началом нет,
    /// в другой их доля (по частоте) не ниже `early_dict_cand_mass`, а перевес правдоподобия
    /// по сочетаниям букв не ниже `early_dict_llr`.
    pub early_dict_keys: usize,
    pub early_dict_cand_mass: f64,
    pub early_dict_llr: f64,
    /// Путь «невозможное сочетание»: в начале есть сочетание букв, которого в текущем языке нет
    /// ни в одном слове, в другой раскладке все сочетания не реже `early_tri_cand_weight`, доля
    /// слов с таким началом не ниже `early_tri_cand_mass`, перевес не ниже `early_tri_llr`.
    pub early_tri_cand_weight: f64,
    pub early_tri_cand_mass: f64,
    pub early_tri_llr: f64,
    /// Путь «перевес»: перевес не ниже `early_llr` при доле слов с таким началом в другой
    /// раскладке не ниже `early_llr_cand_mass` (в словаре текущего языка есть мусорная строка).
    pub early_llr: f64,
    pub early_llr_cand_mass: f64,
    /// Язык слова среди раскладок одной письменности (ADR-040): слово считается словом языка,
    /// если его частота там не ниже `evident_min_freq` и в `evident_ratio` раз выше, чем
    /// в соседнем языке. Общие слова («не», «так») языком окна не считаются.
    pub evident_min_freq: f64,
    pub evident_ratio: f64,
    /// Слово есть и в текущем языке, и в соседнем («была» и «біла»), а последние слова окна
    /// написаны на соседнем: исправляем, если слово соседнего языка не реже текущего больше чем
    /// в столько раз (доля от частоты текущего слова).
    pub context_ratio: f64,
    /// Столько последних слов окна с ясным языком должны быть на одном языке, чтобы он решал
    /// такой спор.
    pub context_words: usize,
    /// Последние слова окна написаны на языке текущей раскладки: слово, которого нет в её
    /// словаре, исправляется в соседний язык той же письменности, только если там оно не реже
    /// этого.
    pub steady_min_freq: f64,
    /// Слово соседнего языка с теми же буквами считается «словом в поле», только если его
    /// частота там не ниже этой: редкие строки словаря («игп», «зва») — мусор, и из-за них
    /// латинское слово, набранное кириллицей, оставалось бы неисправленным.
    pub twin_min_freq: f64,
    /// Слово с опечаткой (ADR-044). Строки в поле нет в словаре, но в одной опечатке от неё есть
    /// слово языка раскладки («куср» и «курс»). Правило действует для строк не короче
    /// `typo_min_len` букв: у коротких строк соседей слишком много («зва» и «два»).
    pub typo_min_len: usize,
    /// Словарный кандидат другой письменности принимается, только если его частота не меньше
    /// частоты соседнего слова, умноженной на это число. «куср» остаётся («курс» в 700 раз чаще,
    /// чем `rech`), а `bltt` становится «идее» (`butt` чаще всего вдвое).
    pub typo_ratio: f64,
    /// То же для кандидата той же письменности (русская и украинская раскладки). Слова этих
    /// языков часто отличаются одной буквой («дыло» рядом с «дело» и «было», а набрано «діло»),
    /// поэтому сосед перевешивает, только когда он чаще кандидата в тысячи раз («быол» рядом с
    /// «было» не становится «біол»).
    pub typo_ratio_sibling: f64,
    /// Кандидат, которого нет в словаре (исправление по сочетаниям букв), не принимается, если
    /// соседнее слово не реже этой частоты.
    pub typo_ngram_min_freq: f64,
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
            ratio_short: 100.0,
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
            retro_min_freq: 1e-5,
            rare_cur_freq: 1e-6,
            ratio_cur_is_rare: 20.0,
            retro_protected_min_freq: 5e-4,
            early_min_keys: 3,
            early_dict_keys: 4,
            early_dict_cand_mass: 1e-4,
            early_dict_llr: 6.0,
            early_tri_cand_weight: 500.0,
            early_tri_cand_mass: 1e-3,
            early_tri_llr: 12.0,
            early_llr: 18.0,
            early_llr_cand_mass: 1e-5,
            evident_min_freq: 1e-6,
            evident_ratio: 30.0,
            context_ratio: 0.1,
            context_words: 2,
            steady_min_freq: 0.0,
            twin_min_freq: 1e-6,
            typo_min_len: 4,
            typo_ratio: 0.01,
            typo_ratio_sibling: 0.001,
            typo_ngram_min_freq: 1e-6,
        }
    }
}

/// Частота, которую получает слово из списка коротких слов, если в словаре его нет.
const SHORT_WORD_FLOOR: f64 = 1e-5;
/// Частота слов переписки («ок», «ща»): в субтитрах и книгах их почти нет, в чатах — много.
const CHAT_WORD_FLOOR: f64 = 1e-2;
/// Частота слова из списка слов переписки (`slang`), если словарь даёт меньше или не знает его.
const SLANG_FLOOR: f64 = 1e-4;

/// Что известно об окне к моменту решения (ADR-024, ADR-034).
#[derive(Debug, Clone, Copy, Default)]
pub struct WindowCtx<'a> {
    /// Последние слова окна набраны на языке текущей раскладки.
    pub steady: bool,
    /// Язык, на котором написано большинство последних слов окна (и больше, чем на языке
    /// текущей раскладки).
    pub leaning: Option<&'a str>,
    /// Перед словом стоит число («200 гр», «5 шт»): короткая строка после числа — обычно единица
    /// измерения, и сама по себе она не исправляется (только вместе со следующим словом).
    pub after_number: bool,
    /// Язык, на котором написаны два последних слова окна с ясным языком (ADR-040). Нужен для
    /// пары языков одной письменности: по одному слову «біла» и «была» не различить.
    pub recent: Option<&'a str>,
    /// Предыдущим словом было римское число, исправленное из кириллицы; до него раскладка была
    /// этого языка. Следующее слово почти наверняка продолжает текст на нём («XIX века»).
    pub expect: Option<&'a str>,
}

/// Сокращение из списка защищённых (`vs`, `db`) в обычном написании. Написание с одной
/// заглавной (`Vs`) сокращением не считается: так пишут начало фразы.
fn protected(word: &str) -> bool {
    shortwords::PROTECTED.contains(&word.to_lowercase().as_str())
        && !shortwords::is_title_case(word)
}

/// То же для «слабых» сокращений (`dj`, `gj`, «шт»): одно такое слово не трогаем.
fn weak(word: &str) -> bool {
    shortwords::WEAK.contains(&word.to_lowercase().as_str()) && !shortwords::is_title_case(word)
}

/// Частота слова (строчными буквами) в языке. Для строк из одной-двух букв решает список
/// коротких слов, а не словарь (ADR-034); с `by_dictionary` годится и словарь — это нужно для
/// сокращений заглавными («РФ» есть в словаре и не должно стать `HA`).
fn known(lang: Option<&str>, model: &LangModel, word: &str, by_dictionary: bool) -> Option<f64> {
    let Some(l) = lang.filter(|l| word.chars().count() <= 2 && shortwords::has_lists(l)) else {
        let freq = model.lookup(word);
        if lang.is_some_and(|l| slang::is_slang(l, word)) {
            return Some(freq.unwrap_or(0.0).max(SLANG_FLOOR));
        }
        return freq;
    };
    if shortwords::is_short_word(l, word) {
        let floor = if shortwords::CHAT.contains(&word) {
            CHAT_WORD_FLOOR
        } else {
            SHORT_WORD_FLOOR
        };
        return Some(model.lookup(word).unwrap_or(0.0).max(floor));
    }
    by_dictionary.then(|| model.lookup(word)).flatten()
}

/// То же для строки, которая сейчас стоит в поле. Отличие одно: латинская строка из двух букв,
/// которой нет в списке коротких слов, но которая есть в словаре (`ne`, `lt`, `dj`), считается
/// словом с её словарной частотой. Латинскими парами букв обозначают что угодно (штаты, единицы,
/// инициалы), и словарь это отражает; у кириллических пар такого нет — там в словаре мусор
/// («рш»), а настоящие сокращения перечислены в `shortwords::PROTECTED`.
fn cur_known(
    lang: Option<&str>,
    model: &LangModel,
    word: &str,
    by_dictionary: bool,
) -> Option<f64> {
    known(lang, model, word, by_dictionary).or_else(|| {
        (word.chars().count() == 2 && is_latin(word))
            .then(|| model.lookup(word))
            .flatten()
    })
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

#[derive(Debug, Clone)]
pub struct Classifier {
    models: HashMap<String, LangModel>,
    pub thresholds: Thresholds,
    /// Если клавиши дают слово в двух языках одной письменности (RU и UA), а включена третья
    /// раскладка, исправлять и выбирать первую по порядку предпочтения: язык последних слов
    /// в этом окне, затем приоритет из настроек (ADR-024).
    /// `false` — такие слова не трогать (FR-07 в строгом виде).
    pub prefer_recent: bool,
    /// Что из ADR-040 включено. Выключатели нужны замерам: каждое правило меряется отдельно.
    pub features: Features,
}

/// Правила ADR-040 по отдельности.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Features {
    /// Язык соседних слов решает спор «слово есть и в русском, и в украинском».
    pub context: bool,
    /// Сочетания букв, невозможные в языке (`spelling`).
    pub spelling: bool,
    /// Римские числа, набранные кириллицей.
    pub roman: bool,
    /// Язык соседних слов решает и для слов, которых нет в словарях.
    pub context_unknown: bool,
    /// Соседние слова считаются только в пределах сообщения (до Enter или Tab).
    pub context_per_message: bool,
    /// Строка в одной опечатке от слова языка раскладки не превращается в редкое слово другой
    /// (ADR-044).
    pub typos: bool,
}

impl Default for Features {
    fn default() -> Self {
        Features {
            context: true,
            spelling: true,
            roman: true,
            context_unknown: true,
            context_per_message: true,
            typos: true,
        }
    }
}

impl Default for Classifier {
    fn default() -> Self {
        Classifier::new(Thresholds::default())
    }
}

/// Письменность букв строки: `Some(true)` — все буквы латинские, `Some(false)` — латинских нет,
/// `None` — букв нет или письменности смешаны.
fn letters_latin(s: &str) -> Option<bool> {
    let mut letters = s.chars().filter(|c| c.is_alphabetic());
    let first = letters.next()?.is_ascii_alphabetic();
    letters
        .all(|c| c.is_ascii_alphabetic() == first)
        .then_some(first)
}

fn is_latin(s: &str) -> bool {
    s.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
}

/// Римское число или несколько через дефис: `XIX`, `XIX-XX`, `IV--V`.
pub fn is_roman_range(s: &str) -> bool {
    s.split('-').any(|p| !p.is_empty())
        && s.split('-')
            .filter(|p| !p.is_empty())
            .all(spelling::is_roman)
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
            features: Features::default(),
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
                .is_some_and(|m| known(Some(lang), m, &core, false).is_some())
    }

    /// Ясно ли по началу слова, что оно набирается не в той раскладке (ADR-038). `cur` — что
    /// сейчас стоит в поле, `cands` — те же клавиши в других раскладках по порядку предпочтения.
    /// Возвращает индекс первого кандидата, для которого правило выполнено.
    pub fn early(&self, cur: &Candidate, cands: &[Candidate]) -> Option<usize> {
        let th = &self.thresholds;
        let norm = |s: &str| s.to_lowercase().replace('ё', "е");
        let cur_text = norm(&cur.text);
        let keys = cur_text.chars().count();
        // Заглавная не на первом месте — имя из кода или сокращение; цифра — не слово. Клавиша,
        // на которой правило сработало бы, должна быть буквой: знак после слова слово не
        // продолжает (`end` и «`», `rf` и `;`). Первая клавиша тоже должна быть буквой: знак
        // перед словом (`<адрес`, `"слово`, `:type`) ставят и в верной раскладке, а дальше он
        // сам «доказывал» бы, что таких слов в языке нет.
        if keys < th.early_min_keys
            || cur.text.chars().skip(1).any(char::is_uppercase)
            || cur_text.chars().any(|c| c.is_ascii_digit())
            || !cur_text.chars().next().is_some_and(char::is_alphabetic)
            || !cur_text.chars().last().is_some_and(char::is_alphabetic)
        {
            return None;
        }
        let cur_model = self.models.get(cur.lang.as_deref()?)?;
        let cur_latin = letters_latin(&cur_text)?;
        // Словарь и «невозможные сочетания» спрашиваются не только у текущей раскладки, но и у
        // остальных включённых раскладок той же письменности (у русской при украинской): начало,
        // которое объясняет любая из них, не доказывает, что нужна латиница. Спор внутри одной
        // письменности решается на разделителе (ADR-024). Перевес по сочетаниям букв в условиях
        // со словарём и с невозможным сочетанием считается против текущей раскладки (соседние
        // там уже спрошены). В третьем условии, где кроме перевеса ничего нет, он считается
        // против лучшей из них: иначе русское слово при украинской раскладке «доказывает»
        // латиницу тем, что оно не украинское («Иудушки» → `Beleirb`, замер 8 декабря).
        let here: Vec<(&LangModel, String)> = std::iter::once((cur_model, cur_text.clone()))
            .chain(cands.iter().filter_map(|c| {
                let text = norm(&c.text);
                (text.chars().count() == keys && letters_latin(&text) == Some(cur_latin))
                    .then(|| Some((self.models.get(c.lang.as_deref()?)?, text)))
                    .flatten()
            }))
            .collect();
        let cur_logp = cur_model.ngram().prefix_logp(&cur_text);
        // Меньше этого перевеса не хватает ни одному из условий: словари тогда не нужны.
        let least = th.early_dict_llr.min(th.early_tri_llr).min(th.early_llr);
        // Словарь и сочетания букв читаются, только если до них дошло дело.
        let known_here = std::cell::OnceCell::new();
        let known_here = || *known_here.get_or_init(|| here.iter().any(|(m, t)| m.has_prefix(t)));
        let impossible_here = std::cell::OnceCell::new();
        let impossible_here = || {
            *impossible_here.get_or_init(|| {
                here.iter()
                    .all(|(m, t)| m.ngram().prefix_min_weight(t) == 0.0)
            })
        };
        let best_here = std::cell::OnceCell::new();
        let best_here = || {
            *best_here.get_or_init(|| {
                here.iter()
                    .map(|(m, t)| m.ngram().prefix_logp(t))
                    .fold(cur_logp, f64::max)
            })
        };
        let hit = cands.iter().position(|cand| {
            let text = norm(&cand.text);
            if text.chars().count() != keys
                || !text.chars().all(char::is_alphabetic)
                || cand.text.chars().skip(1).any(char::is_uppercase)
                || letters_latin(&text) != Some(!cur_latin)
            {
                return false;
            }
            let Some(model) = cand.lang.as_deref().and_then(|l| self.models.get(l)) else {
                return false;
            };
            let cand_logp = model.ngram().prefix_logp(&text);
            let llr = cand_logp - cur_logp;
            if llr < least {
                return false;
            }
            let mass = |need: f64| model.prefix_mass(&text, need) >= need;
            (keys >= th.early_dict_keys
                && llr >= th.early_dict_llr
                && !known_here()
                && mass(th.early_dict_cand_mass))
                || (llr >= th.early_tri_llr
                    && impossible_here()
                    && model.ngram().prefix_min_weight(&text) >= th.early_tri_cand_weight
                    && mass(th.early_tri_cand_mass))
                || (llr >= th.early_llr
                    && cand_logp - best_here() >= th.early_llr
                    && mass(th.early_llr_cand_mass))
        })?;
        // Правило доказывает письменность, а не раскладку: если те же буквы даёт раскладка,
        // стоящая раньше по предпочтению (русская перед украинской), выбирается она. Иначе
        // «нав…» включало украинскую, и на разделителе слово перенабиралось второй раз.
        Some(
            cands[..hit]
                .iter()
                .position(|c| c.text == cands[hit].text)
                .unwrap_or(hit),
        )
    }

    /// Можно ли исправить короткое слово, оставленное перед только что исправленным (ADR-034).
    /// `cur` — как оно стоит в поле, `target` — те же клавиши в раскладке, в которую исправлено
    /// следующее слово. Условия: в поле не слово своего языка и не сокращение, а в новой
    /// раскладке получается настоящее слово не длиннее трёх букв.
    pub fn retro_ok(&self, cur: &Candidate, target: &Candidate) -> bool {
        if exceptions::check_soft(&cur.text).is_some() {
            return false;
        }
        let (Some(cl), Some(tl)) = (cur.lang.as_deref(), target.lang.as_deref()) else {
            return false;
        };
        let (Some(cm), Some(tm)) = (self.models.get(cl), self.models.get(tl)) else {
            return false;
        };
        let (cc, tc) = (core_of(&cur.text), core_of(&target.text));
        let n = tc.chars().count();
        if !(1..=3).contains(&n) || !tc.chars().all(char::is_alphabetic) {
            return false;
        }
        if exceptions::is_camel(cc) || exceptions::is_camel(tc) {
            return false;
        }
        let cn = cc.chars().count();
        // Сокращение заглавными (`NS`, `РФ`) оставляем.
        if cn >= 2 && cc.chars().all(char::is_uppercase) {
            return false;
        }
        let t_low = tc.to_lowercase();
        let c_low = cc.to_lowercase();
        // Соседняя раскладка той же письменности (ADR-040): следующее слово только что показало,
        // что человек пишет на её языке. Слово с теми же буквами цепочку не рвёт, а пара
        // («ті» — «ты») исправляется, если слово нового языка не намного реже.
        if self.features.context && cn > 0 && letters_latin(cc) == letters_latin(tc) {
            if c_low == t_low {
                return true;
            }
            let (ft, fc) = (
                known(Some(tl), tm, &t_low, false),
                known(Some(cl), cm, &c_low, false),
            );
            return match (ft, fc) {
                (Some(f), Some(fu)) => f >= fu * self.thresholds.context_ratio,
                (Some(_), None) => true,
                _ => false,
            };
        }
        let target_is_word = match known(Some(tl), tm, &t_low, false) {
            Some(f) => n <= 2 || f >= self.thresholds.retro_min_freq,
            None => false,
        };
        if !target_is_word {
            return false;
        }
        if cn > 0 && protected(cc) {
            // `vs ghbdtn`: сокращение перед словом в чужой раскладке — это «мы привет».
            return n == 2
                && known(Some(tl), tm, &t_low, false)
                    .is_some_and(|f| f >= self.thresholds.retro_protected_min_freq);
        }
        let cur_is_word = cn > 0 && known(Some(cl), cm, &c_low, false).is_some();
        // `of ghble` — это «ща приду»: английское слово из двух букв прямо перед словом,
        // набранным кириллицей, не пишут, а слова переписки перед ним стоят постоянно.
        let chat_word = is_latin(cc) && shortwords::CHAT.contains(&t_low.as_str());
        !cur_is_word || chat_word
    }

    /// Римское число, набранное кириллицей: «ЧШЧ» — это `XIX`, «ЧМШШШ-ЧШЧ» — `XVIII-XIX`
    /// (ADR-040). Возвращает индекс латинского кандидата. Условия: в текущей строке на месте
    /// числа — заглавные «Ш», «М», «Ч» (клавиши I, V, X) и дефисы, знаков числа не меньше двух,
    /// и это не сокращение «ЧМ». Остальные клавиши слова должны давать в обеих раскладках одно
    /// и то же либо быть буквой в текущей: знак, набранный по-русски («ЧШЧ,»), в латинице стал
    /// бы другим знаком (`XIX?`), такое слово не трогаем.
    fn roman(&self, cur: &Candidate, cands: &[Candidate]) -> Option<usize> {
        /// «Чемпионат мира» встречается в переписке чаще, чем `XV`.
        const NOT_NUMBERS: &[&str] = &["ЧМ"];
        let cur_chars: Vec<char> = cur.text.chars().collect();
        cands.iter().position(|c| {
            let chars: Vec<char> = c.text.chars().collect();
            let (Some(from), Some(to)) = (
                chars.iter().position(|ch| ch.is_alphabetic()),
                chars.iter().rposition(|ch| ch.is_alphabetic()),
            ) else {
                return false;
            };
            if chars.len() != cur_chars.len() {
                return false;
            }
            let number: String = chars[from..=to].iter().collect();
            let span: String = cur_chars[from..=to].iter().collect();
            number.chars().filter(|ch| *ch != '-').count() >= 2
                && is_roman_range(&number)
                && span.chars().all(|ch| matches!(ch, 'Ш' | 'М' | 'Ч' | '-'))
                && !NOT_NUMBERS.contains(&span.as_str())
                && (0..chars.len())
                    .filter(|i| !(from..=to).contains(i))
                    .all(|i| chars[i] == cur_chars[i] || cur_chars[i].is_alphabetic())
        })
    }

    /// Слово сразу после римского числа, исправленного из кириллицы (ADR-040): раскладка после
    /// числа латинская, а текст продолжается на языке `lang`. Исправляем обратно, если клавиши
    /// дают слово этого языка или сокращение, которое пишут после римских чисел («в.», «вв.»).
    fn after_numeral(&self, cur: &Candidate, cands: &[Candidate], lang: &str) -> Option<usize> {
        /// «XIX в.», «XIX–XX вв.», «XX ст.», «1917 г.» и украинское «XX ст.».
        const FOLLOWERS: &[&str] = &["в", "вв", "г", "гг", "ст"];
        let cur_core = core_of(&cur.text);
        // Ещё одно римское число («XIII, XIV вв.») набрано уже латиницей.
        if !is_latin(cur_core) || is_roman_range(cur_core) {
            return None;
        }
        let model = self.models.get(lang)?;
        cands.iter().position(|c| {
            let core = core_of(&c.text).to_lowercase();
            c.lang.as_deref() == Some(lang)
                && c.text.chars().count() == cur.text.chars().count()
                && !core.is_empty()
                && core.chars().all(|ch| ch.is_alphabetic() && !ch.is_ascii())
                && (FOLLOWERS.contains(&core.as_str())
                    || known(Some(lang), model, &core, false).is_some())
        })
    }

    /// Язык, которому слово принадлежит явно, среди текущей раскладки и соседних раскладок той
    /// же письменности (ADR-040). `cur` — слово, оставленное в поле как есть, `cands` — те же
    /// клавиши в других раскладках. Слово языка: частота не ниже `evident_min_freq` и
    /// в `evident_ratio` раз выше, чем у тех же клавиш в каждом из остальных языков той же
    /// письменности. Слово другого языка засчитывается, только если буквы те же самые
    /// («она» при украинской раскладке): иначе его следовало бы исправить, и раз оно оставлено,
    /// уверенности нет. Общие слова («не», «так») и пары («ті» — «ты») — `None`.
    pub fn evident_language(&self, cur: &Candidate, cands: &[Candidate]) -> Option<String> {
        let th = &self.thresholds;
        let cur_core = core_of(&cur.text).to_lowercase();
        let cur_latin = letters_latin(&cur_core)?;
        let freq = |lang: Option<&str>, text: &str| -> Option<f64> {
            let model = self.models.get(lang?)?;
            Some(known(lang, model, text, false).unwrap_or(0.0))
        };
        // (язык, частота, те же ли буквы, что в поле)
        let mut all = vec![(
            cur.lang.as_deref()?,
            freq(cur.lang.as_deref(), &cur_core)?,
            true,
        )];
        for c in cands {
            let core = core_of(&c.text).to_lowercase();
            if letters_latin(&core) != Some(cur_latin) {
                continue;
            }
            let (Some(lang), Some(f)) = (c.lang.as_deref(), freq(c.lang.as_deref(), &core)) else {
                continue;
            };
            all.push((lang, f, core == cur_core));
        }
        if !self.features.context || all.len() == 1 {
            // Соседей нет (или правило выключено): прежнее правило — слово языка текущей раскладки.
            return (cur_core.chars().count() >= 2 && all[0].1 > 0.0).then(|| all[0].0.to_string());
        }
        let short = cur_core.chars().count() <= 2;
        all.iter()
            .find(|(lang, f, same)| {
                *same
                    && (*f >= th.evident_min_freq || (short && *f > 0.0))
                    && all
                        .iter()
                        .all(|(l, g, _)| l == lang || *f >= *g * th.evident_ratio)
            })
            .map(|(lang, _, _)| lang.to_string())
    }

    /// `cur` — что человек видит сейчас. `cands` — те же клавиши в других включённых раскладках,
    /// в порядке предпочтения (обычно — по давности использования). `strict` — строгий режим.
    pub fn decide(&self, cur: &Candidate, cands: &[Candidate], strict: bool) -> Verdict {
        self.decide_in(cur, cands, strict, WindowCtx::default())
    }

    /// То же с учётом окна. `ctx.steady`: последние слова в этом окне набраны на языке текущей
    /// раскладки. Тогда слово из одной-двух букв само по себе не исправляется в слово другой
    /// письменности: посреди ровного текста короткая «не слово» — скорее сокращение, чем смена
    /// языка (`ye`, `nt`). Если же язык и правда сменился, это покажет следующее слово, и
    /// короткое исправится вместе с ним. На выбор между RU и UA это не влияет.
    /// `ctx.leaning`: окно написано в основном на другом языке; тогда одна латинская буква,
    /// на клавише которой стоит слово этого языка (`d` → «в», `z` → «я»), исправляется сразу.
    pub fn decide_in(
        &self,
        cur: &Candidate,
        cands: &[Candidate],
        strict: bool,
        ctx: WindowCtx,
    ) -> Verdict {
        let steady = ctx.steady;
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
        if ctx.after_number && natural && whole_len <= 2 {
            return Verdict::Keep(Reason::TooShort);
        }
        // Римское число, набранное кириллицей («ЧШЧ век»).
        if self.features.roman && !strict {
            if let Some(candidate) = self.roman(cur, cands) {
                return Verdict::Switch {
                    candidate,
                    reason: Reason::CorrectedNumeral,
                };
            }
        }
        if let Some(lang) = ctx.expect.filter(|_| self.features.roman && !strict) {
            if let Some(candidate) = self.after_numeral(cur, cands, lang) {
                return Verdict::Switch {
                    candidate,
                    reason: Reason::CorrectedByContext,
                };
            }
        }
        // Одна буква, которая в своём языке не слово, а на её клавише — слово другого языка.
        // Кириллическая в латинскую («ф», «ш» → `a`, `I`) исправляется сразу. Латинскими
        // одиночными буквами (`d`, `c`, `x`) обозначают что угодно, а русское «э» бывает
        // сокращением («до н. э.»), поэтому такая буква сама по себе исправляется, только если
        // окно написано на языке кандидата; иначе — вместе со следующим словом (`retro_ok`).
        if natural && whole_len == 1 && cur.text == whole && !strict {
            let low = whole.to_lowercase();
            let cur_is_word = cur
                .lang
                .as_deref()
                .is_some_and(|l| shortwords::is_short_word(l, &low));
            if !cur_is_word {
                let fits = |c: &Candidate| {
                    c.text.chars().count() == 1
                        && c.text.to_lowercase() != low
                        // В ровном тексте буква другого языка не появляется сама собой.
                        && !steady
                        && c.lang.as_deref().is_some_and(|l| {
                            let cl = c.text.to_lowercase();
                            // Кириллическая буква в латинскую — сразу. Между русским и
                            // украинским — если буква кандидата в `ratio_short` раз чаще («ы» →
                            // «і», но не «э» → «є»: «до н. э.»). В остальных случаях — только
                            // когда окно написано на языке кандидата.
                            let much_more_frequent = || {
                                let f = self.models.get(l).and_then(|m| m.lookup(&cl));
                                let fu = cur_model.and_then(|m| m.lookup(&low)).unwrap_or(0.0);
                                f.is_some_and(|f| f >= fu * th.ratio_short)
                            };
                            shortwords::is_short_word(l, &cl)
                                && (ctx.leaning == Some(l)
                                    || (!is_latin(whole)
                                        && (is_latin(&c.text) || much_more_frequent())))
                        })
                };
                if let Some(candidate) = cands.iter().position(fits) {
                    return Verdict::Switch {
                        candidate,
                        reason: Reason::CorrectedByDictionary,
                    };
                }
            }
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
        if natural && protected(whole) {
            return Verdict::Keep(Reason::CurrentIsWord);
        }
        let cur_lang = cur.lang.as_deref();
        // Раскладки, в которых те же клавиши дают те же буквы (русская при украинской для слова
        // без «ы», «э», «ъ», «ё»). Слово одного из этих языков — тоже «слово в поле»: оно
        // набрано верно, только раскладка соседняя, и превращать его в латиницу нельзя
        // («Идут» при украинской раскладке становилось `Blen`, «шею» — `it.`; ADR-040).
        let cur_low = cur.text.to_lowercase();
        let twins: Vec<(&str, &LangModel)> = cands
            .iter()
            .filter(|c| c.text.to_lowercase() == cur_low)
            .filter_map(|c| {
                let l = c.lang.as_deref()?;
                Some((l, self.models.get(l)?))
            })
            .collect();
        // Частота и оценка строки в поле: лучшая среди языка текущей раскладки и таких соседей.
        let here_freq = |text: &str| -> Option<f64> {
            cur_model
                .and_then(|m| cur_known(cur_lang, m, text, abbreviation))
                .into_iter()
                .chain(
                    twins
                        .iter()
                        .filter_map(|(l, m)| cur_known(Some(l), m, text, abbreviation))
                        .filter(|f| *f >= th.twin_min_freq),
                )
                .reduce(f64::max)
        };
        let here_score = |text: &str| -> Option<f64> {
            cur_model
                .map(|m| m.score(text))
                .into_iter()
                .chain(twins.iter().map(|(_, m)| m.score(text)))
                .reduce(f64::max)
        };
        let whole_freq = (natural && whole_len >= 2)
            .then(|| here_freq(&whole.to_lowercase()))
            .flatten();

        // Строки в поле нет в словаре, но в одной опечатке от неё есть слово языка раскладки или
        // соседнего с теми же буквами (ADR-044): частота самого частого такого слова. Считается
        // один раз и только когда до неё дошло дело.
        let near_cell = std::cell::OnceCell::new();
        let near = || -> Option<f64> {
            *near_cell.get_or_init(|| {
                if !self.features.typos
                    || !natural
                    || abbreviation
                    || whole_len < th.typo_min_len
                    || whole_freq.is_some()
                {
                    return None;
                }
                let low = whole.to_lowercase();
                cur_model
                    .into_iter()
                    .chain(twins.iter().map(|(_, m)| *m))
                    .filter_map(|m| m.nearest(&low))
                    .reduce(f64::max)
            })
        };

        struct Info {
            idx: usize,
            len: usize,
            text: String,
            latin: bool,
            freq: Option<f64>,
            score: f64,
            /// Текущая строка на тех же клавишах, что и слово кандидата.
            cur_freq: Option<f64>,
            /// То же, но только по словарю языка текущей раскладки (без соседних).
            cur_own: Option<f64>,
            cur_score: Option<f64>,
            cur_latin: bool,
            /// Текущая строка на этих клавишах — одни буквы (не `e[`, не `;t`).
            cur_alpha: bool,
        }
        let mut infos = Vec::new();
        let mut identifier = false;
        let mut weak_hit = false;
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
            // Латинское слово не начинают с запятой или точки с запятой, а в кириллице на этих
            // клавишах буквы «б» и «ж»: «бууд» — опечатка в «буду», а не `,eel` (ADR-043).
            if is_latin(&core)
                && chars.len() == cur_chars.len()
                && (0..from).any(|i| matches!(chars[i], ',' | ';') && cur_chars[i].is_alphabetic())
            {
                continue;
            }
            // Клавиши слова кандидата в текущей раскладке: `;t` для «же», `let` для «дую.».
            let span: String = if chars.len() == cur_chars.len() {
                cur_chars[from..=to].iter().collect()
            } else {
                core_of(&cur.text).to_string()
            };
            // camelCase в текущей строке — идентификатор. Кандидат с заглавной внутри (`GitHub`,
            // `iPhone`) допустим, только если текущая строка — кириллица, а само слово есть
            // в словаре: «ПшеРги» идентификатором быть не может.
            let low = core.to_lowercase();
            let span_latin = is_latin(core_of(&span));
            if (span_latin && exceptions::is_camel(&span))
                || (exceptions::is_camel(&core) && (span_latin || model.lookup(&low).is_none()))
            {
                identifier = true;
                continue;
            }
            let core = low;
            let span_inner = core_of(&span);
            if protected(span_inner) {
                return Verdict::Keep(Reason::CurrentIsWord);
            }
            // «Слабое» сокращение (`dj`, `nt`) — только когда кандидат стоит ровно на его
            // клавишах: `nt;` — это «теж», а `"nj` — «Это».
            if weak(span_inner)
                && span.chars().count() == span_inner.chars().count()
                && span == cur.text.trim_end_matches(CLOSERS)
            {
                weak_hit = true;
                continue;
            }
            let span = span.to_lowercase();
            // Текущая строка — словарное слово, а кандидат получается из неё только отбрасыванием
            // букв в знаки («шею» → `it.`): верим текущей.
            if whole_freq.is_some() && core.chars().count() < whole_len {
                continue;
            }
            let inner = core_of(&span);
            let cur_freq = [here_freq(&span), whole_freq]
                .into_iter()
                .flatten()
                .reduce(f64::max);
            infos.push(Info {
                idx,
                len: core.chars().count(),
                latin: is_latin(&core),
                freq: known(c.lang.as_deref(), model, &core, false).filter(|f| *f >= cand_floor),
                score: model.score(&core),
                cur_freq,
                cur_own: cur_model.and_then(|m| cur_known(cur_lang, m, &span, abbreviation)),
                cur_score: here_score(&span),
                cur_latin: is_latin(inner),
                cur_alpha: span.chars().all(char::is_alphabetic),
                text: core,
            });
        }
        if infos.is_empty() {
            return Verdict::Keep(if weak_hit {
                Reason::CurrentIsWord
            } else if identifier {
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

        // Слово есть и в текущем языке, и в соседнем той же письменности («біла» и «была»), а два
        // последних слова окна с ясным языком написаны на соседнем (ADR-040): человек пишет на
        // нём, не переключив раскладку. Без этого такие пары не исправлялись вовсе.
        if let Some(lang) = ctx.recent.filter(|_| self.features.context && !strict) {
            let by_context = infos.iter().find(|i| {
                cands[i.idx].lang.as_deref() == Some(lang)
                    && cur.lang.as_deref() != Some(lang)
                    && i.latin == i.cur_latin
                    && i.cur_alpha
                    && i.len >= 2
                    && i.len == whole_len
                    && match (i.freq, i.cur_freq) {
                        (Some(f), Some(fu)) => f >= fu * th.context_ratio,
                        // Ни той, ни другой строки в словарях нет: хватает того, что кандидат
                        // похож на слово своего языка не меньше, чем строка в поле — на слово
                        // своего, и в нём нет невозможных сочетаний букв.
                        (None, None) => {
                            self.features.context_unknown
                                && i.len >= 3
                                && !abbreviation
                                && i.score >= th.ngram_cand_min
                                && i.cur_score.is_some_and(|cs| i.score >= cs)
                                && !spelling::impossible(lang, &i.text)
                        }
                        _ => false,
                    }
            });
            if let Some(i) = by_context {
                return keep_soft(
                    Verdict::Switch {
                        candidate: i.idx,
                        reason: Reason::CorrectedByContext,
                    },
                    i.len,
                );
            }
        }

        // Путь 1: кандидат — слово словаря.
        let mut eligible: Vec<(&Info, f64)> = Vec::new();
        let mut typo = false;
        for i in &infos {
            let Some(f) = i.freq else { continue };
            if i.len < 2
                || (strict && i.len < 4)
                || (steady && i.len == 2 && i.latin != i.cur_latin)
            {
                continue;
            }
            if only_signs && f < th.short_min_freq {
                continue;
            }
            if i.len == 3 && f < th.short3_min_freq {
                continue;
            }
            // Латинское сокращение из списка против редкой кириллической строки: редкая строка
            // словаря соседнего языка («зва» есть и в украинском) — такой же мусор, как своя, и
            // сокращению мешает не больше: сравниваем со своим словарём.
            let rare_vs_protected = i.latin
                && !i.cur_latin
                && i.cur_freq.is_some_and(|fu| fu < th.rare_cur_freq)
                && shortwords::PROTECTED.contains(&i.text.as_str());
            let cur_freq = if rare_vs_protected {
                i.cur_own
            } else {
                i.cur_freq
            };
            let ok = match (i.len, cur_freq) {
                // Слово из списка коротких слов. Если на его клавишах сейчас стоит знак (`e[`,
                // `;t`), текущая строка заведомо не слово, и частота не нужна.
                (2, None) => f >= th.short_min_freq || !i.cur_alpha,
                (2, Some(fu)) => f >= th.short_min_freq && f / fu >= th.ratio_short,
                // Только кириллица → латиница: редкая латинская строка — обычно настоящее
                // сокращение (`tls`, `kbd`), редкая кириллическая — мусор словаря.
                (_, Some(fu))
                    if fu < th.rare_cur_freq
                        && shortwords::PROTECTED.contains(&i.text.as_str())
                        && i.latin
                        && !i.cur_latin =>
                {
                    f / fu >= th.ratio_cur_is_rare * k
                }
                (_, Some(fu)) => f / fu >= th.ratio_cur_is_word * k,
                // Последние слова окна написаны на языке текущей раскладки, а строки в её словаре
                // нет: в соседний язык той же письменности исправляем только в частое слово или
                // при невозможном сочетании букв. Редкая словоформа, которой нет в словаре
                // («тучны», «жирній»), иначе превращалась в редкое слово соседнего языка
                // («тучні», «жирный»; ADR-040).
                (_, None)
                    if self.features.context
                        && i.latin == i.cur_latin
                        && ctx.recent.is_some()
                        && ctx.recent == cur_lang
                        && f < th.steady_min_freq
                        && !cur_lang
                            .is_some_and(|l| spelling::impossible(l, &whole.to_lowercase())) =>
                {
                    false
                }
                (_, None) => {
                    let gap = if i.latin != i.cur_latin {
                        th.dict_gap_cross_script
                    } else {
                        th.dict_gap_same_script
                    };
                    f >= th.gap_free_freq || i.cur_score.is_none_or(|s| i.score - s >= gap)
                }
            };
            // Опечатка в слове языка раскладки вероятнее, чем редкое слово другой (ADR-044).
            let typo_ratio = if i.latin == i.cur_latin {
                th.typo_ratio_sibling
            } else {
                th.typo_ratio
            };
            if ok && cur_freq.is_none() && near().is_some_and(|n| f < n * typo_ratio * k) {
                typo = true;
                continue;
            }
            if ok {
                eligible.push((i, f));
            }
        }
        // В поле буквы и знак на клавише буквы соседней раскладки («ещ'»). Кандидат той же
        // письменности, у которого и эта клавиша — буква («ещё»), сильнее кандидата другой
        // письменности, у которого она осталась знаком (`to` и знак): буквы этой письменности
        // человек набирал намеренно (ADR-040).
        let full = eligible
            .iter()
            .filter(|(i, _)| i.latin == i.cur_latin && !i.cur_alpha && self.features.spelling)
            .map(|(i, _)| i.len)
            .max();
        let dropped = |i: &Info| full.is_some_and(|n| i.latin != i.cur_latin && i.len < n);
        eligible.retain(|(i, _)| !dropped(i));
        if !eligible.is_empty() {
            eligible.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.idx.cmp(&b.0.idx)));
            let (best, best_f) = eligible[0];
            // Соперники: другие словарные кандидаты с близкой частотой.
            let rivals: Vec<&Info> = infos
                .iter()
                .filter(|i| {
                    i.idx != best.idx
                        && !dropped(i)
                        && i.freq.is_some_and(|f| best_f / f < th.ambiguity_ratio)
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
        if typo {
            return Verdict::Keep(Reason::LooksLikeTypo);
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
        // Строка в поле — слово соседнего языка с теми же буквами, пусть и редкое («Бузук» при
        // русской раскладке): кандидат, похожий на слово только по сочетаниям букв, слабее
        // (выходило `<eper`; ADR-040).
        let whole_low = whole.to_lowercase();
        if natural
            && twins
                .iter()
                .any(|(l, m)| cur_known(Some(l), m, &whole_low, abbreviation).is_some())
        {
            return Verdict::Keep(Reason::CurrentIsWord);
        }
        // Кандидат похож на слово только по сочетаниям букв, а строка в поле в одной опечатке от
        // настоящего слова своего языка: «пугкту» — это «пункту», а не `geurne` (ADR-044).
        if near().is_some_and(|n| n >= th.typo_ngram_min_freq) {
            return Verdict::Keep(Reason::LooksLikeTypo);
        }
        // Сосед той же письменности: в текущей строке есть сочетание букв, невозможное в её
        // языке («жынка», «обїект»), а у кандидата таких нет и он похож на слово (ADR-040).
        if self.features.spelling {
            let by_spelling = infos.iter().find(|i| {
                let (Some(cl), Some(l)) = (cur.lang.as_deref(), cands[i.idx].lang.as_deref())
                else {
                    return false;
                };
                i.latin == i.cur_latin
                    && i.cur_alpha
                    && i.len >= 3
                    && i.len == whole_len
                    && !abbreviation
                    && i.score >= th.ngram_cand_min
                    && spelling::impossible(cl, &whole.to_lowercase())
                    && !spelling::impossible(l, &i.text)
            });
            if let Some(i) = by_spelling {
                return Verdict::Switch {
                    candidate: i.idx,
                    reason: Reason::CorrectedByNgram,
                };
            }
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
    fn has_prefix_knows_starts_of_dictionary_words() {
        let c = tiny();
        let ru = &c.models["ru"];
        assert!(ru.has_prefix("прив"));
        assert!(ru.has_prefix("привет"));
        assert!(!ru.has_prefix("привы"));
        assert!(!ru.has_prefix("яя"));
    }

    #[test]
    fn prefix_mass_of_a_start_with_many_words_is_their_sum() {
        // Сто слов на «стол…» по 2 и одно другое: доля начала не зависит от того, как она
        // считается (для начал с большим числом слов — по таблице, а не обходом словаря).
        let mut rows: Vec<(String, u64)> = (0..100).map(|i| (format!("стол{i:03}"), 2)).collect();
        rows.push(("стул".into(), 800));
        let m = LangModel::from_counts(&rows);
        assert!((m.prefix_mass("стол", 1.0) - 0.2).abs() < 1e-12);
        assert!((m.prefix_mass("сто", 1.0) - 0.2).abs() < 1e-12);
        assert!((m.prefix_mass("ст", 1.0) - 1.0).abs() < 1e-12);
        assert!((m.prefix_mass("стол0", 1.0) - 0.2).abs() < 1e-12);
        assert!((m.prefix_mass("стол00", 1.0) - 0.02).abs() < 1e-12);
        assert!(m.prefix_mass("стол", 0.05) >= 0.05);
        // В таблице только начала, под которыми много слов: «сто», «стол», «стол0».
        assert_eq!(m.heavy.len(), 3);
    }

    #[test]
    fn apostrophe_t_makes_a_word_only_after_n() {
        let rows: Vec<(String, u64)> = [("don", 50u64), ("lf", 30), ("bush", 20)]
            .iter()
            .map(|(w, c)| (w.to_string(), *c))
            .collect();
        let m = LangModel::from_counts(&rows);
        assert!(m.lookup("don't").is_some());
        assert!(m.lookup("bush's").is_some());
        // «даэе» на латинских клавишах — `lf't`: после `lf` хвоста `'t` не бывает.
        assert!(m.lookup("lf't").is_none());
        assert!(m.lookup("bush't").is_none());
    }

    #[test]
    fn nearest_finds_a_word_one_typo_away() {
        let rows: Vec<(String, u64)> = [
            ("было", 600u64),
            ("курс", 300),
            ("буду", 70),
            ("мир", 20),
            ("куст", 10),
        ]
        .iter()
        .map(|(w, c)| (w.to_string(), *c))
        .collect();
        let m = LangModel::from_counts(&rows);
        let f = |w: &str| m.nearest(w).map(|x| (x * 1000.0).round() as u32);
        // Перестановка соседних букв, пропуск, лишняя буква (в середине и в конце), замена.
        assert_eq!(f("быол"), Some(600));
        assert_eq!(f("куср"), Some(300));
        assert_eq!(f("крс"), Some(300));
        assert_eq!(f("кур"), Some(300));
        assert_eq!(f("куурс"), Some(300));
        assert_eq!(f("курсы"), Some(300));
        assert_eq!(f("ккурс"), Some(300));
        assert_eq!(f("кукс"), Some(300));
        assert_eq!(f("бууд"), Some(70));
        // Из двух слов на расстоянии одной опечатки берётся частое: «кусс» — это «курс» и «куст».
        assert_eq!(f("кусс"), Some(300));
        // Само слово соседом себе не считается; две опечатки — уже не сосед.
        assert_eq!(f("мир"), None);
        assert_eq!(f("рукс"), None);
        assert_eq!(f("кс"), None);
        assert_eq!(f("привет"), None);
        assert_eq!(f(""), None);
    }

    #[test]
    fn nearest_works_with_latin_and_mixed_width_letters() {
        let rows: Vec<(String, u64)> = [("hello", 50u64), ("the", 40), ("п'ять", 10)]
            .iter()
            .map(|(w, c)| (w.to_string(), *c))
            .collect();
        let m = LangModel::from_counts(&rows);
        let f = |w: &str| m.nearest(w).map(|x| (x * 100.0).round() as u32);
        assert_eq!(f("helo"), Some(50));
        assert_eq!(f("hlelo"), Some(50));
        assert_eq!(f("thе"), Some(40)); // кириллическая «е» на месте латинской: замена
        assert_eq!(f("пять"), Some(10));
        assert_eq!(f("п'ятть"), Some(10));
        assert_eq!(f("world"), None);
    }

    #[test]
    fn prefix_mass_sums_words_with_that_start() {
        let ru: Vec<(String, u64)> = [("привет", 30u64), ("пример", 20), ("мир", 50)]
            .iter()
            .map(|(w, c)| (w.to_string(), *c))
            .collect();
        let m = LangModel::from_counts(&ru);
        assert!((m.prefix_mass("при", 1.0) - 0.5).abs() < 1e-9);
        assert!((m.prefix_mass("прив", 1.0) - 0.3).abs() < 1e-9);
        assert_eq!(m.prefix_mass("прик", 1.0), 0.0);
        // «ё» в словаре записана как «е».
        assert!((m.prefix_mass("привё", 1.0) - 0.3).abs() < 1e-9);
        // Достигнув нужной доли, дальше не считает.
        assert!(m.prefix_mass("при", 0.1) >= 0.1);
    }

    #[test]
    fn early_switches_when_start_is_impossible_here_and_common_there() {
        let c = tiny();
        assert_eq!(c.early(&cand("en", "ghbd"), &[cand("ru", "прив")]), Some(0));
        // Заглавная первая буква не мешает.
        assert_eq!(c.early(&cand("en", "Ghbd"), &[cand("ru", "Прив")]), Some(0));
    }

    #[test]
    fn early_waits_for_enough_letters() {
        let c = tiny();
        assert_eq!(c.early(&cand("en", "ghb"), &[cand("ru", "при")]), None);
    }

    #[test]
    fn early_keeps_a_start_of_a_word_of_the_current_language() {
        let c = tiny();
        assert_eq!(c.early(&cand("en", "hell"), &[cand("ru", "рудд")]), None);
        assert_eq!(c.early(&cand("ru", "прив"), &[cand("en", "ghbd")]), None);
    }

    #[test]
    fn early_takes_the_preferred_layout_among_those_with_the_same_letters() {
        let c = tiny();
        let cands = [cand("uk", "прив"), cand("ru", "прив")];
        assert_eq!(c.early(&cand("en", "ghbd"), &cands), Some(0));
        // Правило выполнено только для русского начала, но буквы те же и в украинской
        // раскладке, а она стоит раньше по предпочтению: письменность доказана, раскладку
        // выбирает предпочтение (на разделителе слово проверяется целиком).
        let cands = [cand("uk", "спас"), cand("ru", "спас")];
        assert_eq!(c.early(&cand("en", "cgfc"), &cands), Some(0));
        // Буквы разные: выбирается раскладка, для которой правило выполнено.
        let cands = [cand("uk", "міло"), cand("ru", "мыло")];
        assert_eq!(c.early(&cand("en", "vskj"), &cands), Some(1));
    }

    #[test]
    fn early_does_not_choose_between_languages_of_one_script() {
        let c = tiny();
        // «дяку» в русском словаре нет, в украинском есть, но это одна письменность.
        assert_eq!(c.early(&cand("ru", "дяку"), &[cand("uk", "дяку")]), None);
    }

    #[test]
    fn early_keeps_a_start_that_a_sibling_layout_explains() {
        // «прив» набрано при украинской раскладке: украинского слова с таким началом нет, а
        // латиницей эти клавиши дают начало частого английского слова. Но те же буквы — начало
        // русского слова, и русская раскладка включена: спор двух раскладок одной письменности
        // решается на разделителе, а не по началу.
        let mut c = tiny();
        c.add_language("uk", LangModel::from_counts(&[("дякую".to_string(), 900)]));
        c.add_language(
            "en",
            LangModel::from_counts(&[("ghbd".to_string(), 5000), ("the".to_string(), 9000)]),
        );
        let (cur, en, ru) = (cand("uk", "прив"), cand("en", "ghbd"), cand("ru", "прив"));
        assert_eq!(
            c.early(&cur, std::slice::from_ref(&en)),
            Some(0),
            "без русской раскладки"
        );
        assert_eq!(c.early(&cur, &[en.clone(), ru.clone()]), None);
        assert_eq!(c.early(&cur, &[ru, en]), None);
    }

    #[test]
    fn early_skips_capitals_inside_digits_and_signs() {
        let c = tiny();
        assert_eq!(c.early(&cand("en", "ghBd"), &[cand("ru", "прИв")]), None);
        assert_eq!(c.early(&cand("en", "GHBD"), &[cand("ru", "ПРИВ")]), None);
        assert_eq!(c.early(&cand("en", "ghb4"), &[cand("ru", "при4")]), None);
        // Клавиша, на которой правило сработало бы, в текущей раскладке не буква: это знак
        // после слова, а не продолжение слова («the;» не становится «еруж»).
        let mut c2 = tiny();
        c2.add_language(
            "ru",
            LangModel::from_counts(&[("чняжа".to_string(), 1000), ("привет".to_string(), 10)]),
        );
        assert_eq!(c2.early(&cand("en", "xyz;"), &[cand("ru", "чняж")]), None);
        assert_eq!(
            c2.early(&cand("en", "xyz;f"), &[cand("ru", "чняжа")]),
            Some(0)
        );
    }

    #[test]
    fn early_accepts_a_sign_key_inside_the_start() {
        // «себя» в латинской раскладке — `ct,z`: запятая стоит на клавише «б».
        let mut c = tiny();
        c.add_language("ru", LangModel::from_counts(&[("себя".to_string(), 1000)]));
        assert_eq!(c.early(&cand("en", "ct,z"), &[cand("ru", "себя")]), Some(0));
    }

    #[test]
    fn early_waits_when_the_word_starts_with_a_sign_of_the_current_layout() {
        // `<ekr` в латинской раскладке — скобка перед словом, а не «Булк»; `,skj` («было») ждёт
        // разделителя по той же причине: знак в начале ничего не говорит о раскладке.
        let mut c = tiny();
        c.add_language(
            "ru",
            LangModel::from_counts(&[("булка".to_string(), 1000), ("было".to_string(), 1000)]),
        );
        assert_eq!(c.early(&cand("en", "<ekr"), &[cand("ru", "Булк")]), None);
        assert_eq!(c.early(&cand("en", ",skj"), &[cand("ru", "было")]), None);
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
        let cands = [cand("uk", "не"), cand("ru", "не")];
        assert_eq!(
            c.decide(&cand("en", "yt"), &cands, false),
            Verdict::Switch {
                candidate: 0,
                reason: Reason::CorrectedSharedWord
            }
        );
        // Посреди ровного английского текста слово из двух букв не трогаем.
        let steady = WindowCtx {
            steady: true,
            leaning: None,
            after_number: false,
            recent: None,
            expect: None,
        };
        assert!(matches!(
            c.decide_in(&cand("en", "yt"), &cands, false, steady),
            Verdict::Keep(_)
        ));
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
