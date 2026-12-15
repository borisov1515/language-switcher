//! Что считать текстом у места ввода (функция 2; ADR-011): какой элемент — место набора, какие
//! строки окна относятся к переписке над полем, когда и какую область экрана распознавать,
//! каким распознавателем. Вызовов ОС нет: сюда приходят прямоугольники и типы элементов,
//! прочитанные в `context.rs`, поэтому правила проверяются на любой системе.
//!
//! Конфиденциальность: строки приходят сюда только на время одного чтения и нигде не
//! сохраняются (NFR-06).

use ls_core::langdetect::{script_of, Script};

/// Прямоугольник в точках экрана: `right` и `bottom` не входят.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }

    pub fn width(&self) -> i32 {
        self.right.saturating_sub(self.left)
    }

    pub fn height(&self) -> i32 {
        self.bottom.saturating_sub(self.top)
    }

    pub fn is_empty(&self) -> bool {
        self.width() <= 0 || self.height() <= 0
    }

    fn area(&self) -> i64 {
        if self.is_empty() {
            0
        } else {
            i64::from(self.width()) * i64::from(self.height())
        }
    }

    /// Общая часть двух прямоугольников; `None` — не пересекаются.
    pub fn intersect(&self, other: &Rect) -> Option<Rect> {
        let r = Rect {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        };
        (!r.is_empty()).then_some(r)
    }

    fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }

    fn center(&self) -> (i32, i32) {
        (self.left + self.width() / 2, self.top + self.height() / 2)
    }
}

/// Типы элементов UI Automation (числа `UIA_*ControlTypeId`).
pub mod kind {
    pub const BUTTON: u32 = 50000;
    pub const CALENDAR: u32 = 50001;
    pub const CHECK_BOX: u32 = 50002;
    pub const COMBO_BOX: u32 = 50003;
    pub const EDIT: u32 = 50004;
    pub const HYPERLINK: u32 = 50005;
    pub const IMAGE: u32 = 50006;
    pub const LIST_ITEM: u32 = 50007;
    pub const LIST: u32 = 50008;
    pub const MENU: u32 = 50009;
    pub const MENU_BAR: u32 = 50010;
    pub const MENU_ITEM: u32 = 50011;
    pub const PROGRESS_BAR: u32 = 50012;
    pub const RADIO_BUTTON: u32 = 50013;
    pub const SCROLL_BAR: u32 = 50014;
    pub const SLIDER: u32 = 50015;
    pub const STATUS_BAR: u32 = 50017;
    pub const TAB: u32 = 50018;
    pub const TAB_ITEM: u32 = 50019;
    pub const TEXT: u32 = 50020;
    pub const TOOL_BAR: u32 = 50021;
    pub const TOOL_TIP: u32 = 50022;
    pub const TREE: u32 = 50023;
    pub const TREE_ITEM: u32 = 50024;
    pub const THUMB: u32 = 50027;
    pub const DATA_GRID: u32 = 50028;
    pub const DATA_ITEM: u32 = 50029;
    pub const DOCUMENT: u32 = 50030;
    pub const SPLIT_BUTTON: u32 = 50031;
    pub const HEADER: u32 = 50034;
    pub const HEADER_ITEM: u32 = 50035;
    pub const TABLE: u32 = 50036;
    pub const TITLE_BAR: u32 = 50037;
    pub const SEPARATOR: u32 = 50038;
    pub const APP_BAR: u32 = 50040;
}

/// Чем является элемент с фокусом для функции 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// В элемент набирают текст: поле ввода, документ, список с полем ввода или любой элемент
    /// с изменяемым значением (как `Probe::takes_text`).
    Text,
    /// Программа о нём ничего определённого не сообщает (панель, окно, группа, «прочее»): так
    /// выглядят программы с собственной отрисовкой, например на Qt.
    Generic,
    /// В элемент текст точно не набирают: кнопка, пункт меню, строка списка, вкладка.
    NotText,
}

/// Элемент управления, в который текст не набирают никогда, что бы программа ни заявляла о его
/// значении: флажок, переключатель, ползунок, кнопка, меню, вкладка. Значение ползунка и
/// флажка тоже «изменяемое», и браузер отдаёт его как текст («2 minutes 5 seconds of 10
/// minutes» у ползунка проигрывателя). В журнале владельца 12 декабря раскладка в браузере
/// менялась по такой подписи: 5 раз на ползунке и 2 раза на флажке за полтора часа.
///
/// Списки, деревья и таблицы сюда не входят: их строка бывает местом набора (ячейка таблицы),
/// а в программах на Qt изменяемое значение заявляет каждая строка списка.
fn never_takes_text(kind: u32) -> bool {
    use kind::*;
    matches!(
        kind,
        BUTTON
            | CALENDAR
            | CHECK_BOX
            | HYPERLINK
            | IMAGE
            | MENU
            | MENU_BAR
            | MENU_ITEM
            | PROGRESS_BAR
            | RADIO_BUTTON
            | SCROLL_BAR
            | SLIDER
            | STATUS_BAR
            | TAB
            | TAB_ITEM
            | TOOL_BAR
            | TOOL_TIP
            | THUMB
            | SPLIT_BUTTON
            | HEADER
            | HEADER_ITEM
            | TITLE_BAR
            | SEPARATOR
    )
}

/// Место набора по типу элемента. `editable_value` спрашивается, только когда по типу решить
/// нельзя: это лишнее обращение к чужой программе.
pub fn place(kind: u32, editable_value: impl FnOnce() -> bool) -> Place {
    use kind::*;
    if matches!(kind, EDIT | DOCUMENT | COMBO_BOX) {
        return Place::Text;
    }
    if never_takes_text(kind) {
        return Place::NotText;
    }
    if editable_value() {
        return Place::Text;
    }
    match kind {
        LIST_ITEM | LIST | TREE | TREE_ITEM | DATA_GRID | DATA_ITEM | TABLE => Place::NotText,
        _ => Place::Generic,
    }
}

/// Стоит ли читать текст у такого места. Там, где места для набора не видно (панель, окно,
/// группа), текст читается, только если элемент лежит внутри страницы или документа
/// (`in_page`: веб-страница приложения, где фокус стоит на её части) либо человек в этом окне
/// уже набирал слова (`typed`). Иначе это Проводник или окно программы с трёхмерной сценой, и
/// язык подписей на экране раскладку менять не должен (журнал владельца 11 декабря:
/// английская раскладка включена в Проводнике и Bambu Studio). Программа с собственной
/// отрисовкой, в которой печатают, проходит после первого набранного слова.
pub fn readable(place: Place, typed: bool, in_page: impl FnOnce() -> bool) -> bool {
    match place {
        Place::Text => true,
        Place::Generic => typed || in_page(),
        Place::NotText => false,
    }
}

/// Элемент управления, подписи внутри которого к переписке не относятся: кнопка, вкладка,
/// меню, панель инструментов, заголовок и строка состояния окна (FR-15). Набор вкладок
/// (`TAB`) сюда не входит: у окон свойств его прямоугольник накрывает и содержимое страницы.
pub fn is_chrome(kind: u32) -> bool {
    use kind::*;
    matches!(
        kind,
        BUTTON
            | CHECK_BOX
            | RADIO_BUTTON
            | SPLIT_BUTTON
            | TAB_ITEM
            | MENU
            | MENU_BAR
            | MENU_ITEM
            | TOOL_BAR
            | TOOL_TIP
            | TITLE_BAR
            | STATUS_BAR
            | SCROLL_BAR
            | SLIDER
            | HEADER
            | HEADER_ITEM
            | APP_BAR
    )
}

/// Видимый элемент окна: текстовый (с текстом) или элемент управления (текст пуст).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub kind: u32,
    pub rect: Rect,
    pub text: String,
}

/// Текст окна рядом с полем ввода.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Nearby {
    /// Строки переписки: ближайшие к полю ввода первыми.
    pub lines: Vec<String>,
    /// Сколько текстовых элементов с буквами нашлось среди просмотренных вообще, где бы они
    /// ни были. 0 — программа текст не отдаёт.
    pub texts: u32,
}

/// Сколько знаков текста над полем берётся самое большее.
pub const NEAR_CHARS: usize = 1500;
/// На столько точек нижний край строки может заходить за верх поля ввода.
const ABOVE_TOLERANCE: i32 = 4;

fn has_letters(text: &str) -> bool {
    text.chars().any(char::is_alphabetic)
}

/// Элемент лежит в столбце поля ввода: не меньше половины его ширины приходится на ширину
/// поля с небольшим запасом по краям. Список чатов сбоку и текст во всю ширину страницы над
/// узким полем поиска сюда не попадают.
fn in_column(rect: &Rect, input: &Rect) -> bool {
    let pad = input.width() / 8 + 16;
    let left = rect.left.max(input.left - pad);
    let right = rect.right.min(input.right + pad);
    let overlap = right.saturating_sub(left);
    overlap > 0 && i64::from(overlap) * 2 >= i64::from(rect.width())
}

/// Строки переписки над полем ввода из видимых элементов окна. Берутся текстовые элементы
/// выше поля в его столбце; подписи внутри кнопок, вкладок, меню и панелей отбрасываются.
/// `page` — страница, в которой лежит поле (`Seen::page`): текст, который начинается выше неё,
/// принадлежит самому браузеру, а не переписке (в ВМ 10 декабря Edge отдавал над страницей
/// невидимую подсказку панели избранного, 53 латинские буквы, и чат на холсте считался
/// английским).
pub fn conversation(nodes: &[Node], input: &Rect, page: Option<&Rect>) -> Nearby {
    let chrome: Vec<&Rect> = nodes
        .iter()
        .filter(|n| is_chrome(n.kind) && !n.rect.is_empty())
        .map(|n| &n.rect)
        .collect();
    let mut texts = 0u32;
    let mut picked: Vec<&Node> = Vec::new();
    for node in nodes {
        if node.kind != kind::TEXT || !has_letters(&node.text) {
            continue;
        }
        texts += 1;
        let r = &node.rect;
        if r.is_empty() || r.bottom > input.top + ABOVE_TOLERANCE || !in_column(r, input) {
            continue;
        }
        if page.is_some_and(|page| r.top < page.top - ABOVE_TOLERANCE) {
            continue;
        }
        let (cx, cy) = r.center();
        if chrome.iter().any(|c| c.contains(cx, cy)) {
            continue;
        }
        picked.push(node);
    }
    // Ближайшие к полю первыми; на одной высоте — слева направо.
    picked.sort_by(|a, b| {
        b.rect
            .bottom
            .cmp(&a.rect.bottom)
            .then(a.rect.left.cmp(&b.rect.left))
    });
    picked.dedup_by(|a, b| a.rect == b.rect && a.text == b.text);
    let mut lines = Vec::new();
    let mut left = NEAR_CHARS;
    for node in picked {
        if left == 0 {
            break;
        }
        let line = head_chars(node.text.trim(), left);
        left -= line.chars().count();
        lines.push(line.to_string());
    }
    Nearby { lines, texts }
}

/// Первые `n` знаков строки.
pub fn head_chars(text: &str, n: usize) -> &str {
    match text.char_indices().nth(n) {
        Some((at, _)) => &text[..at],
        None => text,
    }
}

/// Последние `n` знаков строки.
pub fn tail_chars(text: &str, n: usize) -> &str {
    let total = text.chars().count();
    if total <= n {
        return text;
    }
    text.char_indices()
        .nth(total - n)
        .map_or("", |(at, _)| &text[at..])
}

/// Текст документа, который отдаёт абзацы по одному (LibreOffice Writer): абзац с курсором и
/// его соседи. `before` и `after` идут от ближайшего абзаца к дальнему. Строки ответа стоят в
/// порядке «абзацы ниже, абзацы выше, абзац с курсором»: детектор читает строки с конца, и
/// ближайшим к курсору считается его абзац, затем текст выше, затем ниже. Всего не больше
/// `max` знаков: место занимают сначала свой абзац (его конец), потом абзацы выше, потом ниже;
/// абзац, который не поместился целиком, и все дальше него отбрасываются.
pub fn paragraphs(own: &str, before: &[String], after: &[String], max: usize) -> String {
    let own = tail_chars(own, max);
    let mut room = max - own.chars().count();
    let mut take = |list: &'_ [String]| -> usize {
        let mut taken = 0;
        for text in list {
            let len = text.chars().count();
            if len > room {
                room = 0;
                break;
            }
            room -= len;
            taken += 1;
        }
        taken
    };
    let above = take(before);
    let below = take(after);
    let mut lines: Vec<&str> = Vec::with_capacity(above + below + 1);
    lines.extend(after[..below].iter().rev().map(String::as_str));
    lines.extend(before[..above].iter().rev().map(String::as_str));
    lines.push(own);
    lines.join("\n")
}

/// Непустые строки текста.
pub fn lines_of(text: &str) -> impl Iterator<Item = &str> {
    text.split(['\r', '\n'])
        .map(str::trim)
        .filter(|line| !line.is_empty())
}

/// На столько точек область поиска должна выходить вверх за поле ввода, чтобы в ней стоило
/// искать переписку.
const REACH_ABOVE: i32 = 64;

/// Элемент-предок заметно выше поля ввода: в нём может лежать переписка.
pub fn reaches_above(scope: &Rect, input: &Rect) -> bool {
    !scope.is_empty() && scope.top <= input.top - REACH_ABOVE
}

/// Высота поля, с которой оно считается документом, если окно неизвестно.
const TALL_ALONE: i32 = 600;

/// Поле занимает большую часть высоты окна: это документ или редактор, а не строка ответа.
/// Над таким полем переписки нет; его собственный текст и есть контекст.
pub fn is_tall(input: &Rect, window: Option<&Rect>) -> bool {
    match window {
        Some(w) if !w.is_empty() => i64::from(input.height()) * 100 >= i64::from(w.height()) * 40,
        _ => input.height() >= TALL_ALONE,
    }
}

/// Список, его строка или часть строки. Фокус на таком элементе не всегда значит, что набор
/// идёт в него: программа может пересылать буквы в поле под списком (`field_below`).
pub fn is_list(kind: u32) -> bool {
    matches!(kind, kind::LIST | kind::LIST_ITEM | kind::DATA_ITEM)
}

/// Список или его строка с фокусом, под которыми поля сообщения не нашлось (`field_below`):
/// текст в них не набирают, даже если программа заявляет изменяемое значение (в Qt его
/// заявляет каждый элемент). Telegram Desktop владельца 12 декабря: после щелчка по чату фокус
/// встал на строку списка чатов, и «над местом ввода» с экрана был прочитан сам список чатов
/// (993 буквы), а просмотр окна занял больше секунды. Ячейка таблицы (`DATA_ITEM`) сюда не
/// входит: в таблицах набирают прямо в ячейку.
pub fn row_without_field(kind: u32) -> bool {
    matches!(kind, kind::LIST | kind::LIST_ITEM)
}

/// В таком элементе поле сообщения ищется дальше, в его детях: окно, панель, группа, «прочее».
/// В списки, таблицы и деревья поиск не спускается: строк в них тысячи.
pub fn is_container(kind: u32) -> bool {
    const CUSTOM: u32 = 50025;
    const GROUP: u32 = 50026;
    const WINDOW: u32 = 50032;
    const PANE: u32 = 50033;
    matches!(kind, CUSTOM | GROUP | WINDOW | PANE)
}

/// Поле сообщения начинается не выше чем на столько точек над нижним краем списка.
const FIELD_OVERLAP: i32 = 8;
/// И не ниже чем на столько под ним (при масштабе 100 %): между списком и полем помещается
/// полоса ответа или вложений, но не другая панель.
const FIELD_GAP: i32 = 200;

/// Поле сообщения под списком (Telegram Desktop 10 декабря: после выбора чата фокус стоит на
/// строке списка сообщений, а буквы программа пересылает в поле под списком). `list` — видимая
/// часть списка, `fields` — поля ввода той же панели. Поле подходит, если начинается сразу под
/// списком, лежит в его столбце (не меньше половины своей ширины), не узкое и над ним есть
/// место для переписки (`MIN_ABOVE`). Поле поиска над списком и адресная строка не подходят.
/// Из подходящих берётся ближайшее к списку; `None` — подходящего нет.
pub fn field_below(list: &Rect, fields: &[Rect], window: &Rect, scale_pct: u32) -> Option<usize> {
    if list.is_empty() || window.is_empty() {
        return None;
    }
    fields
        .iter()
        .enumerate()
        .filter(|(_, f)| {
            let gap = f.top - list.bottom;
            let shared = f.right.min(list.right) - f.left.max(list.left);
            !f.is_empty()
                && f.intersect(window).is_some()
                && f.width() >= scaled(NARROW_INPUT, scale_pct)
                && gap >= -scaled(FIELD_OVERLAP, scale_pct)
                && gap <= scaled(FIELD_GAP, scale_pct)
                && i64::from(shared) * 2 >= i64::from(f.width())
                && f.top - window.top >= scaled(MIN_ABOVE, scale_pct)
        })
        .min_by_key(|(_, f)| (f.top - list.bottom).abs())
        .map(|(i, _)| i)
}

/// Что известно о месте ввода к шагу распознавания с экрана.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seen {
    pub place: Place,
    /// Тип элемента с фокусом (`kind`).
    pub kind: u32,
    /// Прямоугольник элемента с фокусом.
    pub input: Option<Rect>,
    /// Рабочая область окна верхнего уровня.
    pub window: Option<Rect>,
    /// В самом поле прочитан хотя бы один знак.
    pub field_has_text: bool,
    /// Сколько текстовых элементов отдало окно; `None` — окно не просматривалось.
    pub window_texts: Option<u32>,
    /// Панель, в которой лежит поле без собственного прямоугольника (`holder`).
    pub holder: Option<Rect>,
    /// Над полем программа дала меньше букв, чем нужно, чтобы назвать язык: поиск ничего не
    /// нашёл (или нашёл одно имя собеседника), не удался или не успел начаться.
    pub few_above: bool,
    /// Букв над полем программа дала достаточно, но язык по ним не назван: ближайшие строки
    /// на одном языке, остальные на другом (`Outcome::Mixed`).
    pub mixed_above: bool,
    /// Страница, в которой лежит поле: самый дальний предок с типом «документ». У браузера
    /// это область сайта без вкладок и адресной строки.
    pub page: Option<Rect>,
}

/// Область экрана для распознавания.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shot {
    pub rect: Rect,
    /// Ближайшие к полю ввода строки внизу области: порядок строк нужно перевернуть.
    pub bottom_first: bool,
    /// Распознаётся сам документ, в котором идёт набор, а не переписка над полем. Отпечаток
    /// чата по такому тексту не снимается: в другом месте документа текст другой.
    pub document: bool,
    /// Та же область над полем, но выше (`TALL_SHOT_HEIGHT`): её распознают, когда в обычной
    /// букв оказалось меньше, чем нужно для языка. `None` — выше некуда или область не над
    /// полем.
    pub taller: Option<Rect>,
}

/// Меньше этого по любой стороне область не распознаётся.
const MIN_SHOT: i32 = 48;
/// Высота области над полем ввода при масштабе 100 %.
const SHOT_HEIGHT: i32 = 400;
/// Высота увеличенной области над полем при масштабе 100 %. В Telegram владельца 11 декабря
/// в обычную область попадало 6–19 букв: последние сообщения без текста или короткие, а
/// для языка нужно 40 букв.
const TALL_SHOT_HEIGHT: i32 = 1200;
/// Поле уже этого (при масштабе 100 %) своей шириной столбец переписки не задаёт.
const NARROW_INPUT: i32 = 240;
/// Ширина области над узким полем при масштабе 100 %.
const SHOT_WIDTH: i32 = 640;

/// Ниже этого (при масштабе 100 %) область над полем не распознаётся, если окно текст
/// отдаёт: над адресной строкой и над полем поиска вверху окна лежат только вкладки и
/// заголовок, а они язык не определяют.
const MIN_ABOVE: i32 = 160;

/// Панель меньше этой доли окна (в процентах площади) документом не считается.
const HOLDER_MIN_PCT: i64 = 15;

fn usable(rect: Rect) -> Option<Rect> {
    (rect.width() >= MIN_SHOT && rect.height() >= MIN_SHOT).then_some(rect)
}

fn scaled(px: i32, scale_pct: u32) -> i32 {
    (i64::from(px) * i64::from(scale_pct.clamp(50, 500)) / 100) as i32
}

/// Область над полем ввода: ширина поля, несколько сотен точек вверх, в пределах окна.
fn region_above(input: &Rect, window: &Rect, scale_pct: u32) -> Option<Rect> {
    region_above_of(input, window, scale_pct, SHOT_HEIGHT)
}

/// То же заданной высоты (при масштабе 100 %).
fn region_above_of(input: &Rect, window: &Rect, scale_pct: u32, height: i32) -> Option<Rect> {
    let (mut left, mut right) = (input.left, input.right);
    if input.width() < scaled(NARROW_INPUT, scale_pct) {
        let half = scaled(SHOT_WIDTH, scale_pct) / 2;
        let (cx, _) = input.center();
        left = cx - half;
        right = cx + half;
    }
    let top = input.top - scaled(height, scale_pct);
    Rect::new(left, top, right, input.top)
        .intersect(window)
        .and_then(usable)
}

/// Увеличенная область над полем, если она выше обычной `rect`.
fn taller_above(input: &Rect, window: &Rect, scale_pct: u32, rect: &Rect) -> Option<Rect> {
    region_above_of(input, window, scale_pct, TALL_SHOT_HEIGHT).filter(|t| t.top < rect.top)
}

/// Область окна, когда о месте ввода ничего не известно: без левой трети (там обычно список
/// чатов или папок), без верхней полосы (заголовок, меню) и без нижней (строка ввода).
fn region_of_window(window: &Rect) -> Option<Rect> {
    let (w, h) = (window.width(), window.height());
    usable(Rect::new(
        window.left + w * 30 / 100,
        window.top + h * 12 / 100,
        window.right,
        window.top + h * 90 / 100,
    ))
}

/// Панель, в которой лежит поле без собственного прямоугольника: ближайший предок, который
/// занимает заметную часть окна, но не всё окно. `ancestors` — прямоугольники предков от
/// ближайшего к дальнему. Так находится панель редактора VS Code: она начинается там, где
/// начинается текст, открыта панель файлов или нет.
pub fn holder(ancestors: impl IntoIterator<Item = Rect>, window: &Rect) -> Option<Rect> {
    let whole = window.area();
    ancestors
        .into_iter()
        .filter_map(|r| r.intersect(window))
        .filter_map(usable)
        .find(|r| r.area() * 100 >= whole * HOLDER_MIN_PCT)
        .filter(|r| r.area() * 10 < whole * 9)
}

/// Нужно ли распознавать текст с экрана и где (ADR-011). Распознавание — запасной путь на
/// случай, когда программа текст не отдаёт:
///
/// * поле-документ во всё окно, из которого не прочитано ни знака (редактор без поддержки
///   доступности): распознаётся само поле;
/// * текстовое поле без прямоугольника (VS Code: набор идёт в невидимый элемент, а сам текст
///   редактора программа не отдаёт): распознаётся панель, в которой лежит поле (`holder`), а
///   если она не нашлась — середина окна;
/// * окно не отдало ни одного текстового элемента, или элемент с фокусом ни о чём не говорит
///   (программа с собственной отрисовкой): распознаётся область над полем, а если у поля нет
///   пригодного прямоугольника — область окна.
///
/// * окно текст отдаёт (или его не успели просмотреть), но над текстовым полем букв от
///   программы слишком мало для языка (Telegram Desktop 10 декабря: тысячи элементов,
///   переписки среди них нет): распознаётся область над полем в пределах страницы
///   (`Seen::page`), если она не ниже `MIN_ABOVE`. Только для поля ввода и документа: строка
///   списка с изменяемым именем (файл в Проводнике) тоже «место набора», но над ней список
///   файлов, а не переписка.
///
/// * букв над полем программа дала достаточно, но ближайшие к полю говорят о другом языке,
///   чем остальные (`Seen::mixed_above`): распознаётся та же область над полем. Программа
///   отдаёт и то, чего на экране нет: в окне Claude владельца 11 декабря три четверти
///   латинских букв над полем давали служебные подписи для программ чтения с экрана
///   (невидимый текст у каждой строки сообщения, ближайший к полю элемент целиком из него),
///   а видимая переписка была русской. Что видит человек, знает только экран.
///
/// Над адресной строкой под вкладками и над полем поиска у верхнего края окна области такой
/// высоты нет, и распознавания там нет: заголовки вкладок и окна язык не определяют. Нет его
/// и тогда, когда программа дала над полем достаточно букв и они не спорят между собой, пусть
/// язык по ним и не назван (чужой язык): ей видно лучше.
pub fn screen_shot(seen: &Seen, scale_pct: u32) -> Option<Shot> {
    let window = seen.window.filter(|w| !w.is_empty())?;
    let input = seen.input.and_then(|r| r.intersect(&window));
    let tall = seen.input.is_some_and(|r| is_tall(&r, Some(&window)));
    let text = seen.place == Place::Text;
    let own = |rect: Rect, document: bool| {
        usable(rect).map(|rect| Shot {
            rect,
            bottom_first: false,
            document,
            taller: None,
        })
    };
    if text && tall && !seen.field_has_text {
        return input.and_then(|rect| own(rect, true));
    }
    if text && seen.input.is_none() {
        return seen
            .holder
            .or_else(|| region_of_window(&window))
            .and_then(|rect| own(rect, true));
    }
    let blind = seen.window_texts == Some(0) || seen.place == Place::Generic;
    if !blind {
        // Окно текст отдаёт, но над полем его нет.
        let entry = matches!(seen.kind, kind::EDIT | kind::DOCUMENT);
        if !(text && entry && (seen.few_above || seen.mixed_above)) || tall {
            return None;
        }
        let bounds = seen
            .page
            .and_then(|page| page.intersect(&window))
            .unwrap_or(window);
        let full = seen.input?;
        input?;
        return region_above(&full, &bounds, scale_pct)
            .filter(|rect| rect.height() >= scaled(MIN_ABOVE, scale_pct))
            .map(|rect| Shot {
                rect,
                bottom_first: true,
                document: false,
                taller: taller_above(&full, &bounds, scale_pct, &rect),
            });
    }
    match (seen.input, input) {
        (Some(full), Some(_)) if !tall => {
            region_above(&full, &window, scale_pct).map(|rect| Shot {
                rect,
                bottom_first: true,
                document: false,
                taller: taller_above(&full, &window, scale_pct, &rect),
            })
        }
        // Панель в части окна: распознаётся она сама.
        (Some(_), Some(part)) if part.area() * 10 < window.area() * 9 => own(part, false),
        _ => region_of_window(&window).and_then(|rect| own(rect, false)),
    }
}

/// Решает ли экран спор в тексте программы над полем (`Seen::mixed_above`). `leaning` — язык,
/// на который указывает основная часть текста программы (`Detection::leaning`), `screen` —
/// язык, названный по экрану. Спор решён, только если это один и тот же язык: тогда ближайшие
/// к полю буквы, которые спорили с остальными, на экране не видны (служебные подписи). Если
/// экран называет другой язык, ближайшие строки на самом деле на нём, и ответа нет, как и
/// задумано для смеси: в переписке с ChatGPT над полем часто стоит английский текст или код,
/// а человек пишет по-русски.
pub fn screen_settles(leaning: Option<&str>, screen: Option<&str>) -> bool {
    matches!((leaning, screen), (Some(a), Some(b)) if a == b)
}

/// Каким распознавателем читать экран.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recognizer {
    /// Распознаватель языка с такой меткой (из списка установленных).
    Tag(String),
    /// Распознаватель языков профиля пользователя.
    Profile,
}

fn primary(tag: &str) -> String {
    tag.split(['-', '_'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn latin_variant(tag: &str) -> bool {
    tag.to_ascii_lowercase().contains("-latn")
}

/// Выбор распознавателя по языкам пользователя и списку установленных в системе (ADR-011).
///
/// Если среди языков пользователя есть кириллический, нужен распознаватель с кириллицей:
/// русский (он же читает украинский: отдельного украинского в Windows нет, язык различается по
/// буквам і, ї, є, ґ). Без русского подойдёт распознаватель единственного кириллического языка
/// пользователя. Если такого нет, ответ `None`: распознаватель латиницы превращает кириллицу в
/// латинский мусор, и по нему вышел бы ложный английский.
///
/// Если все языки латинские: распознаватель первого из языков пользователя, для которого он
/// установлен, затем английский, затем распознаватель профиля.
pub fn pick_recognizer(langs: &[String], available: &[String]) -> Option<Recognizer> {
    let find = |lang: &str, cyrillic: bool| {
        available
            .iter()
            .find(|tag| primary(tag) == lang && !(cyrillic && latin_variant(tag)))
            .map(|tag| Recognizer::Tag(tag.clone()))
    };
    let mut cyrillic: Vec<&str> = Vec::new();
    for lang in langs {
        if script_of(lang) == Some(Script::Cyrillic) && !cyrillic.contains(&lang.as_str()) {
            cyrillic.push(lang);
        }
    }
    if !cyrillic.is_empty() {
        return find("ru", true).or_else(|| match cyrillic.as_slice() {
            [only] => find(only, true),
            _ => None,
        });
    }
    langs
        .iter()
        .find_map(|lang| find(lang, false))
        .or_else(|| find("en", false))
        .or_else(|| (!available.is_empty()).then_some(Recognizer::Profile))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str, rect: Rect) -> Node {
        Node {
            kind: kind::TEXT,
            rect,
            text: s.to_string(),
        }
    }

    fn control(kind: u32, rect: Rect) -> Node {
        Node {
            kind,
            rect,
            text: String::new(),
        }
    }

    fn strings(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    /// Окно мессенджера 1000×700: список чатов слева (0..300), переписка справа, поле ввода
    /// внизу.
    const WINDOW: Rect = Rect::new(0, 0, 1000, 700);
    const INPUT: Rect = Rect::new(320, 640, 900, 680);

    #[test]
    fn place_follows_control_type_and_editable_value() {
        assert_eq!(place(kind::EDIT, || false), Place::Text);
        assert_eq!(place(kind::DOCUMENT, || false), Place::Text);
        assert_eq!(place(kind::COMBO_BOX, || false), Place::Text);
        assert_eq!(place(kind::BUTTON, || false), Place::NotText);
        assert_eq!(place(kind::LIST_ITEM, || false), Place::NotText);
        assert_eq!(place(kind::MENU_ITEM, || false), Place::NotText);
        assert_eq!(place(kind::TAB_ITEM, || false), Place::NotText);
        assert_eq!(place(kind::HYPERLINK, || false), Place::NotText);
        // Ячейка таблицы с изменяемым значением — место набора.
        assert_eq!(place(kind::DATA_ITEM, || true), Place::Text);
        // Панель, окно, группа, «прочее», неизвестный тип: программа ничего не сообщила.
        for generic in [50033, 50032, 50026, 50025, 0] {
            assert_eq!(place(generic, || false), Place::Generic);
        }
    }

    #[test]
    fn window_without_a_place_to_type_is_read_only_after_typing_there() {
        // Поле и документ читаются всегда, предков при этом не спрашивают.
        assert!(readable(Place::Text, false, || panic!("лишнее обращение")));
        // Проводник, окно с трёхмерной сценой: не читается, пока в нём не печатали.
        assert!(!readable(Place::Generic, false, || false));
        assert!(readable(Place::Generic, true, || panic!(
            "лишнее обращение"
        )));
        // Часть веб-страницы в приложении: читается сразу.
        assert!(readable(Place::Generic, false, || true));
        assert!(!readable(Place::NotText, true, || true));
    }

    #[test]
    fn editable_value_is_not_asked_when_the_type_decides() {
        let mut asked = false;
        place(kind::EDIT, || {
            asked = true;
            false
        });
        assert!(!asked);
    }

    #[test]
    fn control_with_an_editable_value_is_still_not_a_place_to_type() {
        // Ползунок проигрывателя, флажок и переключатель в браузере заявляют изменяемое
        // значение; набирать в них нельзя, и их подпись раскладку не меняет.
        for control in [
            kind::SLIDER,
            kind::CHECK_BOX,
            kind::RADIO_BUTTON,
            kind::BUTTON,
            kind::HYPERLINK,
            kind::MENU_ITEM,
            kind::TAB_ITEM,
            kind::SCROLL_BAR,
            kind::PROGRESS_BAR,
        ] {
            assert_eq!(
                place(control, || panic!("лишнее обращение")),
                Place::NotText,
                "{control}"
            );
        }
        // Строка списка в программе на Qt и ячейка таблицы остаются местом набора.
        for row in [
            kind::LIST_ITEM,
            kind::LIST,
            kind::TREE_ITEM,
            kind::DATA_ITEM,
        ] {
            assert_eq!(place(row, || true), Place::Text, "{row}");
            assert_eq!(place(row, || false), Place::NotText, "{row}");
        }
    }

    #[test]
    fn lines_above_the_input_come_nearest_first() {
        let nodes = [
            text("первое сообщение", Rect::new(340, 100, 700, 120)),
            text("третье сообщение", Rect::new(340, 600, 700, 620)),
            text("второе сообщение", Rect::new(500, 300, 880, 320)),
        ];
        let near = conversation(&nodes, &INPUT, None);
        assert_eq!(
            near.lines,
            strings(&["третье сообщение", "второе сообщение", "первое сообщение"])
        );
        assert_eq!(near.texts, 3);
    }

    #[test]
    fn sidebar_and_text_below_are_not_conversation() {
        let nodes = [
            text("Chats", Rect::new(10, 10, 100, 30)),
            text("Иван: привет", Rect::new(10, 300, 290, 320)),
            text("сообщение в переписке", Rect::new(340, 300, 700, 320)),
            text("подпись под полем", Rect::new(340, 685, 700, 699)),
            text("Write a message", Rect::new(330, 650, 500, 670)),
        ];
        let near = conversation(&nodes, &INPUT, None);
        assert_eq!(near.lines, strings(&["сообщение в переписке"]));
        // Текст в окне есть, пусть и не над полем: программа его отдаёт.
        assert_eq!(near.texts, 5);
    }

    #[test]
    fn labels_inside_buttons_tabs_and_toolbars_are_dropped() {
        let nodes = [
            control(kind::TOOL_BAR, Rect::new(300, 0, 1000, 40)),
            text("File Edit View", Rect::new(340, 10, 600, 30)),
            control(kind::TAB_ITEM, Rect::new(320, 40, 520, 70)),
            text("Inbox - Mail", Rect::new(330, 45, 500, 65)),
            control(kind::BUTTON, Rect::new(600, 580, 760, 620)),
            text("Scroll to latest", Rect::new(610, 590, 750, 610)),
            text("само сообщение", Rect::new(340, 300, 700, 320)),
        ];
        let near = conversation(&nodes, &INPUT, None);
        assert_eq!(near.lines, strings(&["само сообщение"]));
    }

    #[test]
    fn tab_control_covering_the_page_does_not_hide_its_content() {
        let nodes = [
            control(kind::TAB, Rect::new(300, 0, 1000, 700)),
            text("текст на странице вкладки", Rect::new(340, 300, 700, 320)),
        ];
        assert_eq!(conversation(&nodes, &INPUT, None).lines.len(), 1);
    }

    #[test]
    fn wide_text_above_a_narrow_search_box_is_not_its_column() {
        let search = Rect::new(700, 60, 900, 90);
        let nodes = [text(
            "Заголовок страницы во всю ширину окна",
            Rect::new(20, 10, 980, 50),
        )];
        assert!(conversation(&nodes, &search, None).lines.is_empty());
    }

    #[test]
    fn numbers_and_empty_names_are_not_text() {
        let nodes = [
            text("12:45", Rect::new(340, 300, 400, 320)),
            text("   ", Rect::new(340, 330, 400, 350)),
            text("", Rect::new(340, 360, 400, 380)),
        ];
        let near = conversation(&nodes, &INPUT, None);
        assert!(near.lines.is_empty());
        assert_eq!(near.texts, 0);
    }

    #[test]
    fn the_same_element_twice_counts_once() {
        let nodes = [
            text("сообщение", Rect::new(340, 300, 700, 320)),
            text("сообщение", Rect::new(340, 300, 700, 320)),
        ];
        assert_eq!(conversation(&nodes, &INPUT, None).lines.len(), 1);
    }

    #[test]
    fn text_is_capped_keeping_the_nearest_lines() {
        let long = "я".repeat(1000);
        let nodes = [
            text(&long, Rect::new(340, 100, 700, 200)),
            text(&long, Rect::new(340, 300, 700, 400)),
            text("ближняя строка", Rect::new(340, 500, 700, 520)),
        ];
        let near = conversation(&nodes, &INPUT, None);
        let total: usize = near.lines.iter().map(|l| l.chars().count()).sum();
        assert_eq!(total, NEAR_CHARS);
        assert_eq!(near.lines[0], "ближняя строка");
        assert_eq!(near.lines.len(), 3);
    }

    #[test]
    fn head_and_tail_respect_character_boundaries() {
        assert_eq!(head_chars("привет", 3), "при");
        assert_eq!(head_chars("привет", 10), "привет");
        assert_eq!(tail_chars("привет", 3), "вет");
        assert_eq!(tail_chars("привет", 10), "привет");
        assert_eq!(tail_chars("привет", 0), "");
    }

    #[test]
    fn lines_of_skips_blank_lines() {
        let lines: Vec<&str> = lines_of("  первая \r\n\r\nвторая\n").collect();
        assert_eq!(lines, ["первая", "вторая"]);
    }

    #[test]
    fn reply_line_is_not_tall_and_an_editor_is() {
        assert!(!is_tall(&INPUT, Some(&WINDOW)));
        assert!(is_tall(&Rect::new(300, 40, 1000, 660), Some(&WINDOW)));
        assert!(!is_tall(&Rect::new(0, 0, 500, 300), None));
        assert!(is_tall(&Rect::new(0, 0, 500, 800), None));
    }

    #[test]
    fn scope_must_reach_well_above_the_input() {
        assert!(reaches_above(&Rect::new(300, 0, 1000, 700), &INPUT));
        assert!(!reaches_above(&Rect::new(300, 620, 1000, 700), &INPUT));
        assert!(!reaches_above(&Rect::default(), &INPUT));
    }

    fn seen(place: Place, input: Option<Rect>, has_text: bool, texts: Option<u32>) -> Seen {
        Seen {
            place,
            kind: kind::EDIT,
            input,
            window: Some(WINDOW),
            field_has_text: has_text,
            window_texts: texts,
            holder: None,
            few_above: false,
            mixed_above: false,
            page: None,
        }
    }

    /// То же, но над полем программа дала слишком мало букв или ничего.
    fn silent(place: Place, input: Option<Rect>, has_text: bool, texts: Option<u32>) -> Seen {
        Seen {
            few_above: true,
            ..seen(place, input, has_text, texts)
        }
    }

    #[test]
    fn window_that_gives_enough_text_above_the_input_is_never_recognized_from_screen() {
        // Программа дала над полем достаточно букв, и они не спорят между собой (пусть язык
        // по ним и не назван): ей видно лучше.
        assert_eq!(
            screen_shot(&seen(Place::Text, Some(INPUT), false, Some(3)), 100),
            None
        );
        assert_eq!(
            screen_shot(&seen(Place::Text, Some(INPUT), false, None), 100),
            None
        );
    }

    #[test]
    fn text_above_that_argues_with_itself_is_checked_on_the_screen() {
        // Окно Claude владельца: над полем сотни букв, ближайшие латинские (невидимые
        // служебные подписи), остальные русские. Распознаётся область над полем.
        let mixed = |place, input, kind| Seen {
            mixed_above: true,
            kind,
            ..seen(place, input, false, Some(40))
        };
        let shot = screen_shot(&mixed(Place::Text, Some(INPUT), kind::EDIT), 100).unwrap();
        assert_eq!(shot.rect, region_above(&INPUT, &WINDOW, 100).unwrap());
        assert!(shot.bottom_first && !shot.document);
        // Не поле ввода (строка списка с изменяемым именем): над ней не переписка.
        assert_eq!(
            screen_shot(&mixed(Place::Text, Some(INPUT), kind::LIST_ITEM), 100),
            None
        );
        // Высокое поле: текст над курсором, а не над полем.
        let editor = Rect::new(0, 60, 1000, 700);
        assert_eq!(
            screen_shot(
                &Seen {
                    field_has_text: true,
                    ..mixed(Place::Text, Some(editor), kind::EDIT)
                },
                100
            ),
            None
        );
    }

    #[test]
    fn screen_settles_a_dispute_only_for_the_language_of_the_rest() {
        // Основная часть текста русская, ближайшие буквы латинские и невидимые: экран русский.
        assert!(screen_settles(Some("ru"), Some("ru")));
        // На экране над полем и правда английский: смесь остаётся смесью.
        assert!(!screen_settles(Some("ru"), Some("en")));
        // Украинский вместо русского тоже другой язык.
        assert!(!screen_settles(Some("ru"), Some("uk")));
        // Экран язык не назвал или основная часть ни на что не указывает.
        assert!(!screen_settles(Some("ru"), None));
        assert!(!screen_settles(None, Some("ru")));
    }

    #[test]
    fn tabs_and_title_above_a_field_at_the_top_are_not_recognized() {
        // Адресная строка под вкладками: текст в окне есть, над полем только вкладки.
        let address_bar = Rect::new(200, 50, 800, 80);
        assert_eq!(
            screen_shot(&silent(Place::Text, Some(address_bar), true, Some(40)), 100),
            None
        );
        // Поле поиска вверху страницы: от верха страницы до поля меньше 160 точек.
        let search = Rect::new(300, 200, 800, 240);
        let page = Seen {
            page: Some(Rect::new(0, 90, 1000, 700)),
            ..silent(Place::Text, Some(search), false, Some(40))
        };
        assert_eq!(screen_shot(&page, 100), None);
        // При масштабе 150 % мерка больше: 240 точек.
        let lower = Rect::new(300, 220, 800, 260);
        assert!(screen_shot(&silent(Place::Text, Some(lower), false, Some(40)), 100).is_some());
        assert_eq!(
            screen_shot(&silent(Place::Text, Some(lower), false, Some(40)), 150),
            None
        );
    }

    #[test]
    fn taller_region_above_the_input_is_offered_when_there_is_room() {
        // Окно 1000×700: над полем 640 точек, обычная область 400, выше есть ещё 240.
        let shot = screen_shot(&silent(Place::Text, Some(INPUT), false, Some(3)), 100).unwrap();
        assert_eq!(shot.rect, Rect::new(320, 240, 900, 640));
        assert_eq!(shot.taller, Some(Rect::new(320, 0, 900, 640)));
        // Telegram владельца: окно 3440×1392, поле у нижнего края. Увеличенная область — 1200
        // точек, до верха окна не доходит.
        let window = Rect::new(0, 0, 3440, 1392);
        let field = Rect::new(640, 1330, 3400, 1380);
        let wide = Seen {
            window: Some(window),
            ..silent(Place::Text, Some(field), false, Some(3))
        };
        let shot = screen_shot(&wide, 100).unwrap();
        assert_eq!(shot.rect, Rect::new(640, 930, 3400, 1330));
        assert_eq!(shot.taller, Some(Rect::new(640, 130, 3400, 1330)));
        // Поле в 300 точках под верхом окна: выше обычной области ничего нет.
        let high = Rect::new(320, 300, 900, 340);
        let shot = screen_shot(&silent(Place::Text, Some(high), false, Some(3)), 100).unwrap();
        assert_eq!(shot.taller, None);
        // Документ распознаётся целиком: области «над полем» у него нет.
        let doc = screen_shot(&seen(Place::Text, Some(WINDOW), false, None), 100).unwrap();
        assert!(doc.document);
        assert_eq!(doc.taller, None);
    }

    #[test]
    fn window_that_gives_text_but_none_above_the_input_is_recognized_above_it() {
        // Telegram Desktop у владельца 10 декабря: окно отдало тысячи элементов, над полем
        // сообщения среди них нет ни буквы. Раньше на этом чтение кончалось.
        let shot = screen_shot(&silent(Place::Text, Some(INPUT), false, Some(3)), 100).unwrap();
        assert_eq!(shot.rect, Rect::new(320, 240, 900, 640));
        assert!(shot.bottom_first && !shot.document);
        // Окно не успели просмотреть: то же.
        let shot = screen_shot(&silent(Place::Text, Some(INPUT), false, None), 100).unwrap();
        assert_eq!(shot.rect, Rect::new(320, 240, 900, 640));
        // Поле на странице браузера: область не выходит за страницу.
        let page = Seen {
            page: Some(Rect::new(0, 300, 1000, 700)),
            ..silent(Place::Text, Some(INPUT), false, Some(3))
        };
        assert_eq!(
            screen_shot(&page, 100).unwrap().rect,
            Rect::new(320, 300, 900, 640)
        );
        // В черновике уже есть текст: это не мешает.
        assert!(screen_shot(&silent(Place::Text, Some(INPUT), true, Some(3)), 100).is_some());
        // Высокое поле с текстом (документ): над ним переписки нет.
        let editor = Rect::new(300, 40, 1000, 660);
        assert_eq!(
            screen_shot(&silent(Place::Text, Some(editor), true, Some(3)), 100),
            None
        );
        // Строка списка с изменяемым именем (файл в Проводнике, прогон в ВМ 10 декабря):
        // над ней список файлов, он не распознаётся.
        let file = Seen {
            kind: kind::LIST_ITEM,
            ..silent(Place::Text, Some(INPUT), false, Some(30))
        };
        assert_eq!(screen_shot(&file, 100), None);
    }

    #[test]
    fn list_row_with_no_field_under_the_list_is_not_a_place_to_type() {
        // Telegram Desktop: строки списка чатов и боковой панели — ListItem, сам список List.
        assert!(row_without_field(kind::LIST_ITEM));
        assert!(row_without_field(kind::LIST));
        // В ячейку таблицы набирают, поле ввода и документ остаются местом набора.
        for other in [kind::DATA_ITEM, kind::EDIT, kind::DOCUMENT, 50026] {
            assert!(!row_without_field(other), "тип {other}");
        }
        // Размеры окна владельца 13 декабря: от строки списка чатов поле сообщения не под
        // списком (оно правее), от бокового списка тоже; под списком сообщений оно есть.
        let window = Rect::new(0, 0, 3440, 1392);
        let message_field = Rect::new(1321, 1355, 3350, 1383);
        let search = Rect::new(83, 33, 1264, 68);
        let fields = [search, message_field];
        let chats = Rect::new(72, 78, 1275, 1392);
        let side = Rect::new(0, 78, 72, 264);
        let messages = Rect::new(1275, 163, 3440, 1346);
        assert_eq!(field_below(&chats, &fields, &window, 100), None);
        assert_eq!(field_below(&side, &fields, &window, 100), None);
        assert_eq!(field_below(&messages, &fields, &window, 100), Some(1));
    }

    #[test]
    fn message_field_right_under_the_list_is_found() {
        // Размеры окна Telegram Desktop на экране 3440×1440: слева список чатов, справа
        // список сообщений, под ним поле сообщения, над списком чатов поле поиска.
        let window = Rect::new(0, 0, 3440, 1392);
        let messages = Rect::new(1275, 163, 3440, 1346);
        let message_field = Rect::new(1321, 1355, 3350, 1383);
        let search = Rect::new(83, 33, 1264, 68);
        let fields = [search, message_field];
        assert_eq!(field_below(&messages, &fields, &window, 100), Some(1));
        // Фокус в списке чатов: поле сообщения не в его столбце, поле поиска над ним.
        let chats = Rect::new(72, 78, 1275, 1392);
        assert_eq!(field_below(&chats, &fields, &window, 100), None);
        // Поле над списком (поиск, адресная строка) не подходит.
        let files = Rect::new(200, 120, 1800, 1000);
        let address = Rect::new(200, 60, 1800, 92);
        assert_eq!(field_below(&files, &[address], &window, 100), None);
        // Поле далеко под списком: между ними другая панель.
        let far = Rect::new(200, 1250, 1800, 1280);
        assert_eq!(field_below(&files, &[far], &window, 100), None);
        // Узкое поле под списком (номер страницы) столбец переписки не задаёт.
        let narrow = Rect::new(200, 1004, 300, 1030);
        assert_eq!(field_below(&files, &[narrow], &window, 100), None);
        // Из двух подходящих берётся ближайшее к списку.
        let near = Rect::new(200, 1004, 1800, 1034);
        let lower = Rect::new(200, 1100, 1800, 1130);
        assert_eq!(field_below(&files, &[lower, near], &window, 100), Some(1));
        // Низкое окно: над полем нет места для переписки.
        let low = Rect::new(0, 0, 800, 150);
        let short = Rect::new(10, 10, 790, 100);
        let under = Rect::new(10, 104, 790, 134);
        assert_eq!(field_below(&short, &[under], &low, 100), None);
    }

    #[test]
    fn lists_and_containers_are_told_apart() {
        assert!(is_list(kind::LIST) && is_list(kind::LIST_ITEM) && is_list(kind::DATA_ITEM));
        assert!(!is_list(kind::EDIT) && !is_list(kind::BUTTON) && !is_list(50026));
        assert!(is_container(50026) && is_container(50033) && is_container(50032));
        assert!(
            !is_container(kind::LIST) && !is_container(kind::TREE) && !is_container(kind::EDIT)
        );
    }

    #[test]
    fn text_that_starts_above_the_page_is_not_conversation() {
        // Edge в ВМ 10 декабря: подсказка панели избранного лежит над страницей в столбце
        // поля, UI Automation отдаёт её как видимую.
        let page = Rect::new(0, 80, 1000, 700);
        let nodes = [
            text(
                "For quick access, place your favorites here on the favorites bar.",
                Rect::new(197, 66, 583, 94),
            ),
            text("Борис", Rect::new(330, 90, 400, 107)),
        ];
        let near = conversation(&nodes, &INPUT, Some(&page));
        assert_eq!(near.lines, vec!["Борис".to_string()]);
        assert_eq!(near.texts, 2);
        // Страница неизвестна: как раньше, берётся всё.
        assert_eq!(conversation(&nodes, &INPUT, None).lines.len(), 2);
    }

    #[test]
    fn blind_window_is_recognized_above_the_input() {
        let shot = screen_shot(&seen(Place::Text, Some(INPUT), false, Some(0)), 100).unwrap();
        assert_eq!(shot.rect, Rect::new(320, 240, 900, 640));
        assert!(shot.bottom_first);
        // При масштабе 150 % область выше, но не выходит за окно.
        let shot = screen_shot(&seen(Place::Text, Some(INPUT), false, Some(0)), 150).unwrap();
        assert_eq!(shot.rect, Rect::new(320, 40, 900, 640));
    }

    #[test]
    fn generic_element_is_recognized_even_when_the_window_gives_text() {
        let shot = screen_shot(&seen(Place::Generic, Some(INPUT), false, Some(12)), 100).unwrap();
        assert_eq!(shot.rect, Rect::new(320, 240, 900, 640));
    }

    #[test]
    fn narrow_input_gets_a_wider_region() {
        let caret = Rect::new(500, 400, 504, 420);
        let shot = screen_shot(&seen(Place::Generic, Some(caret), false, None), 100).unwrap();
        assert_eq!(shot.rect, Rect::new(182, 0, 822, 400));
    }

    #[test]
    fn unreadable_editor_is_recognized_itself() {
        let editor = Rect::new(300, 40, 1000, 660);
        let shot = screen_shot(&seen(Place::Text, Some(editor), false, None), 100).unwrap();
        assert_eq!(shot.rect, editor);
        assert!(!shot.bottom_first && shot.document);
        // Редактор, из которого текст прочитан, не распознаётся.
        assert_eq!(
            screen_shot(&seen(Place::Text, Some(editor), true, None), 100),
            None
        );
    }

    #[test]
    fn text_field_without_a_rectangle_gives_the_window_region_as_a_document() {
        // VS Code: фокус в невидимом поле без прямоугольника, в нём один знак, текст редактора
        // программа не отдаёт (прогон в ВМ 9 декабря: 0 из 10).
        let shot = screen_shot(&seen(Place::Text, None, true, None), 100).unwrap();
        assert_eq!(shot.rect, Rect::new(300, 84, 1000, 630));
        assert!(shot.document && !shot.bottom_first);
        // Панель редактора известна: распознаётся она, с начала строк.
        let pane = Rect::new(53, 90, 1000, 687);
        let known = Seen {
            holder: holder([Rect::new(60, 100, 61, 101), pane, WINDOW], &WINDOW),
            ..seen(Place::Text, None, true, None)
        };
        let shot = screen_shot(&known, 100).unwrap();
        assert_eq!(shot.rect, pane);
        assert!(shot.document);
        // Переписка над полем документом не считается.
        let chat = screen_shot(&seen(Place::Text, Some(INPUT), false, Some(0)), 100).unwrap();
        assert!(!chat.document && chat.bottom_first);
    }

    #[test]
    fn holder_is_the_nearest_ancestor_that_is_a_part_of_the_window() {
        let line = Rect::new(60, 100, 900, 120);
        let pane = Rect::new(53, 90, 1000, 687);
        assert_eq!(holder([line, pane, WINDOW], &WINDOW), Some(pane));
        // Ближайший крупный предок и есть всё окно: панели нет.
        assert_eq!(holder([line, WINDOW], &WINDOW), None);
        assert_eq!(holder([], &WINDOW), None);
        // Предок выходит за окно: берётся видимая часть.
        let wide = Rect::new(53, 90, 1400, 687);
        assert_eq!(holder([wide], &WINDOW), Some(pane));
    }

    #[test]
    fn generic_element_covering_the_window_gives_the_window_region() {
        let shot = screen_shot(&seen(Place::Generic, Some(WINDOW), false, None), 100).unwrap();
        assert_eq!(shot.rect, Rect::new(300, 84, 1000, 630));
        assert!(!shot.bottom_first);
        // Нет прямоугольника вовсе — то же самое.
        let shot = screen_shot(&seen(Place::Generic, None, false, None), 100).unwrap();
        assert_eq!(shot.rect, Rect::new(300, 84, 1000, 630));
        // Панель в части окна распознаётся сама.
        let pane = Rect::new(300, 40, 1000, 600);
        let shot = screen_shot(&seen(Place::Generic, Some(pane), false, None), 100).unwrap();
        assert_eq!(shot.rect, pane);
    }

    #[test]
    fn no_window_or_tiny_region_means_no_recognition() {
        let mut s = seen(Place::Generic, Some(INPUT), false, Some(0));
        s.window = None;
        assert_eq!(screen_shot(&s, 100), None);
        // Поле у самого верха окна: над ним нечего распознавать.
        let top_input = Rect::new(320, 20, 900, 60);
        assert_eq!(
            screen_shot(&seen(Place::Generic, Some(top_input), false, Some(0)), 100),
            None
        );
    }

    #[test]
    fn cyrillic_languages_need_a_cyrillic_recognizer() {
        let user = strings(&["en", "ru", "uk"]);
        assert_eq!(
            pick_recognizer(&user, &strings(&["en-US", "ru"])),
            Some(Recognizer::Tag("ru".into()))
        );
        assert_eq!(
            pick_recognizer(&user, &strings(&["en-US", "ru-RU"])),
            Some(Recognizer::Tag("ru-RU".into()))
        );
        // Только английский распознаватель: шаг пропускается, а не угадывается.
        assert_eq!(pick_recognizer(&user, &strings(&["en-US"])), None);
        assert_eq!(pick_recognizer(&user, &[]), None);
    }

    #[test]
    fn single_cyrillic_language_may_use_its_own_recognizer() {
        assert_eq!(
            pick_recognizer(&strings(&["en", "bg"]), &strings(&["en-US", "bg-BG"])),
            Some(Recognizer::Tag("bg-BG".into()))
        );
        // Русский и украинский вместе: украинским распознавателем русские буквы не читаются.
        assert_eq!(
            pick_recognizer(&strings(&["ru", "uk"]), &strings(&["uk-UA", "en-US"])),
            None
        );
        // Сербская латиница кириллицу не читает.
        assert_eq!(
            pick_recognizer(&strings(&["sr"]), &strings(&["sr-Latn-RS"])),
            None
        );
        assert_eq!(
            pick_recognizer(&strings(&["sr"]), &strings(&["sr-Latn-RS", "sr-Cyrl-RS"])),
            Some(Recognizer::Tag("sr-Cyrl-RS".into()))
        );
    }

    #[test]
    fn latin_languages_take_their_own_then_english_then_profile() {
        assert_eq!(
            pick_recognizer(&strings(&["de", "en"]), &strings(&["en-US", "de-DE"])),
            Some(Recognizer::Tag("de-DE".into()))
        );
        assert_eq!(
            pick_recognizer(&strings(&["de"]), &strings(&["ru", "en-GB"])),
            Some(Recognizer::Tag("en-GB".into()))
        );
        assert_eq!(
            pick_recognizer(&strings(&["de"]), &strings(&["ja"])),
            Some(Recognizer::Profile)
        );
        assert_eq!(pick_recognizer(&strings(&["en"]), &[]), None);
    }

    #[test]
    fn paragraphs_end_with_the_paragraph_of_the_caret() {
        let text = paragraphs(
            "свой абзац",
            &strings(&["выше первый", "выше второй"]),
            &strings(&["ниже первый", "ниже второй"]),
            600,
        );
        assert_eq!(
            lines_of(&text).collect::<Vec<_>>(),
            [
                "ниже второй",
                "ниже первый",
                "выше второй",
                "выше первый",
                "свой абзац"
            ]
        );
    }

    #[test]
    fn paragraphs_drop_the_far_ones_when_there_is_no_room() {
        // 10 знаков своего абзаца, 11 ближайшего сверху: на дальний и на нижние места нет.
        let text = paragraphs(
            "свой абзац",
            &strings(&["выше первый", "выше второй"]),
            &strings(&["ниже первый"]),
            21,
        );
        assert_eq!(
            lines_of(&text).collect::<Vec<_>>(),
            ["выше первый", "свой абзац"]
        );
        // Длинный абзац с курсором режется до своего конца.
        assert_eq!(paragraphs("начало и конец", &[], &[], 5), "конец");
        // Пустой абзац с курсором: остаются соседи.
        let text = paragraphs("", &strings(&["выше"]), &strings(&["ниже"]), 600);
        assert_eq!(lines_of(&text).collect::<Vec<_>>(), ["ниже", "выше"]);
    }
}
