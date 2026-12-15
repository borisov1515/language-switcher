//! Контроллер: единственный, кто решает, исправлять ли слово, отменять ли исправление и когда
//! сбросить накопленное (ADR-004, 005, 009, 010, 012). Детерминирован и однопоточен.
//! Ничего не знает об ОС: вход — события, выход — действия для исполнителя.
//!
//! Конфиденциальность: буфер хранит позиции клавиш только пока слово набирается, в пароле — не
//! хранит вовсе; на диск и в журнал ничего из этого не попадает (NFR-06).

use crate::classifier::{core_of, is_roman_range, Candidate, Classifier, Verdict, WindowCtx};
use crate::diag::{DiagLog, Reason, Record};
use crate::layouts::{is_modifier_scan, is_printable_scan, scan};
use crate::ports::{FieldInfo, LayoutCatalog};
use crate::types::{Generation, InputEvent, KeyPos, LayoutId, Millis, Modifiers};
use std::collections::{HashSet, VecDeque};
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct Config {
    /// Функция 1 включена.
    pub enabled: bool,
    pub paused: bool,
    /// Раскладки, участвующие в автоматике, в порядке приоритета пользователя. Приоритет решает,
    /// какую из RU и UA выбрать для слова, подходящего обеим, когда в окне ещё нет текста (ADR-024).
    pub layouts: Vec<LayoutId>,
    pub excluded_apps: Vec<String>,
    /// Приложения со строгим порогом: слова короче 4 букв не исправляются, пороги в 10 раз
    /// выше. По умолчанию список пуст (ADR-014, решение владельца 6 декабря): в редакторах кода
    /// строгий порог отнимал больше половины исправлений обычного текста.
    pub strict_apps: Vec<String>,
    /// Исправлять ли «очевидное» при ручной блокировке (ADR-009).
    pub fix_obvious_when_locked: bool,
    /// Исправлять ли, если сведения о поле получить не удалось (ADR-013).
    pub allow_unknown_field: bool,
    /// Backspace сразу после исправления отменяет его (ADR-010). По умолчанию выключено: отмена
    /// остаётся только по горячей клавише (`Controller::undo_now`).
    pub undo_with_backspace: bool,
    /// Исправлять начало слова, не дожидаясь разделителя, когда раскладка ясна наверняка
    /// (ADR-038).
    pub fix_early: bool,
    /// Через сколько мс отмена перестаёт быть доступной.
    pub undo_ttl_ms: Millis,
    /// Сколько мс ждать `InputEvent::RetypeDone`. Если исполнитель так и не сообщил о конце
    /// перенабора, запрет на новые действия снимается сам, иначе автоматика молча выключилась бы.
    pub retype_timeout_ms: Millis,
}

impl Config {
    pub fn new(layouts: Vec<LayoutId>) -> Self {
        Config {
            enabled: true,
            paused: false,
            layouts,
            excluded_apps: Vec::new(),
            strict_apps: Vec::new(),
            fix_obvious_when_locked: false,
            allow_unknown_field: false,
            undo_with_backspace: false,
            fix_early: true,
            undo_ttl_ms: 10_000,
            retype_timeout_ms: 1_000,
        }
    }
}

/// Нажатая клавиша с модификаторами.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypedKey {
    pub pos: KeyPos,
    pub shift: bool,
    pub caps: bool,
}

impl TypedKey {
    pub fn mods(self) -> Modifiers {
        Modifiers {
            shift: self.shift,
            caps: self.caps,
            ..Modifiers::default()
        }
    }
}

/// Что должен сделать исполнитель ввода. Способ выбран опытами M2: стереть свои нажатия,
/// запросить раскладку у окна с фокусом и дождаться подтверждения, затем нажать те же клавиши
/// скан-кодами (символы выберет раскладка программы), и сообщить `InputEvent::RetypeDone`.
/// Подряд два действия ядро не выдаёт: следующее возможно только после `RetypeDone`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Задержать нажатую клавишу, стереть `backspaces` символов, включить `set_layout`, нажать
    /// заново `keys` (клавиши слова) и затем `after` (задержанную клавишу: пробел, Tab, Enter
    /// или знак препинания — в новой раскладке она даёт нужный знак; при исправлении по началу
    /// слова — очередную букву слова, ADR-038).
    Correct {
        backspaces: usize,
        set_layout: LayoutId,
        keys: Vec<TypedKey>,
        after: TypedKey,
        /// Что `keys` дадут в новой раскладке. Для диагностики в памяти и запасного пути
        /// (подача символами), на диск не пишется.
        text: String,
        /// Что даст `after` в новой раскладке, если это знак препинания или буква; для пробела,
        /// Tab и Enter — `None`.
        after_text: Option<String>,
    },
    /// Поглотить нажатый Backspace; стереть `backspaces` символов (исправленное слово и
    /// разделитель), включить исходную раскладку `set_layout` и нажать заново `keys` (исходные
    /// клавиши слова и разделитель).
    Undo {
        backspaces: usize,
        set_layout: LayoutId,
        keys: Vec<TypedKey>,
        /// Что `keys` дадут в исходной раскладке: исходное слово и разделитель.
        text: String,
    },
}

/// Клавиши, на которые ядро ответит действием, если нажать их следующими. Платформе это нужно
/// заранее: клавишу, запускающую исправление, надо задержать ещё в перехвате, а перехват сам
/// ничего не решает (ADR-033). Список верен, пока ядро не получило нового события.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Armed {
    /// Backspace отменит последнее исправление.
    pub undo: bool,
    /// Пробел, Tab и Enter исправят слово.
    pub separators: bool,
    /// Клавиши знаков, которые исправят слово, и клавиши букв, на которых слово будет исправлено
    /// по началу (ADR-038), — с учётом Shift и Caps Lock.
    pub keys: Vec<TypedKey>,
}

impl Armed {
    pub fn is_empty(&self) -> bool {
        !self.undo && !self.separators && self.keys.is_empty()
    }

    /// Ответит ли ядро действием на такое нажатие.
    pub fn contains(&self, pos: KeyPos, mods: Modifiers) -> bool {
        if pos.extended || mods.ctrl || mods.alt || mods.win {
            return false;
        }
        match pos.scan {
            scan::BACKSPACE => self.undo,
            scan::SPACE | scan::TAB | scan::ENTER => self.separators,
            _ => self.keys.contains(&TypedKey {
                pos,
                shift: mods.shift,
                caps: mods.caps,
            }),
        }
    }
}

/// Знаки, которые запускают проверку слова (FR-01).
const TRIGGER_PUNCTUATION: &[char] = &['.', ',', '!', '?', ';', ':', ')'];

#[derive(Debug, Clone)]
struct UndoLog {
    backspaces: usize,
    /// Исходные клавиши слова и разделитель.
    keys: Vec<TypedKey>,
    text: String,
    from: LayoutId,
    word: String,
    app: String,
    at: Millis,
    /// Исправление записало язык в память окна — при отмене запись убирается.
    noted: Option<WindowKey>,
}

/// Слово, начало которого уже исправлено, не дожидаясь разделителя (ADR-038).
#[derive(Debug, Clone)]
struct Early {
    /// Раскладка, в которой человек набирал слово.
    from: LayoutId,
    /// Короткие слова, оставленные как есть прямо перед ним (см. `Controller::pending`), и
    /// сколько последних из них исправлено вместе с началом.
    pending: Vec<Vec<TypedKey>>,
    taken: usize,
    app: String,
}

impl Early {
    /// Последние `n` коротких слов перед словом.
    fn words(&self, n: usize) -> &[Vec<TypedKey>] {
        &self.pending[self.pending.len() - n.min(self.pending.len())..]
    }
}

/// Окно: приложение и номер окна.
type WindowKey = (String, u64);

/// Сколько последних слов окна определяют его язык.
const WINDOW_WORDS: usize = 5;
/// Сколько окон помним.
const WINDOWS_MAX: usize = 64;
/// Сколько последних слов окна на одном языке делают этот язык «установившимся» (ADR-034).
const STEADY_WORDS: usize = 3;
/// Сколько коротких слов перед текущим можно исправить вместе с ним (ADR-034).
const PENDING_WORDS: usize = 3;
/// Короткое слово для этого — не больше стольких клавиш (буквы и знак после них).
const PENDING_KEYS: usize = 4;
/// Начало слова длиннее стольких клавиш по началу уже не проверяется (ADR-038): если раскладка
/// не стала ясной к этому месту, решит разделитель.
const EARLY_MAX_KEYS: usize = 8;
/// Сколько последних знаков перед местом ввода ядро помнит (только «знак слова или пробел»).
const TRAIL_MAX: usize = 1024;

/// Набранное начало слова без следующей клавиши: для решения по началу слова (ADR-038).
struct EarlyCtx {
    cur: Candidate,
    cands: Vec<Candidate>,
    app: String,
}

pub struct Controller<C: LayoutCatalog> {
    catalog: C,
    classifier: Arc<Classifier>,
    pub config: Config,
    layout: Option<LayoutId>,
    /// Память окон: языки последних слов, набранных в окне (новые — в конце). Только коды
    /// языков, без текста. Окна — по давности, последнее — в конце.
    windows: Vec<(WindowKey, VecDeque<String>)>,
    /// То же, но только слова, язык которых ясен и среди раскладок одной письменности
    /// (ADR-040): по ним выбирается русский или украинский для слов-пар.
    evident: Vec<(WindowKey, VecDeque<String>)>,
    /// Сколько слов записано в память окон и сколько записей из неё отменено за всё время
    /// (`word_marks`).
    noted: u64,
    forgot: u64,
    buf: Vec<TypedKey>,
    /// В слове была клавиша без символа (мёртвая) — слово не трогаем.
    poisoned: bool,
    /// Слово продолжает прежний текст: человек стёр Backspace-ом пробел после слова или его
    /// буквы, и место ввода стоит сразу за знаком, который он сам набрал (см. `trail`).
    /// Набранное дальше — хвост прежнего слова («чтоб», пробел, Backspace, «ы»), и по нему
    /// одному язык не определить. До следующего разделителя исправлений нет.
    glued: bool,
    /// Что стоит перед местом ввода, насколько ядро это видело: по одному признаку на знак,
    /// набранный подряд без клика, стрелок и смены поля (`true` — знак слова, `false` —
    /// пробел). Только признаки, не текст (NFR-06).
    trail: Vec<bool>,
    /// Человек сам выбрал раскладку в этом поле: ответ о языке переписки (функция 2) её не
    /// меняет до смены поля (FR-17).
    manual_lock: bool,
    /// Человек переключил раскладку сам: слово, в котором или перед которым это случилось, не
    /// исправляется (ADR-009 в редакции 6 декабря). Со следующего слова исправления работают.
    manual_word: bool,
    /// Короткие слова, оставленные как есть прямо перед текущим: клавиши слова и пробел после
    /// него. Если текущее слово будет исправлено, они исправляются вместе с ним (ADR-034).
    pending: Vec<Vec<TypedKey>>,
    /// Предыдущее слово — число, и после него только пробел («200 гр», «5 шт»).
    after_number: bool,
    /// Предыдущим словом было римское число, исправленное из кириллицы: язык раскладки, которая
    /// была до него (ADR-040). Живёт до конца следующего слова.
    after_numeral: Option<String>,
    /// `after_numeral` поставлено словом, которое только что закончилось.
    numeral_fresh: bool,
    /// Сколько слов с ясным языком записано в память окна с последней смены раскладки (ADR-040).
    stint: usize,
    /// Начало текущего слова уже исправлено (ADR-038).
    early: Option<Early>,
    /// Раннее исправление этого слова человек отменил: до конца слова исправлений нет.
    word_off: bool,
    /// Раннее исправление этого слова не состоялось (клавишу не успели задержать, раскладка
    /// не сменилась): второй попытки посреди слова нет, решение — на разделителе.
    early_off: bool,
    generation: Generation,
    undo: Option<UndoLog>,
    /// Исполнитель выполняет перенабор с этого момента; до `RetypeDone` новых действий нет.
    retype: Option<Millis>,
    /// Раскладка до выданного действия: к ней ядро возвращается, если перенабора не было.
    retype_from: Option<LayoutId>,
    remembered: HashSet<(String, String)>,
    diag: DiagLog,
}

impl<C: LayoutCatalog> Controller<C> {
    pub fn new(catalog: C, classifier: Arc<Classifier>, config: Config) -> Self {
        Controller {
            catalog,
            classifier,
            config,
            layout: None,
            windows: Vec::new(),
            evident: Vec::new(),
            noted: 0,
            forgot: 0,
            buf: Vec::new(),
            poisoned: false,
            glued: false,
            trail: Vec::new(),
            manual_lock: false,
            manual_word: false,
            pending: Vec::new(),
            after_number: false,
            after_numeral: None,
            numeral_fresh: false,
            stint: 0,
            early: None,
            word_off: false,
            early_off: false,
            generation: Generation::default(),
            undo: None,
            retype: None,
            retype_from: None,
            remembered: HashSet::new(),
            diag: DiagLog::new(256),
        }
    }

    pub fn generation(&self) -> Generation {
        self.generation
    }

    /// Ответ по запросу контекста годится, только если поколение не изменилось, слово пусто и
    /// исполнитель не занят перенабором (вторая смена раскладки подряд ломает слово).
    pub fn accepts_context_answer(&self, g: Generation) -> bool {
        g == self.generation && self.buf.is_empty() && !self.manual_lock && self.retype.is_none()
    }

    /// Исполнитель ещё не сообщил о конце перенабора.
    pub fn retype_pending(&self) -> bool {
        self.retype.is_some()
    }

    pub fn buffer_len(&self) -> usize {
        self.buf.len()
    }

    pub fn manual_lock(&self) -> bool {
        self.manual_lock
    }

    /// Текущее слово не исправляется: человек только что сам переключил раскладку.
    pub fn manual_word(&self) -> bool {
        self.manual_word
    }

    pub fn current_layout(&self) -> Option<&LayoutId> {
        self.layout.as_ref()
    }

    pub fn diag(&self) -> &DiagLog {
        &self.diag
    }

    pub fn catalog(&self) -> &C {
        &self.catalog
    }

    fn set_layout(&mut self, layout: LayoutId) {
        if self.layout.as_ref() != Some(&layout) {
            self.stint = 0;
        }
        self.layout = Some(layout);
    }

    /// Действие выдано исполнителю: раскладка считается сменённой на `to`; прежняя помнится
    /// до `RetypeDone` на случай, если перенабора не будет.
    fn begin_retype(&mut self, to: LayoutId, at: Millis) {
        self.stint = 0;
        self.retype_from = self.layout.replace(to);
        self.retype = Some(at);
    }

    fn window_key(field: Option<&FieldInfo>) -> WindowKey {
        field.map_or((String::new(), 0), |f| (f.app.to_lowercase(), f.window))
    }

    /// Записать язык только что набранного слова в память окна (ADR-024).
    fn note_language(&mut self, key: &WindowKey, lang: String) {
        Self::push_language(&mut self.windows, key, lang);
        self.noted += 1;
    }

    /// Записать слово, язык которого ясен и среди раскладок той же письменности (ADR-040):
    /// «там» при русской раскладке говорит, что пишут кириллицей, но не говорит, по-русски или
    /// по-украински, и сюда не попадает.
    fn note_evident(&mut self, key: &WindowKey, lang: String) {
        Self::push_language(&mut self.evident, key, lang);
        self.stint += 1;
    }

    fn push_language(map: &mut Vec<(WindowKey, VecDeque<String>)>, key: &WindowKey, lang: String) {
        let pos = map.iter().position(|(k, _)| k == key);
        let mut entry = match pos {
            Some(i) => map.remove(i),
            None => (key.clone(), VecDeque::new()),
        };
        entry.1.push_back(lang);
        while entry.1.len() > WINDOW_WORDS {
            entry.1.pop_front();
        }
        map.push(entry);
        if map.len() > WINDOWS_MAX {
            map.remove(0);
        }
    }

    fn forget_last_language(&mut self, key: &WindowKey) {
        if let Some((_, words)) = self.windows.iter_mut().find(|(k, _)| k == key) {
            if words.pop_back().is_some() {
                self.forgot += 1;
            }
        }
        if let Some((_, words)) = self.evident.iter_mut().find(|(k, _)| k == key) {
            words.pop_back();
        }
    }

    /// Счётчики памяти окон: сколько слов в неё записано и сколько записей отменено за всё
    /// время работы. По их росту за одно событие платформа узнаёт, что слово только что
    /// набрано или отменено (память чата, функция 2); язык слова — последний в
    /// `window_languages`.
    pub fn word_marks(&self) -> (u64, u64) {
        (self.noted, self.forgot)
    }

    /// Языки последних слов окна (новые — в конце). Для диагностики и тестов.
    pub fn window_languages(&self, field: Option<&FieldInfo>) -> Vec<String> {
        let key = Self::window_key(field);
        self.windows
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, w)| w.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Порядок предпочтения раскладки для слова, подходящего двум языкам (меньше — лучше):
    /// 1) каким языком написано больше последних слов в этом окне; 2) какой из них был позже;
    /// 3) приоритет из настроек.
    fn preference(&self, layout: &LayoutId, key: &WindowKey) -> (usize, usize, usize) {
        let settings = self
            .config
            .layouts
            .iter()
            .position(|l| l == layout)
            .unwrap_or(usize::MAX);
        let words = self.windows.iter().find(|(k, _)| k == key).map(|(_, w)| w);
        let (Some(words), Some(lang)) = (words, self.catalog.language(layout)) else {
            return (WINDOW_WORDS, WINDOW_WORDS, settings);
        };
        let count = words.iter().filter(|l| **l == lang).count();
        let age = words
            .iter()
            .rev()
            .position(|l| *l == lang)
            .unwrap_or(WINDOW_WORDS);
        (WINDOW_WORDS - count.min(WINDOW_WORDS), age, settings)
    }

    /// Последние слова окна (не меньше `STEADY_WORDS`) набраны на языке `lang`.
    fn steady(&self, key: &WindowKey, lang: Option<&str>) -> bool {
        let (Some(lang), Some((_, words))) = (lang, self.windows.iter().find(|(k, _)| k == key))
        else {
            return false;
        };
        words.len() >= STEADY_WORDS && words.iter().rev().take(STEADY_WORDS).all(|l| l == lang)
    }

    /// Язык, на котором написано не меньше двух из последних слов окна и больше, чем на языке
    /// текущей раскладки `cur`.
    fn leaning(&self, key: &WindowKey, cur: Option<&str>) -> Option<String> {
        let (_, words) = self.windows.iter().find(|(k, _)| k == key)?;
        let count = |l: &str| words.iter().filter(|w| *w == l).count();
        let mine = cur.map_or(0, count);
        words
            .iter()
            .filter(|l| Some(l.as_str()) != cur)
            .map(|l| (count(l), l))
            .filter(|(n, _)| *n >= 2 && *n > mine)
            .max_by_key(|(n, _)| *n)
            .map(|(_, l)| l.clone())
    }

    fn reset_word(&mut self) {
        self.buf.clear();
        self.poisoned = false;
        self.glued = false;
        self.early = None;
        self.word_off = false;
        self.early_off = false;
    }

    /// Место ввода могло сместиться, или текст перед ним изменился без нас: что стоит перед ним,
    /// больше не известно.
    fn lose_place(&mut self) {
        self.trail.clear();
    }

    /// Человек набрал знак: `word` — знак слова, иначе пробел.
    fn note_typed(&mut self, word: bool) {
        if self.trail.len() >= TRAIL_MAX {
            self.trail.drain(..TRAIL_MAX / 2);
        }
        self.trail.push(word);
    }

    /// Любое действие человека: новое поколение, отмена гаснет.
    fn human_action(&mut self) {
        self.after_numeral = None;
        self.numeral_fresh = false;
        self.generation = self.generation.next();
        self.undo = None;
    }

    fn log(&mut self, at: Millis, reason: Reason, keys: usize) {
        self.diag.push(Record { at, reason, keys });
    }

    /// Обработать событие. `field` — сведения о поле в фокусе (платформа держит их в кэше).
    pub fn handle(&mut self, ev: InputEvent, field: Option<&FieldInfo>) -> Option<Action> {
        if let Some(since) = self.retype {
            if ev.at().saturating_sub(since) > self.config.retype_timeout_ms {
                self.retype = None;
            }
        }
        match ev {
            InputEvent::RetypeDone { completed, .. } => {
                self.retype = None;
                let from = self.retype_from.take();
                if !completed {
                    self.lose_place();
                    // Перенабора не было или раскладка не сменилась: в программе прежняя.
                    if let Some(from) = from {
                        self.set_layout(from);
                    }
                    // Отменять нечего, язык слова в память окна не идёт.
                    if let Some(key) = self.undo.take().and_then(|u| u.noted) {
                        self.forget_last_language(&key);
                    }
                    match self.early.take() {
                        // Не состоялось исправление по началу слова: слово ещё набирается, в
                        // поле его буквы как набраны. Решение будет на разделителе.
                        Some(early) => {
                            self.pending = early.pending;
                            self.early_off = true;
                        }
                        None => self.reset_word(),
                    }
                }
                None
            }
            InputEvent::KeyDown {
                injected_by_us: true,
                ..
            }
            | InputEvent::KeyUp { .. }
            | InputEvent::LayoutChanged { by_us: true, .. } => {
                if let InputEvent::LayoutChanged { layout, .. } = ev {
                    self.set_layout(layout);
                    self.forget_pending();
                }
                None
            }
            InputEvent::Mouse { .. } => {
                self.lose_place();
                self.reset_word();
                self.human_action();
                self.manual_word = false;
                self.forget_pending();
                None
            }
            InputEvent::FocusChanged { .. } => {
                self.lose_place();
                self.reset_word();
                self.human_action();
                self.manual_lock = false;
                self.manual_word = false;
                self.forget_pending();
                None
            }
            InputEvent::FieldEntered { .. } => {
                self.lose_place();
                self.manual_lock = false;
                self.manual_word = false;
                self.forget_pending();
                None
            }
            InputEvent::LayoutChanged { layout, .. } => {
                self.set_layout(layout);
                self.reset_word();
                self.human_action();
                self.manual_lock = true;
                self.manual_word = true;
                self.forget_pending();
                None
            }
            InputEvent::KeyDown { pos, mods, at, .. } => self.key_down(pos, mods, at, field),
        }
    }

    fn key_down(
        &mut self,
        pos: KeyPos,
        mods: Modifiers,
        at: Millis,
        field: Option<&FieldInfo>,
    ) -> Option<Action> {
        // Сами по себе модификаторы ничего не меняют.
        if !pos.extended && is_modifier_scan(pos.scan) {
            return None;
        }
        if let Some(u) = &self.undo {
            if at.saturating_sub(u.at) > self.config.undo_ttl_ms {
                self.undo = None;
            }
        }
        // Пароль: ничего не копим (ADR-013).
        if field.is_some_and(|f| f.is_password) {
            self.lose_place();
            self.reset_word();
            self.human_action();
            self.forget_pending();
            return None;
        }
        let chord = mods.ctrl || mods.alt || mods.win;
        if chord {
            self.lose_place();
            self.reset_word();
            self.human_action();
            self.forget_pending();
            return None;
        }
        let ext_nav = pos.extended; // стрелки, Home/End, Delete и т. п.
        if ext_nav {
            // Enter на цифровом блоке — тоже extended; разделителем не считаем.
            self.lose_place();
            self.reset_word();
            self.human_action();
            self.forget_pending();
            return None;
        }

        match pos.scan {
            scan::BACKSPACE => {
                self.forget_pending();
                if self.retype.is_some() && self.undo.take().is_some() {
                    // Платформа должна была задержать клавишу до конца перенабора. Раз она дошла,
                    // состояние поля неизвестно: отмену не выдаём.
                    self.log(at, Reason::RetypePending, 0);
                }
                if !self.config.undo_with_backspace {
                    // Backspace — обычная клавиша: как любая другая, она гасит отмену.
                    self.undo = None;
                }
                if let Some(action) = self.take_undo(at) {
                    return Some(action);
                }
                self.generation = self.generation.next();
                self.trail.pop();
                self.buf.pop();
                if self.buf.is_empty() {
                    self.reset_word();
                    // Слова в буфере нет, а перед местом ввода стоит знак слова, набранный
                    // человеком: дальше идёт продолжение этого слова. Если что там стоит,
                    // неизвестно (стёрто всё набранное или больше), слово считается новым.
                    self.glued = self.trail.last() == Some(&true);
                }
                None
            }
            scan::SPACE | scan::TAB | scan::ENTER => {
                let key = TypedKey {
                    pos,
                    shift: mods.shift,
                    caps: mods.caps,
                };
                let had_word = !self.buf.is_empty();
                let was_early = self.early.is_some();
                // Между римским числом и словом после него бывают знаки и другие числа
                // («XIII -- XIV вв.», «XIII, XV, XVI вв.»): они ожидание прежнего языка не снимают.
                let between = self.after_numeral.is_some()
                    && self
                        .layout
                        .as_ref()
                        .and_then(|l| self.render(l))
                        .is_some_and(|t| {
                            let core = core_of(&t);
                            core.is_empty() || is_roman_range(core)
                        });
                let out = self.try_correct(key, true, at, field);
                self.reset_word();
                if pos.scan == scan::SPACE {
                    self.note_typed(false);
                } else {
                    // Enter отправляет сообщение, Tab уводит в другое поле.
                    self.lose_place();
                }
                if had_word {
                    // Слово, в котором человек сам переключил раскладку, закончилось.
                    self.manual_word = false;
                    // Слово после римского числа тоже: прежний язык больше не ждём.
                    if !std::mem::take(&mut self.numeral_fresh) && !between {
                        self.after_numeral = None;
                    }
                }
                if pos.scan != scan::SPACE && self.classifier.features.context_per_message {
                    // Enter и Tab заканчивают сообщение или поле: следующее может быть на другом
                    // языке, и слова этого о нём не говорят (ADR-040).
                    self.stint = 0;
                }
                if out.is_none() {
                    if was_early && self.undo.is_some() {
                        // Слово исправлено по началу и на разделителе осталось как есть: отмена
                        // всего слова доступна, как после исправления на разделителе.
                        self.generation = self.generation.next();
                    } else {
                        // Знак или число между римским числом и словом после него ожидание
                        // прежнего языка не снимают: оно уже пересчитано выше.
                        let numeral = (self.after_numeral.take(), self.numeral_fresh);
                        self.human_action();
                        (self.after_numeral, self.numeral_fresh) = numeral;
                    }
                }
                out
            }
            s if is_printable_scan(s) => {
                let key = TypedKey {
                    pos,
                    shift: mods.shift,
                    caps: mods.caps,
                };
                if let Some(action) = self.try_early(key, at, field) {
                    // Слово продолжается: в поле стоят те же клавиши в новой раскладке.
                    self.buf.push(key);
                    self.note_typed(true);
                    return Some(action);
                }
                let typed = self
                    .layout
                    .as_ref()
                    .and_then(|l| self.catalog.translate(l, pos, mods));
                let is_trigger = !self.buf.is_empty() && self.sign_ends_word(key);
                let out = if is_trigger {
                    self.try_correct(key, false, at, field)
                } else {
                    None
                };
                if out.is_none() {
                    self.undo = None;
                    self.generation = self.generation.next();
                    if self.layout.is_some() && typed.is_none() {
                        self.poisoned = true;
                    }
                }
                // Слово продолжается: после исправления в поле стоят те же клавиши в новой раскладке.
                self.buf.push(key);
                if typed.is_some() {
                    self.note_typed(true);
                } else {
                    // Клавиша без знака (мёртвая): сколько знаков в поле, неизвестно.
                    self.lose_place();
                }
                out
            }
            _ => {
                self.lose_place();
                self.reset_word();
                self.human_action();
                self.forget_pending();
                None
            }
        }
    }

    /// Отмена последнего исправления, если она ещё доступна.
    fn take_undo(&mut self, at: Millis) -> Option<Action> {
        let u = self.undo.take()?;
        self.remembered.insert((u.app.clone(), u.word.clone()));
        if let Some(key) = &u.noted {
            self.forget_last_language(key);
        }
        self.generation = self.generation.next();
        self.manual_lock = false;
        self.manual_word = false;
        self.forget_pending();
        self.reset_word();
        self.log(at, Reason::Undone, 0);
        self.begin_retype(u.from.clone(), at);
        Some(Action::Undo {
            backspaces: u.backspaces,
            set_layout: u.from,
            keys: u.keys,
            text: u.text,
        })
    }

    /// Отмена по горячей клавише (FR-12): то же, что Backspace сразу после исправления, но сама
    /// клавиша в поле не попадает. `None`, если отменять нечего или идёт перенабор.
    pub fn undo_now(&mut self, at: Millis) -> Option<Action> {
        if self.retype_active(at) {
            return None;
        }
        if self.early.is_some() && !self.buf.is_empty() {
            return self.undo_early(at);
        }
        if self
            .undo
            .as_ref()
            .is_some_and(|u| at.saturating_sub(u.at) > self.config.undo_ttl_ms)
        {
            self.undo = None;
        }
        self.take_undo(at)
    }

    /// Отмена раннего исправления, пока слово ещё набирается (ADR-038): в поле возвращаются
    /// исходные буквы и раскладка, слово продолжается, и до его конца исправлений нет.
    fn undo_early(&mut self, at: Millis) -> Option<Action> {
        let early = self.early.take()?;
        let now = self.layout.clone()?;
        let (shown, typed) = (self.render(&now)?, self.render(&early.from)?);
        self.remembered
            .insert((early.app.clone(), core_of(&typed).to_lowercase()));
        self.word_off = true;
        self.undo = None;
        self.generation = self.generation.next();
        self.manual_lock = false;
        self.forget_pending();
        self.log(at, Reason::Undone, 0);
        self.begin_retype(early.from.clone(), at);
        let words = early.words(early.taken);
        Some(Action::Undo {
            backspaces: self.words_text(words, &now).chars().count() + shown.chars().count(),
            keys: words.iter().flatten().chain(&self.buf).copied().collect(),
            text: format!("{}{typed}", self.words_text(words, &early.from)),
            set_layout: early.from,
        })
    }

    /// Может ли следующая клавиша запустить исправление по началу слова: проверка без словарей.
    fn early_possible(&self) -> bool {
        let keys = self.buf.len() + 1;
        self.config.fix_early
            && self.early.is_none()
            && !self.word_off
            && !self.early_off
            && !self.after_number
            && self.retype.is_none()
            && keys >= self.classifier.thresholds.early_min_keys
            && keys <= EARLY_MAX_KEYS
    }

    /// Клавиша в текущей раскладке даёт одну строчную букву.
    fn small_letter_here(&self, key: TypedKey) -> bool {
        let text = self
            .layout
            .as_ref()
            .and_then(|l| self.catalog.translate(l, key.pos, key.mods()));
        let mut cs = text.iter().flat_map(|t| t.chars());
        matches!((cs.next(), cs.next()), (Some(c), None) if c.is_alphabetic() && !c.is_uppercase())
    }

    /// Всё, что нужно для решения по началу слова и не зависит от следующей клавиши: набранное
    /// в текущей раскладке и в остальных (по предпочтению) и приложение. `None` — исправление
    /// по началу слова сейчас невозможно.
    fn early_ctx(&self, field: Option<&FieldInfo>) -> Option<EarlyCtx> {
        if !self.early_possible() {
            return None;
        }
        let (layout, app, strict) = self.admit(field).ok()?;
        if strict {
            return None;
        }
        let cur = Candidate {
            lang: self.catalog.language(&layout),
            text: self.render(&layout)?,
            layout: layout.clone(),
        };
        let cands = self.candidates(&layout, field, |l| self.render(l));
        Some(EarlyCtx { cur, cands, app })
    }

    /// Что даст исправление по началу слова, если следующей нажать клавишу `key` (ADR-038):
    /// раскладка, в которую исправить. Состояние не меняется.
    fn early_target(&self, ctx: &EarlyCtx, key: TypedKey) -> Option<Candidate> {
        let with_key = |c: &Candidate| -> Option<Candidate> {
            let mut c = c.clone();
            c.text
                .push_str(&self.catalog.translate(&c.layout, key.pos, key.mods())?);
            Some(c)
        };
        let cur = with_key(&ctx.cur)?;
        let cands: Vec<Candidate> = ctx.cands.iter().filter_map(with_key).collect();
        let i = self.classifier.early(&cur, &cands)?;
        // Слово, исправление которого человек отменял в этой программе, не трогаем: ни само,
        // ни слово с таким началом.
        let start = cur.text.to_lowercase();
        let remembered = self.remembered.iter().any(|(a, w)| {
            *a == ctx.app
                && (w.starts_with(&start) || (w.chars().count() >= 3 && start.starts_with(w)))
        });
        (!remembered).then(|| cands[i].clone())
    }

    /// Исправить начало слова перед клавишей `key`, не дожидаясь разделителя (ADR-038).
    fn try_early(
        &mut self,
        key: TypedKey,
        at: Millis,
        field: Option<&FieldInfo>,
    ) -> Option<Action> {
        let ctx = self.early_ctx(field)?;
        let target = self.early_target(&ctx, key)?;
        let app = ctx.app;
        let from = self.layout.clone()?;
        let (old, new) = (self.render(&from)?, self.render(&target.layout)?);
        let after_text = self.catalog.translate(&target.layout, key.pos, key.mods());
        let pending = std::mem::take(&mut self.pending);
        let taken = self.pending_count(&pending, &from, &target.layout, field, &app);
        let early = Early {
            from,
            pending,
            taken,
            app,
        };
        let words = early.words(taken);
        for word in words {
            self.log(at, Reason::CorrectedWithNext, word.len() - 1);
        }
        self.log(at, Reason::CorrectedEarly, self.buf.len() + 1);
        let action = Action::Correct {
            backspaces: self.words_text(words, &early.from).chars().count() + old.chars().count(),
            set_layout: target.layout.clone(),
            keys: words.iter().flatten().chain(&self.buf).copied().collect(),
            after: key,
            text: format!("{}{new}", self.words_text(words, &target.layout)),
            after_text,
        };
        self.early = Some(early);
        self.undo = None;
        self.generation = self.generation.next();
        self.begin_retype(target.layout, at);
        Some(action)
    }

    /// Разделитель после слова, начало которого уже исправлено (ADR-038). Слово проверяется
    /// заново по исходным клавишам, как если бы раннего исправления не было: во что его
    /// исправили бы на разделителе, причина и приложение — или `None`, если не исправили бы.
    fn early_recheck(&self, field: Option<&FieldInfo>) -> Option<(Candidate, Reason, String)> {
        let early = self.early.as_ref()?;
        let (_, target, reason, app) = self.evaluate_from(early.from.clone(), field).ok()?;
        Some((target, reason, app))
    }

    /// Надо ли на разделителе исправить слово ещё раз: проверка по исходным клавишам выбрала
    /// не ту раскладку, что включена сейчас (другая раскладка той же письменности).
    fn early_again(&self, field: Option<&FieldInfo>) -> bool {
        self.early_recheck(field)
            .is_some_and(|(target, ..)| Some(&target.layout) != self.layout.as_ref())
    }

    /// Закончить на разделителе `key` слово, начало которого уже исправлено.
    fn finish_early(
        &mut self,
        key: TypedKey,
        at: Millis,
        field: Option<&FieldInfo>,
    ) -> Option<Action> {
        let whole = self.early_recheck(field);
        let early = self.early.take()?;
        let now = self.layout.clone()?;
        let (shown, typed) = (self.render(&now)?, self.render(&early.from)?);
        let window = Self::window_key(field);
        let sep = match key.pos.scan {
            scan::SPACE => " ",
            scan::TAB => "\t",
            _ => "",
        };
        let keys = self.buf.len();
        let (words, new_text, noted, action) = match whole {
            Some((target, reason, app)) if target.layout != now => {
                // Короткие слова перед словом идут за ним: и те, что исправлены вместе с началом,
                // и те, что подходят только раскладке, выбранной теперь.
                let n = early.taken.max(self.pending_count(
                    &early.pending,
                    &early.from,
                    &target.layout,
                    field,
                    &app,
                ));
                let words = early.words(n);
                for word in &words[..n - early.taken] {
                    self.log(at, Reason::CorrectedWithNext, word.len() - 1);
                }
                self.log(at, reason, keys);
                let noted = self.note_fixed(&target, reason, &window);
                let new_text = format!("{}{}", self.words_text(words, &target.layout), target.text);
                self.generation = self.generation.next();
                self.begin_retype(target.layout.clone(), at);
                let action = Action::Correct {
                    backspaces: self.words_text(words, &now).chars().count()
                        + shown.chars().count(),
                    set_layout: target.layout,
                    keys: words.iter().flatten().chain(&self.buf).copied().collect(),
                    after: key,
                    text: new_text.clone(),
                    after_text: None,
                };
                (words, new_text, noted, Some(action))
            }
            whole => {
                // Язык окна подкрепляет только слово, которое и целиком исправили бы в эту же
                // раскладку, и по тем же правилам, что на разделителе (общее слово двух языков
                // не подкрепляет).
                let noted =
                    whole.and_then(|(target, reason, _)| self.note_fixed(&target, reason, &window));
                let words = early.words(early.taken);
                let new_text = format!("{}{shown}", self.words_text(words, &now));
                (words, new_text, noted, None)
            }
        };
        // Отмена возвращает то, что человек набрал сам; доступна, если после слова стоит
        // печатный символ (не Enter).
        self.undo = (!sep.is_empty()).then(|| UndoLog {
            backspaces: new_text.chars().count() + sep.len(),
            keys: words
                .iter()
                .flatten()
                .chain(&self.buf)
                .copied()
                .chain([key])
                .collect(),
            text: format!("{}{typed}{sep}", self.words_text(words, &early.from)),
            from: early.from.clone(),
            word: core_of(&typed).to_lowercase(),
            app: early.app.clone(),
            at,
            noted,
        });
        action
    }

    /// Записать язык исправленного слова в память окна. Язык окна определяют только
    /// однозначные слова: исправление, выбранное по самому предпочтению, его не подкрепляет.
    fn note_fixed(
        &mut self,
        target: &Candidate,
        reason: Reason,
        window: &WindowKey,
    ) -> Option<WindowKey> {
        match (&target.lang, reason) {
            (Some(lang), Reason::CorrectedByDictionary | Reason::CorrectedByNgram) => {
                self.note_language(window, lang.clone());
                self.note_evident(window, lang.clone());
                Some(window.clone())
            }
            _ => None,
        }
    }

    fn retype_active(&self, at: Millis) -> bool {
        self.retype
            .is_some_and(|since| at.saturating_sub(since) <= self.config.retype_timeout_ms)
    }

    /// Клавиша знака заканчивает слово (FR-01): в текущей раскладке она не буква и хотя бы в
    /// одной включённой раскладке даёт знак препинания (русская точка в EN выглядит как «/»,
    /// вопросительный знак — как «&»). Если сейчас это буква, человек, скорее всего, продолжает
    /// слово («шею» не превращаем в `it.` на полпути): решаем на пробеле.
    fn sign_ends_word(&self, key: TypedKey) -> bool {
        let is_sign = |t: Option<String>| {
            t.is_some_and(|t| {
                let mut cs = t.chars();
                matches!((cs.next(), cs.next()), (Some(c), None) if TRIGGER_PUNCTUATION.contains(&c))
            })
        };
        let typed = self
            .layout
            .as_ref()
            .and_then(|l| self.catalog.translate(l, key.pos, key.mods()));
        let letter_now = typed
            .as_deref()
            .is_some_and(|t| t.chars().any(char::is_alphabetic));
        !letter_now
            && (is_sign(typed)
                || self
                    .config
                    .layouts
                    .iter()
                    .any(|l| is_sign(self.catalog.translate(l, key.pos, key.mods()))))
    }

    /// Что клавиша знака даёт в исходной и в новой раскладке. `None`: решать рано — в новой
    /// раскладке эта клавиша буква, слово ещё не закончено (`cgfcb,` → «спасиб»); вернёмся к нему
    /// на следующем разделителе.
    fn sign_texts(
        &self,
        from: &LayoutId,
        to: &LayoutId,
        key: TypedKey,
    ) -> Option<(String, String)> {
        let old = self.catalog.translate(from, key.pos, key.mods())?;
        let new = self.catalog.translate(to, key.pos, key.mods())?;
        if new.chars().any(char::is_alphabetic) {
            return None;
        }
        Some((old, new))
    }

    /// На какие клавиши ядро ответит действием, если нажать их следующими в момент `at`
    /// (см. `Armed`). Состояние не меняется.
    pub fn armed(&self, at: Millis, field: Option<&FieldInfo>) -> Armed {
        let mut out = Armed::default();
        if self.retype_active(at) || field.is_some_and(|f| f.is_password) {
            return out;
        }
        out.undo = self.config.undo_with_backspace
            && self
                .undo
                .as_ref()
                .is_some_and(|u| at.saturating_sub(u.at) <= self.config.undo_ttl_ms);
        if self.buf.is_empty() {
            return out;
        }
        if self.early.is_some() {
            // Начало слова уже исправлено: на разделителе возможна только смена на другую
            // раскладку той же письменности, знаки решения не запускают.
            out.separators = self.early_again(field);
            return out;
        }
        if let Some(ctx) = self.early_ctx(field) {
            for scan in crate::layouts::printable_scans() {
                // До словарей доходят только клавиши, дающие сейчас строчную букву: другие
                // раннего исправления не запускают (ADR-038). Строчную букву клавиша даёт без
                // Shift и Caps Lock или с обоими сразу; ответ для обоих случаев один.
                let key = |on: bool| TypedKey {
                    pos: KeyPos {
                        scan,
                        extended: false,
                    },
                    shift: on,
                    caps: on,
                };
                let same = |a: TypedKey, b: TypedKey| {
                    self.config.layouts.iter().all(|l| {
                        self.catalog.translate(l, a.pos, a.mods())
                            == self.catalog.translate(l, b.pos, b.mods())
                    })
                };
                let (plain, both) = (key(false), key(true));
                let fires =
                    self.small_letter_here(plain) && self.early_target(&ctx, plain).is_some();
                if fires {
                    out.keys.push(plain);
                }
                if self.small_letter_here(both)
                    && if same(plain, both) {
                        fires
                    } else {
                        self.early_target(&ctx, both).is_some()
                    }
                {
                    out.keys.push(both);
                }
            }
        }
        let (Ok((_, target, _, _)), Some(from)) = (self.evaluate(field), self.layout.as_ref())
        else {
            return out;
        };
        out.separators = true;
        if self.buf.len() == 1 {
            // Одна буква и знак после неё — чаще инициал или сокращение («Ф.», «э.»), чем слово.
            return out;
        }
        for scan in crate::layouts::printable_scans() {
            for (shift, caps) in [(false, false), (true, false), (false, true), (true, true)] {
                let key = TypedKey {
                    pos: KeyPos {
                        scan,
                        extended: false,
                    },
                    shift,
                    caps,
                };
                if self.sign_ends_word(key) && self.sign_texts(from, &target.layout, key).is_some()
                {
                    out.keys.push(key);
                }
            }
        }
        out
    }

    /// Проверить накопленное слово перед клавишей `key`. `is_separator`: пробел, Tab или Enter
    /// (иначе — знак препинания; тогда пропуски в диагностику не пишутся, слово ещё не закончено).
    fn try_correct(
        &mut self,
        key: TypedKey,
        is_separator: bool,
        at: Millis,
        field: Option<&FieldInfo>,
    ) -> Option<Action> {
        let keys = self.buf.len();
        if keys == 0 {
            // Второй пробел подряд: между словами уже не один пробел.
            self.forget_pending();
            return None;
        }
        if self.retype.is_some() {
            // Клавиша дошла до ядра раньше `RetypeDone`: второе действие подряд не выдаём.
            if is_separator {
                self.log(at, Reason::RetypePending, keys);
                self.forget_pending();
            }
            return None;
        }
        if self.early.is_some() {
            // Знак после слова, начало которого уже исправлено, ничего не решает: слово
            // проверяется заново на разделителе.
            return is_separator
                .then(|| self.finish_early(key, at, field))
                .flatten();
        }
        let window = Self::window_key(field);
        let (cur_text, target, reason, app) = match self.evaluate(field) {
            Ok(x) => x,
            Err(r) => {
                if is_separator {
                    self.log(at, r, keys);
                    if self.word_off {
                        self.remember_word(field);
                    } else {
                        self.note_kept_word(field, &window);
                    }
                    self.keep_pending(key, r);
                }
                return None;
            }
        };
        if !is_separator && keys == 1 {
            // См. `armed`: одна буква перед знаком не исправляется.
            return None;
        }
        let from = self.layout.clone()?;
        // Что стояло бы после слова без нас и что будет стоять теперь.
        let (after_text, old_sep, new_sep) = if is_separator {
            let s = match key.pos.scan {
                scan::SPACE => " ",
                scan::TAB => "\t",
                _ => "",
            };
            (None, s.to_string(), s.to_string())
        } else {
            let (old, new) = self.sign_texts(&from, &target.layout, key)?;
            if reason == Reason::CorrectedNumeral && old != new {
                // Знак после римского числа набран по-русски («ЧШЧ,»): в латинской раскладке
                // эта клавиша дала бы другой знак (`XIX?`). Такое число не трогаем (ADR-040).
                return None;
            }
            (Some(new.clone()), old, new)
        };
        // Короткие слова прямо перед этим, оставленные как есть, исправляются вместе с ним.
        let (pre_keys, pre_old, pre_new) = self.take_pending(&from, &target.layout, field, &app);
        self.after_number = false;
        for word in pre_keys.split(|k| k.pos.scan == scan::SPACE) {
            if !word.is_empty() {
                self.log(at, Reason::CorrectedWithNext, word.len());
            }
        }
        self.log(at, reason, keys);
        let noted = self.note_fixed(&target, reason, &window);
        // После римского числа текст продолжается на прежнем языке (ADR-040).
        // Язык текста — тот, на котором написаны последние слова окна; если он не ясен, язык
        // раскладки, которая была до числа.
        self.after_numeral = (reason == Reason::CorrectedNumeral)
            .then(|| {
                self.recent(&window)
                    .or_else(|| self.catalog.language(&from))
            })
            .flatten();
        self.numeral_fresh = self.after_numeral.is_some();
        // Отмена доступна, только если после слова стоит печатный символ (не Enter).
        let word_keys: Vec<TypedKey> = pre_keys.iter().chain(&self.buf).copied().collect();
        let new_text = format!("{pre_new}{}", target.text);
        self.undo = (!old_sep.is_empty()).then(|| UndoLog {
            backspaces: new_text.chars().count() + new_sep.chars().count(),
            keys: word_keys.iter().copied().chain([key]).collect(),
            text: format!("{pre_old}{cur_text}{old_sep}"),
            from,
            word: core_of(&cur_text).to_lowercase(),
            app,
            at,
            noted,
        });
        self.generation = self.generation.next();
        self.begin_retype(target.layout.clone(), at);
        Some(Action::Correct {
            backspaces: pre_old.chars().count() + cur_text.chars().count(),
            set_layout: target.layout,
            keys: word_keys,
            after: key,
            text: new_text,
            after_text,
        })
    }

    /// Слово оставлено как есть перед пробелом `key`. Если оно короткое и оставлено из-за
    /// сомнения в самом слове, запоминаем его клавиши: возможно, его исправит следующее слово.
    fn keep_pending(&mut self, key: TypedKey, reason: Reason) {
        let number = reason == Reason::HasDigits && key.pos.scan == scan::SPACE;
        self.keep_pending_word(key, reason);
        self.after_number = number;
    }

    /// Забыть короткие слова, оставленные перед текущим, и то, что перед ним стояло число.
    fn forget_pending(&mut self) {
        self.pending.clear();
        self.after_number = false;
    }

    fn keep_pending_word(&mut self, key: TypedKey, reason: Reason) {
        let doubt = matches!(
            reason,
            Reason::CurrentIsWord
                | Reason::TooShort
                | Reason::NotConfident
                | Reason::Ambiguous
                | Reason::LooksLikeTypo
        );
        if !doubt || key.pos.scan != scan::SPACE || self.buf.len() > PENDING_KEYS {
            self.forget_pending();
            return;
        }
        let mut word = self.buf.clone();
        word.push(key);
        self.pending.push(word);
        if self.pending.len() > PENDING_WORDS {
            self.pending.remove(0);
        }
    }

    /// Забрать короткие слова перед текущим, которые в раскладке `to` дают настоящие слова, а в
    /// `from` словами не были. Возвращает их клавиши (с пробелами), текст, который сейчас стоит
    /// в поле, и текст, который получится.
    fn take_pending(
        &mut self,
        from: &LayoutId,
        to: &LayoutId,
        field: Option<&FieldInfo>,
        app: &str,
    ) -> (Vec<TypedKey>, String, String) {
        let pending = std::mem::take(&mut self.pending);
        let n = self.pending_count(&pending, from, to, field, app);
        let words = &pending[pending.len() - n..];
        (
            words.iter().flatten().copied().collect(),
            self.words_text(words, from),
            self.words_text(words, to),
        )
    }

    /// Сколько последних слов из `pending` исправляется вместе со словом, исправленным из `from`
    /// в `to`. Цепочка идёт от текущего слова назад до первого слова, которое исправлять нельзя.
    fn pending_count(
        &self,
        pending: &[Vec<TypedKey>],
        from: &LayoutId,
        to: &LayoutId,
        field: Option<&FieldInfo>,
        app: &str,
    ) -> usize {
        let strict = self.manual_word
            || self
                .config
                .strict_apps
                .iter()
                .any(|x| x.to_lowercase() == app);
        if strict || field.is_none() {
            return 0;
        }
        let render = |layout: &LayoutId, keys: &[TypedKey]| -> Option<String> {
            let mut s = String::new();
            for k in keys {
                s.push_str(&self.catalog.translate(layout, k.pos, k.mods())?);
            }
            Some(s)
        };
        // `seen` — сколько слов подряд годится, `take` — до самого дальнего из них, которое
        // при этом меняется: слова, одинаковые в обеих раскладках, перенабирать незачем.
        let (mut seen, mut take) = (0, 0);
        for word in pending.iter().rev() {
            let letters = &word[..word.len() - 1];
            let (Some(old), Some(new)) = (render(from, letters), render(to, letters)) else {
                break;
            };
            let changes = old != new;
            let remembered = self
                .remembered
                .contains(&(app.to_string(), core_of(&old).to_lowercase()));
            let cur = Candidate {
                layout: from.clone(),
                lang: self.catalog.language(from),
                text: old,
            };
            let target = Candidate {
                layout: to.clone(),
                lang: self.catalog.language(to),
                text: new,
            };
            if remembered || !self.classifier.retro_ok(&cur, &target) {
                break;
            }
            seen += 1;
            if changes {
                take = seen;
            }
        }
        take
    }

    /// Текст коротких слов (каждое с пробелом после него) в раскладке `layout`.
    fn words_text(&self, words: &[Vec<TypedKey>], layout: &LayoutId) -> String {
        let mut s = String::new();
        for word in words {
            for k in &word[..word.len() - 1] {
                if let Some(t) = self.catalog.translate(layout, k.pos, k.mods()) {
                    s.push_str(&t);
                }
            }
            s.push(' ');
        }
        s
    }

    /// Слово оставлено как есть: если оно — слово языка текущей раскладки, это тоже свидетельство
    /// о языке окна. В пароле и при отключённой автоматике ничего не запоминаем.
    fn note_kept_word(&mut self, field: Option<&FieldInfo>, key: &WindowKey) {
        if !self.config.enabled
            || self.poisoned
            || self.glued
            || field.is_none_or(|f| f.is_password)
        {
            return;
        }
        let Some(layout) = self.layout.clone() else {
            return;
        };
        let (Some(lang), Some(text)) = (self.catalog.language(&layout), self.render(&layout))
        else {
            return;
        };
        let cur = Candidate {
            lang: Some(lang),
            layout: layout.clone(),
            text,
        };
        let cands = self.candidates(&layout, field, |l| self.render(l));
        // Память окна для выбора между письменностями ведётся как раньше (ADR-024): слово языка
        // текущей раскладки, пусть и общее с соседним («там», «не»). Память для спора русского
        // и украинского — отдельно, в неё идут только слова с ясным языком (ADR-040).
        if let Some(lang) = self.classifier.evident_language(&cur, &cands) {
            self.note_evident(key, lang);
        }
        if let Some(lang) = cur.lang.filter(|l| self.classifier.is_word(l, &cur.text)) {
            self.note_language(key, lang);
        }
    }

    /// Язык, на котором написаны два последних слова окна с ясным языком (ADR-040). Считаются
    /// только слова, набранные при нынешней раскладке: то, что было до её смены (нами или
    /// человеком), о нынешнем тексте не говорит — иначе после перехода на другой язык память
    /// тянула бы слова обратно. После того как человек сам переключил раскладку в этом поле,
    /// не используется вовсе: он выбрал язык сам.
    fn recent(&self, key: &WindowKey) -> Option<String> {
        let need = self.classifier.thresholds.context_words;
        if self.manual_lock || self.stint < need {
            return None;
        }
        let (_, words) = self.evident.iter().find(|(k, _)| k == key)?;
        let mut last = words.iter().rev().take(need);
        let lang = last.next()?;
        (words.len() >= need && last.all(|l| l == lang)).then(|| lang.clone())
    }

    /// Слово, раннее исправление которого человек отменил, закончено: запомнить его целиком
    /// как «не трогать» в этой программе.
    fn remember_word(&mut self, field: Option<&FieldInfo>) {
        let app = field.map_or(String::new(), |f| f.app.to_lowercase());
        if let Some(text) = self.layout.clone().and_then(|l| self.render(&l)) {
            self.remembered.insert((app, core_of(&text).to_lowercase()));
        }
    }

    /// Решение по накопленному слову: `Ok((что набрано, во что исправить, причина, приложение))`
    /// или причина пропуска.
    fn evaluate(
        &self,
        field: Option<&FieldInfo>,
    ) -> Result<(String, Candidate, Reason, String), Reason> {
        let (layout, _, _) = self.admit(field)?;
        self.evaluate_from(layout, field)
    }

    /// Можно ли сейчас исправлять в этом поле: `Ok((текущая раскладка, приложение, строгий ли
    /// порог))` или причина пропуска.
    fn admit(&self, field: Option<&FieldInfo>) -> Result<(LayoutId, String, bool), Reason> {
        if !self.config.enabled {
            return Err(Reason::Disabled);
        }
        if self.config.paused {
            return Err(Reason::Paused);
        }
        let layout = self.layout.clone().ok_or(Reason::NoLayoutInfo)?;
        let app = match field {
            Some(f) => {
                if f.is_password {
                    return Err(Reason::PasswordField);
                }
                if f.is_read_only {
                    return Err(Reason::ReadOnlyField);
                }
                if f.ime_composing {
                    return Err(Reason::ImeComposing);
                }
                if f.elevated {
                    return Err(Reason::ElevatedWindow);
                }
                let a = f.app.to_lowercase();
                if self
                    .config
                    .excluded_apps
                    .iter()
                    .any(|x| x.to_lowercase() == a)
                {
                    return Err(Reason::ExcludedApp);
                }
                a
            }
            None => {
                if !self.config.allow_unknown_field {
                    return Err(Reason::UnknownField);
                }
                String::new()
            }
        };
        if self.poisoned {
            return Err(Reason::DeadKey);
        }
        if self.glued {
            return Err(Reason::ContinuedWord);
        }
        if self.manual_word && !self.config.fix_obvious_when_locked {
            return Err(Reason::ManualLayout);
        }
        if self.word_off {
            return Err(Reason::RememberedByUser);
        }
        let strict_app = self
            .config
            .strict_apps
            .iter()
            .any(|x| x.to_lowercase() == app);
        Ok((layout, app, strict_app || self.manual_word))
    }

    /// Те же клавиши в остальных включённых раскладках, по порядку предпочтения окна.
    fn candidates(
        &self,
        layout: &LayoutId,
        field: Option<&FieldInfo>,
        render: impl Fn(&LayoutId) -> Option<String>,
    ) -> Vec<Candidate> {
        let mut others: Vec<&LayoutId> = self
            .config
            .layouts
            .iter()
            .filter(|l| *l != layout)
            .collect();
        let key = Self::window_key(field);
        others.sort_by_key(|l| self.preference(l, &key));
        others
            .into_iter()
            .filter_map(|l| {
                Some(Candidate {
                    layout: l.clone(),
                    lang: self.catalog.language(l),
                    text: render(l)?,
                })
            })
            .collect()
    }

    /// Решение по накопленному слову так, как если бы в поле оно стояло в раскладке `layout`.
    fn evaluate_from(
        &self,
        layout: LayoutId,
        field: Option<&FieldInfo>,
    ) -> Result<(String, Candidate, Reason, String), Reason> {
        let (_, app, strict) = self.admit(field)?;
        let cur_text = self.render(&layout).ok_or(Reason::DeadKey)?;
        let key = Self::window_key(field);
        let cands = self.candidates(&layout, field, |l| self.render(l));
        let cur = Candidate {
            lang: self.catalog.language(&layout),
            layout,
            text: cur_text.clone(),
        };
        let word_key = core_of(&cur_text).to_lowercase();
        if self.remembered.contains(&(app.clone(), word_key)) {
            return Err(Reason::RememberedByUser);
        }
        let leaning = self.leaning(&key, cur.lang.as_deref());
        let recent = self.recent(&key);
        let ctx = WindowCtx {
            steady: self.steady(&key, cur.lang.as_deref()),
            leaning: leaning.as_deref(),
            after_number: self.after_number,
            recent: recent.as_deref(),
            expect: self.after_numeral.as_deref(),
        };
        match self.classifier.decide_in(&cur, &cands, strict, ctx) {
            Verdict::Keep(r) => Err(r),
            Verdict::Switch { candidate, reason } => {
                Ok((cur_text, cands[candidate].clone(), reason, app))
            }
        }
    }

    /// Слово буфера в указанной раскладке; `None`, если какая-то клавиша не даёт символ.
    fn render(&self, layout: &LayoutId) -> Option<String> {
        let mut s = String::new();
        for k in &self.buf {
            s.push_str(&self.catalog.translate(layout, k.pos, k.mods())?);
        }
        Some(s)
    }
}
