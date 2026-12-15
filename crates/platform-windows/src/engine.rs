//! Поток контроллера: связывает очередь перехвата, ядро и исполнитель ввода (ADR-028, ADR-033).
//!
//! Здесь нет вызовов ОС: всё системное приходит через `Os`, поэтому порядок действий проверяется
//! тестами на любой машине, с поддельной «программой» вместо Windows. Настоящая реализация `Os` —
//! в `os.rs`.
//!
//! Конфиденциальность: в диагностику идут только коды причин, длина слова в клавишах, имя
//! программы и время (ADR-016). Текст и сами клавиши не записываются.

use crate::gate::{Gate, Kind, RawEvent};
use ls_core::classifier::Classifier;
use ls_core::controller::{Action, Config, Controller, TypedKey};
use ls_core::diag::Reason;
use ls_core::layouts::scan;
use ls_core::ports::{FieldInfo, LayoutCatalog};
use ls_core::types::{InputEvent, KeyPos, LayoutId, Millis, Modifiers};
use std::sync::Arc;

mod chat;
#[cfg(test)]
mod chat_tests;
pub use chat::trace as context_trace;
pub use chat::{ChatConfig, ContextAnswer, ContextRequest, ContextStatus};

/// Окно и поле, куда сейчас идёт ввод.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Focus {
    /// Окно верхнего уровня.
    pub top: u64,
    /// Окно с фокусом ввода (ему отправляется запрос раскладки, ADR-008).
    pub field: u64,
    pub thread: u32,
    pub pid: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppInfo {
    /// Имя файла программы без «.exe», строчными.
    pub name: String,
    pub elevated: bool,
}

/// Одно нажатие для исполнителя: клавиша и модификаторы, с которыми её надо нажать.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stroke {
    pub pos: KeyPos,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub win: bool,
}

impl Stroke {
    fn plain(scan: u16, extended: bool) -> Stroke {
        Stroke {
            pos: KeyPos { scan, extended },
            shift: false,
            ctrl: false,
            alt: false,
            win: false,
        }
    }
}

/// Проверка поля непосредственно перед исправлением (ADR-027).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Guard {
    /// Поле пароля; `None` — прочитать не удалось.
    pub password: Option<bool>,
    /// Длина выделения в поле; `None` — прочитать не удалось.
    pub selection: Option<usize>,
}

/// Сведения о поле, прочитанные при смене фокуса.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Probe {
    pub password: Option<bool>,
    /// Номер элемента с фокусом: у одного и того же элемента он один и тот же, пока поток
    /// чтения его помнит. 0 — элемент прочитать не удалось.
    pub element: u32,
    /// Тип элемента по UI Automation (число); 0 — неизвестен.
    pub kind: u32,
    /// Признаки элемента: биты `Probe::VALUE`, `READ_ONLY`, `TEXT`, `FOCUSABLE`.
    pub traits: u32,
}

impl Probe {
    /// У элемента есть значение (образец Value).
    pub const VALUE: u32 = 1;
    /// Значение нельзя менять.
    pub const READ_ONLY: u32 = 2;
    /// Элемент отдаёт текст (образец Text).
    pub const TEXT: u32 = 4;
    /// Элемент может принять фокус клавиатуры.
    pub const FOCUSABLE: u32 = 8;

    /// В элемент набирают текст: поле ввода, список с полем ввода, документ или любой элемент
    /// с изменяемым значением (так браузеры показывают редактируемую часть страницы). Всё
    /// остальное, получив фокус посреди слова, полем не считается: это подсказка, меню или
    /// строка списка, а набор идёт в прежнее поле.
    pub fn takes_text(&self) -> bool {
        const COMBO_BOX: u32 = 50003;
        const EDIT: u32 = 50004;
        const DOCUMENT: u32 = 50030;
        self.password == Some(true)
            || matches!(self.kind, COMBO_BOX | EDIT | DOCUMENT)
            || self.traits & (Self::VALUE | Self::READ_ONLY) == Self::VALUE
    }
}

/// Сочетание клавиш, занятое горячей клавишей программы.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chord {
    pub vk: u8,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
}

impl Chord {
    fn matches(&self, ev: &RawEvent) -> bool {
        self.vk == ev.vk
            && self.ctrl == ev.mods.ctrl()
            && self.alt == ev.mods.alt()
            && self.shift == ev.mods.shift()
            && self.win == ev.mods.win()
    }
}

/// Запись диагностики. Без текста и клавиш.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagEvent {
    /// `decision` — решение ядра; `fix`, `undo` — перенабор; остальное — служебные случаи.
    pub what: &'static str,
    pub reason: Option<Reason>,
    /// Длина слова в клавишах. В записях `focus` о другом элементе того же окна (`moved`,
    /// `popup`, `returned`, `element`) — тип элемента по UI Automation.
    pub keys: usize,
    pub app: String,
    /// Длительность перенабора, мс; в записях `probe` и `focus` — сколько ждали, а в записях
    /// `moved` и `popup` — признаки элемента (`Probe::traits`).
    pub ms: u64,
    pub ok: bool,
    pub note: &'static str,
}

/// Всё, что контроллеру нужно от операционной системы.
pub trait Os {
    /// Монотонные часы, мс. Та же шкала, что у часов перехвата (младшие 32 бита).
    fn now(&self) -> Millis;
    fn focus(&self) -> Option<Focus>;
    /// Сколько раз переднее окно сменилось на другое (счётчик наблюдателя фокуса).
    fn focus_moves(&self) -> u64 {
        0
    }
    /// Раскладка потока, в котором фокус ввода.
    fn layout(&self, focus: &Focus) -> Option<LayoutId>;
    fn app(&self, focus: &Focus) -> AppInfo;
    /// Запросить раскладку у окна с фокусом и дождаться подтверждения. `false` — не подтвердилась.
    fn switch_layout(&mut self, focus: &Focus, to: &LayoutId) -> bool;
    /// Нажать и отпустить клавишу; событие помечается как собственное.
    fn tap(&mut self, stroke: Stroke);
    /// Подать Shift и Ctrl, которые человек нажал или отпустил во время перенабора: перехват их
    /// задержал (`Gate::modifier`).
    fn settle_mods(&mut self) {}
    /// Дождаться, пока поток окна с фокусом вернётся к разбору сообщений; не дольше `limit_ms`.
    /// `false` — окно за это время не ответило (`EngineConfig::sync_ms`).
    fn sync(&mut self, _focus: &Focus, _limit_ms: u32) -> bool {
        true
    }
    /// То же, что `tap`, но модификаторы подаются отдельно от клавиши, и после каждой части
    /// ожидается `sync`. Для опытов (`EngineConfig::sync_split`).
    fn tap_split(&mut self, stroke: Stroke, _focus: &Focus, _limit_ms: u32) {
        self.tap(stroke);
    }
    fn pause(&mut self, ms: u32);
    /// Прочитать пароль и выделение в поле с фокусом; ждать не дольше 30 мс.
    fn guard(&mut self, focus: &Focus) -> Guard;
    /// Прочитать сведения о поле в другом потоке; ответ придёт в `Engine::on_probe` с тем же
    /// номером.
    fn inspect(&mut self, focus: &Focus, token: u64);
    /// Когда система последний раз видела ввод (часы перехвата).
    fn last_input_tick(&self) -> u32;
    /// Поставить перехват заново (сторож).
    fn reinstall_hooks(&mut self);
    fn log(&mut self, ev: &DiagEvent);
    /// Прочитать в другом потоке текст у места ввода (функция 2); ответ придёт в
    /// `Engine::on_context` с тем же номером.
    fn read_context(&mut self, _focus: &Focus, _req: ContextRequest) {}
    /// Строка журнала диагностики в готовом виде (JSON): только коды и числа.
    fn log_line(&mut self, _json: &str) {}
    /// Сколько мс назад создано окно верхнего уровня `top`, если оно создано после запуска
    /// программы и недавно; `None` — давно или неизвестно.
    fn window_age(&self, _top: u64) -> Option<Millis> {
        None
    }
}

#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub core: Config,
    /// Горячие клавиши программы: их нажатия ядру не показываются.
    pub hotkeys: Vec<Chord>,
    /// Пауза между нажатиями при перенаборе, мс (ADR-028). Блокнот Windows 11 не успевает за
    /// нажатиями с шагом 3 мс: теряет регистр, буквы и порядок знаков (третий прогон в ВМ,
    /// 6 декабря); с шагом 10 мс потерь нет.
    pub pace_ms: u32,
    /// Пауза после подтверждённой смены раскладки, перед повтором клавиш, мс. По умолчанию 0.
    /// Параметр для опытов в тестовой ВМ.
    pub after_switch_ms: u32,
    /// Пауза после последнего стирания, перед запросом раскладки, мс. По умолчанию 0. Тоже для
    /// опытов: запрос раскладки приходит в окно в обход очереди ввода и может обогнать
    /// последний Backspace.
    pub before_switch_ms: u32,
    /// После каждого нажатия при перенаборе и после смены раскладки ждать, пока поток окна
    /// вернётся к разбору сообщений, но не дольше стольких мс (ADR-028). 0 — не ждать. Если
    /// окно не ответило в срок, до конца этого перенабора его больше не ждём. Блокнот
    /// Windows 11 при шаге 10 мс изредка всё же терял пробел или букву (3 сообщения из 160
    /// в наборе с чередованием языков); с ожиданием 200 из 200, цена 0,15 мс на нажатие
    /// (четвёртый прогон в ВМ, 6 декабря).
    pub sync_ms: u32,
    /// Вместе с `sync_ms`: Shift и Ctrl подаются отдельно от клавиши, с ожиданием между ними.
    pub sync_split: bool,
    /// Вместе с `sync_ms`: сколько раз подряд ждать ответа окна перед стиранием, перед запросом
    /// раскладки, после её смены и перед клавишей человека, отдаваемой после перенабора.
    /// Ответ приходит между двумя сообщениями окна, поэтому N ответов означают, что окно
    /// разобрало не меньше N−1 сообщений из своей очереди или очередь пуста. 0 — как 1 после
    /// смены раскладки и ни разу в остальных местах. Для опытов.
    pub sync_barrier: u32,
    /// Клавиши человека, задержанные на время перенабора, подаются не раньше чем через столько
    /// мс после него и друг после друга (ADR-028). Поданные пачкой сразу за перенабором, они
    /// пропадали в Блокноте, и следующее исправление стирало лишнее.
    pub replay_pace_ms: u32,
    /// Язык до первой буквы (функция 2). По умолчанию выключена: включает программа по
    /// настройкам, а стенды — ключом запуска.
    pub chat: ChatConfig,
}

impl EngineConfig {
    pub fn new(core: Config) -> Self {
        EngineConfig {
            core,
            hotkeys: Vec::new(),
            pace_ms: 10,
            after_switch_ms: 0,
            before_switch_ms: 0,
            sync_ms: 100,
            sync_split: false,
            sync_barrier: 0,
            replay_pace_ms: 10,
            chat: ChatConfig::default(),
        }
    }
}

/// Не чаще чем раз в столько мс сторож переустанавливает перехват.
const REINSTALL_EVERY_MS: Millis = 10_000;
/// Перехват считается потерянным, если система видела ввод на столько мс позже, чем он.
const HOOK_LAG_MS: u32 = 1_000;
/// Через сколько мс без ответа сведения о поле запрашиваются снова.
const PROBE_RETRY_MS: Millis = 500;
/// Сколько мс после перенабора задержанные клавиши человека подаются с осторожностью
/// (`EngineConfig::replay_pace_ms`).
const REPLAY_CARE_MS: Millis = 500;
/// Задержанный Shift или Ctrl человека подаётся не раньше чем через столько мс после нашего
/// последнего нажатия. Блокнот Windows 11 обрабатывает нажатия с запозданием: Shift, поданный
/// сразу за нашей клавишей и примерно через 10 мс после буквы перед ней, делал эту букву
/// заглавной («созвон в Zoom» → «созвон В Zoom», прогоны в ВМ 6 декабря).
const MOD_QUIET_MS: Millis = 30;
/// Сколько мс фокус должен пробыть на другом поле того же окна, чтобы слово было сброшено:
/// страница может на десятки мс перевести фокус в другое поле и тут же вернуть его.
const ELEMENT_SETTLE_MS: Millis = 200;
/// Сколько мс после щелчка или клавиши перехода (Tab, Enter, стрелки, сочетания) смена элемента
/// считается её следствием. Браузеры сообщают о новом поле с опозданием, когда первые буквы
/// в нём уже набраны: эти буквы относятся к новому полю, и сбрасывать их нельзя.
const NAV_LAG_MS: Millis = 1_000;
/// Сколько мс после создания окна верхнего уровня программа сама не обращается к его
/// доступности (сведения о поле, текст у места ввода). LibreOffice Writer, у которого в первые
/// сотни мс, пока он строит документ, спросили UI Automation или MSAA (хватает одного
/// GetFocusedElement), до закрытия отдаёт 7 элементов вместо 178: документа нет, фокус на окне.
/// Запрос через 250 мс ещё ломал фокус, через 500 мс и позже — нет (ВМ, 15 декабря). Клавиша
/// человека запрашивает сведения о поле и в это время: окно уже принимает ввод.
pub(crate) const NEW_WINDOW_QUIET_MS: Millis = 1_000;

/// Клавиша, которой человек переходит в другое поле или отдаёт команду, а не набирает текст.
fn is_navigation(ev: &RawEvent) -> bool {
    ev.mods.ctrl()
        || ev.mods.alt()
        || ev.mods.win()
        || ev.extended
        || matches!(
            ev.scan,
            scan::TAB | scan::ENTER | scan::ESC | 0x3B..=0x44 | 0x57 | 0x58
        )
}

pub struct Engine<O: Os, C: LayoutCatalog> {
    ctl: Controller<C>,
    os: O,
    gate: Arc<Gate>,
    cfg: EngineConfig,
    focus: Option<Focus>,
    app: AppInfo,
    field: Option<FieldInfo>,
    /// Раскладку окна удалось прочитать; иначе поле считается неизвестным.
    layout_ok: bool,
    /// Элемент, к которому относятся поле и набранное слово (номер из `Probe`).
    element: u32,
    /// В этот элемент набирают текст (`Probe::takes_text`).
    text: bool,
    /// С какого момента фокус замечен на другом элементе того же окна. Пока это не решилось
    /// (вернулся или остался), исправления не делаются.
    moved: Option<Millis>,
    /// Когда человек последний раз щёлкнул мышью или нажал клавишу перехода (слово при этом
    /// сброшено).
    nav_at: Option<Millis>,
    /// Второй элемент, к которому может относиться набираемое слово: тот, с которого фокус
    /// перешёл вслед за действием человека. 0 — нет.
    also: u32,
    /// Переход в другое поле принят без сброса слова, но ядру о нём ещё не сообщено: ждём, не
    /// вернётся ли фокус.
    entered: Option<Millis>,
    token: u64,
    probe_sent: Option<Millis>,
    last_seq: u64,
    /// Когда закончился последний перенабор (для `replay_pace_ms`).
    retyped_at: Option<Millis>,
    /// Окно не ответило в срок (`sync_ms`): до следующего перенабора его не ждём.
    sync_off: bool,
    last_reinstall: Millis,
    /// Сколько раз сторож переустановил перехват.
    pub reinstalls: u32,
    /// Язык до первой буквы (функция 2).
    /// Значение `Gate::switch_gestures`, уже учтённое при сверке раскладки.
    gestures: u32,
    /// Показание счётчика смен переднего окна при последнем входе в окно.
    moves: u64,
    /// Окно верхнего уровня создано только что: до этого момента к его доступности сами не
    /// обращаемся (`NEW_WINDOW_QUIET_MS`).
    quiet: Option<(u64, Millis)>,
    chat: chat::ChatState,
}

impl<O: Os, C: LayoutCatalog> Engine<O, C> {
    pub fn new(
        os: O,
        catalog: C,
        classifier: Arc<Classifier>,
        gate: Arc<Gate>,
        cfg: EngineConfig,
    ) -> Self {
        let mut e = Engine {
            ctl: Controller::new(catalog, classifier, cfg.core.clone()),
            os,
            gate,
            cfg,
            focus: None,
            app: AppInfo::default(),
            field: None,
            layout_ok: false,
            element: 0,
            text: false,
            moved: None,
            nav_at: None,
            also: 0,
            entered: None,
            token: 0,
            probe_sent: None,
            last_seq: 0,
            retyped_at: None,
            sync_off: false,
            last_reinstall: 0,
            reinstalls: 0,
            gestures: 0,
            moves: 0,
            quiet: None,
            chat: chat::ChatState::default(),
        };
        let (now, focus) = (e.os.now(), e.os.focus());
        e.focus_changed(focus, now);
        e
    }

    pub fn controller(&self) -> &Controller<C> {
        &self.ctl
    }

    pub fn os(&self) -> &O {
        &self.os
    }

    pub fn os_mut(&mut self) -> &mut O {
        &mut self.os
    }

    fn tick32(&self) -> u32 {
        self.os.now() as u32
    }

    /// Передать событие ядру и выписать его новые решения в диагностику.
    fn feed(&mut self, ev: InputEvent) -> Option<Action> {
        let seen = self.ctl.diag().total();
        let field = if self.layout_ok && self.moved.is_none() {
            self.field.as_ref()
        } else {
            None
        };
        let (noted, forgot) = self.ctl.word_marks();
        let act = self.ctl.handle(ev, field);
        // Память чата (функция 2): слова, только что набранные или отменённые в этом окне.
        let (noted_now, forgot_now) = self.ctl.word_marks();
        if let Some(top) = field.map(|f| f.window) {
            let fresh = (noted_now - noted) as usize;
            if fresh > 0 || forgot_now > forgot {
                let words = self.ctl.window_languages(field);
                let fresh = &words[words.len().saturating_sub(fresh)..];
                self.chat.words(top, forgot_now - forgot, fresh);
            }
        }
        for r in self.ctl.diag().since(seen) {
            self.os.log(&DiagEvent {
                what: "decision",
                reason: Some(r.reason),
                keys: r.keys,
                app: self.app.name.clone(),
                ms: 0,
                ok: true,
                note: "",
            });
        }
        act
    }

    fn note(&mut self, what: &'static str, note: &'static str, keys: usize, ms: u64, ok: bool) {
        self.os.log(&DiagEvent {
            what,
            reason: None,
            keys,
            app: self.app.name.clone(),
            ms,
            ok,
            note,
        });
    }

    /// Опубликовать для перехвата список клавиш, которые сейчас запустят действие.
    fn rearm(&mut self) {
        let field = if self.layout_ok && self.moved.is_none() {
            self.field.as_ref()
        } else {
            None
        };
        let armed = self.ctl.armed(self.os.now(), field);
        self.gate.publish(self.last_seq, &armed);
    }

    fn focus_changed(&mut self, focus: Option<Focus>, at: Millis) {
        self.feed(InputEvent::FocusChanged { at });
        self.focus = focus;
        self.field = None;
        self.element = 0;
        self.text = false;
        self.moved = None;
        self.also = 0;
        self.entered = None;
        self.gate.set_field_known(false);
        self.app = AppInfo::default();
        self.layout_ok = false;
        self.probe_sent = None;
        // Сочетания, нажатые до входа в окно (Alt+Shift+Tab), к его раскладке не относятся.
        self.gestures = self.gate.switch_gestures();
        self.moves = self.os.focus_moves();
        self.quiet = None;
        if let Some(f) = focus {
            self.app = self.os.app(&f);
            match self
                .os
                .window_age(f.top)
                .filter(|&age| age < NEW_WINDOW_QUIET_MS)
            {
                Some(age) => {
                    self.quiet = Some((f.top, at + NEW_WINDOW_QUIET_MS - age));
                    self.note("probe", "young", 0, age, true);
                }
                None => self.request_probe(&f, at),
            }
            self.sync_layout(at, true);
            self.chat_entered(at, false);
        } else {
            self.chat_cancel();
        }
    }

    /// До какого момента окно с фокусом не трогаем (`NEW_WINDOW_QUIET_MS`); `None` — можно.
    fn quiet_until(&self, at: Millis) -> Option<Millis> {
        let (top, until) = self.quiet?;
        (self.focus.is_some_and(|f| f.top == top) && at < until).then_some(until)
    }

    /// Тишина для нового окна кончилась: запросить сведения о поле, если их ещё нет.
    fn quiet_tick(&mut self, at: Millis) {
        let Some((top, until)) = self.quiet else {
            return;
        };
        if at < until {
            return;
        }
        self.quiet = None;
        if let (Some(f), None, None) = (self.focus, &self.field, self.probe_sent) {
            if f.top == top {
                self.note("probe", "quiet_over", 0, 0, true);
                self.request_probe(&f, at);
            }
        }
    }

    fn request_probe(&mut self, focus: &Focus, at: Millis) {
        self.token += 1;
        self.probe_sent = Some(at);
        self.os.inspect(focus, self.token);
    }

    /// Сверить раскладку окна с тем, что знает ядро. `ours`: смена не считается ручной (сменился
    /// фокус или мы сами её запросили); иначе человек переключил раскладку сам (ADR-009).
    ///
    /// Возвращает `None`, если раскладка та же, что знает ядро, иначе `Some(ручная ли смена)`.
    fn sync_layout(&mut self, at: Millis, ours: bool) -> Option<bool> {
        let f = self.focus?;
        match self.os.layout(&f) {
            Some(actual) => {
                self.layout_ok = true;
                if self.ctl.current_layout() != Some(&actual) {
                    // Человек меняет раскладку сочетанием клавиш. Смена без него — дело
                    // системы: общая раскладка переносится в окно, получившее фокус, чуть
                    // позже самого фокуса, и ручным выбором это не считается.
                    // Сочетание, нажатое, пока программа сама меняла раскладку, остаётся
                    // за человеком: его смена придёт следом.
                    let gestures = self.gate.switch_gestures();
                    let manual = !ours && gestures != self.gestures;
                    if manual {
                        self.gestures = gestures;
                        self.chat_manual(f.top, &actual);
                    }
                    self.feed(InputEvent::LayoutChanged {
                        layout: actual,
                        by_us: !manual,
                        at,
                    });
                    return Some(manual);
                }
            }
            None => self.layout_ok = false,
        }
        None
    }

    /// Контроллер молчал `ms` (система не давала ему работать). Человек за это время мог уйти в
    /// другое окно и вернуться, а контроллер этого не видел. Признак: раскладка окна стала
    /// другой, хотя ни программа, ни человек сочетанием клавиш её не меняли. Тогда текст у места
    /// ввода читается заново, как при входе в окно. Если раскладка прежняя, ничего не делается:
    /// молчанием может оказаться и долгий перенабор в медленной программе.
    pub fn on_stall(&mut self, ms: Millis) {
        let at = self.os.now();
        let cur = self.os.focus();
        let reread = if cur != self.focus {
            self.focus_changed(cur, at);
            true
        } else {
            let carried = self.sync_layout(at, false) == Some(false);
            if carried {
                self.chat_entered(at, false);
            }
            carried
        };
        self.note("stall", "silent", 0, ms, reread);
    }

    /// Окно или поле с фокусом могло смениться (сигнал наблюдателя).
    pub fn on_focus_hint(&mut self) {
        let at = self.os.now();
        let cur = self.os.focus();
        // Переднее окно сменилось не меньше двух раз, а фокус там же, где был: человек ушёл и
        // вернулся, пока контроллер был занят. Это такой же вход в окно, как замеченный.
        let revisit = cur.is_some()
            && cur == self.focus
            && self.os.focus_moves().saturating_sub(self.moves) >= 2;
        if cur != self.focus || revisit {
            self.focus_changed(cur, at);
            self.note(
                "focus",
                match (cur.is_some(), revisit) {
                    (false, _) => "none",
                    (true, false) => "window",
                    (true, true) => "revisit",
                },
                0,
                0,
                true,
            );
        } else if let Some(f) = cur {
            // Окно то же: возможно, фокус перешёл на другой элемент внутри него (страница в
            // браузере). Решит ответ о поле. Новое окно, пока оно строится, не трогаем: о поле
            // спросим, когда тишина кончится.
            if self.quiet_until(at).is_none() {
                self.request_probe(&f, at);
            }
        }
        self.rearm();
    }

    /// Ответ о поле с фокусом.
    pub fn on_probe(&mut self, token: u64, probe: Probe) {
        let at = self.os.now();
        let waited = self.probe_sent.map_or(0, |t| at.saturating_sub(t));
        if token != self.token {
            self.note("probe", "stale", 0, waited, false);
            return;
        }
        let kind = match probe.password {
            Some(true) => "password",
            Some(false) => "plain",
            None => "unknown",
        };
        self.note("probe", kind, 0, waited, probe.password.is_some());
        self.probe_sent = None;
        let Some(f) = self.focus else {
            return;
        };
        if self.field.is_some()
            && self.text
            && probe.element != self.element
            && probe.kind != 0
            && !probe.takes_text()
        {
            // Фокус в окне, где есть поле, объявлен на элементе, в который текст не набирают:
            // подсказка, меню, строка списка. VS Code время от времени посреди слова на
            // 50–150 мс называет так строку своей подсказки, а набор идёт в редактор. Поле и
            // слово остаются прежними; ждать возврата фокуса нельзя: пока разделитель задержан,
            // VS Code фокус не возвращает (четвёртый прогон в ВМ).
            let traits = u64::from(probe.traits);
            self.note("focus", "popup", probe.kind as usize, traits, true);
            return;
        }
        if self.field.is_some() && probe.element != self.element {
            let word = self.ctl.buffer_len() > 0;
            let by_hand = self
                .nav_at
                .is_some_and(|t| at.saturating_sub(t) <= NAV_LAG_MS);
            if word && probe.element == self.also {
                // Фокус вернулся туда, откуда ушёл вслед за действием человека: это был не
                // переход в другое поле. Слово может относиться к обоим элементам.
                self.also = self.element;
                self.moved = None;
                self.entered = None;
                self.note("focus", "back", probe.kind as usize, 0, true);
            } else if word && by_hand {
                // Человек сам перешёл в другое поле, а сообщение об этом опоздало: набранное
                // уже относится к новому полю, слово не сбрасываем.
                self.also = self.element;
                self.moved = None;
                self.entered = Some(at);
                let lag = at.saturating_sub(self.nav_at.unwrap_or(at));
                self.note("focus", "entered", probe.kind as usize, lag, true);
                self.sync_layout(at, true);
            } else {
                // Слово начато, а фокус ушёл сам. Сразу слово не сбрасываем: фокус может тут
                // же вернуться (ELEMENT_SETTLE_MS); до тех пор поле считается неизвестным.
                // Если слова нет, терять нечего: смена действует сразу.
                let since = *self.moved.get_or_insert(at);
                if word && at.saturating_sub(since) < ELEMENT_SETTLE_MS {
                    let traits = u64::from(probe.traits);
                    self.note("focus", "moved", probe.kind as usize, traits, true);
                    self.gate.set_field_known(false);
                    self.rearm();
                    return;
                }
                // Фокус остался на новом элементе: слово и отмена к нему не относятся (FR-13).
                self.moved = None;
                self.also = 0;
                self.entered = None;
                self.feed(InputEvent::FocusChanged { at });
                self.note(
                    "focus",
                    "element",
                    probe.kind as usize,
                    at.saturating_sub(since),
                    true,
                );
                self.sync_layout(at, true);
                self.chat_entered(at, true);
            }
        } else if let Some(since) = self.moved.take() {
            // Фокус вернулся на прежний элемент: слово продолжается.
            self.note(
                "focus",
                "returned",
                probe.kind as usize,
                at.saturating_sub(since),
                true,
            );
        }
        self.element = probe.element;
        self.text = probe.takes_text();
        self.chat_probe(&probe);
        self.gate.set_field_known(probe.password.is_some());
        self.field = probe.password.map(|is_password| FieldInfo {
            app: self.app.name.clone(),
            window: f.top,
            is_password,
            is_read_only: false,
            ime_composing: false,
            elevated: self.app.elevated,
        });
        self.rearm();
    }

    /// Новые настройки: действуют со следующего нажатия.
    pub fn set_config(&mut self, cfg: EngineConfig) {
        self.ctl.config = cfg.core.clone();
        self.cfg = cfg;
        if !self.cfg.chat.enabled || self.cfg.core.paused {
            self.chat_cancel();
        }
        self.rearm();
    }

    /// Обработать всё, что накопилось в очереди перехвата.
    pub fn pump(&mut self) {
        while let Some(ev) = self.gate.pop() {
            self.gate.beat(self.tick32());
            self.last_seq = ev.seq;
            if self.gate.take_overflow() {
                // Часть событий потеряна: накопленному слову верить нельзя.
                let at = self.os.now();
                self.feed(InputEvent::FocusChanged { at });
                self.note("overflow", "queue", 0, 0, false);
            }
            match ev.kind {
                Kind::Mouse | Kind::Foreign => {
                    let at = self.os.now();
                    self.feed(InputEvent::Mouse { at });
                    if ev.kind == Kind::Mouse {
                        self.nav_at = Some(at);
                        self.chat_recheck(at);
                    }
                }
                Kind::Key => self.on_key(&ev),
            }
            self.rearm();
            if ev.held {
                self.release(ev.seq);
            }
        }
    }

    fn on_key(&mut self, ev: &RawEvent) {
        let at = self.os.now();
        let stroke = Stroke {
            pos: ev.pos(),
            shift: ev.mods.shift(),
            ctrl: ev.mods.ctrl(),
            alt: ev.mods.alt(),
            win: ev.mods.win(),
        };
        if self.cfg.hotkeys.iter().any(|h| h.matches(ev)) {
            // Собственная горячая клавиша: ядру её не показываем, иначе она погасила бы отмену.
            if ev.held {
                self.os.tap(stroke);
            }
            return;
        }
        let cur = self.os.focus();
        if cur != self.focus {
            self.focus_changed(cur, at);
        } else {
            self.sync_layout(at, false);
            let unsettled = self
                .moved
                .is_some_and(|t| at.saturating_sub(t) >= ELEMENT_SETTLE_MS);
            if self.field.is_none() || unsettled {
                if let (Some(f), true) = (
                    cur,
                    self.probe_sent
                        .is_none_or(|t| at.saturating_sub(t) > PROBE_RETRY_MS),
                ) {
                    self.request_probe(&f, at);
                }
            }
        }
        self.confirm_entered(at);
        let fresh = self.ctl.buffer_len() == 0;
        let act = self.feed(InputEvent::KeyDown {
            pos: ev.pos(),
            mods: Modifiers {
                shift: ev.mods.shift(),
                caps: ev.mods.caps(),
                altgr: false,
                ctrl: ev.mods.ctrl(),
                alt: ev.mods.alt(),
                win: ev.mods.win(),
            },
            at,
            injected_by_us: false,
        });
        match (act, ev.held) {
            (None, false) => {}
            // Клавиша задержана, а действия нет: отдаём её программе как есть.
            (None, true) => self.replay(stroke),
            (Some(a), true) => self.execute(a, Some(stroke)),
            (Some(a), false) => {
                // Перехват не задержал клавишу (список был устаревшим), она уже в программе.
                // Исправлять поверх неё нельзя: отказываемся.
                let keys = action_keys(&a);
                self.cancel_retype();
                self.note("skip", "late", keys, 0, false);
            }
        }
        self.chat_key(ev, at);
        if self.ctl.buffer_len() == 0 {
            if is_navigation(ev) {
                self.nav_at = Some(self.os.now());
            }
        } else if fresh {
            // Началось новое слово: оно относится только к элементу, который сейчас в фокусе.
            self.also = 0;
        }
    }

    /// Переход в другое поле, принятый без сброса слова, подтвердился (фокус не вернулся):
    /// сообщаем ядру.
    fn confirm_entered(&mut self, at: Millis) {
        if self
            .entered
            .is_some_and(|t| at.saturating_sub(t) >= ELEMENT_SETTLE_MS)
        {
            self.entered = None;
            self.feed(InputEvent::FieldEntered { at });
        }
    }

    /// Ядро уже считает, что перенабор начат; сообщаем, что его не было.
    fn cancel_retype(&mut self) {
        let at = self.os.now();
        self.feed(InputEvent::RetypeDone {
            completed: false,
            at,
        });
        // Ядро запомнило раскладку, которую собиралось включить: возвращаем настоящую.
        self.sync_layout(at, true);
    }

    /// Какой Shift нужен при повторе клавиши. Если Caps Lock с момента нажатия переключили,
    /// для буквы Shift меняется на противоположный: на регистр буквы они действуют одинаково.
    fn stroke_of(&self, key: TypedKey, layout: &LayoutId) -> Stroke {
        let mut shift = key.shift;
        if key.caps != self.gate.caps_on() {
            let letter = self
                .ctl
                .catalog()
                .translate(layout, key.pos, Modifiers::default())
                .is_some_and(|t| t.chars().any(char::is_alphabetic));
            if letter {
                shift = !shift;
            }
        }
        Stroke {
            shift,
            ..Stroke::plain(key.pos.scan, key.pos.extended)
        }
    }

    fn tap(&mut self, stroke: Stroke) {
        self.os.tap(stroke);
        self.gate.beat(self.tick32());
    }

    /// Отдать программе клавишу человека, которую перехват задержал, а ядро оставило как есть.
    /// Вскоре после перенабора (`replay_pace_ms`, `sync_ms`) — с паузой и ожиданием окна:
    /// программа может не успевать за пачкой нажатий.
    fn replay(&mut self, stroke: Stroke) {
        let now = self.os.now();
        let after_retype = self
            .retyped_at
            .filter(|t| now.saturating_sub(*t) < REPLAY_CARE_MS);
        let Some(t) = after_retype else {
            self.retyped_at = None;
            self.os.tap(stroke);
            return;
        };
        let wait = (t + Millis::from(self.cfg.replay_pace_ms)).saturating_sub(now);
        if wait > 0 {
            self.os.pause(wait as u32);
        }
        match self.focus {
            Some(f) if self.cfg.sync_ms > 0 => {
                self.barrier(&f);
                self.tap_in(stroke, &f, false);
            }
            _ => self.tap(stroke),
        }
        self.retyped_at = Some(self.os.now());
    }

    /// Снять задержку клавиш после события `seq`, если за ним ничего не нажато. Shift и Ctrl,
    /// задержанные перехватом, подаются до снятия: следующая клавиша человека должна застать
    /// их в системе. Второй раз — для события, которое пришло между подачей и снятием.
    ///
    /// Пока в очереди ждут клавиши человека, Shift и Ctrl не подаются: каждая клавиша несёт
    /// свои модификаторы, а поданный раньше времени Shift пришлось бы снимать вокруг клавиш,
    /// нажатых до него. Блокнот такую обёртку не выдерживает: «созвон в Zoom» выходило как
    /// «созвон В Zoom» (третий прогон в ВМ, 6 декабря).
    ///
    /// Перед подачей выдерживается `MOD_QUIET_MS` после нашего последнего нажатия. Клавиши,
    /// нажатые за это время, идут первыми.
    fn release(&mut self, seq: u64) {
        if !self.gate.is_empty() {
            return;
        }
        if self.quiet_before_mods() && !self.gate.is_empty() {
            return;
        }
        self.os.settle_mods();
        if self.gate.release(seq) {
            self.os.settle_mods();
        }
    }

    /// Если задержанные Shift или Ctrl ждут подачи, а наше последнее нажатие было только что,
    /// выждать остаток `MOD_QUIET_MS`. `true` — пришлось ждать.
    fn quiet_before_mods(&mut self) -> bool {
        if !self.gate.mods_pending() {
            return false;
        }
        let Some(t) = self.retyped_at else {
            return false;
        };
        let wait = (t + MOD_QUIET_MS).saturating_sub(self.os.now());
        if wait == 0 {
            return false;
        }
        self.os.pause(wait as u32);
        self.gate.beat(self.tick32());
        true
    }

    /// Дождаться, пока окно разберёт свою очередь (`EngineConfig::sync_barrier`). На всё
    /// ожидание не больше `sync_ms`.
    fn barrier(&mut self, focus: &Focus) {
        let limit = self.cfg.sync_ms;
        if limit == 0 {
            return;
        }
        let started = self.os.now();
        for _ in 0..self.cfg.sync_barrier {
            self.wait_window(focus);
            if self.os.now().saturating_sub(started) >= Millis::from(limit) {
                break;
            }
        }
        self.gate.beat(self.tick32());
    }

    /// Дождаться, пока окно вернётся к разбору сообщений (`EngineConfig::sync_ms`). Окно,
    /// которое не ответило в срок, до конца перенабора больше не ждём: иначе зависшая
    /// программа растянула бы исправление на срок ожидания, умноженный на число нажатий.
    fn wait_window(&mut self, focus: &Focus) {
        let limit = self.cfg.sync_ms;
        if limit == 0 || self.sync_off {
            return;
        }
        if !self.os.sync(focus, limit) {
            self.sync_off = true;
        }
    }

    /// Нажатие при перенаборе в поле `focus`: с ожиданием окна, если оно включено.
    fn tap_in(&mut self, stroke: Stroke, focus: &Focus, paced: bool) {
        let limit = self.cfg.sync_ms;
        if limit > 0 && self.cfg.sync_split {
            self.os.tap_split(stroke, focus, limit);
        } else {
            self.os.tap(stroke);
            self.wait_window(focus);
        }
        self.gate.beat(self.tick32());
        if paced {
            self.os.pause(self.cfg.pace_ms);
        }
    }

    /// Выполнить действие ядра: стереть, сменить раскладку с подтверждением, нажать те же
    /// клавиши (ADR-028). `trigger` — задержанная клавиша, которая запустила действие.
    fn execute(&mut self, action: Action, trigger: Option<Stroke>) {
        let t0 = self.os.now();
        let (what, backspaces, set_layout, keys, after) = match action {
            Action::Correct {
                backspaces,
                set_layout,
                keys,
                after,
                ..
            } => ("fix", backspaces, set_layout, keys, Some(after)),
            Action::Undo {
                backspaces,
                set_layout,
                keys,
                ..
            } => ("undo", backspaces, set_layout, keys, None),
        };
        let n = keys.len();
        let Some(focus) = self.focus else {
            if let Some(t) = trigger {
                self.tap(t);
            }
            self.cancel_retype();
            self.note("skip", "no_focus", n, 0, false);
            return;
        };
        // Страховка перед стиранием (ADR-027): пароль не трогаем, выделение убираем.
        let guard = self.os.guard(&focus);
        self.gate.beat(self.tick32());
        if guard.password == Some(true) {
            if let Some(f) = self.field.as_mut() {
                f.is_password = true;
            }
            if let Some(t) = trigger {
                self.tap(t);
            }
            self.cancel_retype();
            self.note("skip", "password", 0, 0, false);
            return;
        }
        self.sync_off = false;
        // Последние клавиши человека должны дойти до поля раньше стирания.
        self.barrier(&focus);
        if guard.selection.is_some_and(|len| len > 0) {
            self.tap_in(Stroke::plain(scan::DELETE, true), &focus, true);
        }
        for _ in 0..backspaces {
            self.tap_in(Stroke::plain(scan::BACKSPACE, false), &focus, true);
        }
        // Запрос раскладки идёт в окно в обход очереди ввода: стирания должны быть разобраны.
        self.barrier(&focus);
        if self.cfg.before_switch_ms > 0 {
            self.os.pause(self.cfg.before_switch_ms);
            self.gate.beat(self.tick32());
        }
        let switched = self.os.switch_layout(&focus, &set_layout);
        self.gate.beat(self.tick32());
        if switched && self.cfg.after_switch_ms > 0 {
            self.os.pause(self.cfg.after_switch_ms);
            self.gate.beat(self.tick32());
        }
        if self.cfg.sync_ms > 0 && self.cfg.sync_barrier == 0 {
            self.wait_window(&focus);
            self.gate.beat(self.tick32());
        }
        self.barrier(&focus);
        // Если раскладка не подтвердилась, те же клавиши вернут в поле исходный текст: слово
        // останется таким, каким его набрал человек.
        for k in &keys {
            let s = self.stroke_of(*k, &set_layout);
            self.tap_in(s, &focus, true);
        }
        if let Some(a) = after {
            let s = self.stroke_of(a, &set_layout);
            self.tap_in(s, &focus, false);
        }
        let at = self.os.now();
        if self.cfg.replay_pace_ms > 0 || self.cfg.sync_ms > 0 {
            self.retyped_at = Some(at);
        }
        self.feed(InputEvent::RetypeDone {
            completed: switched,
            at,
        });
        if !switched {
            self.sync_layout(at, true);
        } else if what == "fix" {
            self.chat_fixed(focus.top, &set_layout);
        }
        let note = match (switched, guard.selection) {
            (false, _) => "layout_not_confirmed",
            (true, Some(len)) if len > 0 => "selection_deleted",
            (true, None) => "selection_unknown",
            (true, Some(_)) => "",
        };
        self.note(what, note, n, at.saturating_sub(t0), switched);
    }

    /// Горячая клавиша «Отменить исправление» (FR-12).
    pub fn undo_hotkey(&mut self) {
        // Пока идёт отмена, клавиши человека задерживаются, как при обычном исправлении.
        let held = self.gate.engine_hold(self.tick32());
        self.pump();
        let at = self.os.now();
        if let Some(a) = self.ctl.undo_now(at) {
            self.note("decision", "undo_hotkey", 0, 0, true);
            self.execute(a, None);
        }
        self.rearm();
        if held && self.gate.is_empty() {
            self.os.settle_mods();
            if self.gate.engine_release() {
                self.os.settle_mods();
            }
        }
        self.pump();
    }

    /// Периодическая проверка (несколько раз в секунду): сторож перехвата (NFR-07).
    pub fn idle(&mut self) {
        let now = self.os.now();
        self.gate.beat(now as u32);
        // Задержку мог снять сам перехват (контроллер долго молчал): тогда задержанные Shift и
        // Ctrl ещё не поданы.
        if !self.gate.holding() {
            self.os.settle_mods();
        }
        // Чтение поля не ответило (первое обращение к UI Automation бывает долгим, чужое окно
        // может зависнуть): спрашиваем снова. Новый запрос заменит зависший поток чтения.
        if let (Some(f), None, Some(sent)) = (self.focus, &self.field, self.probe_sent) {
            if now.saturating_sub(sent) > PROBE_RETRY_MS {
                self.note("probe", "retry", 0, now.saturating_sub(sent), false);
                self.request_probe(&f, now);
            }
        }
        self.confirm_entered(now);
        // Фокус замечен на другом элементе и с тех пор не вернулся: пора решить, остался ли он
        // там.
        if let (Some(f), Some(since), None) = (self.focus, self.moved, self.probe_sent) {
            if now.saturating_sub(since) >= ELEMENT_SETTLE_MS {
                self.request_probe(&f, now);
            }
        }
        let lag = self
            .os
            .last_input_tick()
            .wrapping_sub(self.gate.last_seen());
        // Система видела ввод заметно позже, чем перехват: Windows сняла его молча.
        if lag > HOOK_LAG_MS
            && lag < u32::MAX / 2
            && now.saturating_sub(self.last_reinstall) >= REINSTALL_EVERY_MS
        {
            self.last_reinstall = now;
            self.reinstalls += 1;
            self.os.reinstall_hooks();
            self.note("watchdog", "hooks_reinstalled", 0, 0, true);
        }
    }
}

fn action_keys(a: &Action) -> usize {
    match a {
        Action::Correct { keys, .. } | Action::Undo { keys, .. } => keys.len(),
    }
}

#[cfg(test)]
mod tests;
