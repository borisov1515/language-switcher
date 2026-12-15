//! Чтение текста у места ввода (функция 2; ADR-011, ADR-039): текст в самом поле, видимый
//! текст над ним через UI Automation, запасной путь — распознавание с экрана. Отдельный поток:
//! чужое окно может не отвечать, и тогда поток бросается, а вместо него создаётся новый
//! (ADR-003).
//!
//! Порядок одного чтения.
//! 1. Элемент с фокусом. Поле пароля не читается вовсе; кнопка, пункт меню, строка списка —
//!    не место набора, ответ `NotText`. Строка списка, под которым лежит поле сообщения,
//!    заменяется этим полем; без такого поля она не место набора, даже если программа
//!    заявляет у неё изменяемое значение (Qt).
//! 2. Текст в самом поле у каретки (`Source::Field`): черновик сообщения или документ.
//! 3. Видимый текст окна над полем в его столбце (`Source::Near`). Сначала в ближайшем
//!    предке поля, который заметно выше него, затем во всём окне.
//! 4. Распознавание с экрана (`Source::Screen`), только если программа текст не отдаёт
//!    (правило — `nearby::screen_shot`).
//!
//! Правила отбора строк, областей и распознавателя вызовов ОС не содержат и лежат в
//! `nearby.rs`; снимок и распознавание — в `ocr.rs`.
//!
//! Конфиденциальность: прочитанный текст и снимок экрана живут только в памяти этого потока
//! на время одного запроса. Наружу уходит `ContextAnswer`: код языка, числа и отпечаток чата.
//! В журналы и на диск текст не попадает (NFR-06).

use crate::engine::{context_trace as trace, ContextAnswer, ContextRequest, ContextStatus, Focus};
use crate::nearby::{self, Node, Place, Rect, Seen};
use crate::ocr;
use ls_core::chat::{Print, Reading, Source};
use ls_core::classifier::Classifier;
use ls_core::langdetect::{detect, detect_screen, Detection, Outcome};
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, POINT, RECT, VARIANT_FALSE};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::Variant::{VARIANT, VT_BOOL};
use windows::Win32::UI::Accessibility::{
    AutomationElementMode_None, CUIAutomation, IUIAutomation, IUIAutomationCacheRequest,
    IUIAutomationCondition, IUIAutomationElement, IUIAutomationLegacyIAccessiblePattern,
    IUIAutomationTextPattern, IUIAutomationTreeWalker, IUIAutomationValuePattern,
    TextPatternRangeEndpoint_End, TextPatternRangeEndpoint_Start, TextUnit_Character,
    TreeScope_Children, TreeScope_Descendants, UIA_BoundingRectanglePropertyId,
    UIA_ControlTypePropertyId, UIA_IsOffscreenPropertyId, UIA_LegacyIAccessiblePatternId,
    UIA_NamePropertyId, UIA_NativeWindowHandlePropertyId, UIA_TextPatternId, UIA_ValuePatternId,
};
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

/// Поток считается зависшим, если одно чтение выполняется дольше. Чтение с распознаванием
/// длиннее запроса о поле (`inspect.rs`), поэтому предел больше.
const STUCK_AFTER: Duration = Duration::from_millis(3000);
/// Первое обращение к UI Automation и первое распознавание в процессе бывают долгими (ADR-033,
/// «Разогрев UI Automation»): пока не выполнено первое чтение, поток зависшим не считается.
const WARMUP_LIMIT: Duration = Duration::from_secs(20);
/// Сколько времени после чтения элемента с фокусом можно тратить на UI Automation. Вызов,
/// который уже идёт, прервать нельзя: предел проверяется перед каждым следующим шагом.
const UIA_BUDGET: Duration = Duration::from_millis(400);
/// Просмотр всего окна после просмотра ближайшего предка начинается, только если прошло меньше.
const WINDOW_SEARCH_BEFORE: Duration = Duration::from_millis(200);
/// Просмотр всего окна, занявший столько и больше, в этом окне больше не повторяется: один
/// запрос прервать нельзя (Telegram Desktop 10 декабря: 7 тысяч элементов, больше секунды).
const SLOW_WINDOW: Duration = Duration::from_millis(300);
/// Сколько окон с долгим просмотром помнится.
const SLOW_WINDOWS: usize = 32;
/// Подъём по предкам поля прекращается, если занял больше.
const WALK_BUDGET: Duration = Duration::from_millis(150);
/// Поиск поля сообщения под списком (`Uia::field_below`): не дольше, не больше стольких
/// запросов «дети элемента», не выше стольких предков списка, не глубже стольких уровней под
/// предком, не больше стольких детей одного элемента.
const FIELD_SEARCH: Duration = Duration::from_millis(120);
const FIELD_SEARCH_CALLS: usize = 24;
const FIELD_SEARCH_UP: usize = 4;
const FIELD_SEARCH_DOWN: usize = 3;
const FIELD_SEARCH_CHILDREN: i32 = 64;
/// Список ищется не дальше стольких предков элемента с фокусом.
const LIST_WITHIN: usize = 3;
/// Поиск, не нашедший поля под списком, столько времени для того же списка не повторяется
/// (прогон app5 в ВМ: в Проводнике каждое чтение на строке списка файлов стало дольше на
/// 100 мс). Срок короткий: под тем же списком поле может появиться (в Telegram после канала,
/// куда писать нельзя, открыт обычный чат).
const NO_FIELD_FOR: Duration = Duration::from_secs(10);
/// Сколько таких списков помнится.
const NO_FIELD_LISTS: usize = 16;
/// Сколько времени самое большее ищется страница среди предков элемента без места ввода.
const PAGE_SEARCH: Duration = Duration::from_millis(60);
/// Сколько предков поля просматривается самое большее.
const MAX_DEPTH: usize = 48;
/// Сколько видимых элементов одной области разбирается самое большее (последние по порядку
/// документа: они ближе к полю ввода).
const MAX_NODES: i32 = 5000;
/// Текст поля: столько знаков до каретки, столько после и столько всего.
const FIELD_BACK: i32 = 400;
const FIELD_FORWARD: i32 = 200;
const FIELD_CHARS: i32 = 600;
/// Абзацы документа, который отдаёт текст только по абзацам (`Uia::paragraph_text`): не больше
/// стольких соседей с каждой стороны и не дольше стольких миллисекунд на всех.
const PARAGRAPHS_NEAR: usize = 8;
const PARAGRAPH_SEARCH: Duration = Duration::from_millis(60);
/// Меньше стольких букв язык не определяется: в поле, над полем, на снимке.
const FIELD_LETTERS: u32 = 20;
const NEAR_LETTERS: u32 = 40;
const SCREEN_LETTERS: u32 = 40;

struct Job {
    focus: Focus,
    req: ContextRequest,
}

type OnAnswer = Arc<dyn Fn(ContextAnswer) + Send + Sync>;

/// Рабочий поток и то, по чему видно его состояние.
struct Worker {
    tx: Sender<Job>,
    /// Когда поток начал текущее чтение (мс от `epoch`, 0 — свободен).
    busy_since: Arc<AtomicU64>,
    /// Поток брошен: начатое он закончит, новых чтений не начнёт.
    dropped: Arc<AtomicBool>,
}

pub struct ContextReader {
    worker: Worker,
    on_answer: OnAnswer,
    classifier: Arc<Classifier>,
    epoch: Instant,
    /// Первое чтение в процессе выполнено: дальше действует предел `STUCK_AFTER`.
    warm: Arc<AtomicBool>,
    /// Сколько раз поток пришлось заменить.
    pub respawns: u32,
}

fn millis(since: Instant) -> u32 {
    u32::try_from(since.elapsed().as_millis()).unwrap_or(u32::MAX)
}

fn wide(text: &[u16]) -> String {
    String::from_utf16_lossy(text)
}

fn rect_of(rect: windows::core::Result<RECT>) -> Option<Rect> {
    let r = rect.ok()?;
    Some(Rect::new(r.left, r.top, r.right, r.bottom)).filter(|r| !r.is_empty())
}

fn focused(uia: &IUIAutomation) -> Option<IUIAutomationElement> {
    unsafe { uia.GetFocusedElement().ok() }
}

fn is_password(el: &IUIAutomationElement) -> Option<bool> {
    unsafe { el.CurrentIsPassword().ok().map(|b| b.as_bool()) }
}

fn control_type(el: &IUIAutomationElement) -> u32 {
    unsafe { el.CurrentControlType().map_or(0, |t| t.0 as u32) }
}

/// У элемента есть значение, которое можно менять. Само значение не читается.
fn editable_value(el: &IUIAutomationElement) -> bool {
    unsafe {
        el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
            .and_then(|value| value.CurrentIsReadOnly())
            .is_ok_and(|read_only| !read_only.as_bool())
    }
}

/// Текст у каретки: до `FIELD_BACK` знаков перед ней и до `FIELD_FORWARD` после.
fn caret_text(pattern: &IUIAutomationTextPattern) -> Option<String> {
    unsafe {
        let ranges = pattern.GetSelection().ok()?;
        if ranges.Length().ok()? < 1 {
            return None;
        }
        // Изменение границ относится к этому объекту: выделение в программе не меняется.
        let range = ranges.GetElement(0).ok()?;
        let _ = range.MoveEndpointByUnit(
            TextPatternRangeEndpoint_Start,
            TextUnit_Character,
            -FIELD_BACK,
        );
        let _ = range.MoveEndpointByUnit(
            TextPatternRangeEndpoint_End,
            TextUnit_Character,
            FIELD_FORWARD,
        );
        // Не дальше границ самого поля: браузер считает знаки по всей странице, и без этого
        // в «текст поля» попали бы подписи и сообщения рядом с ним.
        if let Ok(all) = pattern.DocumentRange() {
            let (start, end) = (TextPatternRangeEndpoint_Start, TextPatternRangeEndpoint_End);
            if range
                .CompareEndpoints(start, &all, start)
                .is_ok_and(|c| c < 0)
            {
                let _ = range.MoveEndpointByRange(start, &all, start);
            }
            if range.CompareEndpoints(end, &all, end).is_ok_and(|c| c > 0) {
                let _ = range.MoveEndpointByRange(end, &all, end);
            }
        }
        range.GetText(FIELD_CHARS).ok().map(|text| wide(&text))
    }
}

/// Текст в самом поле: у каретки, иначе начало документа, иначе значение простого поля.
/// `None` — поле текст не отдаёт. Вызывать только после проверки, что это не пароль.
fn field_text(el: &IUIAutomationElement) -> Option<String> {
    unsafe {
        if let Ok(pattern) = el.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) {
            let text = caret_text(&pattern)
                .filter(|text| !text.trim().is_empty())
                .or_else(|| {
                    let all = pattern.DocumentRange().ok()?;
                    all.GetText(FIELD_CHARS).ok().map(|text| wide(&text))
                });
            if text.is_some() {
                return text;
            }
        }
        let value: IUIAutomationValuePattern = el.GetCurrentPatternAs(UIA_ValuePatternId).ok()?;
        let value = wide(&value.CurrentValue().ok()?);
        Some(nearby::tail_chars(&value, FIELD_CHARS as usize).to_string())
    }
}

/// Значение элемента по старому интерфейсу доступности (MSAA). `None` — такого интерфейса у
/// элемента нет. Вызывать только после проверки, что это не пароль.
fn legacy_value(el: &IUIAutomationElement) -> Option<String> {
    unsafe {
        let legacy: IUIAutomationLegacyIAccessiblePattern = el
            .GetCurrentPatternAs(UIA_LegacyIAccessiblePatternId)
            .ok()?;
        let value = wide(&legacy.CurrentValue().ok()?);
        Some(nearby::tail_chars(&value, FIELD_CHARS as usize).to_string())
    }
}

/// Рабочая область окна верхнего уровня в точках экрана.
fn window_rect(top: HWND) -> Option<Rect> {
    if top.0.is_null() {
        return None;
    }
    unsafe {
        let mut client = RECT::default();
        GetClientRect(top, &mut client).ok()?;
        let mut a = POINT {
            x: client.left,
            y: client.top,
        };
        let mut b = POINT {
            x: client.right,
            y: client.bottom,
        };
        if !ClientToScreen(top, &mut a).as_bool() || !ClientToScreen(top, &mut b).as_bool() {
            return None;
        }
        // У окна с письмом справа налево стороны меняются местами.
        Some(Rect::new(
            a.x.min(b.x),
            a.y.min(b.y),
            a.x.max(b.x),
            a.y.max(b.y),
        ))
        .filter(|r| !r.is_empty())
    }
}

/// Масштаб окна в процентах (100 — без увеличения).
fn scale_of(top: HWND) -> u32 {
    match unsafe { GetDpiForWindow(top) } {
        0 => 100,
        dpi => dpi * 100 / 96,
    }
}

/// Значение «нет» для условия поиска.
fn variant_false() -> VARIANT {
    let mut value = VARIANT::default();
    unsafe {
        let inner = &mut *value.Anonymous.Anonymous;
        inner.vt = VT_BOOL;
        inner.Anonymous.boolVal = VARIANT_FALSE;
    }
    value
}

fn reading(found: Detection, source: Source, print: Print) -> Reading {
    Reading {
        lang: found.lang,
        source: Some(source),
        letters: found.letters,
        outcome: found.outcome,
        print,
        shape: found.shape,
    }
}

/// Область поиска текста над полем.
struct Scope {
    el: IUIAutomationElement,
    /// Это всё окно верхнего уровня.
    window: bool,
}

/// UI Automation в рабочем потоке и заготовки запросов к ней.
struct Uia {
    uia: IUIAutomation,
    walker: Option<IUIAutomationTreeWalker>,
    /// Что читать у предков поля: прямоугольник и окно.
    up: Option<IUIAutomationCacheRequest>,
    /// Что читать у элементов окна одним запросом: тип, прямоугольник, имя.
    find: Option<IUIAutomationCacheRequest>,
    /// Условие поиска: элемент виден на экране.
    visible: Option<IUIAutomationCondition>,
    /// Как идёт текущее чтение: биты `trace`, тип элемента с фокусом и код последней ошибки.
    /// Окна, просмотр которых целиком оказался долгим (`SLOW_WINDOW`).
    slow: Vec<isize>,
    /// Списки, под которыми поле сообщения недавно не нашлось: окно, видимая часть списка,
    /// время поиска (`NO_FIELD_FOR`).
    no_field: RefCell<Vec<(isize, Rect, Instant)>>,
    /// Последний поиск поля под списком оборван по времени (`FIELD_SEARCH`): есть ли поле,
    /// осталось неизвестно. Предел по числу запросов сюда не входит: он от времени не зависит.
    search_late: Cell<bool>,
    /// Только числа, для журнала диагностики.
    trace: Cell<u32>,
    kind: Cell<u32>,
    err: Cell<u32>,
}

impl Uia {
    fn new() -> Option<Uia> {
        let uia: IUIAutomation =
            unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()? };
        let mut out = Uia {
            uia,
            walker: None,
            up: None,
            find: None,
            visible: None,
            slow: Vec::new(),
            no_field: RefCell::new(Vec::new()),
            search_late: Cell::new(false),
            trace: Cell::new(0),
            kind: Cell::new(0),
            err: Cell::new(0),
        };
        out.build_tools();
        Some(out)
    }

    /// Создать заготовки запросов, которых ещё нет. В ВМ 9 декабря один запуск программы из
    /// пяти читал только само поле до конца своей работы: поиск над полем не начинался ни в
    /// одном окне. Заготовки создавались один раз при запуске потока, и неудача тогда
    /// оставалась навсегда. Теперь недостающее создаётся заново перед каждым чтением.
    fn build_tools(&mut self) {
        unsafe {
            if self.walker.is_none() {
                self.walker = self.keep(self.uia.ControlViewWalker());
            }
            if self.up.is_none() {
                self.up = self.keep(self.uia.CreateCacheRequest()).filter(|cache| {
                    self.keep(cache.AddProperty(UIA_BoundingRectanglePropertyId))
                        .is_some()
                        && self
                            .keep(cache.AddProperty(UIA_NativeWindowHandlePropertyId))
                            .is_some()
                        && self
                            .keep(cache.AddProperty(UIA_ControlTypePropertyId))
                            .is_some()
                });
            }
            if self.find.is_none() {
                // Элементы окна нужны только как набор прочитанных свойств: связь с
                // программой для каждого из них не держится.
                self.find = self.keep(self.uia.CreateCacheRequest()).filter(|cache| {
                    self.keep(cache.AddProperty(UIA_ControlTypePropertyId))
                        .is_some()
                        && self
                            .keep(cache.AddProperty(UIA_BoundingRectanglePropertyId))
                            .is_some()
                        && self.keep(cache.AddProperty(UIA_NamePropertyId)).is_some()
                        && self
                            .keep(cache.SetAutomationElementMode(AutomationElementMode_None))
                            .is_some()
                });
            }
            if self.visible.is_none() {
                self.visible = self.keep(
                    self.uia
                        .CreatePropertyCondition(UIA_IsOffscreenPropertyId, &variant_false())
                        .or_else(|_| self.uia.CreateTrueCondition()),
                );
            }
        }
    }

    fn tools_ready(&self) -> bool {
        self.walker.is_some() && self.up.is_some() && self.find.is_some() && self.visible.is_some()
    }

    fn mark(&self, bit: u32) {
        self.trace.set(self.trace.get() | bit);
    }

    /// Результат обращения к UI Automation; код ошибки запоминается для журнала.
    fn keep<T>(&self, result: windows::core::Result<T>) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(e) => {
                self.err.set(e.code().0 as u32);
                None
            }
        }
    }

    /// Текст документа, который отдаёт его только по абзацам и только старым интерфейсом
    /// доступности: LibreOffice Writer (замеры в ВМ 13 декабря: у абзаца с курсором нет ни
    /// текста, ни значения UI Automation, а экран над ним читается с ошибками и вместе с
    /// панелями программы). Берётся значение элемента с фокусом и его соседей того же типа,
    /// если все они лежат прямо в документе. Сосед другого типа не читается: у ссылки на
    /// странице значением служит адрес. `None` — это не такой абзац или текста нет.
    fn paragraph_text(
        &self,
        el: &IUIAutomationElement,
        kind: u32,
        nodes: &mut u32,
    ) -> Option<String> {
        let walker = self.walker.as_ref()?;
        let clock = Instant::now();
        unsafe {
            let parent = walker.GetParentElement(el).ok()?;
            *nodes += 1;
            if control_type(&parent) != nearby::kind::DOCUMENT {
                return None;
            }
            let own = legacy_value(el)?;
            let mut chars = own.chars().count();
            let mut around = |forward: bool| -> Vec<String> {
                let mut found = Vec::new();
                let mut cur = el.clone();
                for _ in 0..PARAGRAPHS_NEAR {
                    if chars >= FIELD_CHARS as usize || clock.elapsed() >= PARAGRAPH_SEARCH {
                        break;
                    }
                    let next = if forward {
                        walker.GetNextSiblingElement(&cur)
                    } else {
                        walker.GetPreviousSiblingElement(&cur)
                    };
                    let Ok(next) = next else {
                        break;
                    };
                    *nodes += 1;
                    // Абзацы идут подряд: элемент другого типа (таблица, рисунок) или пароль
                    // обрывает ряд.
                    if control_type(&next) != kind || is_password(&next) != Some(false) {
                        break;
                    }
                    let Some(value) = legacy_value(&next) else {
                        break;
                    };
                    chars += value.chars().count();
                    found.push(value);
                    cur = next;
                }
                found
            };
            let before = around(false);
            let after = around(true);
            let text = nearby::paragraphs(&own, &before, &after, FIELD_CHARS as usize);
            (!text.trim().is_empty()).then_some(text)
        }
    }

    /// Лежит ли элемент внутри страницы или документа: есть ли среди его предков до окна
    /// верхнего уровня элемент с типом «документ». Не дольше `PAGE_SEARCH`.
    fn inside_page(&self, el: &IUIAutomationElement, top: HWND, nodes: &mut u32) -> bool {
        let (Some(walker), Some(cache)) = (&self.walker, &self.up) else {
            return false;
        };
        let clock = Instant::now();
        unsafe {
            if top.0.is_null() || el.CurrentNativeWindowHandle().unwrap_or_default() == top {
                return false;
            }
            let mut cur = el.clone();
            for _ in 0..MAX_DEPTH {
                if clock.elapsed() >= PAGE_SEARCH {
                    self.mark(trace::OUT_OF_TIME);
                    return false;
                }
                let Some(parent) = self.keep(walker.GetParentElementBuildCache(&cur, cache)) else {
                    return false;
                };
                *nodes += 1;
                if parent
                    .CachedControlType()
                    .is_ok_and(|t| t.0 as u32 == nearby::kind::DOCUMENT)
                {
                    return true;
                }
                if parent.CachedNativeWindowHandle().is_ok_and(|h| h == top) {
                    return false;
                }
                cur = parent;
            }
        }
        false
    }

    /// Где искать текст над полем: ближайший предок поля, который заметно выше него, и всё
    /// окно. Поиск в предке дешевле: дерево большой страницы целиком не обходится. Заодно
    /// находится страница, в которой лежит поле (`Seen::page`).
    fn scopes(
        &self,
        el: &IUIAutomationElement,
        input: &Rect,
        top: HWND,
        nodes: &mut u32,
        clock: Instant,
    ) -> (Vec<Scope>, Option<Rect>) {
        let mut out = Vec::new();
        let mut page: Option<Rect> = None;
        if top.0.is_null() {
            self.mark(trace::NO_TOP);
            return (out, page);
        }
        let mut first: Option<IUIAutomationElement> = None;
        let mut root: Option<IUIAutomationElement> = None;
        let mut first_is_root = false;
        unsafe {
            let own = el.CurrentNativeWindowHandle().unwrap_or_default();
            if own == top {
                self.mark(trace::FOCUS_IS_TOP);
            }
            if let (Some(walker), Some(cache), false) = (&self.walker, &self.up, own == top) {
                let mut cur = el.clone();
                for step in 0..MAX_DEPTH {
                    if clock.elapsed() >= WALK_BUDGET {
                        self.mark(trace::OUT_OF_TIME);
                        break;
                    }
                    let Some(parent) = self.keep(walker.GetParentElementBuildCache(&cur, cache))
                    else {
                        if step == 0 {
                            self.mark(trace::NO_PARENT);
                        }
                        break;
                    };
                    *nodes += 1;
                    let rect = rect_of(parent.CachedBoundingRectangle());
                    let above = rect.is_some_and(|r| nearby::reaches_above(&r, input));
                    let is_top = parent.CachedNativeWindowHandle().is_ok_and(|h| h == top);
                    if parent
                        .CachedControlType()
                        .is_ok_and(|t| t.0 as u32 == nearby::kind::DOCUMENT)
                    {
                        page = rect.or(page);
                    }
                    if first.is_none() && above {
                        first = Some(parent.clone());
                        first_is_root = is_top;
                    }
                    if is_top {
                        root = Some(parent);
                        break;
                    }
                    cur = parent;
                }
            }
            if root.is_none() {
                // До окна по предкам не дошли: найденный предок может оказаться выше окна
                // (рабочий стол), искать в нём нельзя.
                first = None;
                self.mark(trace::ROOT_BY_HANDLE);
                root = self.keep(self.uia.ElementFromHandle(top));
                if root.is_none() {
                    self.mark(trace::NO_ROOT);
                }
            }
        }
        if let Some(el) = first.filter(|_| !first_is_root) {
            out.push(Scope { el, window: false });
        }
        if let Some(el) = root {
            out.push(Scope { el, window: true });
        }
        (out, page)
    }

    /// Панель, в которой лежит поле без собственного прямоугольника (`nearby::holder`).
    fn holder(
        &self,
        el: &IUIAutomationElement,
        top: HWND,
        window: &Rect,
        nodes: &mut u32,
        clock: Instant,
    ) -> Option<Rect> {
        let (walker, cache) = (self.walker.as_ref()?, self.up.as_ref()?);
        let mut rects = Vec::new();
        let mut cur = el.clone();
        for _ in 0..MAX_DEPTH {
            if clock.elapsed() >= WALK_BUDGET {
                self.mark(trace::OUT_OF_TIME);
                break;
            }
            let Some(parent) = self.keep(unsafe { walker.GetParentElementBuildCache(&cur, cache) })
            else {
                break;
            };
            *nodes += 1;
            rects.extend(unsafe { rect_of(parent.CachedBoundingRectangle()) });
            if unsafe { parent.CachedNativeWindowHandle() }.is_ok_and(|h| h == top) {
                break;
            }
            cur = parent;
        }
        let found = nearby::holder(rects, window);
        if found.is_some() {
            self.mark(trace::HOLDER);
        }
        found
    }

    /// Поля ввода в поддереве `root` не глубже `FIELD_SEARCH_DOWN`: в списки, таблицы и сами
    /// поля поиск не спускается. Каждый запрос возвращает детей одного элемента.
    fn fields_under(
        &self,
        root: &IUIAutomationElement,
        calls: &mut usize,
        nodes: &mut u32,
        clock: Instant,
    ) -> Vec<(IUIAutomationElement, Rect)> {
        let mut out = Vec::new();
        let (Some(cache), Some(visible)) = (self.up.as_ref(), self.visible.as_ref()) else {
            return out;
        };
        let mut queue = std::collections::VecDeque::from([(root.clone(), 0usize)]);
        while let Some((el, depth)) = queue.pop_front() {
            let late = clock.elapsed() >= FIELD_SEARCH;
            if late || *calls >= FIELD_SEARCH_CALLS {
                self.mark(trace::OUT_OF_TIME);
                if late {
                    self.search_late.set(true);
                }
                break;
            }
            *calls += 1;
            let Some(children) =
                self.keep(unsafe { el.FindAllBuildCache(TreeScope_Children, visible, cache) })
            else {
                continue;
            };
            let count = unsafe { children.Length() }.unwrap_or(0);
            *nodes = nodes.saturating_add(count.max(0) as u32);
            for i in 0..count.min(FIELD_SEARCH_CHILDREN) {
                let Ok(child) = (unsafe { children.GetElement(i) }) else {
                    continue;
                };
                let kind = unsafe { child.CachedControlType() }.map_or(0, |t| t.0 as u32);
                if matches!(kind, nearby::kind::EDIT | nearby::kind::DOCUMENT) {
                    if let Some(rect) = rect_of(unsafe { child.CachedBoundingRectangle() }) {
                        out.push((child, rect));
                    }
                } else if nearby::is_container(kind) && depth + 1 < FIELD_SEARCH_DOWN {
                    queue.push_back((child, depth + 1));
                }
            }
        }
        out
    }

    /// Поле сообщения под списком, на строке которого стоит фокус (`nearby::field_below`).
    /// Список — сам элемент с фокусом или его ближайший предок; поле ищется в предках списка,
    /// от ближнего к дальнему, пока не найдётся подходящее.
    fn field_below(
        &self,
        el: &IUIAutomationElement,
        kind: u32,
        top: HWND,
        window: &Rect,
        nodes: &mut u32,
    ) -> Option<IUIAutomationElement> {
        let mut searched: Option<Rect> = None;
        self.search_late.set(false);
        let found = self.search_field_below(el, kind, top, window, nodes, &mut searched);
        if let (None, Some(list)) = (&found, searched) {
            let mut known = self.no_field.borrow_mut();
            known.retain(|(_, _, at)| at.elapsed() < NO_FIELD_FOR);
            if known.len() >= NO_FIELD_LISTS {
                known.remove(0);
            }
            known.push((top.0 as isize, list, Instant::now()));
        }
        found
    }

    /// Недавно под этим списком поля не нашлось.
    fn no_field_lately(&self, top: HWND, list: &Rect) -> bool {
        self.no_field
            .borrow()
            .iter()
            .any(|(t, r, at)| *t == top.0 as isize && r == list && at.elapsed() < NO_FIELD_FOR)
    }

    /// Сам поиск. В `searched` остаётся видимая часть списка, если поиск по предкам начат.
    fn search_field_below(
        &self,
        el: &IUIAutomationElement,
        kind: u32,
        top: HWND,
        window: &Rect,
        nodes: &mut u32,
        searched: &mut Option<Rect>,
    ) -> Option<IUIAutomationElement> {
        let (walker, cache) = (self.walker.as_ref()?, self.up.as_ref()?);
        if top.0.is_null() {
            return None;
        }
        let clock = Instant::now();
        let scale = scale_of(top);
        let mut list: Option<Rect> = None;
        if kind == nearby::kind::LIST {
            list = Some(rect_of(unsafe { el.CurrentBoundingRectangle() })?.intersect(window)?);
        }
        // Список известен: если под ним только что искали и не нашли, второй раз не ищем.
        let mut begin = |list: Rect| -> bool {
            if self.no_field_lately(top, &list) {
                return false;
            }
            *searched = Some(list);
            true
        };
        if let Some(list) = list {
            if !begin(list) {
                return None;
            }
        }
        let (mut cur, mut calls, mut above) = (el.clone(), 0usize, 0usize);
        for step in 0..MAX_DEPTH {
            if clock.elapsed() >= FIELD_SEARCH {
                self.mark(trace::OUT_OF_TIME);
                self.search_late.set(true);
                return None;
            }
            let parent = self.keep(unsafe { walker.GetParentElementBuildCache(&cur, cache) })?;
            *nodes += 1;
            let rect = rect_of(unsafe { parent.CachedBoundingRectangle() });
            let is_top = unsafe { parent.CachedNativeWindowHandle() }.is_ok_and(|h| h == top);
            let Some(seen) = list else {
                // Список ещё не найден: это он или идём выше.
                let found = unsafe { parent.CachedControlType() }
                    .is_ok_and(|t| t.0 as u32 == nearby::kind::LIST);
                if found {
                    let rect = rect?.intersect(window)?;
                    if !begin(rect) {
                        return None;
                    }
                    list = Some(rect);
                } else if is_top || step + 1 >= LIST_WITHIN {
                    return None;
                }
                cur = parent;
                continue;
            };
            // Видимая часть списка: то, что не обрезано его предками.
            let seen = match rect {
                Some(r) => seen.intersect(&r)?,
                None => seen,
            };
            list = Some(seen);
            let fields = self.fields_under(&parent, &mut calls, nodes, clock);
            let rects: Vec<Rect> = fields.iter().map(|(_, r)| *r).collect();
            if let Some(i) = nearby::field_below(&seen, &rects, window, scale) {
                return fields.into_iter().nth(i).map(|(el, _)| el);
            }
            above += 1;
            if is_top || above >= FIELD_SEARCH_UP || calls >= FIELD_SEARCH_CALLS {
                return None;
            }
            cur = parent;
        }
        None
    }

    /// Видимые элементы области одним запросом: текстовые (с текстом) и элементы управления,
    /// подписи внутри которых к переписке не относятся. `None` — запрос не удался.
    fn visible_nodes(&self, scope: &IUIAutomationElement, nodes: &mut u32) -> Option<Vec<Node>> {
        let (cache, visible) = (self.find.as_ref()?, self.visible.as_ref()?);
        unsafe {
            let all = self.keep(scope.FindAllBuildCache(TreeScope_Descendants, visible, cache))?;
            let count = self.keep(all.Length())?;
            *nodes = nodes.saturating_add(count.max(0) as u32);
            let mut out = Vec::new();
            for i in (count - MAX_NODES).max(0)..count {
                let Ok(el) = all.GetElement(i) else {
                    continue;
                };
                let kind = el.CachedControlType().map_or(0, |t| t.0 as u32);
                let is_text = kind == nearby::kind::TEXT;
                if !is_text && !nearby::is_chrome(kind) {
                    continue;
                }
                let Some(rect) = rect_of(el.CachedBoundingRectangle()) else {
                    continue;
                };
                let text = if is_text {
                    el.CachedName().map(|name| wide(&name)).unwrap_or_default()
                } else {
                    String::new()
                };
                out.push(Node { kind, rect, text });
            }
            Some(out)
        }
    }

    /// Одно чтение. Текст живёт только в переменных этой функции.
    fn read(
        &mut self,
        classifier: &Classifier,
        focus: &Focus,
        req: &ContextRequest,
        nodes: &mut u32,
        screen_ms: &mut u32,
    ) -> (ContextStatus, Reading) {
        let failed = (ContextStatus::Failed, Reading::empty());
        self.trace.set(0);
        self.kind.set(0);
        // Код ошибки прошлой неудачной попытки создать заготовки не стираем: он уйдёт в
        // журнал вместе с этим чтением.
        if self.tools_ready() {
            self.err.set(0);
        } else {
            for (missing, bit) in [
                (self.walker.is_none(), trace::WAS_NO_WALKER),
                (self.up.is_none(), trace::WAS_NO_UP),
                (self.find.is_none(), trace::WAS_NO_FIND),
                (self.visible.is_none(), trace::WAS_NO_VISIBLE),
            ] {
                if missing {
                    self.mark(bit);
                }
            }
            self.build_tools();
            self.mark(if self.tools_ready() {
                trace::REBUILT
            } else {
                trace::NO_TOOLS
            });
        }
        let Some(el) = self.keep(unsafe { self.uia.GetFocusedElement() }) else {
            return failed;
        };
        *nodes += 1;
        match is_password(&el) {
            Some(false) => {}
            // В поле пароля не читается ничего (ADR-013).
            Some(true) => return (ContextStatus::Password, Reading::empty()),
            // Не удалось узнать, пароль ли это: тоже ничего не читаем.
            None => return failed,
        }
        self.kind.set(control_type(&el));
        let top = HWND(focus.top as usize as *mut core::ffi::c_void);
        let window = window_rect(top);
        // Фокус на строке списка, а под списком поле сообщения: набор уйдёт в поле, и местом
        // ввода считается оно. В журнале остаётся тип элемента с фокусом и бит `FIELD_BELOW`.
        let (mut el, mut kind) = (el, self.kind.get());
        if nearby::is_list(kind) {
            let field = window
                .as_ref()
                .and_then(|window| self.field_below(&el, kind, top, window, nodes));
            // Поиск не оборван по времени. Об оборванном известно только, что поле не
            // найдено, и чтение идёт дальше как раньше.
            let searched = window.is_some() && !self.search_late.get();
            if let Some(field) = field {
                match is_password(&field) {
                    Some(false) => {}
                    Some(true) => return (ContextStatus::Password, Reading::empty()),
                    None => return failed,
                }
                self.mark(trace::FIELD_BELOW);
                kind = nearby::kind::EDIT;
                el = field;
            } else if searched && nearby::row_without_field(kind) {
                // Строка списка, под которым поля нет (список чатов, боковая панель): текст в
                // неё не набирают, что бы программа ни заявляла об изменяемом значении.
                self.mark(trace::ROW_NO_FIELD);
                return (ContextStatus::NotText, Reading::empty());
            }
        }
        let place = nearby::place(kind, || editable_value(&el));
        if place == Place::NotText {
            return (ContextStatus::NotText, Reading::empty());
        }
        if !nearby::readable(place, req.typed, || self.inside_page(&el, top, nodes)) {
            self.mark(trace::NO_PLACE);
            return (ContextStatus::NotText, Reading::empty());
        }
        let input = unsafe { rect_of(el.CurrentBoundingRectangle()) };
        if window.is_none() {
            self.mark(trace::NO_WINDOW_RECT);
        }
        if input.is_none() {
            self.mark(trace::NO_INPUT_RECT);
        }
        let langs = req.langs.as_slice();
        // Долгое первое обращение к UI Automation в предел не засчитывается.
        let clock = Instant::now();

        // Текст в самом поле. Место без своего текста может оказаться абзацем документа,
        // который отдаёт текст по абзацам.
        let mut field = field_text(&el);
        let mut paragraph = false;
        if field.is_none() && place == Place::Generic {
            field = self.paragraph_text(&el, kind, nodes);
            paragraph = field.is_some();
        }
        if paragraph {
            self.mark(trace::PARAGRAPH);
        }
        let field = field.unwrap_or_else(|| {
            self.mark(trace::NO_FIELD_TEXT);
            String::new()
        });
        let field_lines: Vec<&str> = nearby::lines_of(&field).collect();
        // Детектору строки нужны от ближайшей к курсору: в черновике это конец текста.
        let mut found = detect(
            field_lines.iter().rev().copied(),
            langs,
            classifier,
            FIELD_LETTERS,
        );
        let mut source = Source::Field;
        // Над документом во всё окно переписки нет.
        let tall = input.is_some_and(|r| nearby::is_tall(&r, window.as_ref()));
        if tall {
            self.mark(trace::TALL);
        }
        if found.lang.is_some() {
            // Документ: текст у курсора в другом месте того же документа другой, и по нему
            // нельзя судить, что «чат сменился». Отпечаток пустой, ручной выбор раскладки
            // в документе держится (FR-17). У поля сообщения отпечаток по черновику.
            let print = if tall || paragraph {
                Print::default()
            } else {
                Print::of(field_lines.iter().copied())
            };
            return (ContextStatus::Read, reading(found, source, print));
        }

        // Видимый текст над полем.
        let mut near: Vec<String> = Vec::new();
        let mut window_texts: Option<u32> = None;
        // Сколько букв программа дала над полем самое большее.
        let mut above_letters = 0u32;
        let mut page: Option<Rect> = None;
        if let Some(input) = input.filter(|_| !tall) {
            let mut texts = 0u32;
            let (scopes, found_page) = self.scopes(&el, &input, top, nodes, clock);
            page = found_page;
            let top_id = top.0 as isize;
            for (i, scope) in scopes.iter().enumerate() {
                if scope.window && self.slow.contains(&top_id) {
                    self.mark(trace::SLOW_WINDOW);
                    continue;
                }
                let limit = if i == 0 {
                    UIA_BUDGET
                } else {
                    WINDOW_SEARCH_BEFORE
                };
                if clock.elapsed() >= limit {
                    self.mark(trace::OUT_OF_TIME);
                    break;
                }
                let began = Instant::now();
                let seen = self.visible_nodes(&scope.el, nodes);
                if scope.window && began.elapsed() >= SLOW_WINDOW {
                    if self.slow.len() >= SLOW_WINDOWS {
                        self.slow.clear();
                    }
                    self.slow.push(top_id);
                }
                let Some(seen) = seen else {
                    self.mark(if scope.window {
                        trace::FIND_WINDOW_FAILED
                    } else {
                        trace::FIND_NEAR_FAILED
                    });
                    continue;
                };
                let got = nearby::conversation(&seen, &input, page.as_ref());
                drop(seen);
                texts = texts.max(got.texts);
                if scope.window || texts > 0 {
                    window_texts = Some(texts);
                }
                let here = detect(
                    got.lines.iter().map(String::as_str),
                    langs,
                    classifier,
                    NEAR_LETTERS,
                );
                above_letters = above_letters.max(here.letters);
                if source == Source::Field || here.lang.is_some() || here.letters >= found.letters {
                    found = here;
                    near = got.lines;
                }
                source = Source::Near;
                if found.lang.is_some() {
                    let print = Print::of(near.iter().map(String::as_str));
                    return (ContextStatus::Read, reading(found, source, print));
                }
            }
        }

        // Распознавание с экрана: когда программа текст не отдаёт или когда отданный ею текст
        // над полем спорит сам с собой (ближайшие буквы на одном языке, остальные на другом).
        let mut shot_lines: Vec<String> = Vec::new();
        let mut document = false;
        let mixed_above = source == Source::Near
            && found.outcome == Outcome::Mixed
            && above_letters >= NEAR_LETTERS;
        // Язык, на который указывает основная часть текста программы: спор решается только в
        // его пользу.
        let leaning = found.leaning.clone().filter(|_| mixed_above);
        if req.screen {
            // Поле без прямоугольника (VS Code): ищем панель, в которой оно лежит.
            let holder = match (place, input, window.as_ref()) {
                (Place::Text, None, Some(window)) => self.holder(&el, top, window, nodes, clock),
                _ => None,
            };
            let seen = Seen {
                place,
                kind,
                input,
                window,
                field_has_text: !field.trim().is_empty(),
                window_texts,
                holder,
                few_above: above_letters < NEAR_LETTERS,
                mixed_above,
                page,
            };
            if let Some(shot) = nearby::screen_shot(&seen, scale_of(top)) {
                if place == Place::Text && window_texts != Some(0) && !shot.document {
                    self.mark(trace::ABOVE_SILENT);
                }
                // Без подходящего распознавателя шаг пропускается (`nearby::pick_recognizer`).
                // Во время входит и первое создание распознавателя.
                let started = Instant::now();
                let engine = ocr::engine(langs);
                if engine.is_none() {
                    self.mark(trace::NO_RECOGNIZER);
                }
                if let Some(engine) = engine {
                    self.mark(trace::SCREEN);
                    if mixed_above {
                        self.mark(trace::MIXED_ABOVE);
                    }
                    // Строки от ближайшей к полю и язык по ним. Строгий режим: распознаватель
                    // без нужного языка выдаёт похожий на слова мусор, и язык называется,
                    // только если словарь знает слова.
                    let look = |rect: Rect| {
                        let mut lines = ocr::read(&engine, rect)?;
                        if shot.bottom_first {
                            lines.reverse();
                        }
                        let found = detect_screen(
                            lines.iter().map(String::as_str),
                            langs,
                            classifier,
                            SCREEN_LETTERS,
                        );
                        Some((found, lines))
                    };
                    let mut got = look(shot.rect);
                    if got.is_none() {
                        self.mark(trace::SCREEN_FAILED);
                    }
                    // В области над полем букв меньше, чем нужно для языка (последние
                    // сообщения без текста или короткие): распознаётся область повыше.
                    let few = got
                        .as_ref()
                        .is_some_and(|(found, _)| found.letters < SCREEN_LETTERS);
                    if let (true, Some(taller)) = (few, shot.taller) {
                        self.mark(trace::TALLER_SHOT);
                        let more = look(taller);
                        let letters = |g: &Option<(Detection, Vec<String>)>| {
                            g.as_ref().map_or(0, |(found, _)| found.letters)
                        };
                        if letters(&more) > letters(&got) {
                            got = more;
                        }
                    }
                    *screen_ms = millis(started).max(1);
                    // Спор в тексте программы экран решает только в пользу языка, на который
                    // указывает основная часть этого текста: значит, спорившие с ним ближайшие
                    // буквы человеку не видны. Если экран называет другой язык или не называет
                    // никакого, ближайшие строки и правда на другом языке, и остаётся ответ
                    // программы «смешанный текст» (ChatGPT владельца 12 декабря: над полем на
                    // экране английский текст, переписка русская, экран дал английский).
                    let settled = |seen_lang: &Detection| {
                        nearby::screen_settles(leaning.as_deref(), seen_lang.lang.as_deref())
                    };
                    if mixed_above && got.as_ref().is_some_and(|(s, _)| !settled(s)) {
                        self.mark(trace::SCREEN_OVERRULED);
                    }
                    let got = got.filter(|(seen_lang, _)| !mixed_above || settled(seen_lang));
                    if let Some((seen_lang, lines)) = got {
                        document = shot.document;
                        found = seen_lang;
                        source = Source::Screen;
                        shot_lines = lines;
                    }
                }
            }
        }

        // Отпечаток: по переписке, если она есть, иначе по тексту поля. Когда экран лишь
        // решил спор в тексте программы, отпечаток остаётся по её тексту: он не зависит от
        // того, каким путём пошло следующее чтение.
        let decided_by_screen = source == Source::Screen && found.lang.is_some() && !mixed_above;
        let print = if document {
            // Распознан сам документ: по его тексту о смене чата судить нельзя (как и по
            // тексту у курсора в высоком поле).
            Print::default()
        } else if !near.is_empty() && !decided_by_screen {
            Print::of(near.iter().map(String::as_str))
        } else if !shot_lines.is_empty() {
            Print::of(shot_lines.iter().map(String::as_str))
        } else {
            Print::of(field_lines.iter().copied())
        };
        (ContextStatus::Read, reading(found, source, print))
    }
}

fn read_one(
    uia: Option<&mut Uia>,
    classifier: &Classifier,
    focus: &Focus,
    req: &ContextRequest,
) -> ContextAnswer {
    let started = Instant::now();
    let (mut nodes, mut screen_ms) = (0u32, 0u32);
    let (mut kind, mut bits, mut err) = (0, trace::NO_TOOLS, 0);
    let (status, reading) = match uia {
        Some(uia) => {
            let out = uia.read(classifier, focus, req, &mut nodes, &mut screen_ms);
            (kind, bits, err) = (uia.kind.get(), uia.trace.get(), uia.err.get());
            out
        }
        None => (ContextStatus::Failed, Reading::empty()),
    };
    ContextAnswer {
        token: req.token,
        status,
        reading,
        ms: millis(started),
        screen_ms,
        nodes,
        kind,
        trace: bits,
        err,
    }
}

fn worker(
    rx: Receiver<Job>,
    on_answer: OnAnswer,
    classifier: Arc<Classifier>,
    busy_since: Arc<AtomicU64>,
    dropped: Arc<AtomicBool>,
    epoch: Instant,
    warm: Arc<AtomicBool>,
) {
    let mut uia = unsafe {
        // Прямоугольники элементов и снимок экрана должны быть в одних и тех же точках, каким
        // бы ни был масштаб и что бы ни объявил о себе процесс.
        if SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
            .0
            .is_null()
        {
            let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE);
        }
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        Uia::new()
    };
    let now = || epoch.elapsed().as_millis() as u64 + 1;
    if !warm.load(Ordering::SeqCst) {
        // Пробное обращение: долгий первый вызов проходит до первого настоящего запроса.
        // Об элементе ничего не читаем.
        busy_since.store(now(), Ordering::SeqCst);
        let _ = uia.as_ref().and_then(|uia| focused(&uia.uia));
        busy_since.store(0, Ordering::SeqCst);
    }
    while let Ok(mut job) = rx.recv() {
        // Несколько запросов подряд: отвечаем только на последний.
        while let Ok(newer) = rx.try_recv() {
            job = newer;
        }
        if dropped.load(Ordering::SeqCst) {
            break;
        }
        busy_since.store(now(), Ordering::SeqCst);
        if uia.is_none() {
            // UI Automation при запуске потока не создалась: пробуем снова.
            uia = Uia::new();
        }
        let answer = read_one(uia.as_mut(), &classifier, &job.focus, &job.req);
        on_answer(answer);
        busy_since.store(0, Ordering::SeqCst);
        warm.store(true, Ordering::SeqCst);
    }
}

impl ContextReader {
    /// `on_answer` вызывается в рабочем потоке: делайте в нём только отправку события дальше.
    pub fn start(
        classifier: Arc<Classifier>,
        on_answer: impl Fn(ContextAnswer) + Send + Sync + 'static,
    ) -> ContextReader {
        let on_answer: OnAnswer = Arc::new(on_answer);
        let epoch = Instant::now();
        let warm = Arc::new(AtomicBool::new(false));
        let worker = Self::spawn(on_answer.clone(), classifier.clone(), epoch, warm.clone());
        ContextReader {
            worker,
            on_answer,
            classifier,
            epoch,
            warm,
            respawns: 0,
        }
    }

    fn spawn(
        on_answer: OnAnswer,
        classifier: Arc<Classifier>,
        epoch: Instant,
        warm: Arc<AtomicBool>,
    ) -> Worker {
        let (tx, rx) = channel();
        let busy_since = Arc::new(AtomicU64::new(0));
        let dropped = Arc::new(AtomicBool::new(false));
        let (busy, gone) = (busy_since.clone(), dropped.clone());
        let _ = std::thread::Builder::new()
            .name("ls-context".into())
            .spawn(move || worker(rx, on_answer, classifier, busy, gone, epoch, warm));
        Worker {
            tx,
            busy_since,
            dropped,
        }
    }

    /// Если рабочий поток застрял в чужом окне, бросить его и завести новый.
    fn replace_if_stuck(&mut self) {
        let since = self.worker.busy_since.load(Ordering::SeqCst);
        let now = self.epoch.elapsed().as_millis() as u64 + 1;
        let limit = if self.warm.load(Ordering::SeqCst) {
            STUCK_AFTER
        } else {
            WARMUP_LIMIT
        };
        if since != 0 && now.saturating_sub(since) > limit.as_millis() as u64 {
            // Старый поток завершится сам, когда чужое окно ответит: его канал закрыт, а
            // запросы, которые он не успел начать, он пропустит. Ответа на зависшее чтение
            // может не быть вовсе: для контроллера это «решения нет».
            self.worker.dropped.store(true, Ordering::SeqCst);
            self.worker = Self::spawn(
                self.on_answer.clone(),
                self.classifier.clone(),
                self.epoch,
                self.warm.clone(),
            );
            self.respawns += 1;
        }
    }

    /// Прочитать текст у места ввода в окне `focus`; ответ придёт в `on_answer`. Несколько
    /// запросов подряд: отвечать нужно только на последний. Вызов не ждёт рабочий поток.
    pub fn read(&mut self, focus: &Focus, req: ContextRequest) {
        self.replace_if_stuck();
        let _ = self.worker.tx.send(Job { focus: *focus, req });
    }
}
