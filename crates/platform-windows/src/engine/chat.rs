//! Язык до первой буквы (функция 2; ADR-011, ADR-012, ADR-039) в потоке контроллера: когда
//! читать текст у места ввода и что делать с ответом. Само чтение идёт в другом потоке
//! (`context.rs`); правила — в ядре (`ls_core::chat`).
//!
//! Конфиденциальность: сюда приходит только итог чтения (код языка, число букв, отпечаток
//! чата). В журнал идут коды и числа (ADR-016).

use super::*;
use crate::diaglog::safe;
use ls_core::chat::{Advice, Cause, ChatMemory, Keep, Reading, Source};
use ls_core::types::Generation;

/// Запрос на чтение текста у места ввода.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextRequest {
    /// Номер запроса: ответ возвращается с ним же.
    pub token: u64,
    /// Языки пользователя: языки включённых раскладок, по приоритету.
    pub langs: Vec<String>,
    /// Можно ли распознавать текст с экрана, если программа его не отдаёт.
    pub screen: bool,
    /// В этом окне человек уже набирал слова. Без этого окно, где места для набора не видно
    /// (фокус на панели или самом окне: Проводник, программа с собственной отрисовкой), не
    /// читается и раскладку не меняет (ADR-039, «Окно без места ввода»).
    pub typed: bool,
}

/// Чем закончилось чтение.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextStatus {
    /// Чтение выполнено; язык мог и не определиться (см. `Reading`).
    Read,
    /// Фокус в поле пароля: ничего не читалось (ADR-013).
    Password,
    /// Фокус на элементе, в который текст не набирают (кнопка, меню, строка списка).
    NotText,
    /// Прочитать не удалось: окно не отвечает или UI Automation недоступна.
    Failed,
}

impl ContextStatus {
    pub fn code(self) -> &'static str {
        match self {
            ContextStatus::Read => "read",
            ContextStatus::Password => "password",
            ContextStatus::NotText => "not_text",
            ContextStatus::Failed => "failed",
        }
    }
}

/// Ответ чтения. Текста в нём нет.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextAnswer {
    pub token: u64,
    pub status: ContextStatus,
    pub reading: Reading,
    /// Сколько длилось чтение целиком, мс.
    pub ms: u32,
    /// Из них распознавание с экрана, мс (0 — не понадобилось).
    pub screen_ms: u32,
    /// Сколько элементов окна просмотрено.
    pub nodes: u32,
    /// Тип элемента с фокусом (код UI Automation, 0 — неизвестен).
    pub kind: u32,
    /// Как шло чтение: биты `trace`. Только для журнала диагностики.
    pub trace: u32,
    /// Код ошибки последнего неудавшегося обращения к UI Automation (0 — ошибок не было).
    pub err: u32,
}

/// Биты `ContextAnswer::trace`: что случилось при чтении. По ним в журнале видно, почему
/// текст над полем не прочитан.
pub mod trace {
    /// У элемента с фокусом нет прямоугольника.
    pub const NO_INPUT_RECT: u32 = 1;
    /// Поле высокое (документ): текст над ним не ищется.
    pub const TALL: u32 = 1 << 1;
    /// Окно верхнего уровня неизвестно.
    pub const NO_TOP: u32 = 1 << 2;
    /// Не удалось узнать рабочую область окна.
    pub const NO_WINDOW_RECT: u32 = 1 << 3;
    /// Заготовки запросов к UI Automation пришлось создавать заново.
    pub const REBUILT: u32 = 1 << 4;
    /// Заготовок запросов нет и создать их не удалось.
    pub const NO_TOOLS: u32 = 1 << 5;
    /// Элемент с фокусом — само окно верхнего уровня.
    pub const FOCUS_IS_TOP: u32 = 1 << 6;
    /// Родитель элемента с фокусом не прочитан.
    pub const NO_PARENT: u32 = 1 << 7;
    /// По предкам до окна не дошли: окно взято по его номеру.
    pub const ROOT_BY_HANDLE: u32 = 1 << 8;
    /// Окно по номеру тоже не получено.
    pub const NO_ROOT: u32 = 1 << 9;
    /// Поиск в ближайшем предке не удался.
    pub const FIND_NEAR_FAILED: u32 = 1 << 10;
    /// Поиск во всём окне не удался.
    pub const FIND_WINDOW_FAILED: u32 = 1 << 11;
    /// Поиск не начат: вышло время.
    pub const OUT_OF_TIME: u32 = 1 << 12;
    /// Текст самого поля прочитать не удалось.
    pub const NO_FIELD_TEXT: u32 = 1 << 13;
    /// Экран распознавался.
    pub const SCREEN: u32 = 1 << 14;
    /// Нужного распознавателя нет.
    pub const NO_RECOGNIZER: u32 = 1 << 15;
    /// Снимок или распознавание не удались.
    pub const SCREEN_FAILED: u32 = 1 << 16;
    /// Каких заготовок не было перед чтением: обход предков, запрос для предков, запрос для
    /// поиска, условие поиска. Вместе с `REBUILT` или `NO_TOOLS`; в `err` тогда код ошибки,
    /// с которой заготовка не создалась в прошлый раз.
    pub const WAS_NO_WALKER: u32 = 1 << 17;
    pub const WAS_NO_UP: u32 = 1 << 18;
    pub const WAS_NO_FIND: u32 = 1 << 19;
    pub const WAS_NO_VISIBLE: u32 = 1 << 20;
    /// У поля нет прямоугольника, найдена панель, в которой оно лежит.
    pub const HOLDER: u32 = 1 << 21;
    /// Просмотр всего окна пропущен: в прошлый раз он был долгим.
    pub const SLOW_WINDOW: u32 = 1 << 22;
    /// Распознана область над полем, хотя окно текст отдаёт: над полем букв от программы
    /// слишком мало.
    pub const ABOVE_SILENT: u32 = 1 << 23;
    /// Фокус на строке списка; местом ввода взято поле сообщения под списком.
    pub const FIELD_BELOW: u32 = 1 << 24;
    /// Места для набора не видно (панель, окно), и в этом окне человек ещё не набирал слов:
    /// ничего не читалось.
    pub const NO_PLACE: u32 = 1 << 25;
    /// В обычной области над полем букв оказалось мало: распознана увеличенная область.
    pub const TALLER_SHOT: u32 = 1 << 26;
    /// Текст программы над полем спорил сам с собой (ближайшие буквы на другом языке): язык
    /// спрошен у экрана.
    pub const MIXED_ABOVE: u32 = 1 << 27;
    /// Экран спор не решил: назвал не тот язык, на который указывает основная часть текста
    /// программы, или не назвал никакого. Ответ остался «смешанный текст».
    pub const SCREEN_OVERRULED: u32 = 1 << 28;
    /// Фокус на списке или его строке, а поля сообщения под списком нет: это не место набора,
    /// хотя программа и заявляет изменяемое значение (`nearby::row_without_field`).
    pub const ROW_NO_FIELD: u32 = 1 << 29;
    /// Текст взят из абзацев документа по старому интерфейсу доступности: у элемента с фокусом
    /// нет ни текста, ни значения UI Automation (LibreOffice Writer).
    pub const PARAGRAPH: u32 = 1 << 30;
}

/// Биты поля `late` записи журнала: почему ответ чтения не применён (`why=late`).
pub mod late {
    /// Фокус уже в другом окне или поле, чем при запросе.
    pub const FOCUS: u32 = 1;
    /// Система называет другое окно с фокусом, а контроллер о нём ещё не знает.
    pub const OS_FOCUS: u32 = 1 << 1;
    /// После запроса было действие человека: клавиша, кнопка или колесо мыши.
    pub const ACTION: u32 = 1 << 2;
    /// Человек набирает слово.
    pub const TYPING: u32 = 1 << 3;
    /// Идёт перенабор слова.
    pub const RETYPE: u32 = 1 << 4;
    /// В очереди перехвата есть необработанные события.
    pub const QUEUE: u32 = 1 << 5;
    /// Пока шло чтение, человек сам сменил раскладку сочетанием клавиш (ADR-009).
    pub const MANUAL: u32 = 1 << 6;
    /// Пока шло чтение, раскладка окна сменилась без сочетания клавиш.
    pub const LAYOUT: u32 = 1 << 7;
}

/// Настройки функции 2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatConfig {
    pub enabled: bool,
    /// Распознавать текст с экрана, если программа его не отдаёт (ADR-011).
    pub screen: bool,
    /// Через сколько мс после входа в окно или поле читать текст: фокус внутри окна
    /// устанавливается не сразу.
    pub enter_ms: u32,
    /// Через сколько мс после щелчка или клавиши перехода читать текст заново: программе нужно
    /// время, чтобы показать другой чат.
    pub recheck_ms: u32,
    /// Сколько раз повторить чтение, если текста не оказалось: браузеры отдают дерево элементов
    /// не с первого обращения (опыт S4).
    pub retries: u8,
    /// Пауза перед повтором, мс.
    pub retry_ms: u32,
    /// Читать и окна своего процесса. В программе выключено: там это окно настроек. Включает
    /// проверка на настоящей Windows, у которой окна-чаты живут в процессе самого теста.
    pub read_own: bool,
}

impl Default for ChatConfig {
    fn default() -> Self {
        ChatConfig {
            enabled: false,
            screen: true,
            enter_ms: 50,
            recheck_ms: 250,
            retries: 2,
            retry_ms: 300,
            read_own: false,
        }
    }
}

/// Через сколько мс повторить отложенное чтение, если исполнитель занят перенабором.
const BUSY_RETRY_MS: Millis = 100;
/// Через сколько мс после щелчка прочитать текст ещё раз, если чат оказался прежним:
/// программа могла не успеть показать другой чат.
const SECOND_LOOK_MS: Millis = 600;

/// Сколько мс после входа в окно переход фокуса на другой его элемент считается тем же входом
/// в окно, если решения по входу ещё не было. В журнале владельца браузер называл поле через
/// 150 мс после кнопки, на которую фокус попал при входе.
const WINDOW_SETTLE_MS: Millis = 1000;

/// Запрос, на который ждём ответа.
struct Pending {
    token: u64,
    generation: Generation,
    cause: Cause,
    focus: Focus,
    sent: Millis,
}

/// Состояние функции 2 в потоке контроллера.
#[derive(Default)]
pub(super) struct ChatState {
    memory: ChatMemory,
    token: u64,
    waiting: Option<Pending>,
    /// Когда читать текст.
    due: Option<Millis>,
    /// Человек вошёл в окно или поле, а решения для этого входа ещё не было: следующее чтение
    /// считается входом, даже если его вызвал щелчок.
    entry: bool,
    /// Этот вход — переход на другой элемент того же окна, а не вход в окно из другого
    /// (`Cause::Moved`).
    inside: bool,
    /// Когда человек вошёл в окно, если по этому входу ещё ничего не решено. Пока так и прошло
    /// не больше `WINDOW_SETTLE_MS`, переход фокуса внутри окна считается тем же входом в окно.
    window_at: Option<Millis>,
    /// Сколько повторов чтения осталось.
    retries: u8,
    /// Повтор после щелчка в том же чате ещё возможен.
    second_look: bool,
    /// Элемент с фокусом точно не принимает текст (кнопка, строка списка): после щелчка
    /// текст не перечитывается.
    not_text: bool,
    /// Окно, в котором язык при входе взят с экрана как у документа (редактор без доступного
    /// текста): после щелчков внутри него экран заново не распознаётся.
    screen_doc: Option<u64>,
    /// Почему последний ответ не применён (биты `late`); уходит в журнал со следующей записью.
    stale: u32,
    /// Язык раскладки на момент, когда пришёл ответ (до возможной смены); уходит в журнал со
    /// следующей записью.
    was: Option<String>,
    /// Сколько действий человека (клавиш, щелчков, сочетаний смены раскладки) было с запуска.
    /// Пишется в журнал (`hand`): по разнице между строками видно, был ли между ними щелчок
    /// или клавиша.
    hand: u64,
    /// Последняя смена раскладки по языку текста: окно, число действий человека к тому моменту
    /// и язык раскладки до смены. Пока человек ничего не делал, смена обратно на тот язык из-за
    /// того, что фокус сам ушёл на другой элемент окна, не делается (`why=bounce`).
    auto: Option<(u64, u64, String)>,
    /// Сколько раз раскладка включена по языку текста или возвращена по ручному выбору.
    pub switches: u32,
    /// Сколько запросов на чтение отправлено.
    pub reads: u32,
}

impl ChatState {
    /// Слова, только что отменённые (`forgot`, сколько) и набранные (`fresh`, их языки) в окне
    /// `top`: память чата узнаёт, на каком языке человек печатает в открытом сейчас чате.
    pub(super) fn words(&mut self, top: u64, forgot: u64, fresh: &[String]) {
        for _ in 0..forgot {
            self.memory.forget_word(top);
        }
        for lang in fresh {
            self.memory.note_word(top, lang);
        }
    }
}

/// Клавиша, которой в программах переходят в другой чат, вкладку или документ.
fn opens_another_chat(ev: &RawEvent) -> bool {
    const PAGE_UP: u16 = 0x49;
    const PAGE_DOWN: u16 = 0x51;
    const ARROWS: [u16; 4] = [0x48, 0x50, 0x4B, 0x4D];
    let (ctrl, alt) = (ev.mods.ctrl(), ev.mods.alt());
    if ev.mods.win() || ctrl == alt {
        return false;
    }
    if ctrl {
        // Ctrl+Tab, Ctrl+PageUp/PageDown, Ctrl+цифра.
        (!ev.extended && (ev.scan == scan::TAB || (0x02..=0x0A).contains(&ev.scan)))
            || (ev.extended && matches!(ev.scan, PAGE_UP | PAGE_DOWN))
    } else {
        // Alt+стрелка.
        ev.extended && ARROWS.contains(&ev.scan)
    }
}

/// Тип элемента ничего не говорит о том, набирают ли в него текст: окно, панель, группа,
/// «прочее» или тип неизвестен. Так выглядят поля программ на Qt.
fn vague(kind: u32) -> bool {
    const PANE: u32 = 50033;
    const WINDOW: u32 = 50032;
    const GROUP: u32 = 50026;
    const CUSTOM: u32 = 50025;
    matches!(kind, 0 | PANE | WINDOW | GROUP | CUSTOM)
}

impl<O: Os, C: LayoutCatalog> Engine<O, C> {
    /// Сколько раз раскладка включена функцией 2 и сколько запросов на чтение отправлено.
    pub fn chat_counts(&self) -> (u32, u32) {
        (self.chat.switches, self.chat.reads)
    }

    fn chat_on(&self) -> bool {
        self.cfg.chat.enabled && !self.cfg.core.paused
    }

    /// Человек вошёл в окно или в другое поле: прочитать текст и решить (правило 1 в
    /// `ls_core::chat`). `inside`: окно то же, фокус перешёл на другой его элемент.
    pub(super) fn chat_entered(&mut self, at: Millis, inside: bool) {
        self.chat.waiting = None;
        if !self.chat_on() {
            self.chat.due = None;
            return;
        }
        if !inside {
            self.chat.window_at = Some(at);
        }
        // Вход в окно ещё не разобран, а фокус внутри него уже перешёл дальше (браузер сначала
        // называет кнопку или страницу, потом поле): это всё тот же вход в окно.
        let settling = self
            .chat
            .window_at
            .is_some_and(|t| at.saturating_sub(t) <= WINDOW_SETTLE_MS);
        self.chat.inside = inside && !settling;
        self.chat.entry = true;
        self.chat.retries = self.cfg.chat.retries;
        self.chat.second_look = false;
        self.chat.not_text = false;
        self.chat.due = Some(at + Millis::from(self.cfg.chat.enter_ms));
    }

    /// Фокуса нет или функция выключена: ничего не ждём.
    pub(super) fn chat_cancel(&mut self) {
        self.chat.waiting = None;
        self.chat.due = None;
        self.chat.entry = false;
        self.chat.window_at = None;
    }

    /// Человек щёлкнул мышью или нажал клавишу перехода: возможно, открыт другой чат.
    pub(super) fn chat_recheck(&mut self, at: Millis) {
        self.chat.hand += 1;
        // Действие человека сменило поколение: ответ на прежний запрос уже не годится.
        self.chat.waiting = None;
        if !self.chat_on() || self.focus.is_none() {
            return;
        }
        let when = at + Millis::from(self.cfg.chat.recheck_ms);
        if self.chat.entry {
            // Вход ещё не разобран: чтение для него состоится в свой срок, щелчок его не
            // откладывает.
            self.chat.due.get_or_insert(when);
            return;
        }
        if self.chat.not_text {
            return;
        }
        self.chat.retries = 0;
        self.chat.second_look = true;
        self.chat.due = Some(when);
    }

    /// Клавиша человека обработана ядром.
    pub(super) fn chat_key(&mut self, ev: &RawEvent, at: Millis) {
        self.chat.hand += 1;
        if self.ctl.buffer_len() > 0 {
            // Человек печатает: запоздалое решение не применяется (FR-16), вход закончен.
            // Ответ на уже отправленный запрос ещё пригодится: по нему запоминается чат.
            self.chat.due = None;
            self.chat.entry = false;
            self.chat.window_at = None;
        } else if opens_another_chat(ev) {
            self.chat_recheck(at);
        }
    }

    /// Ответ о поле с фокусом: принимает ли элемент текст.
    pub(super) fn chat_probe(&mut self, probe: &Probe) {
        self.chat.not_text = probe.kind != 0 && !probe.takes_text() && !vague(probe.kind);
    }

    /// Человек сам переключил раскладку в окне `top` (ADR-009).
    pub(super) fn chat_manual(&mut self, top: u64, layout: &LayoutId) {
        self.chat.hand += 1;
        self.chat.memory.note_manual(top, layout.clone());
        self.chat.waiting = None;
        self.chat.due = None;
        self.chat.entry = false;
        self.chat.window_at = None;
    }

    /// Программа исправила слово в окне `top` и включила раскладку `layout`. Если человек
    /// раньше сам выбрал здесь другую, тот выбор закончился: он набрал слово на другом языке.
    pub(super) fn chat_fixed(&mut self, top: u64, layout: &LayoutId) {
        if self.chat.memory.manual(top).is_some_and(|m| m != layout) {
            self.chat.memory.forget_manual(top);
        }
    }

    /// Через сколько мс нужно вызвать `chat_tick`; `None` — чтение не запланировано.
    /// Учитывает и конец тишины для нового окна (`NEW_WINDOW_QUIET_MS`).
    pub fn chat_wait(&self) -> Option<Millis> {
        let quiet = self.quiet.map(|(_, until)| until);
        let next = match (self.chat.due, quiet) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        next.map(|t| t.saturating_sub(self.os.now()))
    }

    /// Языки включённых раскладок по приоритету.
    fn chat_langs(&self) -> Vec<String> {
        let mut langs: Vec<String> = Vec::new();
        for layout in &self.cfg.core.layouts {
            if let Some(lang) = self.ctl.catalog().language(layout) {
                if !langs.contains(&lang) {
                    langs.push(lang);
                }
            }
        }
        langs
    }

    fn chat_layout(&self, lang: &str) -> Option<LayoutId> {
        self.cfg
            .core
            .layouts
            .iter()
            .find(|l| self.ctl.catalog().language(l).as_deref() == Some(lang))
            .cloned()
    }

    /// Запись журнала о функции 2: коды и числа, без текста.
    #[allow(clippy::too_many_arguments)]
    fn chat_log(
        &mut self,
        why: &str,
        cause: Cause,
        answer: Option<&ContextAnswer>,
        lang: &str,
        src: &str,
        wait_ms: Millis,
        ok: bool,
    ) {
        let (status, outcome, letters, ms, screen_ms, nodes) = match answer {
            Some(a) => (
                a.status.code(),
                a.reading.outcome.code(),
                a.reading.letters,
                a.ms,
                a.screen_ms,
                a.nodes,
            ),
            None => ("", "", 0, 0, 0, 0),
        };
        let (kind, trace, err) = answer.map_or((0, 0, 0), |a| (a.kind, a.trace, a.err));
        let late = std::mem::take(&mut self.chat.stale);
        // Раскладка на момент решения и состав прочитанного текста: по ним видно, должна ли
        // была быть смена и почему язык не назван. Только код языка и числа.
        let cur = self.chat.was.take().unwrap_or_else(|| self.layout_lang());
        let shape = answer.map(|a| a.reading.shape).unwrap_or_default();
        let (m, s) = (shape.pct, shape.scores);
        let line = format!(
            "{{\"t\":{},\"ev\":\"context\",\"why\":\"{why}\",\"cause\":\"{}\",\"status\":\"{status}\",\"src\":\"{src}\",\"lang\":\"{}\",\"cur\":\"{}\",\"outcome\":\"{outcome}\",\"letters\":{letters},\"mix\":[{},{},{},{},{},{}],\"score\":[{},{},{},{}],\"ms\":{ms},\"screen_ms\":{screen_ms},\"nodes\":{nodes},\"kind\":{kind},\"trace\":{trace},\"err\":{err},\"late\":{late},\"wait_ms\":{wait_ms},\"hand\":{},\"app\":\"{}\",\"ok\":{ok}}}",
            self.os.now(),
            cause.code(),
            safe(lang),
            safe(&cur),
            m[0],
            m[1],
            m[2],
            m[3],
            m[4],
            m[5],
            s[0],
            s[1],
            s[2],
            s[3],
            self.chat.hand,
            safe(&self.app.name),
        );
        self.os.log_line(&line);
    }

    /// Код языка текущей раскладки; пусто — раскладка неизвестна.
    fn layout_lang(&self) -> String {
        self.ctl
            .current_layout()
            .and_then(|l| self.ctl.catalog().language(l))
            .unwrap_or_default()
    }

    /// Пора ли читать текст; если да — отправить запрос. Вызывается после каждого прохода
    /// цикла контроллера.
    pub fn chat_tick(&mut self) {
        let now = self.os.now();
        self.quiet_tick(now);
        let Some(due) = self.chat.due else {
            return;
        };
        if now < due {
            return;
        }
        if let Some(until) = self.quiet_until(now) {
            // Окно только что создано и, возможно, ещё строится: читать его рано.
            self.chat.due = Some(until);
            return;
        }
        self.chat.due = None;
        let cause = match (self.chat.entry, self.chat.inside) {
            (true, false) => Cause::Entered,
            (true, true) => Cause::Moved,
            (false, _) => Cause::Recheck,
        };
        let Some(focus) = self.focus.filter(|_| self.chat_on()) else {
            self.chat.entry = false;
            return;
        };
        if self.ctl.buffer_len() > 0 {
            self.chat.entry = false;
            return;
        }
        if self.ctl.retype_pending() || self.gate.holding() {
            self.chat.due = Some(now + BUSY_RETRY_MS);
            return;
        }
        let excluded = self
            .cfg
            .core
            .excluded_apps
            .iter()
            .any(|x| x.eq_ignore_ascii_case(&self.app.name));
        let password = self.field.as_ref().is_some_and(|f| f.is_password);
        let skip = if focus.pid == std::process::id() && !self.cfg.chat.read_own {
            // Окно самой программы (настройки): язык его текста ни к чему, а чтение через
            // UI Automation в момент нажатия кнопки там только мешает.
            Some("own")
        } else if self.chat.not_text {
            // Фокус на кнопке или строке списка: текст туда не набирают.
            Some("not_text")
        } else if excluded {
            Some("excluded")
        } else if self.app.elevated {
            Some("elevated")
        } else if password {
            Some("password")
        } else {
            None
        };
        if let Some(why) = skip {
            self.chat.entry = false;
            self.chat_log(why, cause, None, "", "", 0, false);
            return;
        }
        self.chat.token += 1;
        self.chat.reads += 1;
        self.chat.waiting = Some(Pending {
            token: self.chat.token,
            generation: self.ctl.generation(),
            cause,
            focus,
            sent: now,
        });
        let typed = !self
            .ctl
            .window_languages(Some(&FieldInfo {
                app: self.app.name.clone(),
                window: focus.top,
                ..FieldInfo::default()
            }))
            .is_empty();
        let req = ContextRequest {
            token: self.chat.token,
            langs: self.chat_langs(),
            typed,
            // Документ, распознанный с экрана при входе в окно, после каждого щелчка заново
            // не распознаётся: это дорого, а «другого чата» в документе нет.
            screen: self.cfg.chat.screen
                && !(cause == Cause::Recheck && self.chat.screen_doc == Some(focus.top)),
        };
        self.os.read_context(&focus, req);
    }

    /// Ответ чтения текста у места ввода.
    pub fn on_context(&mut self, answer: ContextAnswer) {
        let Some(p) = self.chat.waiting.take_if(|p| p.token == answer.token) else {
            return;
        };
        let now = self.os.now();
        let waited = now.saturating_sub(p.sent);
        if !self.chat_on() {
            return;
        }
        // Раскладку мог сменить сам человек, пока шло чтение: о такой смене ядро узнаёт здесь
        // (ADR-009), и ответ тогда устарел.
        let synced = if self.focus == Some(p.focus) {
            self.sync_layout(now, false)
        } else {
            None
        };
        self.chat.was = Some(self.layout_lang());
        let mut stale = 0;
        for (bit, set) in [
            (late::FOCUS, self.focus != Some(p.focus)),
            (late::OS_FOCUS, self.os.focus() != self.focus),
            (late::ACTION, self.ctl.generation() != p.generation),
            (late::TYPING, self.ctl.buffer_len() > 0),
            (late::RETYPE, self.ctl.retype_pending()),
            (late::QUEUE, !self.gate.is_empty()),
        ] {
            if set {
                stale |= bit;
            }
        }
        let fresh = stale == 0;
        // Смена раскладки сама делает ответ устаревшим (она меняет поколение); в журнале видно,
        // какая это была смена.
        stale |= match synced {
            Some(true) => late::MANUAL,
            Some(false) => late::LAYOUT,
            None => 0,
        };
        if answer.status != ContextStatus::Read {
            // Пароль, не поле или чтение не удалось: решать не по чему.
            let failed = answer.status == ContextStatus::Failed;
            if fresh && failed && self.chat.retries > 0 {
                self.chat.retries -= 1;
                self.chat.due = Some(now + Millis::from(self.cfg.chat.retry_ms));
            } else {
                self.chat.entry = false;
            }
            self.chat_log(
                answer.status.code(),
                p.cause,
                Some(&answer),
                "",
                "",
                waited,
                false,
            );
            return;
        }
        let src = answer.reading.source.map_or("", |s| s.code());
        let read_lang = answer.reading.lang.clone().unwrap_or_default();
        if answer.reading.source == Some(Source::Screen) && answer.reading.print.is_empty() {
            self.chat.screen_doc = Some(p.focus.top);
        } else if p.cause != Cause::Recheck {
            self.chat.screen_doc = None;
        }
        if !fresh {
            // Человек уже что-то сделал (FR-16): раскладку не трогаем, но чат запоминаем,
            // чтобы следующее чтение не приняло его за новый.
            if self.focus == Some(p.focus) {
                self.chat.memory.observe(p.focus.top, &answer.reading);
                // Человек нажал клавишу, которая текста не набирает (сочетание, пробел): вход
                // ещё не разобран, читаем снова.
                if self.chat.entry && self.ctl.buffer_len() == 0 && self.chat.retries > 0 {
                    self.chat.retries -= 1;
                    self.chat
                        .due
                        .get_or_insert(now + Millis::from(self.cfg.chat.enter_ms));
                }
            }
            self.chat.stale = stale;
            self.chat_log(
                "late",
                p.cause,
                Some(&answer),
                &read_lang,
                src,
                waited,
                false,
            );
            return;
        }
        self.chat.entry = false;
        // По входу в окно есть прочитанный текст и решение: дальше переходы внутри окна.
        self.chat.window_at = None;
        let typed = self.ctl.window_languages(Some(&FieldInfo {
            app: self.app.name.clone(),
            window: p.focus.top,
            ..FieldInfo::default()
        }));
        let verdict = self
            .chat
            .memory
            .decide(p.focus.top, p.cause, &answer.reading, &typed);
        // Текста не оказалось: браузер мог ещё не отдать дерево элементов. Читаем снова; если
        // текст появится, чат будет считаться другим и решение примется заново.
        let no_text = answer.reading.lang.is_none() && answer.reading.print.is_empty();
        if no_text && self.chat.retries > 0 {
            self.chat.retries -= 1;
            self.chat.due = Some(now + Millis::from(self.cfg.chat.retry_ms));
        }
        if verdict.new_chat && self.ctl.manual_lock() {
            // Другой чат в том же поле: ручной выбор раскладки больше не действует (FR-17).
            self.feed(InputEvent::FieldEntered { at: now });
        }
        let (target, why, lang, src) = match verdict.advice {
            Advice::Keep(Keep::SameChat) => {
                if std::mem::take(&mut self.chat.second_look) {
                    self.chat.due = Some(now + SECOND_LOOK_MS);
                }
                self.chat_log(
                    "same_chat",
                    p.cause,
                    Some(&answer),
                    &read_lang,
                    src,
                    waited,
                    false,
                );
                return;
            }
            Advice::Keep(Keep::Unknown) => {
                self.chat_log("unknown", p.cause, Some(&answer), "", src, waited, false);
                return;
            }
            Advice::Manual(layout) => {
                let lang = self.ctl.catalog().language(&layout).unwrap_or_default();
                (Some(layout), "manual", lang, "manual")
            }
            Advice::Language { lang, source } => {
                (self.chat_layout(&lang), "switch", lang, source.code())
            }
        };
        self.chat.second_look = false;
        let Some(target) = target else {
            self.chat_log(
                "no_layout",
                p.cause,
                Some(&answer),
                &lang,
                src,
                waited,
                false,
            );
            return;
        };
        if self.ctl.manual_lock() {
            self.chat_log("locked", p.cause, Some(&answer), &lang, src, waited, false);
            return;
        }
        if self.ctl.current_layout() == Some(&target) {
            self.chat_log("already", p.cause, Some(&answer), &lang, src, waited, true);
            return;
        }
        // Фокус сам перебегает между частями окна с текстом на разных языках (журнал владельца
        // 14 декабря, ChatGPT: шесть смен за полторы секунды без единого действия человека).
        // Раскладка не возвращается туда, откуда её только что увела программа, пока человек
        // ничего не сделал. Щелчок и клавиша перехода (`Recheck`) этим не ограничены.
        let language = why == "switch";
        if language && p.cause != Cause::Recheck {
            let hand = self.chat.hand;
            if self
                .chat
                .auto
                .as_ref()
                .is_some_and(|(top, at, from)| *top == p.focus.top && *at == hand && *from == lang)
            {
                self.chat_log("bounce", p.cause, Some(&answer), &lang, src, waited, false);
                return;
            }
        }
        let before = self.layout_lang();
        // На время смены клавиши человека задерживаются: буква, нажатая в этот момент, выйдет
        // уже в новой раскладке, а не посреди смены (FR-16).
        let held = self.gate.engine_hold(self.tick32());
        let switched = self.gate.is_empty() && self.os.switch_layout(&p.focus, &target);
        self.gate.beat(self.tick32());
        if switched {
            self.chat.switches += 1;
            self.chat.auto = language.then_some((p.focus.top, self.chat.hand, before));
            self.sync_layout(self.os.now(), true);
        }
        let took = self.os.now().saturating_sub(p.sent);
        let why = if switched { why } else { "not_switched" };
        self.chat_log(why, p.cause, Some(&answer), &lang, src, took, switched);
        self.rearm();
        if held && self.gate.is_empty() {
            self.os.settle_mods();
            if self.gate.engine_release() {
                self.os.settle_mods();
            }
        }
        self.pump();
    }
}
