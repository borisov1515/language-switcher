//! Проверки функции 2 (язык до первой буквы) в потоке контроллера на поддельной системе: окна,
//! раскладка, ответы «чтения текста». Человек нажимает клавиши и щёлкает мышью через тот же
//! затвор, что и перехват в Windows.
//!
//! Сборка: текущая из дерева. Программа: поддельная. Тип поля: условное поле ввода. Источник
//! ввода: вызовы затвора из теста. Результат (раскладка окна, набранные буквы) проверяет сам тест.

use super::*;
use crate::gate::{KeyInput, Mods, PhysMod, Verdict};
use ls_core::chat::{Print, Reading, Source};
use ls_core::langdetect::Outcome;
use ls_core::layouts::BuiltinLayouts;
use std::cell::RefCell;
use std::rc::Rc;

const RU_CHAT: &str = "Привет, завтра встречаемся около десяти возле магазина, возьми документы";
const RU_CHAT_2: &str = "Посылка пришла сегодня утром, спасибо большое, всё получилось отлично";
const EN_CHAT: &str = "Hello, please review the latest changes before tomorrow morning meeting";

const EDIT: u32 = 50004;
const BUTTON: u32 = 50000;

const CHAT: Focus = Focus {
    top: 100,
    field: 101,
    thread: 1,
    pid: 10,
};
const EDITOR: Focus = Focus {
    top: 200,
    field: 201,
    thread: 2,
    pid: 20,
};

/// Клавиша g: в русской раскладке «п».
const KEY_G: u16 = 0x22;

struct World {
    gate: Arc<Gate>,
    now: Millis,
    layout: LayoutId,
    focus: Option<Focus>,
    app: AppInfo,
    /// Запросы на чтение текста, ещё не получившие ответа.
    requests: Vec<ContextRequest>,
    /// Сколько запросов отправлено всего.
    asked: usize,
    probes: Vec<u64>,
    lines: Vec<String>,
    switch_ok: bool,
    /// Человек нажимает эту клавишу, пока идёт смена раскладки.
    key_on_switch: Option<u16>,
    /// Человек нажимает Alt+Shift, пока идёт смена раскладки.
    hotkey_on_switch: bool,
    /// Сколько раз сменилось переднее окно (счётчик наблюдателя).
    moves: u64,
    /// Что получила программа.
    typed: String,
    /// Когда создано окно верхнего уровня (номер окна, время); остальные созданы давно.
    born: Vec<(u64, Millis)>,
}

impl World {
    fn deliver(&mut self, pos: KeyPos) {
        if pos.scan == scan::SPACE {
            self.typed.push(' ');
        } else if let Some(s) = BuiltinLayouts.translate(&self.layout, pos, Modifiers::default()) {
            self.typed.push_str(&s);
        }
    }

    /// Человек нажал клавишу: то же, что делает перехват.
    fn user_key(&mut self, scan: u16, mods: u8, extended: bool) {
        self.now += 1;
        let ctrl = mods & Mods::CTRL != 0;
        if ctrl {
            self.gate.modifier(PhysMod::LCtrl, true, self.now as u32);
        }
        let verdict = self.gate.key_down(KeyInput {
            scan,
            vk: 0,
            extended,
            tick: self.now as u32,
            system_mods: Mods(mods),
            caps_on: false,
        });
        if ctrl {
            self.gate.modifier(PhysMod::LCtrl, false, self.now as u32);
        }
        self.gate.key_up(scan, extended);
        self.gate.touch(self.now as u32);
        if verdict == Verdict::Pass && mods == 0 && !extended {
            self.deliver(KeyPos { scan, extended });
        }
    }
}

struct FakeOs(Rc<RefCell<World>>);

impl Os for FakeOs {
    fn now(&self) -> Millis {
        self.0.borrow().now
    }
    fn focus(&self) -> Option<Focus> {
        self.0.borrow().focus
    }
    fn focus_moves(&self) -> u64 {
        self.0.borrow().moves
    }
    fn layout(&self, _: &Focus) -> Option<LayoutId> {
        Some(self.0.borrow().layout.clone())
    }
    fn app(&self, _: &Focus) -> AppInfo {
        self.0.borrow().app.clone()
    }
    fn switch_layout(&mut self, _: &Focus, to: &LayoutId) -> bool {
        let mut w = self.0.borrow_mut();
        w.now += 5;
        if let Some(scan) = w.key_on_switch.take() {
            w.user_key(scan, 0, false);
        }
        if std::mem::take(&mut w.hotkey_on_switch) {
            let tick = w.now as u32;
            w.gate.modifier(PhysMod::LAlt, true, tick);
            w.gate.modifier(PhysMod::LShift, true, tick);
        }
        if w.switch_ok {
            w.layout = to.clone();
        }
        w.switch_ok
    }
    fn tap(&mut self, stroke: Stroke) {
        let mut w = self.0.borrow_mut();
        w.now += 1;
        w.deliver(stroke.pos);
    }
    fn pause(&mut self, ms: u32) {
        self.0.borrow_mut().now += Millis::from(ms);
    }
    fn guard(&mut self, _: &Focus) -> Guard {
        Guard {
            password: Some(false),
            selection: Some(0),
        }
    }
    fn inspect(&mut self, _: &Focus, token: u64) {
        self.0.borrow_mut().probes.push(token);
    }
    fn last_input_tick(&self) -> u32 {
        self.0.borrow().gate.last_seen()
    }
    fn reinstall_hooks(&mut self) {}
    fn log(&mut self, _: &DiagEvent) {}
    fn read_context(&mut self, _: &Focus, req: ContextRequest) {
        let mut w = self.0.borrow_mut();
        w.asked += 1;
        w.requests.push(req);
    }
    fn log_line(&mut self, json: &str) {
        self.0.borrow_mut().lines.push(json.to_string());
    }
    fn window_age(&self, top: u64) -> Option<Millis> {
        let w = self.0.borrow();
        w.born
            .iter()
            .find(|(t, _)| *t == top)
            .map(|(_, at)| w.now.saturating_sub(*at))
    }
}

struct Rig {
    w: Rc<RefCell<World>>,
    e: Engine<FakeOs, BuiltinLayouts>,
    /// Что отвечает чтение поля об элементе с фокусом.
    element: u32,
    kind: u32,
}

fn text(lang: &str, text: &str) -> Reading {
    Reading {
        lang: Some(lang.into()),
        source: Some(Source::Near),
        letters: text.chars().filter(|c| c.is_alphabetic()).count() as u32,
        outcome: Outcome::Clear,
        print: Print::of(text.lines()),
        shape: Default::default(),
    }
}

impl Rig {
    fn new(layout: &str) -> Rig {
        Self::with(layout, |_| {})
    }

    fn with(layout: &str, tune: impl FnOnce(&mut EngineConfig)) -> Rig {
        let gate = Arc::new(Gate::new());
        let w = Rc::new(RefCell::new(World {
            gate: gate.clone(),
            now: 1000,
            layout: LayoutId(layout.into()),
            focus: Some(EDITOR),
            app: AppInfo {
                name: "editor".into(),
                elevated: false,
            },
            requests: Vec::new(),
            asked: 0,
            probes: Vec::new(),
            lines: Vec::new(),
            switch_ok: true,
            key_on_switch: None,
            hotkey_on_switch: false,
            moves: 0,
            typed: String::new(),
            born: Vec::new(),
        }));
        let classifier = Arc::new(ls_langdata::builtin_classifier());
        let mut cfg = EngineConfig::new(Config::new(BuiltinLayouts.installed()));
        cfg.chat.enabled = true;
        tune(&mut cfg);
        let e = Engine::new(FakeOs(w.clone()), BuiltinLayouts, classifier, gate, cfg);
        let mut rig = Rig {
            w,
            e,
            element: 1,
            kind: EDIT,
        };
        rig.answer_probes();
        rig
    }

    fn answer_probes(&mut self) {
        let tokens = std::mem::take(&mut self.w.borrow_mut().probes);
        for t in tokens {
            self.e.on_probe(
                t,
                Probe {
                    password: Some(false),
                    element: self.element,
                    kind: self.kind,
                    traits: 0,
                },
            );
        }
    }

    /// Прошло `ms` мс; контроллер проснулся.
    fn wait(&mut self, ms: Millis) {
        self.w.borrow_mut().now += ms;
        self.e.pump();
        self.e.chat_tick();
    }

    /// Человек перешёл в окно `focus` (раскладка в Windows общая и не меняется).
    fn go(&mut self, focus: Focus, app: &str) {
        {
            let mut w = self.w.borrow_mut();
            w.now += 20;
            w.focus = Some(focus);
            w.app.name = app.into();
        }
        self.e.on_focus_hint();
        self.answer_probes();
    }

    /// Вход в окно и ожидание до отправки запроса на чтение.
    fn enter(&mut self, focus: Focus, app: &str) {
        self.go(focus, app);
        self.wait(60);
    }

    fn click(&mut self) {
        {
            let mut w = self.w.borrow_mut();
            w.now += 20;
            w.gate.mouse();
        }
        self.e.pump();
    }

    fn key(&mut self, scan: u16) {
        self.w.borrow_mut().user_key(scan, 0, false);
        self.e.pump();
        self.e.chat_tick();
    }

    fn chord(&mut self, scan: u16, mods: u8, extended: bool) {
        self.w.borrow_mut().user_key(scan, mods, extended);
        self.e.pump();
        self.e.chat_tick();
    }

    /// Alt+Shift: раскладка меняется, клавиш в очереди нет.
    fn hotkey(&mut self, layout: &str) {
        self.alt_shift(true);
        self.w.borrow_mut().layout = LayoutId(layout.into());
        self.alt_shift(false);
    }

    /// Alt и Shift нажаты или отпущены (модификаторы через очередь не идут).
    fn alt_shift(&mut self, down: bool) {
        let w = self.w.borrow();
        let tick = w.now as u32;
        w.gate.modifier(PhysMod::LAlt, down, tick);
        w.gate.modifier(PhysMod::LShift, down, tick);
    }

    /// Человек сам переключил раскладку; ядро узнаёт об этом со следующей клавишей.
    fn switch_by_hand(&mut self, layout: &str) {
        self.hotkey(layout);
        self.chord(scan::LSHIFT, 0, false);
        // Shift через очередь не идёт: о смене узнаём по обычной клавише (стрелка).
        self.chord(0x4B, 0, true);
    }

    /// Сколько запросов на чтение ждут ответа.
    fn pending(&self) -> usize {
        self.w.borrow().requests.len()
    }

    fn asked(&self) -> usize {
        self.w.borrow().asked
    }

    /// Поток чтения ответил на последний запрос (на прежние ответа не будет).
    fn answer_with(&mut self, status: ContextStatus, reading: Reading) {
        let req = {
            let mut w = self.w.borrow_mut();
            w.now += 40;
            let last = w.requests.pop().expect("запроса на чтение нет");
            w.requests.clear();
            last
        };
        self.e.on_context(ContextAnswer {
            token: req.token,
            status,
            reading,
            ms: 40,
            screen_ms: 0,
            nodes: 120,
            kind: 0,
            trace: 0,
            err: 0,
        });
    }

    fn answer(&mut self, reading: Reading) {
        self.answer_with(ContextStatus::Read, reading);
    }

    fn layout(&self) -> String {
        self.w.borrow().layout.0.clone()
    }

    fn typed(&self) -> String {
        self.w.borrow().typed.clone()
    }

    /// Причина из последней записи журнала о функции 2.
    fn why(&self) -> String {
        let w = self.w.borrow();
        let line = w.lines.last().cloned().unwrap_or_default();
        let from = line.find("\"why\":\"").map_or(0, |i| i + 7);
        line[from..].split('"').next().unwrap_or("").to_string()
    }

    /// Раскладка на момент решения: поле `cur` последней записи журнала.
    fn cur(&self) -> String {
        let w = self.w.borrow();
        let line = w.lines.last().cloned().unwrap_or_default();
        let from = line.find("\"cur\":\"").map_or(line.len(), |i| i + 7);
        line[from..].split('"').next().unwrap_or("").to_string()
    }

    /// Почему ответ не применён: поле `late` последней записи журнала (биты `chat::late`).
    fn late(&self) -> u32 {
        let w = self.w.borrow();
        let line = w.lines.last().cloned().unwrap_or_default();
        let from = line.find("\"late\":").map_or(line.len(), |i| i + 7);
        let digits: String = line[from..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        digits.parse().unwrap_or(u32::MAX)
    }
}

#[test]
fn off_by_default() {
    assert!(
        !EngineConfig::new(Config::new(BuiltinLayouts.installed()))
            .chat
            .enabled
    );
    let mut r = Rig::with("en", |c| c.chat.enabled = false);
    r.enter(CHAT, "chat");
    r.wait(1000);
    assert_eq!(r.asked(), 0);
}

#[test]
fn entering_a_window_turns_on_the_language_of_its_text() {
    let mut r = Rig::new("en");
    r.go(CHAT, "chat");
    assert_eq!(
        r.pending(),
        0,
        "чтение идёт не сразу: фокус ещё устанавливается"
    );
    r.wait(60);
    assert_eq!(r.pending(), 1);
    assert_eq!(
        r.w.borrow().requests[0].langs,
        ["en", "ru", "uk"].map(String::from)
    );
    r.answer(text("ru", RU_CHAT));
    assert_eq!(r.layout(), "ru");
    assert_eq!(r.why(), "switch");
    // В журнале раскладка, которая была до смены: по ней видно, нужна ли была смена.
    assert_eq!(r.cur(), "en");
    assert!(
        !r.e.controller().manual_lock(),
        "собственная смена раскладки не считается ручной"
    );
    // Первая буква выходит уже в новой раскладке.
    r.key(KEY_G);
    assert_eq!(r.typed(), "п");
    // Раскладка в Windows общая: в другом окне язык берётся из его текста.
    r.enter(EDITOR, "editor");
    r.answer(text("en", EN_CHAT));
    assert_eq!(r.layout(), "en");
    assert_eq!(r.cur(), "ru");
    r.enter(CHAT, "chat");
    r.answer(text("ru", RU_CHAT));
    assert_eq!(r.layout(), "ru");
    assert_eq!(r.e.chat_counts().0, 3);
}

#[test]
fn right_layout_is_left_alone() {
    let mut r = Rig::new("ru");
    r.enter(CHAT, "chat");
    r.answer(text("ru", RU_CHAT));
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("ru", "already"));
    assert_eq!(r.e.chat_counts().0, 0);
}

#[test]
fn late_answer_does_not_touch_a_started_word() {
    let mut r = Rig::new("en");
    r.enter(CHAT, "chat");
    // Человек начал печатать раньше, чем пришёл ответ (FR-16).
    r.key(KEY_G);
    r.answer(text("ru", RU_CHAT));
    assert_eq!(r.layout(), "en");
    assert_eq!(r.why(), "late");
    // В журнале видно, что помешало: клавиша после запроса и начатое слово.
    assert_eq!(r.late(), chat::late::ACTION | chat::late::TYPING);
    r.key(KEY_G);
    assert_eq!(r.typed(), "gg");
    // Щелчок в том же чате после этого раскладку тоже не меняет: чат запомнен.
    r.key(scan::SPACE);
    r.click();
    r.wait(300);
    r.answer(text("ru", RU_CHAT));
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("en", "same_chat"));
}

#[test]
fn typing_before_the_read_cancels_it() {
    let mut r = Rig::new("en");
    r.go(CHAT, "chat");
    r.key(KEY_G);
    r.wait(500);
    assert_eq!(r.asked(), 0, "человек печатает: читать уже незачем");
}

#[test]
fn key_pressed_during_the_switch_comes_out_in_the_new_layout() {
    let mut r = Rig::new("en");
    r.enter(CHAT, "chat");
    r.w.borrow_mut().key_on_switch = Some(KEY_G);
    r.answer(text("ru", RU_CHAT));
    assert_eq!(r.layout(), "ru");
    assert_eq!(r.typed(), "п", "клавиша задержана на время смены раскладки");
    assert!(!r.w.borrow().gate.holding());
}

#[test]
fn key_already_in_the_queue_stops_the_switch() {
    let mut r = Rig::new("en");
    r.enter(CHAT, "chat");
    // Клавиша нажата, но контроллер её ещё не разобрал.
    r.w.borrow_mut().user_key(KEY_G, 0, false);
    r.answer(text("ru", RU_CHAT));
    assert_eq!(r.layout(), "en");
    assert_eq!(r.typed(), "g");
}

#[test]
fn layout_chosen_by_hand_stays_until_the_chat_changes() {
    let mut r = Rig::new("en");
    r.enter(CHAT, "chat");
    r.answer(text("ru", RU_CHAT));
    assert_eq!(r.layout(), "ru");
    r.switch_by_hand("en");
    assert!(r.e.controller().manual_lock());
    // Щелчок в том же чате: ручной выбор остаётся (FR-17).
    r.click();
    r.wait(300);
    r.answer(text("ru", RU_CHAT));
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("en", "same_chat"));
    // Ушёл в другое окно, там включился другой язык; вернулся в тот же чат: ручной выбор
    // возвращается.
    r.enter(EDITOR, "editor");
    r.answer(text(
        "uk",
        "Привіт, завтра зустрічаємося біля десятої, візьми документи",
    ));
    assert_eq!(r.layout(), "uk");
    r.enter(CHAT, "chat");
    r.answer(text("ru", RU_CHAT));
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("en", "manual"));
    // В том же окне открыт другой чат: ручной выбор забыт, включается язык переписки.
    r.click();
    r.wait(300);
    r.answer(text("ru", RU_CHAT_2));
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("ru", "switch"));
}

#[test]
fn another_chat_releases_the_manual_lock_of_the_field() {
    let mut r = Rig::new("ru");
    r.enter(CHAT, "chat");
    r.answer(text("ru", RU_CHAT));
    r.switch_by_hand("uk");
    assert!(r.e.controller().manual_lock());
    r.click();
    r.wait(300);
    r.answer(text("en", EN_CHAT));
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("en", "switch"));
    assert!(!r.e.controller().manual_lock());
}

#[test]
fn manual_switch_during_the_read_wins() {
    let mut r = Rig::new("en");
    r.enter(CHAT, "chat");
    // Человек переключил раскладку, пока шло чтение; клавиш после этого не было.
    r.hotkey("uk");
    r.answer(text("ru", RU_CHAT));
    assert_eq!(r.layout(), "uk");
    assert_eq!(r.why(), "late");
    // В журнале видно, что это ручная смена раскладки, а не набор.
    assert_eq!(r.late(), chat::late::ACTION | chat::late::MANUAL);
    assert!(r.e.controller().manual_lock());
}

#[test]
fn click_in_the_same_chat_changes_nothing_and_looks_once_more() {
    let mut r = Rig::new("en");
    r.enter(CHAT, "chat");
    r.answer(text("ru", RU_CHAT));
    // Человек переключил язык исправлением слова или иначе; щёлкнул в том же чате.
    r.click();
    r.wait(200);
    assert_eq!(
        r.pending(),
        0,
        "после щелчка программе даётся время показать чат"
    );
    r.wait(100);
    r.answer(text("ru", RU_CHAT));
    assert_eq!(r.why(), "same_chat");
    // Программа могла не успеть показать другой чат: ещё одно чтение, и только одно.
    r.wait(700);
    assert_eq!(r.pending(), 1);
    r.answer(text("en", EN_CHAT));
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("en", "switch"));
    r.wait(2000);
    assert_eq!(r.pending(), 0);
}

#[test]
fn chat_switched_from_the_keyboard_is_reread() {
    let mut r = Rig::new("en");
    r.enter(CHAT, "chat");
    r.answer(text("ru", RU_CHAT));
    let before = r.asked();
    // Ctrl+Tab.
    r.chord(scan::TAB, Mods::CTRL, false);
    r.wait(300);
    assert_eq!(r.asked(), before + 1);
    r.answer(text("en", EN_CHAT));
    assert_eq!(r.layout(), "en");
    // Ctrl+V и стрелки чтения не вызывают.
    let before = r.asked();
    r.chord(0x2F, Mods::CTRL, false);
    r.chord(0x4B, 0, true);
    r.wait(1000);
    assert_eq!(r.asked(), before);
}

#[test]
fn empty_first_answer_is_retried() {
    let mut r = Rig::new("en");
    r.enter(CHAT, "chat");
    // Браузер отдаёт дерево элементов не с первого обращения (опыт S4).
    r.answer(Reading::empty());
    assert_eq!(r.why(), "unknown");
    r.wait(310);
    assert_eq!(r.pending(), 1);
    r.answer(text("ru", RU_CHAT));
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("ru", "switch"));
}

#[test]
fn retries_are_limited() {
    let mut r = Rig::new("en");
    r.enter(CHAT, "chat");
    r.answer(Reading::empty());
    r.wait(310);
    r.answer(Reading::empty());
    r.wait(310);
    r.answer(Reading::empty());
    r.wait(5000);
    assert_eq!(r.asked(), 3, "первое чтение и два повтора");
}

#[test]
fn failed_read_is_retried_as_the_same_entry() {
    let mut r = Rig::new("en");
    r.enter(CHAT, "chat");
    r.answer_with(ContextStatus::Failed, Reading::empty());
    r.wait(310);
    r.answer(text("ru", RU_CHAT));
    assert_eq!(r.layout(), "ru");
}

#[test]
fn password_and_excluded_programs_are_not_touched() {
    let mut r = Rig::new("en");
    r.enter(CHAT, "chat");
    r.answer_with(ContextStatus::Password, Reading::empty());
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("en", "password"));
    r.wait(2000);
    assert_eq!(r.pending(), 0, "поле пароля повторно не читается");

    let mut r = Rig::with("en", |c| c.core.excluded_apps = vec!["Terminal".into()]);
    r.enter(CHAT, "terminal");
    assert_eq!(r.asked(), 0);
    assert_eq!(r.why(), "excluded");
}

#[test]
fn answer_for_a_window_already_left_is_dropped() {
    let mut r = Rig::new("en");
    r.enter(CHAT, "chat");
    let stale = r.w.borrow().requests[0].token;
    r.go(EDITOR, "editor");
    r.e.on_context(ContextAnswer {
        token: stale,
        status: ContextStatus::Read,
        reading: text("ru", RU_CHAT),
        ms: 40,
        screen_ms: 0,
        nodes: 1,
        kind: 0,
        trace: 0,
        err: 0,
    });
    assert_eq!(r.layout(), "en");
}

#[test]
fn window_without_text_takes_the_language_typed_there() {
    let mut r = Rig::new("ru");
    r.enter(CHAT, "chat");
    // В окне ещё ничего не набирали: читателю это сказано (окно без места ввода он тогда
    // не читает).
    assert!(!r.w.borrow().requests[0].typed);
    r.answer(Reading::empty());
    // Три русских слова в этом окне.
    for word in [[0x22u16, 0x23, 0x30, 0x20, 0x14, 0x31]; 3] {
        for scan in word {
            r.key(scan);
        }
        r.key(scan::SPACE);
    }
    assert_eq!(r.typed(), "привет привет привет ");
    r.wait(5000);
    r.enter(EDITOR, "editor");
    r.answer(text("en", EN_CHAT));
    assert_eq!(r.layout(), "en");
    r.enter(CHAT, "chat");
    assert!(
        r.w.borrow().requests[0].typed,
        "в этом окне слова уже набирали"
    );
    r.answer(Reading::empty());
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("ru", "switch"));
    assert!(r
        .w
        .borrow()
        .lines
        .last()
        .unwrap()
        .contains("\"src\":\"memory\""));
}

#[test]
fn click_on_a_button_is_not_a_reason_to_read() {
    let mut r = Rig::new("en");
    r.kind = BUTTON;
    r.enter(CHAT, "chat");
    assert_eq!((r.asked(), r.why().as_str()), (0, "not_text"));
    r.click();
    r.wait(1000);
    assert_eq!(r.asked(), 0);
}

#[test]
fn element_the_reader_calls_not_text_is_left_alone() {
    // Чтение поля ничего определённого об элементе не сказало, а поток чтения текста увидел,
    // что это не поле.
    let mut r = Rig::new("en");
    r.kind = 0;
    r.enter(CHAT, "chat");
    r.answer_with(ContextStatus::NotText, Reading::empty());
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("en", "not_text"));
    r.wait(2000);
    assert_eq!(r.pending(), 0);
}

#[test]
fn another_field_of_the_same_window_is_an_entry() {
    let mut r = Rig::new("en");
    r.enter(CHAT, "chat");
    r.answer(text("ru", RU_CHAT));
    assert_eq!(r.layout(), "ru");
    // Человек щёлкнул в другое поле той же страницы: рядом с ним другой текст.
    r.click();
    r.element = 2;
    r.e.on_focus_hint();
    r.answer_probes();
    r.wait(60);
    assert_eq!(
        r.pending(),
        1,
        "новое поле читается как вход, без паузы после щелчка"
    );
    r.answer(text("en", EN_CHAT));
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("en", "switch"));
}

/// Три русских слова в окне с фокусом: язык последних слов окна становится русским.
fn type_three_russian_words(r: &mut Rig) {
    for word in [[0x22u16, 0x23, 0x30, 0x20, 0x14, 0x31]; 3] {
        for scan in word {
            r.key(scan);
        }
        r.key(scan::SPACE);
    }
    assert_eq!(r.typed(), "привет привет привет ");
}

/// Фокус перешёл на другой элемент того же окна; запрос на чтение отправлен.
fn move_inside(r: &mut Rig, element: u32) {
    r.element = element;
    r.e.on_focus_hint();
    r.answer_probes();
    r.wait(60);
}

fn last_line(r: &Rig) -> String {
    r.w.borrow().lines.last().cloned().unwrap_or_default()
}

#[test]
fn language_typed_in_a_chat_beats_its_text_on_return() {
    // Решение владельца 13 декабря: там, где человек уже печатал, включается его язык, а
    // текст переписки решает только в чатах, где он ещё не печатал.
    let mut r = Rig::new("ru");
    r.enter(CHAT, "chat");
    r.answer(text("ru", RU_CHAT));
    type_three_russian_words(&mut r);
    r.wait(5000);
    r.enter(EDITOR, "editor");
    r.answer(text("en", EN_CHAT));
    assert_eq!(r.layout(), "en");
    // За это время в чат пришло сообщение на английском: ближайший к полю текст английский.
    r.enter(CHAT, "chat");
    r.answer(text("en", &format!("Please send the invoice\n{RU_CHAT}")));
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("ru", "switch"));
    assert!(last_line(&r).contains("\"src\":\"chat_memory\""));
    // Другой чат того же окна, в котором он не печатал: решает текст.
    r.wait(3000);
    r.click();
    r.wait(300);
    r.answer(text("en", EN_CHAT));
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("en", "switch"));
    assert!(last_line(&r).contains("\"src\":\"near\""));
    // Возврат в первый чат: снова его язык.
    r.wait(3000);
    r.click();
    r.wait(300);
    r.answer(text("ru", RU_CHAT));
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("ru", "switch"));
    assert!(last_line(&r).contains("\"src\":\"chat_memory\""));
}

#[test]
fn element_without_text_in_the_same_window_keeps_the_layout() {
    // Журнал владельца 12 декабря: в браузере он набирал по-русски, потом открыл английскую
    // страницу. Каждый переход на элемент без текста возвращал русскую раскладку по памяти
    // окна, а следующий переход на страницу снова включал английскую.
    let mut r = Rig::new("ru");
    r.enter(CHAT, "chrome");
    r.answer(Reading::empty());
    type_three_russian_words(&mut r);
    r.wait(5000);
    // Другая вкладка того же окна: страница на английском.
    r.click();
    move_inside(&mut r, 2);
    r.answer(text("en", EN_CHAT));
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("en", "switch"));
    assert!(last_line(&r).contains("\"cause\":\"moved\""));
    // Поле без текста рядом (адресная строка): раскладка остаётся английской.
    r.wait(3000);
    r.click();
    move_inside(&mut r, 3);
    r.answer(Reading::empty());
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("en", "unknown"));
    assert!(last_line(&r).contains("\"cause\":\"moved\""));
    // Повторы чтения пустого места раскладку тоже не трогают.
    while r.pending() > 0 {
        r.answer(Reading::empty());
        r.wait(400);
    }
    r.wait(2000);
    assert_eq!(r.layout(), "en");
}

#[test]
fn focus_that_settles_right_after_entering_a_window_is_the_same_entry() {
    // Браузер при входе в окно сначала называет кнопку, через 150 мс поле: это вход в окно,
    // и язык последних набранных в нём слов действует, если текста рядом нет.
    let mut r = Rig::new("ru");
    r.enter(CHAT, "chrome");
    r.answer(Reading::empty());
    type_three_russian_words(&mut r);
    r.wait(5000);
    r.enter(EDITOR, "editor");
    r.answer(text("en", EN_CHAT));
    assert_eq!(r.layout(), "en");
    // Возврат в браузер: фокус сначала на кнопке.
    r.kind = BUTTON;
    r.element = 7;
    r.enter(CHAT, "chrome");
    assert_eq!(r.why(), "not_text");
    // Через 150 мс фокус на поле без текста.
    r.kind = EDIT;
    r.wait(90);
    move_inside(&mut r, 8);
    r.answer(Reading::empty());
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("ru", "switch"));
    let line = last_line(&r);
    assert!(line.contains("\"src\":\"memory\"") && line.contains("\"cause\":\"entered\""));
}

#[test]
fn switch_that_was_not_confirmed_is_reported() {
    let mut r = Rig::new("en");
    r.w.borrow_mut().switch_ok = false;
    r.enter(CHAT, "chat");
    r.answer(text("ru", RU_CHAT));
    assert_eq!(
        (r.layout().as_str(), r.why().as_str()),
        ("en", "not_switched")
    );
    assert!(!r.w.borrow().gate.holding());
}

#[test]
fn log_has_codes_and_numbers_only() {
    let mut r = Rig::new("en");
    r.enter(CHAT, "chat");
    r.answer(text("ru", RU_CHAT));
    let line = r.w.borrow().lines.last().cloned().unwrap();
    assert!(line.contains("\"ev\":\"context\"") && line.contains("\"lang\":\"ru\""));
    assert!(line.contains("\"src\":\"near\"") && line.contains("\"cause\":\"entered\""));
    for word in RU_CHAT.split(|c: char| !c.is_alphabetic()) {
        assert!(
            word.is_empty() || !line.contains(word),
            "в журнале текст: {word}"
        );
    }
}

#[test]
fn layout_carried_into_the_window_by_the_system_is_not_a_manual_choice() {
    // Раскладка в Windows общая: в окно, получившее фокус, она переносится из прежнего окна
    // чуть позже самого фокуса. Человек при этом ничего не переключал (прогон в ВМ 9 декабря:
    // вход по Alt+Tab, 0 из 12).
    let mut r = Rig::new("en");
    r.go(CHAT, "chat");
    r.w.borrow_mut().layout = LayoutId("uk".into());
    r.wait(60);
    r.answer(text("ru", RU_CHAT));
    assert_eq!(r.layout(), "ru");
    assert_eq!(r.why(), "switch");
    assert!(!r.e.controller().manual_lock());
    // И в следующий раз так же: «ручного выбора» за окном не записано.
    r.enter(EDITOR, "editor");
    r.answer(text("en", EN_CHAT));
    assert_eq!(r.layout(), "en");
    r.go(CHAT, "chat");
    r.wait(60);
    r.answer(text("ru", RU_CHAT));
    assert_eq!(r.layout(), "ru");
    assert_eq!(r.why(), "switch");
}

#[test]
fn hotkey_pressed_on_the_way_into_the_window_is_not_a_choice_for_it() {
    // Alt+Shift+Tab: сочетание нажато до входа в окно и к его раскладке не относится.
    let mut r = Rig::new("en");
    r.alt_shift(true);
    r.go(CHAT, "chat");
    r.alt_shift(false);
    r.w.borrow_mut().layout = LayoutId("uk".into());
    r.wait(60);
    r.answer(text("ru", RU_CHAT));
    assert_eq!(r.layout(), "ru");
    assert_eq!(r.why(), "switch");
}

#[test]
fn shift_for_a_capital_letter_is_not_a_layout_hotkey() {
    let mut r = Rig::new("en");
    r.go(CHAT, "chat");
    r.w.borrow_mut().layout = LayoutId("uk".into());
    // Shift нажат один: раскладку так не меняют.
    r.chord(scan::LSHIFT, 0, false);
    r.chord(0x4B, 0, true);
    assert!(!r.e.controller().manual_lock());
}

#[test]
fn clicks_inside_a_document_read_from_the_screen_do_not_recognize_it_again() {
    // Редактор без доступного текста: язык при входе взят с экрана, приметы чата у него нет.
    let mut r = Rig::new("en");
    r.enter(EDITOR, "editor");
    assert!(r.w.borrow().requests[0].screen);
    r.answer(Reading {
        source: Some(Source::Screen),
        print: Print::default(),
        ..text("ru", RU_CHAT)
    });
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("ru", "switch"));
    r.click();
    r.wait(400);
    assert_eq!(r.pending(), 1);
    assert!(
        !r.w.borrow().requests[0].screen,
        "щелчок в документе не повод распознавать экран заново"
    );
    r.answer(Reading::empty());
    assert_eq!(r.layout(), "ru");
    // Новый вход в окно снова смотрит на экран.
    r.enter(CHAT, "chat");
    r.answer(text("en", EN_CHAT));
    r.enter(EDITOR, "editor");
    assert!(r.w.borrow().requests[0].screen);
}

#[test]
fn hotkey_pressed_while_the_program_switches_is_still_a_manual_choice() {
    // Сочетание нажато в те миллисекунды, пока программа сама включала раскладку по тексту
    // чата (сборка CI 9 декабря: ручной выбор после этого потерялся).
    let mut r = Rig::new("en");
    r.enter(CHAT, "chat");
    r.w.borrow_mut().hotkey_on_switch = true;
    r.answer(text("ru", RU_CHAT));
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("ru", "switch"));
    // Система выполнила сочетание: раскладка сменилась, человек отпустил клавиши.
    r.w.borrow_mut().layout = LayoutId("en".into());
    r.alt_shift(false);
    r.chord(0x4B, 0, true);
    assert!(r.e.controller().manual_lock());
    r.enter(EDITOR, "editor");
    r.answer(text(
        "uk",
        "Привіт, завтра зустрічаємося біля десятої, візьми документи",
    ));
    assert_eq!(r.layout(), "uk");
    r.enter(CHAT, "chat");
    r.answer(text("ru", RU_CHAT));
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("en", "manual"));
}

#[test]
fn after_a_long_silence_of_the_controller_the_window_is_read_again() {
    // CI 10 декабря: контроллер молчал 4 секунды, человек за это время ушёл в другое окно и
    // вернулся, раскладка стала другой. О переходах контроллер не узнал и считал чат прежним.
    let mut r = Rig::new("en");
    r.enter(CHAT, "chat");
    r.answer(text("ru", RU_CHAT));
    assert_eq!(r.layout(), "ru");
    r.w.borrow_mut().layout = LayoutId("en".into());
    r.wait(4000);
    r.e.on_stall(4000);
    r.click();
    r.wait(300);
    r.answer(text("ru", RU_CHAT));
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("ru", "switch"));
    assert!(!r.e.controller().manual_lock());
}

#[test]
fn silence_without_a_layout_change_reads_nothing() {
    // Молчанием может оказаться долгий перенабор: раскладка та, что знает программа.
    let mut r = Rig::new("en");
    r.enter(CHAT, "chat");
    r.answer(text("ru", RU_CHAT));
    let asked = r.asked();
    r.wait(4000);
    r.e.on_stall(4000);
    r.wait(1000);
    assert_eq!(r.asked(), asked);
    assert_eq!(r.layout(), "ru");
}

#[test]
fn hotkey_pressed_during_the_silence_is_a_manual_choice() {
    let mut r = Rig::new("en");
    r.enter(CHAT, "chat");
    r.answer(text("ru", RU_CHAT));
    let asked = r.asked();
    r.hotkey("en");
    r.wait(4000);
    r.e.on_stall(4000);
    r.wait(1000);
    assert_eq!(r.asked(), asked);
    assert_eq!(r.layout(), "en");
    assert!(r.e.controller().manual_lock());
}

#[test]
fn leaving_and_returning_unseen_by_the_controller_is_still_an_entry() {
    // CI 10 декабря: человек набрал слово сразу после входа (решения по окну не было), ушёл в
    // другое окно и вернулся, а контроллер всё это время молчал и переходов не видел. Раньше
    // щелчок по возвращении читался как «тот же чат», и раскладка оставалась чужой.
    let mut r = Rig::new("en");
    r.go(CHAT, "chat");
    r.key(KEY_G);
    r.wait(60);
    assert_eq!(r.pending(), 0, "набор отменил чтение");
    r.wait(1200);
    // Два перехода, которых контроллер не видел: фокус там же, где был.
    r.w.borrow_mut().moves += 2;
    r.click();
    r.e.on_focus_hint();
    r.wait(60);
    r.answer(text("ru", RU_CHAT));
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("ru", "switch"));
    // Один переход без смены окна (окно стало передним повторно) входом не считается.
    let asked = r.asked();
    r.w.borrow_mut().moves += 1;
    r.e.on_focus_hint();
    r.wait(1000);
    assert_eq!(r.asked(), asked);
}

#[test]
fn focus_wandering_on_its_own_does_not_switch_the_layout_back() {
    // Журнал владельца 14 декабря, ChatGPT: фокус без единого действия человека каждые 150 мс
    // переходил между частями окна с русским и английским текстом, и раскладка за полторы
    // секунды сменилась шесть раз.
    let mut r = Rig::new("en");
    r.enter(CHAT, "chatgpt");
    r.answer(text("ru", RU_CHAT));
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("ru", "switch"));
    r.wait(1500);
    move_inside(&mut r, 2);
    r.answer(text("en", EN_CHAT));
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("ru", "bounce"));
    assert!(last_line(&r).contains("\"cause\":\"moved\""));
    move_inside(&mut r, 3);
    r.answer(text("ru", RU_CHAT_2));
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("ru", "already"));
    move_inside(&mut r, 4);
    r.answer(text("en", EN_CHAT));
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("ru", "bounce"));
}

#[test]
fn after_an_action_of_the_person_the_layout_may_go_back() {
    let mut r = Rig::new("en");
    r.enter(CHAT, "chatgpt");
    r.answer(text("ru", RU_CHAT));
    assert_eq!(r.layout(), "ru");
    r.wait(1500);
    // Человек щёлкнул, и фокус перешёл на часть окна с английским текстом.
    r.click();
    move_inside(&mut r, 2);
    r.answer(text("en", EN_CHAT));
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("en", "switch"));
}

#[test]
fn focus_moving_on_its_own_may_switch_once() {
    // Окно сначала даёт фокус элементу, рядом с которым язык уже верный, а потом само переводит
    // его в поле сообщения с другим языком (так бывает в мессенджерах после входа): одна смена
    // допустима, ограничен только возврат.
    let mut r = Rig::new("en");
    r.enter(CHAT, "telegram");
    r.answer(text("en", EN_CHAT));
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("en", "already"));
    r.wait(1500);
    move_inside(&mut r, 2);
    r.answer(text("ru", RU_CHAT));
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("ru", "switch"));
}

#[test]
fn bounce_guard_belongs_to_one_window() {
    let mut r = Rig::new("en");
    r.enter(CHAT, "chatgpt");
    r.answer(text("ru", RU_CHAT));
    assert_eq!(r.layout(), "ru");
    // Другое окно появилось само (без клавиш и щелчков): его текст решает как обычно.
    r.wait(1500);
    r.enter(EDITOR, "editor");
    r.answer(text("en", EN_CHAT));
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("en", "switch"));
}

/// Окно `focus` создано только что (за `ago` мс до текущего момента).
fn born(r: &mut Rig, focus: Focus, ago: Millis) {
    let mut w = r.w.borrow_mut();
    let at = w.now.checked_sub(ago).expect("часы теста ещё не дошли");
    w.born.push((focus.top, at));
}

fn probes(r: &Rig) -> usize {
    r.w.borrow().probes.len()
}

#[test]
fn a_new_window_is_left_alone_while_it_is_built() {
    // LibreOffice Writer: запрос к доступности окна, пока оно строит документ, ломает его до
    // закрытия (ВМ, 15 декабря). Ни сведений о поле, ни чтения текста в первую секунду.
    let mut r = Rig::new("en");
    born(&mut r, CHAT, 0);
    {
        let mut w = r.w.borrow_mut();
        w.now += 20;
        w.focus = Some(CHAT);
        w.app.name = "soffice".into();
    }
    r.e.on_focus_hint();
    assert_eq!(probes(&r), 0, "о поле нового окна сразу не спрашиваем");
    // Окно строится и само двигает фокус: и тогда не спрашиваем.
    r.wait(300);
    r.e.on_focus_hint();
    assert_eq!((probes(&r), r.asked()), (0, 0));
    // Контроллер знает, когда проснуться: к концу тишины.
    let wait = r.e.chat_wait().expect("пробуждение не назначено");
    assert!(wait <= NEW_WINDOW_QUIET_MS - 320, "ждать {wait} мс");
    r.wait(wait - 1);
    assert_eq!((probes(&r), r.asked()), (0, 0), "тишина ещё не кончилась");
    r.wait(1);
    assert_eq!(probes(&r), 1, "тишина кончилась: сведения о поле запрошены");
    assert_eq!(r.asked(), 1, "и текст прочитан");
    r.answer_probes();
    r.answer(text("ru", RU_CHAT));
    assert_eq!((r.layout().as_str(), r.why().as_str()), ("ru", "switch"));
}

#[test]
fn an_old_window_is_read_at_once() {
    let mut r = Rig::new("en");
    r.wait(2000);
    born(&mut r, CHAT, NEW_WINDOW_QUIET_MS + 20);
    r.w.borrow_mut().probes.clear();
    let before = r.asked();
    {
        let mut w = r.w.borrow_mut();
        w.now += 20;
        w.focus = Some(CHAT);
    }
    r.e.on_focus_hint();
    assert_eq!(probes(&r), 1, "давно созданное окно спрашиваем сразу");
    r.answer_probes();
    r.wait(60);
    assert_eq!(r.asked(), before + 1);
}

#[test]
fn quiet_is_counted_from_the_birth_of_the_window() {
    // Окно создано за 700 мс до того, как вышло вперёд: ждать остаётся 300 мс, а не секунду.
    let mut r = Rig::new("en");
    born(&mut r, CHAT, 680);
    r.go(CHAT, "chat");
    assert_eq!(probes(&r), 0);
    r.wait(290);
    assert_eq!(r.asked(), 0);
    r.wait(20);
    assert_eq!((probes(&r), r.asked()), (1, 1));
}

#[test]
fn a_key_in_a_new_window_still_asks_about_the_field() {
    // Человек уже печатает: окно принимает ввод, и функции 1 нужны сведения о поле.
    let mut r = Rig::new("en");
    born(&mut r, CHAT, 0);
    r.go(CHAT, "dialog");
    assert_eq!(probes(&r), 0);
    r.wait(100);
    r.key(KEY_G);
    assert_eq!(
        probes(&r),
        1,
        "клавиша человека запрашивает сведения о поле"
    );
    r.answer_probes();
    r.wait(NEW_WINDOW_QUIET_MS);
    assert_eq!(probes(&r), 0, "второй раз о поле не спрашиваем");
    assert_eq!(r.asked(), 0, "человек печатает: чтение для входа не нужно");
}

#[test]
fn leaving_a_new_window_ends_its_quiet() {
    let mut r = Rig::new("en");
    born(&mut r, CHAT, 0);
    r.go(CHAT, "soffice");
    r.wait(100);
    r.w.borrow_mut().probes.clear();
    r.enter(EDITOR, "editor");
    assert_eq!(r.asked(), 1, "в старом окне читаем как обычно");
    r.answer(text("en", EN_CHAT));
    r.wait(NEW_WINDOW_QUIET_MS);
    assert_eq!(
        r.asked(),
        1,
        "конец тишины ушедшего окна ничего не запрашивает"
    );
}

#[test]
fn windows_of_the_program_itself_are_not_read() {
    let mut r = Rig::new("en");
    let before = r.asked();
    let own = Focus {
        top: 300,
        field: 301,
        thread: 3,
        pid: std::process::id(),
    };
    r.enter(own, "typoglot");
    r.wait(1000);
    assert_eq!(r.asked(), before, "окно настроек программы не читаем");
    assert_eq!(r.why(), "own");
}
