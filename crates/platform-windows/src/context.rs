//! Чтение текста у места ввода (функция 2; ADR-011, ADR-039): текст в самом поле, видимый
//! текст над ним через UI Automation, запасной путь — распознавание с экрана. Отдельный поток:
//! чужое окно может не отвечать, и тогда поток бросается, а вместо него создаётся новый
//! (ADR-003).
//!
//! Порядок одного чтения.
//! 1. Элемент с фокусом. Поле пароля не читается вовсе; кнопка, пункт меню, строка списка —
//!    не место набора, ответ `NotText`.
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

use crate::engine::{ContextAnswer, ContextRequest, ContextStatus, Focus};
use crate::nearby::{self, Node, Place, Rect, Seen};
use crate::ocr;
use ls_core::chat::{Print, Reading, Source};
use ls_core::classifier::Classifier;
use ls_core::langdetect::{detect, detect_screen, Detection};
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
    IUIAutomationCondition, IUIAutomationElement, IUIAutomationTextPattern,
    IUIAutomationTreeWalker, IUIAutomationValuePattern, TextPatternRangeEndpoint_End,
    TextPatternRangeEndpoint_Start, TextUnit_Character, TreeScope_Descendants,
    UIA_BoundingRectanglePropertyId, UIA_ControlTypePropertyId, UIA_IsOffscreenPropertyId,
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
/// Подъём по предкам поля прекращается, если занял больше.
const WALK_BUDGET: Duration = Duration::from_millis(150);
/// Сколько предков поля просматривается самое большее.
const MAX_DEPTH: usize = 48;
/// Сколько видимых элементов одной области разбирается самое большее (последние по порядку
/// документа: они ближе к полю ввода).
const MAX_NODES: i32 = 5000;
/// Текст поля: столько знаков до каретки, столько после и столько всего.
const FIELD_BACK: i32 = 400;
const FIELD_FORWARD: i32 = 200;
const FIELD_CHARS: i32 = 600;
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
}

impl Uia {
    fn new() -> Option<Uia> {
        unsafe {
            let uia: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
            let walker = uia.ControlViewWalker().ok();
            let up = uia.CreateCacheRequest().ok().filter(|cache| {
                cache.AddProperty(UIA_BoundingRectanglePropertyId).is_ok()
                    && cache.AddProperty(UIA_NativeWindowHandlePropertyId).is_ok()
            });
            // Элементы окна нужны только как набор прочитанных свойств: связь с программой
            // для каждого из них не держится.
            let find = uia.CreateCacheRequest().ok().filter(|cache| {
                cache.AddProperty(UIA_ControlTypePropertyId).is_ok()
                    && cache.AddProperty(UIA_BoundingRectanglePropertyId).is_ok()
                    && cache.AddProperty(UIA_NamePropertyId).is_ok()
                    && cache
                        .SetAutomationElementMode(AutomationElementMode_None)
                        .is_ok()
            });
            let visible = uia
                .CreatePropertyCondition(UIA_IsOffscreenPropertyId, &variant_false())
                .or_else(|_| uia.CreateTrueCondition())
                .ok();
            Some(Uia {
                uia,
                walker,
                up,
                find,
                visible,
            })
        }
    }

    /// Где искать текст над полем: ближайший предок поля, который заметно выше него, и всё
    /// окно. Поиск в предке дешевле: дерево большой страницы целиком не обходится.
    fn scopes(
        &self,
        el: &IUIAutomationElement,
        input: &Rect,
        top: HWND,
        nodes: &mut u32,
        clock: Instant,
    ) -> Vec<Scope> {
        let mut out = Vec::new();
        if top.0.is_null() {
            return out;
        }
        let mut first: Option<IUIAutomationElement> = None;
        let mut root: Option<IUIAutomationElement> = None;
        let mut first_is_root = false;
        unsafe {
            let own = el.CurrentNativeWindowHandle().unwrap_or_default();
            if let (Some(walker), Some(cache), false) = (&self.walker, &self.up, own == top) {
                let mut cur = el.clone();
                for _ in 0..MAX_DEPTH {
                    if clock.elapsed() >= WALK_BUDGET {
                        break;
                    }
                    let Ok(parent) = walker.GetParentElementBuildCache(&cur, cache) else {
                        break;
                    };
                    *nodes += 1;
                    let above = rect_of(parent.CachedBoundingRectangle())
                        .is_some_and(|r| nearby::reaches_above(&r, input));
                    let is_top = parent.CachedNativeWindowHandle().is_ok_and(|h| h == top);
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
                root = self.uia.ElementFromHandle(top).ok();
            }
        }
        if let Some(el) = first.filter(|_| !first_is_root) {
            out.push(Scope { el, window: false });
        }
        if let Some(el) = root {
            out.push(Scope { el, window: true });
        }
        out
    }

    /// Видимые элементы области одним запросом: текстовые (с текстом) и элементы управления,
    /// подписи внутри которых к переписке не относятся. `None` — запрос не удался.
    fn visible_nodes(&self, scope: &IUIAutomationElement, nodes: &mut u32) -> Option<Vec<Node>> {
        let (cache, visible) = (self.find.as_ref()?, self.visible.as_ref()?);
        unsafe {
            let all = scope
                .FindAllBuildCache(TreeScope_Descendants, visible, cache)
                .ok()?;
            let count = all.Length().ok()?;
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
        &self,
        classifier: &Classifier,
        focus: &Focus,
        req: &ContextRequest,
        nodes: &mut u32,
        screen_ms: &mut u32,
    ) -> (ContextStatus, Reading) {
        let failed = (ContextStatus::Failed, Reading::empty());
        let Some(el) = focused(&self.uia) else {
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
        let place = nearby::place(control_type(&el), || editable_value(&el));
        if place == Place::NotText {
            return (ContextStatus::NotText, Reading::empty());
        }
        let top = HWND(focus.top as usize as *mut core::ffi::c_void);
        let window = window_rect(top);
        let input = unsafe { rect_of(el.CurrentBoundingRectangle()) };
        let langs = req.langs.as_slice();
        // Долгое первое обращение к UI Automation в предел не засчитывается.
        let clock = Instant::now();

        // Текст в самом поле.
        let field = field_text(&el).unwrap_or_default();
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
        if found.lang.is_some() {
            // Документ: текст у курсора в другом месте того же документа другой, и по нему
            // нельзя судить, что «чат сменился». Отпечаток пустой, ручной выбор раскладки
            // в документе держится (FR-17). У поля сообщения отпечаток по черновику.
            let print = if tall {
                Print::default()
            } else {
                Print::of(field_lines.iter().copied())
            };
            return (ContextStatus::Read, reading(found, source, print));
        }

        // Видимый текст над полем.
        let mut near: Vec<String> = Vec::new();
        let mut window_texts: Option<u32> = None;
        if let Some(input) = input.filter(|_| !tall) {
            let mut texts = 0u32;
            let scopes = self.scopes(&el, &input, top, nodes, clock);
            for (i, scope) in scopes.iter().enumerate() {
                let limit = if i == 0 {
                    UIA_BUDGET
                } else {
                    WINDOW_SEARCH_BEFORE
                };
                if clock.elapsed() >= limit {
                    break;
                }
                let Some(seen) = self.visible_nodes(&scope.el, nodes) else {
                    continue;
                };
                let got = nearby::conversation(&seen, &input);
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

        // Распознавание с экрана: только когда программа текст не отдаёт.
        let mut shot_lines: Vec<String> = Vec::new();
        if req.screen {
            let seen = Seen {
                place,
                input,
                window,
                field_has_text: !field.trim().is_empty(),
                window_texts,
            };
            if let Some(shot) = nearby::screen_shot(&seen, scale_of(top)) {
                // Без подходящего распознавателя шаг пропускается (`nearby::pick_recognizer`).
                // Во время входит и первое создание распознавателя.
                let started = Instant::now();
                if let Some(engine) = ocr::engine(langs) {
                    let lines = ocr::read(&engine, shot.rect);
                    *screen_ms = millis(started).max(1);
                    if let Some(mut lines) = lines {
                        if shot.bottom_first {
                            lines.reverse();
                        }
                        // Строгий режим: распознаватель без нужного языка выдаёт похожий на
                        // слова мусор, и язык называется, только если словарь знает слова.
                        found = detect_screen(
                            lines.iter().map(String::as_str),
                            langs,
                            classifier,
                            SCREEN_LETTERS,
                        );
                        source = Source::Screen;
                        shot_lines = lines;
                    }
                }
            }
        }

        // Отпечаток: по переписке, если она есть, иначе по тексту поля.
        let decided_by_screen = source == Source::Screen && found.lang.is_some();
        let print = if !near.is_empty() && !decided_by_screen {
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
    uia: Option<&Uia>,
    classifier: &Classifier,
    focus: &Focus,
    req: &ContextRequest,
) -> ContextAnswer {
    let started = Instant::now();
    let (mut nodes, mut screen_ms) = (0u32, 0u32);
    let (status, reading) = match uia {
        Some(uia) => uia.read(classifier, focus, req, &mut nodes, &mut screen_ms),
        None => (ContextStatus::Failed, Reading::empty()),
    };
    ContextAnswer {
        token: req.token,
        status,
        reading,
        ms: millis(started),
        screen_ms,
        nodes,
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
    let uia = unsafe {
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
        let answer = read_one(uia.as_ref(), &classifier, &job.focus, &job.req);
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
