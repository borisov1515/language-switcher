//! Проверки потока контроллера на поддельной «программе»: одно поле ввода, раскладка, каретка.
//! Человек «нажимает клавиши» через тот же затвор, что и перехват в Windows; результат читается
//! из поля, а не из сообщений контроллера.

use super::*;
use crate::gate::{KeyInput, Mods, PhysMod, Verdict};
use ls_core::layouts::BuiltinLayouts;
use std::cell::RefCell;
use std::rc::Rc;

struct World {
    gate: Arc<Gate>,
    now: Millis,
    /// Текст до каретки.
    doc: String,
    /// Выделенный «хвост» после каретки (подсказка автодополнения в адресной строке).
    tail: String,
    layout: LayoutId,
    caps: bool,
    focus: Option<Focus>,
    app: AppInfo,
    /// Что отвечает чтение поля: пароль или нет; `None` — прочитать нельзя.
    password: Option<bool>,
    /// Номер элемента с фокусом, который вернёт чтение поля.
    element: u32,
    /// Тип этого элемента по UI Automation и его признаки (`Probe::traits`).
    kind: u32,
    traits: u32,
    selection_readable: bool,
    switch_ok: bool,
    taps: usize,
    /// Время каждого нажатия исполнителя.
    tap_at: Vec<Millis>,
    /// Сколько всего исполнитель простоял в паузах.
    paused: Millis,
    /// Сколько раз исполнитель ждал ответа окна и сколько мс окно отвечает; `None` — не
    /// отвечает вовсе.
    syncs: usize,
    answers_in: Option<Millis>,
    /// Сколько раз исполнителю пришлось снимать Shift вокруг клавиши без Shift.
    unshifted: usize,
    /// После нажатия номер N исполнителя человек нажимает клавишу (скан-код, Shift, Ctrl).
    script: Vec<(usize, u16, bool, bool)>,
    /// После нажатия номер N исполнителя человек нажимает (`true`) или отпускает Shift.
    shift_script: Vec<(usize, bool)>,
    /// Программа считает Shift нажатым.
    shift_sys: bool,
    /// Сколько нажатий и отпусканий Shift перехват задержал.
    shift_held_back: usize,
    /// Сколько задержанных событий Shift исполнитель подал после перенабора.
    shift_settled: usize,
    /// Когда исполнитель подал задержанный Shift.
    shift_settled_at: Vec<Millis>,
    /// Во время первой паузы не короче 15 мс человек нажимает клавишу (скан-код, Shift).
    key_in_pause: Option<(u16, bool)>,
    /// Клавиши человека, проскочившие в программу мимо задержки во время перенабора.
    slipped: usize,
    retyping: bool,
    probes: Vec<u64>,
    logs: Vec<DiagEvent>,
    chords: Vec<(usize, u16)>,
    reinstalls: usize,
    last_input: u32,
}

impl World {
    /// Программа получила нажатие.
    fn apply(&mut self, pos: KeyPos, shift: bool) {
        if pos.extended {
            if pos.scan == scan::DELETE {
                self.tail.clear();
            }
            return;
        }
        match pos.scan {
            scan::BACKSPACE => {
                // Первый Backspace стирает только выделенный хвост (как в адресной строке Chrome).
                if !self.tail.is_empty() {
                    self.tail.clear();
                } else {
                    self.doc.pop();
                }
            }
            scan::SPACE => self.put(" "),
            scan::TAB => self.put("\t"),
            scan::ENTER => self.put("\n"),
            _ => {
                let mods = Modifiers {
                    shift,
                    caps: self.caps,
                    ..Modifiers::default()
                };
                if let Some(s) = BuiltinLayouts.translate(&self.layout, pos, mods) {
                    self.put(&s);
                }
            }
        }
    }

    fn put(&mut self, s: &str) {
        self.tail.clear();
        self.doc.push_str(s);
    }

    /// Человек нажал клавишу: то же, что делает перехват.
    fn user_key(&mut self, scan: u16, shift: bool, ctrl: bool) {
        self.now += 1;
        let pos = KeyPos {
            scan,
            extended: false,
        };
        if shift {
            self.user_shift(true);
        }
        let mut system = 0;
        if self.shift_sys {
            system |= Mods::SHIFT;
        }
        if ctrl {
            self.gate.modifier(PhysMod::LCtrl, true, self.now as u32);
            system |= Mods::CTRL;
        }
        let verdict = self.gate.key_down(KeyInput {
            scan,
            vk: 0,
            extended: false,
            tick: self.now as u32,
            system_mods: Mods(system),
            caps_on: self.caps,
        });
        // Клавиша, дошедшая до программы сама, получает тот Shift, который видит программа.
        let seen_shift = self.shift_sys;
        if shift {
            self.user_shift(false);
        }
        self.gate.modifier(PhysMod::LCtrl, false, self.now as u32);
        self.gate.key_up(scan, false);
        self.last_input = self.now as u32;
        self.gate.touch(self.now as u32);
        if verdict == Verdict::Pass {
            if self.retyping {
                self.slipped += 1;
            }
            if ctrl {
                self.chords.push((self.doc.chars().count(), scan));
            } else {
                self.apply(pos, seen_shift);
            }
        }
    }

    /// Человек нажал или отпустил Shift: то же, что делает перехват.
    fn user_shift(&mut self, down: bool) {
        match self.gate.modifier(PhysMod::LShift, down, self.now as u32) {
            Verdict::Pass => self.shift_sys = down,
            Verdict::Swallow => self.shift_held_back += 1,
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
    fn layout(&self, _: &Focus) -> Option<LayoutId> {
        Some(self.0.borrow().layout.clone())
    }
    fn app(&self, _: &Focus) -> AppInfo {
        self.0.borrow().app.clone()
    }
    fn switch_layout(&mut self, _: &Focus, to: &LayoutId) -> bool {
        let mut w = self.0.borrow_mut();
        w.now += 5;
        if w.switch_ok {
            w.layout = to.clone();
        }
        w.switch_ok
    }
    fn tap(&mut self, stroke: Stroke) {
        let mut w = self.0.borrow_mut();
        w.now += 1;
        // Исполнитель приводит Shift к нужному, отсчитывая от `sys_bits`: это значение обязано
        // совпадать с тем, что видит программа, иначе буква выйдет не в том регистре.
        assert_eq!(
            w.gate.sys_bits() & PhysMod::LShift as u8 != 0,
            w.shift_sys,
            "исполнитель и программа расходятся в том, нажат ли Shift"
        );
        if !stroke.shift && w.shift_sys {
            w.unshifted += 1;
        }
        if stroke.ctrl {
            let at = w.doc.chars().count();
            w.chords.push((at, stroke.pos.scan));
        } else {
            w.apply(stroke.pos, stroke.shift);
        }
        w.taps += 1;
        let at = w.now;
        w.tap_at.push(at);
        let n = w.taps;
        let due: Vec<_> = w.script.iter().filter(|s| s.0 == n).copied().collect();
        for (_, scan, shift, ctrl) in due {
            w.user_key(scan, shift, ctrl);
        }
        let due: Vec<_> = w
            .shift_script
            .iter()
            .filter(|s| s.0 == n)
            .copied()
            .collect();
        for (_, down) in due {
            w.user_shift(down);
        }
    }
    fn settle_mods(&mut self) {
        let mut w = self.0.borrow_mut();
        let (press, lift) = w.gate.settle_mods();
        let bit = PhysMod::LShift as u8;
        if press & bit != 0 {
            w.shift_sys = true;
        }
        if lift & bit != 0 {
            w.shift_sys = false;
        }
        w.shift_settled += ((press | lift) & bit).count_ones() as usize;
        if (press | lift) & bit != 0 {
            let at = w.now;
            w.shift_settled_at.push(at);
        }
    }
    fn pause(&mut self, ms: u32) {
        let mut w = self.0.borrow_mut();
        w.now += Millis::from(ms);
        w.paused += Millis::from(ms);
        if ms >= 15 {
            if let Some((scan, shift)) = w.key_in_pause.take() {
                w.user_key(scan, shift, false);
            }
        }
    }
    fn sync(&mut self, _: &Focus, limit_ms: u32) -> bool {
        let mut w = self.0.borrow_mut();
        w.syncs += 1;
        let limit = Millis::from(limit_ms);
        let took = w.answers_in.map_or(limit, |ms| ms.min(limit));
        w.now += took;
        w.answers_in.is_some_and(|ms| ms < limit)
    }
    fn guard(&mut self, _: &Focus) -> Guard {
        let mut w = self.0.borrow_mut();
        w.retyping = true;
        Guard {
            password: w.password,
            selection: w.selection_readable.then(|| w.tail.chars().count()),
        }
    }
    fn inspect(&mut self, _: &Focus, token: u64) {
        self.0.borrow_mut().probes.push(token);
    }
    fn last_input_tick(&self) -> u32 {
        self.0.borrow().last_input
    }
    fn reinstall_hooks(&mut self) {
        self.0.borrow_mut().reinstalls += 1;
    }
    fn log(&mut self, ev: &DiagEvent) {
        let mut w = self.0.borrow_mut();
        if matches!(ev.what, "fix" | "undo" | "skip") {
            w.retyping = false;
        }
        w.logs.push(ev.clone());
    }
}

struct Rig {
    w: Rc<RefCell<World>>,
    e: Engine<FakeOs, BuiltinLayouts>,
}

/// Типы элементов по UI Automation: поле ввода и группа (так VS Code называет строку подсказки).
const EDIT: u32 = 50004;
const GROUP: u32 = 50026;

const NOTEPAD: Focus = Focus {
    top: 100,
    field: 101,
    thread: 1,
    pid: 10,
};

impl Rig {
    fn new(layout: &str) -> Rig {
        Self::with(layout, |_| {})
    }

    fn with(layout: &str, setup: impl FnOnce(&mut World)) -> Rig {
        let gate = Arc::new(Gate::new());
        let mut world = World {
            gate: gate.clone(),
            now: 1000,
            doc: String::new(),
            tail: String::new(),
            layout: LayoutId(layout.into()),
            caps: false,
            focus: Some(NOTEPAD),
            app: AppInfo {
                name: "notepad".into(),
                elevated: false,
            },
            password: Some(false),
            element: 1,
            kind: EDIT,
            traits: 0,
            selection_readable: true,
            switch_ok: true,
            taps: 0,
            tap_at: Vec::new(),
            paused: 0,
            syncs: 0,
            answers_in: Some(0),
            unshifted: 0,
            script: Vec::new(),
            shift_script: Vec::new(),
            shift_sys: false,
            shift_held_back: 0,
            shift_settled: 0,
            shift_settled_at: Vec::new(),
            key_in_pause: None,
            slipped: 0,
            retyping: false,
            probes: Vec::new(),
            logs: Vec::new(),
            chords: Vec::new(),
            reinstalls: 0,
            last_input: 0,
        };
        setup(&mut world);
        let w = Rc::new(RefCell::new(world));
        let classifier = Arc::new(ls_langdata::builtin_classifier());
        let cfg = EngineConfig::new(Config::new(BuiltinLayouts.installed()));
        let e = Engine::new(FakeOs(w.clone()), BuiltinLayouts, classifier, gate, cfg);
        let mut rig = Rig { w, e };
        rig.answer_probes();
        rig
    }

    /// Как `new`, но слово исправляется только на разделителе (исправление по началу слова,
    /// ADR-038, выключено): для проверок хода самого перенабора, где сценарий привязан к
    /// номерам нажатий исполнителя.
    fn at_space(layout: &str) -> Rig {
        Self::at_space_with(layout, |_| {})
    }

    fn at_space_with(layout: &str, setup: impl FnOnce(&mut World)) -> Rig {
        let mut rig = Self::with(layout, setup);
        let mut cfg = EngineConfig::new(Config::new(BuiltinLayouts.installed()));
        cfg.core.fix_early = false;
        rig.e.set_config(cfg);
        rig
    }

    /// Включить отмену по Backspace (ADR-010): по умолчанию она выключена, отменяет горячая
    /// клавиша.
    fn backspace_undoes(mut self) -> Rig {
        let mut cfg = self.e.cfg.clone();
        cfg.core.undo_with_backspace = true;
        self.e.set_config(cfg);
        self
    }

    /// Поток чтения поля ответил на все запросы.
    fn answer_probes(&mut self) {
        let (tokens, probe) = {
            let mut w = self.w.borrow_mut();
            let probe = Probe {
                password: w.password,
                element: w.element,
                kind: w.kind,
                traits: w.traits,
            };
            (std::mem::take(&mut w.probes), probe)
        };
        for t in tokens {
            self.e.on_probe(t, probe);
        }
    }

    /// Человек нажал клавишу, контроллер успел её обработать.
    /// Человек сам переключил раскладку сочетанием Alt+Shift (ADR-009). Смена без сочетания
    /// ручной не считается: так система переносит общую раскладку в окно с фокусом.
    fn switch_by_hand(&mut self, layout: &str) {
        let mut w = self.w.borrow_mut();
        let tick = w.now as u32;
        w.gate.modifier(PhysMod::LAlt, true, tick);
        w.gate.modifier(PhysMod::LShift, true, tick);
        w.layout = LayoutId(layout.into());
        w.gate.modifier(PhysMod::LShift, false, tick);
        w.gate.modifier(PhysMod::LAlt, false, tick);
    }

    fn press(&mut self, scan: u16, shift: bool) {
        self.press_lagging(scan, shift);
        self.e.pump();
    }

    /// Человек нажал клавишу, а контроллер ещё не проснулся.
    fn press_lagging(&mut self, scan: u16, shift: bool) {
        let mut w = self.w.borrow_mut();
        w.now += 40;
        w.user_key(scan, shift, false);
    }

    /// Человек печатает `text`, нажимая клавиши, которые дают его в раскладке `meant`.
    fn type_as(&mut self, text: &str, meant: &str) {
        for (scan, shift) in keys_of(text, meant) {
            self.press(scan, shift);
        }
    }

    fn doc(&self) -> String {
        let w = self.w.borrow();
        format!("{}{}", w.doc, w.tail)
    }

    fn layout(&self) -> String {
        self.w.borrow().layout.0.clone()
    }

    fn notes(&self, what: &str) -> Vec<&'static str> {
        self.w
            .borrow()
            .logs
            .iter()
            .filter(|l| l.what == what)
            .map(|l| l.note)
            .collect()
    }

    fn slipped(&self) -> usize {
        self.w.borrow().slipped
    }
}

fn keys_of(text: &str, meant: &str) -> Vec<(u16, bool)> {
    let meant = LayoutId(meant.to_string());
    text.chars()
        .map(|ch| match ch {
            ' ' => (scan::SPACE, false),
            '\n' => (scan::ENTER, false),
            '\t' => (scan::TAB, false),
            c => {
                let (pos, mods) = BuiltinLayouts::reverse(&meant, c)
                    .unwrap_or_else(|| panic!("нет клавиши для {c:?}"));
                (pos.scan, mods.shift)
            }
        })
        .collect()
}

#[test]
fn word_in_wrong_layout_is_fixed_on_space() {
    let mut r = Rig::new("en");
    r.type_as("привет ", "ru");
    assert_eq!(r.doc(), "привет ");
    assert_eq!(r.layout(), "ru");
    assert_eq!(r.notes("fix"), [""]);
    // Следующая буква идёт уже в новой раскладке и напрямую, без задержки (FR-02).
    r.type_as("мир", "ru");
    assert_eq!(r.doc(), "привет мир");
    assert!(!r.w.borrow().gate.holding());
}

#[test]
fn correct_words_are_left_alone_and_nothing_is_swallowed() {
    let mut r = Rig::new("en");
    r.type_as("hello world, ok ", "en");
    assert_eq!(r.doc(), "hello world, ok ");
    assert_eq!(r.w.borrow().taps, 0, "исполнитель не нажимал ничего");
    assert_eq!(r.layout(), "en");
}

#[test]
fn case_and_sign_keys_survive_the_retype() {
    let mut r = Rig::new("en");
    r.type_as("Спасибо, ", "ru");
    assert_eq!(r.doc(), "Спасибо, ");
    let mut r = Rig::new("ru");
    r.type_as("Hello ", "en");
    assert_eq!(r.doc(), "Hello ");
    assert_eq!(r.layout(), "en");
}

#[test]
fn caps_lock_word_is_retyped_in_caps() {
    let mut r = Rig::with("en", |w| w.caps = true);
    r.type_as("привет ", "ru");
    assert_eq!(r.doc(), "ПРИВЕТ ");
}

#[test]
fn by_default_backspace_right_after_fix_is_an_ordinary_key() {
    // Решение владельца от 10 декабря: Backspace нажимают постоянно, отменять им нельзя.
    let mut r = Rig::new("en");
    r.type_as("привет ", "ru");
    r.press(scan::BACKSPACE, false);
    assert_eq!(r.doc(), "привет");
    assert_eq!(r.layout(), "ru");
    assert!(r.notes("undo").is_empty());
    assert_eq!(r.slipped(), 0);
}

#[test]
fn backspace_right_after_fix_restores_text_and_layout_when_switched_on() {
    let mut r = Rig::new("en").backspace_undoes();
    r.type_as("привет ", "ru");
    r.press(scan::BACKSPACE, false);
    assert_eq!(r.doc(), "ghbdtn ");
    assert_eq!(r.layout(), "en");
    assert_eq!(r.notes("undo"), [""]);
    // Второй Backspace — обычный.
    r.press(scan::BACKSPACE, false);
    assert_eq!(r.doc(), "ghbdtn");
    assert_eq!(r.slipped(), 0);
}

#[test]
fn ending_typed_after_erasing_the_space_is_left_alone() {
    // ADR-041: «чтоб», пробел, Backspace, «ы» — это окончание слова, а не слово «і».
    let mut r = Rig::new("ru");
    r.type_as("чтоб ", "ru");
    r.press(scan::BACKSPACE, false);
    r.type_as("ы ", "ru");
    assert_eq!(r.doc(), "чтобы ");
    assert_eq!(r.layout(), "ru");
    assert!(r.notes("fix").is_empty());
    assert_eq!(r.slipped(), 0);
    // Следующее слово исправляется как обычно.
    r.type_as("hello ", "en");
    assert_eq!(r.doc(), "чтобы hello ");
    assert_eq!(r.layout(), "en");
}

#[test]
fn short_word_is_fixed_together_with_the_next_one_and_undone_with_it() {
    // ADR-034: «z ljvf» → «я дома» одним перенабором; пробел между словами нажимается заново.
    let mut r = Rig::new("en");
    r.type_as("я ", "ru");
    assert_eq!(r.doc(), "z ");
    r.type_as("дома ", "ru");
    assert_eq!(r.doc(), "я дома ");
    assert_eq!(r.layout(), "ru");
    assert_eq!(r.slipped(), 0);
    r.e.undo_hotkey();
    assert_eq!(r.doc(), "z ljvf ");
    assert_eq!(r.layout(), "en");
}

#[test]
fn mouse_click_makes_backspace_ordinary_again() {
    let mut r = Rig::new("en").backspace_undoes();
    r.type_as("привет ", "ru");
    r.w.borrow().gate.mouse();
    r.e.pump();
    r.press(scan::BACKSPACE, false);
    assert_eq!(r.doc(), "привет");
    assert_eq!(r.layout(), "ru");
}

#[test]
fn keys_typed_during_the_retype_come_after_it_in_order() {
    // FR-09: человек продолжает печатать, пока исполнитель стирает и набирает слово.
    let v = keys_of("мир", "ru");
    let mut r = Rig::at_space_with("en", |w| {
        w.script = vec![
            (2, v[0].0, false, false),
            (7, v[1].0, false, false),
            (12, v[2].0, false, false),
        ];
    });
    r.type_as("привет ", "ru");
    assert_eq!(r.doc(), "привет мир");
    assert_eq!(r.slipped(), 0, "ни одна клавиша не обогнала перенабор");
    assert!(!r.w.borrow().gate.holding(), "задержка снята");
}

#[test]
fn keys_typed_during_the_retype_are_given_back_at_the_retype_pace() {
    // Третий прогон в ВМ: клавиши человека, поданные пачкой сразу за перенабором, пропадали
    // в Блокноте. Между любыми двумя нашими нажатиями проходит не меньше шага перенабора.
    let v = keys_of("мир", "ru");
    let mut r = Rig::at_space_with("en", |w| {
        w.script = vec![
            (2, v[0].0, false, false),
            (7, v[1].0, false, false),
            (12, v[2].0, false, false),
        ];
    });
    r.type_as("привет ", "ru");
    assert_eq!(r.doc(), "привет мир");
    let at = r.w.borrow().tap_at.clone();
    // 6 стираний, 6 букв, пробел и три клавиши человека.
    assert_eq!(at.len(), 16);
    for pair in at.windows(2) {
        assert!(pair[1] - pair[0] >= 10, "нажатия идут пачкой: {at:?}");
    }
    assert!(!r.w.borrow().gate.holding());
}

#[test]
fn shift_pressed_after_keys_typed_during_the_retype_does_not_reach_them() {
    // «созвон в Zoom»: «в» и пробел нажаты во время перенабора, потом человек нажал Shift для
    // следующей буквы. Shift подаётся программе после этих клавиш, а не до них.
    let v = keys_of("в ", "ru");
    let mut r = Rig::at_space_with("en", |w| {
        w.script = vec![(3, v[0].0, false, false), (6, v[1].0, false, false)];
        w.shift_script = vec![(9, true)];
    });
    r.type_as("привет ", "ru");
    assert_eq!(r.doc(), "привет в ");
    assert_eq!(r.w.borrow().shift_held_back, 1);
    assert_eq!(
        r.w.borrow().unshifted,
        0,
        "Shift подан раньше клавиш, нажатых до него"
    );
    assert!(
        r.w.borrow().shift_sys,
        "Shift человека не дошёл до программы"
    );
    assert!(!r.w.borrow().gate.holding());
}

#[test]
fn shift_held_back_is_given_some_time_after_our_last_key() {
    // Блокнот обрабатывает нажатия с запозданием: Shift, поданный сразу за нашей клавишей,
    // делал заглавной букву перед ней («созвон В Zoom» в четвёртом прогоне в ВМ).
    let v = keys_of("в ", "ru");
    let mut r = Rig::at_space_with("en", |w| {
        w.script = vec![(3, v[0].0, false, false), (6, v[1].0, false, false)];
        w.shift_script = vec![(9, true)];
    });
    r.type_as("привет ", "ru");
    assert_eq!(r.doc(), "привет в ");
    let w = r.w.borrow();
    let last_tap = *w.tap_at.last().unwrap();
    assert_eq!(w.shift_settled_at.len(), 1);
    let gap = w.shift_settled_at[0] - last_tap;
    assert!(gap >= 29, "Shift подан через {gap} мс после нашей клавиши");
    assert!(w.shift_sys);
    assert!(!w.gate.holding());
}

#[test]
fn key_pressed_while_shift_waits_goes_before_it() {
    // Пока задержанный Shift ждёт своей паузы, человек нажал с ним букву: буква идёт первой
    // и несёт свой Shift сама, а Shift подаётся после неё.
    let v = keys_of("в ", "ru");
    let z = keys_of("Я", "ru");
    let mut r = Rig::at_space_with("en", |w| {
        w.script = vec![(3, v[0].0, false, false), (6, v[1].0, false, false)];
        w.shift_script = vec![(9, true)];
    });
    r.type_as("привет", "ru");
    // Клавиша придёт во время паузы перед подачей Shift (первая пауза от 15 мс).
    r.w.borrow_mut().key_in_pause = Some((z[0].0, false));
    r.type_as(" ", "ru");
    let w = r.w.borrow();
    assert_eq!(w.doc, "привет в Я");
    assert_eq!(w.unshifted, 0);
    assert_eq!(w.slipped, 0);
}

#[test]
fn key_held_long_after_a_retype_is_given_back_at_once() {
    let mut r = Rig::new("en");
    r.type_as("привет ", "ru");
    r.w.borrow_mut().now += 2_000;
    let before = r.w.borrow().paused;
    // Слово в своей раскладке: пробел задержан перехватом и отдан без исправления и без паузы.
    r.type_as("мир ", "ru");
    assert_eq!(r.doc(), "привет мир ");
    assert_eq!(r.w.borrow().paused, before);
}

#[test]
fn second_word_typed_entirely_during_the_first_retype_comes_out_right() {
    let second = keys_of("привет ", "ru");
    let mut r = Rig::at_space_with("en", |w| {
        w.script = second.iter().map(|k| (1, k.0, k.1, false)).collect();
    });
    r.type_as("привет ", "ru");
    assert_eq!(r.doc(), "привет привет ");
    assert_eq!(r.slipped(), 0);
    // Второе слово дошло до программы уже в русской раскладке: исправлять его не пришлось.
    assert_eq!(r.notes("fix").len(), 1);
    assert!(!r.w.borrow().gate.holding());
}

#[test]
fn shortcut_pressed_during_the_retype_keeps_its_place_and_modifier() {
    let mut r = Rig::at_space_with("en", |w| w.script = vec![(3, 0x2F, false, true)]);
    r.type_as("привет ", "ru");
    assert_eq!(r.doc(), "привет ");
    // Ctrl+V дошло до программы после исправленного слова и пробела, с Ctrl.
    assert_eq!(r.w.borrow().chords, [(7, 0x2F)]);
    assert_eq!(r.slipped(), 0);
}

#[test]
fn shift_released_during_the_retype_does_not_stick() {
    // Прогон в ВМ 6 декабря: «привет,» выходило как «привЕТ,». Запятая в русской раскладке —
    // Shift и клавиша; человек отпускал Shift, пока шёл перенабор.
    for released_after in 1..=13 {
        let mut r = Rig::at_space("en");
        r.type_as("привет", "ru");
        let (comma, shifted) = *keys_of(",", "ru").last().unwrap();
        assert!(shifted);
        {
            let mut w = r.w.borrow_mut();
            w.shift_script = vec![(released_after, false)];
            w.now += 40;
            w.user_shift(true);
            w.user_key(comma, false, false);
        }
        r.e.pump();
        assert_eq!(
            r.doc(),
            "привет,",
            "Shift отпущен после нажатия {released_after}"
        );
        let w = r.w.borrow();
        assert_eq!(w.taps, 13, "шесть стираний, шесть букв, знак");
        assert_eq!((w.shift_held_back, w.shift_settled), (1, 1));
        assert!(!w.shift_sys, "после перенабора Shift в программе отпущен");
        assert_eq!(w.gate.sys_bits(), 0);
        assert!(!w.gate.holding());
    }
}

#[test]
fn shift_pressed_during_the_retype_reaches_the_next_letter() {
    // Человек начал следующее слово с заглавной буквы, пока шёл перенабор: буквы перенабора
    // остаются строчными, а Shift доходит до программы к следующей клавише.
    for pressed_after in 1..=12 {
        let mut r = Rig::at_space_with("en", |w| w.shift_script = vec![(pressed_after, true)]);
        r.type_as("привет ", "ru");
        assert_eq!(
            r.doc(),
            "привет ",
            "Shift нажат после нажатия {pressed_after}"
        );
        assert!(
            r.w.borrow().shift_sys,
            "Shift подан программе после перенабора"
        );
        let (letter, _) = keys_of("м", "ru")[0];
        r.press(letter, false);
        r.w.borrow_mut().user_shift(false);
        r.type_as("ир ", "ru");
        assert_eq!(r.doc(), "привет Мир ");
        assert!(!r.w.borrow().shift_sys);
        assert_eq!(r.slipped(), 0);
    }
}

#[test]
fn letter_with_shift_typed_during_the_retype_stays_capital() {
    // И Shift, и буква нажаты во время перенабора: обе задержаны, буква повторяется заглавной.
    let (letter, _) = keys_of("м", "ru")[0];
    let mut r = Rig::at_space_with("en", |w| {
        w.shift_script = vec![(4, true), (9, false)];
        w.script = vec![(6, letter, false, false)];
    });
    r.type_as("привет ", "ru");
    assert_eq!(r.doc(), "привет М");
    let w = r.w.borrow();
    assert_eq!(w.shift_held_back, 2);
    assert!(!w.shift_sys);
    assert_eq!(w.gate.sys_bits(), 0);
}

#[test]
fn password_noticed_by_the_guard_is_not_touched() {
    // При смене фокуса поле выглядело обычным, а перед исправлением оказалось паролем (ADR-027).
    let mut r = Rig::new("en");
    r.w.borrow_mut().password = Some(true);
    r.type_as("привет ", "ru");
    assert_eq!(r.doc(), "ghbdtn ", "слово цело, пробел возвращён");
    assert_eq!(r.layout(), "en");
    assert_eq!(r.notes("skip"), ["password"]);
    // Дальше поле считается паролем: клавиши не копятся и исполнитель не работает.
    let taps = r.w.borrow().taps;
    r.type_as("привет ", "ru");
    assert_eq!(r.doc(), "ghbdtn ghbdtn ");
    assert_eq!(r.w.borrow().taps, taps);
    assert_eq!(r.e.controller().buffer_len(), 0);
}

#[test]
fn password_field_known_from_focus_never_buffers_keys() {
    let mut r = Rig::with("en", |w| w.password = Some(true));
    for (scan, shift) in keys_of("привет", "ru") {
        r.press(scan, shift);
        assert_eq!(
            r.e.controller().buffer_len(),
            0,
            "FR-08: нажатия не копятся"
        );
    }
    r.press(scan::SPACE, false);
    assert_eq!(r.doc(), "ghbdtn ");
    assert_eq!(r.w.borrow().taps, 0);
}

#[test]
fn unknown_field_is_not_touched_until_it_is_inspected() {
    let mut r = Rig::with("en", |w| w.password = None);
    r.type_as("привет ", "ru");
    assert_eq!(r.doc(), "ghbdtn ", "ADR-013: поле неизвестно — не трогаем");
    // Чтение поля ответило: дальше исправляем.
    r.w.borrow_mut().password = Some(false);
    r.w.borrow_mut().now += 1000;
    r.press(scan::SPACE, false);
    r.answer_probes();
    r.type_as("привет ", "ru");
    assert_eq!(r.doc(), "ghbdtn  привет ");
}

#[test]
fn unanswered_field_probe_is_repeated_while_idle() {
    let mut r = Rig::new("en");
    // Новое окно: чтение поля молчит.
    r.w.borrow_mut().focus.as_mut().unwrap().top += 1;
    r.e.on_focus_hint();
    let first = r.w.borrow().probes.clone();
    assert_eq!(first.len(), 1);
    r.e.idle();
    assert_eq!(
        r.w.borrow().probes.len(),
        1,
        "рано: ответа ждём не меньше полсекунды"
    );
    r.w.borrow_mut().now += 600;
    r.e.idle();
    assert_eq!(r.w.borrow().probes.len(), 2, "запрос повторён");
    // Ответ на повторный запрос принят, исправление снова возможно.
    r.answer_probes();
    r.w.borrow_mut().now += 600;
    r.e.idle();
    assert!(
        r.w.borrow().probes.is_empty(),
        "поле известно: повторов нет"
    );
    r.type_as("привет ", "ru");
    assert_eq!(r.doc(), "привет ");
}

#[test]
fn autocomplete_tail_is_deleted_before_erasing() {
    // ADR-027: в адресной строке подсказка дописывает выделенный хвост.
    let mut r = Rig::at_space("en");
    r.type_as("привет", "ru");
    r.w.borrow_mut().tail = "abc.example".into();
    r.press(scan::SPACE, false);
    assert_eq!(r.doc(), "привет ");
    assert_eq!(r.notes("fix"), ["selection_deleted"]);
}

#[test]
fn unconfirmed_layout_leaves_the_word_as_typed() {
    let mut r = Rig::at_space_with("en", |w| w.switch_ok = false).backspace_undoes();
    r.type_as("привет ", "ru");
    assert_eq!(r.doc(), "ghbdtn ", "те же клавиши вернули исходный текст");
    assert_eq!(r.layout(), "en");
    assert_eq!(r.notes("fix"), ["layout_not_confirmed"]);
    // Отмены для несостоявшегося исправления нет: Backspace обычный.
    r.press(scan::BACKSPACE, false);
    assert_eq!(r.doc(), "ghbdtn");
    assert_eq!(r.e.controller().current_layout().unwrap().0, "en");
}

#[test]
fn separator_that_outran_the_controller_is_not_fixed_over() {
    // Контроллер не успел обработать последнюю букву до пробела: список клавиш устарел,
    // пробел ушёл в программу. Исправлять поверх него нельзя.
    let mut r = Rig::at_space("en");
    let keys = keys_of("привет", "ru");
    for (scan, shift) in &keys[..5] {
        r.press(*scan, *shift);
    }
    r.press_lagging(keys[5].0, keys[5].1);
    r.press_lagging(scan::SPACE, false);
    r.e.pump();
    assert_eq!(r.doc(), "ghbdtn ");
    assert_eq!(r.layout(), "en");
    assert_eq!(r.notes("skip"), ["late"]);
    assert_eq!(r.w.borrow().taps, 0);
    assert_eq!(r.e.controller().current_layout().unwrap().0, "en");
    assert!(!r.e.controller().retype_pending());
    // Следующее слово исправляется как обычно.
    r.type_as("привет ", "ru");
    assert_eq!(r.doc(), "ghbdtn привет ");
}

#[test]
fn manual_layout_choice_protects_one_word_and_lasts_for_the_field() {
    let mut r = Rig::new("en");
    // Человек сам включил русскую раскладку (ADR-009) и пишет латиницей по-русски.
    r.switch_by_hand("ru");
    r.type_as("hello ", "en");
    assert_eq!(
        r.doc(),
        "руддщ ",
        "слово после ручного переключения не трогаем"
    );
    // Выбор человека помнится до смены поля (для функции 2), но исправления уже работают.
    assert!(r.e.controller().manual_lock());
    assert!(!r.e.controller().manual_word());
    r.type_as("hello ", "en");
    assert_eq!(r.doc(), "руддщ hello ", "следующее слово исправляется");
    assert!(r.e.controller().manual_lock());
    // Другое окно: выбор забыт.
    {
        let mut w = r.w.borrow_mut();
        w.focus = Some(Focus {
            top: 200,
            field: 201,
            thread: 2,
            pid: 20,
        });
        w.doc.clear();
    }
    r.e.on_focus_hint();
    r.answer_probes();
    assert!(!r.e.controller().manual_lock());
    r.type_as("hello ", "en");
    assert_eq!(r.doc(), "hello ");
}

#[test]
fn another_element_in_the_same_window_resets_the_word_once_focus_stays_there() {
    let mut r = Rig::new("en");
    r.type_as("при", "ru");
    assert_eq!(r.e.controller().buffer_len(), 3);
    // Наблюдатель сообщил о смене фокуса, окно то же; чтение поля говорит: элемент другой.
    r.w.borrow_mut().element = 2;
    r.e.on_focus_hint();
    r.answer_probes();
    assert_eq!(
        r.e.controller().buffer_len(),
        3,
        "сразу слово не трогаем: фокус может вернуться"
    );
    assert_eq!(r.notes("focus").last(), Some(&"moved"));
    // Фокус остался на новом элементе: проверка на холостом ходу это подтверждает.
    r.w.borrow_mut().now += 250;
    r.e.idle();
    r.answer_probes();
    assert_eq!(r.e.controller().buffer_len(), 0);
    assert_eq!(r.notes("focus").last(), Some(&"element"));
    // В новом элементе исправление работает как обычно.
    r.type_as("ghbdtn ", "en");
    assert_eq!(r.doc(), "ghbпривет ");
}

#[test]
fn moving_to_another_element_between_words_takes_effect_at_once() {
    let mut r = Rig::new("en");
    r.type_as("ghbdtn ", "en");
    assert_eq!(r.doc(), "привет ");
    // Человек перешёл в соседнее поле клавишей Tab и сразу печатает.
    r.press(0x0F, false);
    r.w.borrow_mut().element = 2;
    r.e.on_focus_hint();
    r.answer_probes();
    assert_eq!(r.notes("focus"), ["element"]);
    // После исправления включена русская раскладка: английское слово набирается кириллицей.
    r.type_as("hello ", "en");
    assert!(r.doc().ends_with("hello "), "{}", r.doc());
}

/// Браузер сообщил о новом поле с опозданием: элемент с фокусом уже другой.
fn late_element(r: &mut Rig, element: u32) {
    r.w.borrow_mut().element = element;
    r.e.on_focus_hint();
    r.answer_probes();
}

#[test]
fn first_word_after_tab_is_fixed_though_the_field_is_reported_late() {
    // Edge и Chrome: Tab в соседнее поле и сразу слово; о новом поле становится известно,
    // когда первые буквы уже набраны.
    let mut r = Rig::new("en");
    r.press(scan::TAB, false);
    r.type_as("ghb", "en");
    late_element(&mut r, 2);
    assert_eq!(r.notes("focus"), ["entered"]);
    assert_eq!(r.e.controller().buffer_len(), 3);
    r.type_as("dtn ", "en");
    assert_eq!(r.doc(), "\tпривет ");
}

#[test]
fn first_word_after_a_click_is_fixed_though_the_field_is_reported_late() {
    let mut r = Rig::new("en");
    r.w.borrow().gate.mouse();
    r.e.pump();
    r.type_as("ghb", "en");
    late_element(&mut r, 2);
    assert_eq!(r.notes("focus"), ["entered"]);
    r.type_as("dtn ", "en");
    assert_eq!(r.doc(), "привет ");
}

#[test]
fn element_change_long_after_navigation_is_not_taken_for_it() {
    let mut r = Rig::new("en");
    r.press(scan::TAB, false);
    r.w.borrow_mut().now += 1_500;
    r.type_as("ghb", "en");
    late_element(&mut r, 2);
    assert_eq!(r.notes("focus"), ["moved"]);
}

#[test]
fn focus_that_comes_back_after_navigation_was_not_a_field_change() {
    // VS Code: Enter, новое слово, и посреди него фокус на миг уходит на другой элемент.
    let mut r = Rig::new("en");
    // Человек сам включил русскую раскладку (ADR-009): следующее слово не трогаем.
    r.switch_by_hand("ru");
    r.press(scan::ENTER, false);
    assert!(r.e.controller().manual_word());
    r.type_as("hel", "en");
    late_element(&mut r, 2);
    late_element(&mut r, 1);
    assert_eq!(r.notes("focus"), ["entered", "back"]);
    r.w.borrow_mut().now += 300;
    r.type_as("lo ", "en");
    assert!(
        r.e.controller().manual_lock(),
        "ручной выбор раскладки остаётся в силе: поле то же"
    );
    assert!(r.doc().ends_with("руддщ "), "{}", r.doc());
}

#[test]
fn entering_another_field_ends_the_manual_layout_choice() {
    let mut r = Rig::new("en");
    r.switch_by_hand("ru");
    r.press(scan::TAB, false);
    assert!(r.e.controller().manual_word());
    r.type_as("hel", "en");
    late_element(&mut r, 2);
    // Фокус остался в новом поле: к пробелу это уже подтверждено.
    r.w.borrow_mut().now += 300;
    r.type_as("lo ", "en");
    assert!(!r.e.controller().manual_lock());
    assert!(r.doc().ends_with("hello "), "{}", r.doc());
}

#[test]
fn same_element_reported_again_keeps_the_word() {
    let mut r = Rig::new("en");
    r.type_as("при", "ru");
    // Ложный сигнал: элемент тот же.
    r.e.on_focus_hint();
    r.answer_probes();
    assert_eq!(r.e.controller().buffer_len(), 3);
    assert!(r.notes("focus").is_empty());
}

#[test]
fn focus_that_returns_to_the_element_keeps_the_word() {
    // Страница посреди слова на десятки мс переводит фокус в другое поле и возвращает его.
    let mut r = Rig::new("en");
    r.type_as("ghb", "en");
    r.w.borrow_mut().element = 2;
    r.e.on_focus_hint();
    r.answer_probes();
    r.w.borrow_mut().element = 1;
    r.w.borrow_mut().now += 60;
    r.e.on_focus_hint();
    r.answer_probes();
    assert_eq!(r.notes("focus"), ["moved", "returned"]);
    r.type_as("dtn ", "en");
    assert_eq!(r.doc(), "привет ");
}

#[test]
fn nothing_is_fixed_while_focus_is_on_another_element() {
    let mut r = Rig::at_space("en");
    r.type_as("ghbdtn", "en");
    r.w.borrow_mut().element = 2;
    r.e.on_focus_hint();
    r.answer_probes();
    // Пробел пришёл, пока неясно, куда ушёл фокус: слово остаётся как набрано.
    r.type_as(" ", "en");
    assert_eq!(r.doc(), "ghbdtn ");
    assert!(r.notes("fix").is_empty());
}

#[test]
fn retype_waits_for_the_window_after_every_key() {
    let mut r = Rig::at_space("en");
    r.type_as("ghbdtn ", "en");
    assert_eq!(r.doc(), "привет ");
    // 6 стираний, смена раскладки, 6 букв и пробел.
    assert_eq!(r.w.borrow().syncs, 14);
}

#[test]
fn window_that_does_not_answer_is_waited_for_once_per_retype() {
    let mut r = Rig::with("en", |w| w.answers_in = None);
    r.type_as("ghbdtn", "en");
    let before = r.w.borrow().now;
    r.type_as(" ", "en");
    assert_eq!(r.doc(), "привет ");
    assert_eq!(r.w.borrow().syncs, 1);
    // Одно ожидание в 100 мс, а не четырнадцать.
    let took = r.w.borrow().now - before;
    assert!(took < 400, "исправление заняло {took} мс");
    // В следующем перенаборе окно спрашиваем снова.
    r.type_as("hello ", "en");
    assert!(r.doc().ends_with("hello "), "{}", r.doc());
    assert_eq!(r.w.borrow().syncs, 2);
}

/// Фокус объявлен на элементе, в который текст не набирают (VS Code: строка подсказки).
fn popup(r: &mut Rig, element: u32) {
    {
        let mut w = r.w.borrow_mut();
        w.element = element;
        w.kind = GROUP;
    }
    r.e.on_focus_hint();
    r.answer_probes();
}

/// Фокус снова объявлен на поле ввода.
fn editor(r: &mut Rig, element: u32) {
    {
        let mut w = r.w.borrow_mut();
        w.element = element;
        w.kind = EDIT;
    }
    r.e.on_focus_hint();
    r.answer_probes();
}

#[test]
fn popup_inside_the_field_does_not_stop_the_fix() {
    // VS Code: посреди слова элементом с фокусом становится строка подсказки, и пока пробел
    // задержан, фокус в редактор не возвращается. Набор при этом идёт в редактор.
    let mut r = Rig::new("en");
    r.type_as("ghbdtn", "en");
    popup(&mut r, 2);
    assert_eq!(r.notes("focus"), ["popup"]);
    let before = r.w.borrow().paused;
    r.type_as(" ", "en");
    assert_eq!(r.doc(), "привет ");
    // Пробел не ждёт возврата фокуса: паузы только между нажатиями перенабора.
    assert!(r.w.borrow().paused - before < 150);
}

#[test]
fn popup_between_words_does_not_drop_the_next_word() {
    // Подсказка появилась, когда слова нет, а в редактор фокус вернулся посреди следующего
    // слова: поле всё это время одно и то же.
    let mut r = Rig::new("en");
    r.type_as("ghbdtn ", "en");
    popup(&mut r, 2);
    r.type_as("hel", "en");
    editor(&mut r, 1);
    popup(&mut r, 3);
    r.w.borrow_mut().now += 300;
    r.e.idle();
    r.answer_probes();
    r.type_as("lo ", "en");
    // Раскладка после первого исправления русская: английское слово тоже исправлено.
    assert_eq!(r.doc(), "привет hello ");
    assert_eq!(r.notes("focus"), ["popup", "popup"]);
}

#[test]
fn popup_keeps_the_undo_of_the_last_fix() {
    let mut r = Rig::new("en");
    r.type_as("ghbdtn ", "en");
    assert_eq!(r.doc(), "привет ");
    popup(&mut r, 2);
    editor(&mut r, 1);
    r.e.undo_hotkey();
    assert_eq!(r.doc(), "ghbdtn ");
}

#[test]
fn group_with_an_editable_value_is_a_field() {
    // Редактируемая часть страницы в браузере бывает «группой»: это поле, а не подсказка.
    let mut r = Rig::at_space("en");
    r.type_as("ghbdtn", "en");
    {
        let mut w = r.w.borrow_mut();
        w.element = 2;
        w.kind = GROUP;
        w.traits = Probe::VALUE;
    }
    r.e.on_focus_hint();
    r.answer_probes();
    assert_eq!(r.notes("focus"), ["moved"]);
    r.type_as(" ", "en");
    assert_eq!(r.doc(), "ghbdtn ");
    // Значение есть, но менять его нельзя: не поле.
    let mut r = Rig::at_space("en");
    r.type_as("ghbdtn", "en");
    r.w.borrow_mut().traits = Probe::VALUE | Probe::READ_ONLY;
    popup(&mut r, 2);
    assert_eq!(r.notes("focus"), ["popup"]);
}

#[test]
fn password_field_is_never_taken_for_a_popup() {
    let mut r = Rig::at_space("en");
    r.type_as("ghbdtn", "en");
    {
        let mut w = r.w.borrow_mut();
        w.element = 2;
        w.kind = GROUP;
        w.password = Some(true);
    }
    r.e.on_focus_hint();
    r.answer_probes();
    assert_eq!(r.notes("focus"), ["moved"]);
    r.type_as(" ", "en");
    assert_eq!(r.doc(), "ghbdtn ");
}

#[test]
fn key_after_the_settle_time_asks_where_focus_is() {
    let mut r = Rig::new("en");
    r.type_as("gh", "en");
    r.w.borrow_mut().element = 2;
    r.e.on_focus_hint();
    r.answer_probes();
    assert!(r.w.borrow().probes.is_empty());
    // Сигнала о возврате не было; следующая клавиша после срока сама спрашивает о поле.
    r.w.borrow_mut().now += 250;
    r.type_as("b", "en");
    assert_eq!(r.w.borrow().probes.len(), 1);
    r.answer_probes();
    assert_eq!(r.notes("focus"), ["moved", "element"]);
    assert_eq!(r.e.controller().buffer_len(), 0);
}

#[test]
fn undo_hotkey_restores_the_word_and_its_own_key_does_not_cancel_it() {
    const VK_PAUSE: u8 = 0x13;
    let mut r = Rig::new("en");
    let mut cfg = EngineConfig::new(Config::new(BuiltinLayouts.installed()));
    cfg.hotkeys = vec![Chord {
        vk: VK_PAUSE,
        ctrl: false,
        alt: false,
        shift: false,
        win: false,
    }];
    r.e.set_config(cfg);
    r.type_as("привет ", "ru");
    // Нажатие самой горячей клавиши проходит через перехват раньше, чем приходит её сигнал.
    {
        let mut w = r.w.borrow_mut();
        w.now += 40;
        let tick = w.now as u32;
        w.gate.key_down(KeyInput {
            scan: 0x45,
            vk: VK_PAUSE,
            extended: false,
            tick,
            system_mods: Mods(0),
            caps_on: false,
        });
    }
    r.e.pump();
    r.e.undo_hotkey();
    assert_eq!(r.doc(), "ghbdtn ");
    assert_eq!(r.layout(), "en");
    assert!(!r.w.borrow().gate.holding());
    // Повторное нажатие ничего не делает.
    let taps = r.w.borrow().taps;
    r.e.undo_hotkey();
    assert_eq!(r.w.borrow().taps, taps);
}

#[test]
fn paused_engine_touches_nothing() {
    let mut r = Rig::new("en");
    let mut cfg = EngineConfig::new(Config::new(BuiltinLayouts.installed()));
    cfg.core.paused = true;
    r.e.set_config(cfg);
    r.type_as("привет ", "ru");
    assert_eq!(r.doc(), "ghbdtn ");
    assert_eq!(r.w.borrow().taps, 0);
}

#[test]
fn watchdog_reinstalls_hooks_when_system_saw_input_we_did_not() {
    let mut r = Rig::new("en");
    r.type_as("а", "ru");
    r.e.idle();
    assert_eq!(
        r.w.borrow().reinstalls,
        0,
        "перехват видит то же, что система"
    );
    // Система видела ввод на 3 с позже, чем перехват: он снят.
    {
        let mut w = r.w.borrow_mut();
        w.now += 20_000;
        w.last_input = w.now as u32;
    }
    r.e.idle();
    assert_eq!(r.w.borrow().reinstalls, 1);
    // Не чаще раза в 10 секунд.
    {
        let mut w = r.w.borrow_mut();
        w.now += 3_000;
        w.last_input = w.now as u32;
    }
    r.e.idle();
    assert_eq!(r.w.borrow().reinstalls, 1);
    assert_eq!(r.notes("watchdog"), ["hooks_reinstalled"]);
}

#[test]
fn diagnostics_carry_no_text() {
    let mut r = Rig::new("en");
    r.type_as("привет ", "ru");
    r.type_as("hello ", "en");
    let w = r.w.borrow();
    assert!(!w.logs.is_empty());
    for l in &w.logs {
        let line = format!("{l:?}");
        for word in ["привет", "ghbdtn", "hello", "руддщ"] {
            assert!(!line.contains(word), "текст попал в диагностику: {line}");
        }
    }
}

// Исправление по началу слова, не дожидаясь разделителя (ADR-038).

#[test]
fn word_is_fixed_on_its_fourth_letter_and_goes_on_in_the_new_layout() {
    let mut r = Rig::new("en");
    r.type_as("прив", "ru");
    assert_eq!(r.doc(), "прив");
    assert_eq!(r.layout(), "ru");
    assert_eq!(r.w.borrow().taps, 7, "три стирания, три буквы и четвёртая");
    assert!(!r.w.borrow().gate.holding());
    // Остальное человек набирает сам, уже в новой раскладке; на пробеле исправлять нечего.
    r.type_as("ет мир", "ru");
    assert_eq!(r.doc(), "привет мир");
    assert_eq!(r.w.borrow().taps, 7);
    r.type_as(" ", "ru");
    assert_eq!(r.doc(), "привет мир ");
    assert_eq!(r.notes("fix"), [""]);
    assert_eq!(r.slipped(), 0);
}

#[test]
fn letters_typed_during_the_early_fix_come_after_it_in_order() {
    // Человек не ждёт: пятая и шестая буквы нажаты, пока исполнитель стирает и набирает начало.
    let v = keys_of("ет", "ru");
    let mut r = Rig::with("en", |w| {
        w.script = vec![(2, v[0].0, false, false), (5, v[1].0, false, false)];
    });
    r.type_as("прив", "ru");
    assert_eq!(r.doc(), "привет");
    assert_eq!(r.slipped(), 0, "ни одна буква не обогнала перенабор");
    assert!(!r.w.borrow().gate.holding());
    r.type_as(" ", "ru");
    assert_eq!(r.doc(), "привет ");
    assert_eq!(r.notes("fix"), [""]);
}

#[test]
fn space_typed_during_the_early_fix_ends_the_word_after_it() {
    // Слово из четырёх букв: пробел нажат, пока идёт перенабор.
    let mut r = Rig::with("en", |w| w.script = vec![(3, scan::SPACE, false, false)]);
    r.type_as("тебе", "ru");
    assert_eq!(r.doc(), "тебе ");
    assert_eq!(r.layout(), "ru");
    assert_eq!(r.slipped(), 0);
    assert!(!r.w.borrow().gate.holding());
}

#[test]
fn capital_first_letter_survives_the_early_fix() {
    let mut r = Rig::new("en");
    r.type_as("Прив", "ru");
    assert_eq!(r.doc(), "Прив");
    r.type_as("ет ", "ru");
    assert_eq!(r.doc(), "Привет ");
    assert_eq!(r.w.borrow().gate.sys_bits(), 0);
}

#[test]
fn short_word_before_is_fixed_together_with_the_start() {
    let mut r = Rig::new("en");
    r.type_as("я прив", "ru");
    assert_eq!(r.doc(), "я прив");
    r.type_as("ет ", "ru");
    assert_eq!(r.doc(), "я привет ");
}

#[test]
fn backspace_after_the_early_fix_is_an_ordinary_key() {
    let mut r = Rig::new("en").backspace_undoes();
    r.type_as("прив", "ru");
    r.press(scan::BACKSPACE, false);
    assert_eq!(r.doc(), "при");
    assert_eq!(r.layout(), "ru");
    assert!(r.notes("undo").is_empty());
    r.type_as("вет ", "ru");
    assert_eq!(r.doc(), "привет ");
}

#[test]
fn backspace_after_the_word_undoes_the_early_fix() {
    let mut r = Rig::new("en").backspace_undoes();
    r.type_as("привет ", "ru");
    r.press(scan::BACKSPACE, false);
    assert_eq!(r.doc(), "ghbdtn ");
    assert_eq!(r.layout(), "en");
    assert_eq!(r.notes("undo"), [""]);
}

#[test]
fn undo_hotkey_in_the_middle_of_the_word_gives_back_what_was_typed() {
    let mut r = Rig::new("en");
    r.type_as("приве", "ru");
    assert_eq!(r.doc(), "приве");
    r.e.undo_hotkey();
    assert_eq!(r.doc(), "ghbdt");
    assert_eq!(r.layout(), "en");
    assert_eq!(r.notes("undo"), [""]);
    assert!(!r.w.borrow().gate.holding());
    // Слово продолжается как набирается, и до его конца исправлений нет.
    r.type_as("n ", "en");
    assert_eq!(r.doc(), "ghbdtn ");
    assert_eq!(
        r.notes("fix"),
        [""],
        "только раннее исправление, отменённое человеком"
    );
}

#[test]
fn fourth_letter_that_outran_the_controller_leaves_the_word_for_the_space() {
    // Контроллер не успел обработать третью букву до четвёртой: список клавиш устарел,
    // четвёртая буква ушла в программу. Поверх неё исправлять нельзя; слово исправится на
    // пробеле, как раньше.
    let mut r = Rig::new("en");
    let keys = keys_of("привет", "ru");
    for (scan, shift) in &keys[..2] {
        r.press(*scan, *shift);
    }
    r.press_lagging(keys[2].0, keys[2].1);
    r.press_lagging(keys[3].0, keys[3].1);
    r.e.pump();
    assert_eq!(r.doc(), "ghbd");
    assert_eq!(r.layout(), "en");
    assert_eq!(r.notes("skip"), ["late"]);
    assert_eq!(r.w.borrow().taps, 0);
    assert_eq!(r.e.controller().current_layout().unwrap().0, "en");
    assert!(!r.e.controller().retype_pending());
    r.type_as("ет", "ru");
    assert_eq!(r.doc(), "ghbdtn", "второй попытки посреди слова нет");
    r.type_as(" ", "ru");
    assert_eq!(r.doc(), "привет ");
    assert_eq!(r.layout(), "ru");
    assert_eq!(r.notes("fix"), [""]);
}

#[test]
fn late_separator_does_not_look_like_a_manual_layout_switch() {
    // Пробел обогнал контроллер: исправления нет, раскладка в программе прежняя. Ядро не должно
    // принять это за ручное переключение раскладки (ADR-009).
    let mut r = Rig::at_space("en");
    let keys = keys_of("привет", "ru");
    for (scan, shift) in &keys[..5] {
        r.press(*scan, *shift);
    }
    r.press_lagging(keys[5].0, keys[5].1);
    r.press_lagging(scan::SPACE, false);
    r.e.pump();
    assert_eq!(r.doc(), "ghbdtn ");
    r.type_as("я ", "ru");
    assert!(!r.e.controller().manual_lock());
}

#[test]
fn unconfirmed_layout_at_the_early_fix_leaves_the_word_as_typed() {
    let mut r = Rig::with("en", |w| w.switch_ok = false);
    r.type_as("прив", "ru");
    assert_eq!(r.doc(), "ghbd", "те же клавиши вернули исходный текст");
    assert_eq!(r.layout(), "en");
    assert_eq!(r.e.controller().current_layout().unwrap().0, "en");
    r.type_as("ет", "ru");
    assert_eq!(r.doc(), "ghbdtn");
    // На пробеле ещё одна попытка, как без раннего исправления.
    r.type_as(" ", "ru");
    assert_eq!(r.doc(), "ghbdtn ");
    assert_eq!(
        r.notes("fix"),
        ["layout_not_confirmed", "layout_not_confirmed"]
    );
}

#[test]
fn password_noticed_at_the_early_fix_is_not_touched() {
    // При смене фокуса поле выглядело обычным, а перед исправлением оказалось паролем (ADR-027).
    let mut r = Rig::new("en");
    r.w.borrow_mut().password = Some(true);
    r.type_as("прив", "ru");
    assert_eq!(r.doc(), "ghbd", "начало цело, четвёртая буква возвращена");
    assert_eq!(r.layout(), "en");
    assert_eq!(r.notes("skip"), ["password"]);
    assert_eq!(r.w.borrow().taps, 1);
}

#[test]
fn no_early_fix_while_focus_is_on_another_element() {
    let mut r = Rig::new("en");
    r.type_as("ghb", "en");
    r.w.borrow_mut().element = 2;
    r.e.on_focus_hint();
    r.answer_probes();
    // Четвёртая буква пришла, пока неясно, куда ушёл фокус: её не задерживаем.
    r.type_as("d", "en");
    assert_eq!(r.doc(), "ghbd");
    assert_eq!(r.w.borrow().taps, 0);
}

#[test]
fn popup_inside_the_field_does_not_stop_the_early_fix() {
    // VS Code: строка подсказки берёт фокус посреди слова, набор идёт в редактор.
    let mut r = Rig::new("en");
    r.type_as("ghb", "en");
    popup(&mut r, 2);
    r.type_as("dtn ", "en");
    assert_eq!(r.doc(), "привет ");
    assert_eq!(r.notes("fix"), [""]);
}

#[test]
fn early_fix_can_be_switched_off() {
    let mut r = Rig::at_space("en");
    r.type_as("прив", "ru");
    assert_eq!(r.doc(), "ghbd");
    assert_eq!(r.w.borrow().taps, 0);
    r.type_as("ет ", "ru");
    assert_eq!(r.doc(), "привет ");
}
