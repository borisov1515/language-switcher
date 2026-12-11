//! Симулятор (уровень L1): поддельная ОС с одним полем ввода и управляемыми часами.
//! Человек «нажимает клавиши» по позициям; симулятор печатает в поле символы текущей раскладки,
//! передаёт события ядру и выполняет его действия так же, как исполнитель ввода (ADR-005):
//! стирает слово, включает раскладку, нажимает те же клавиши заново и сообщает `RetypeDone`.
//! Клавиши, нажатые человеком во время перенабора, задерживаются и доходят до ядра после него.

pub mod eval;
pub mod langeval;
pub mod stream;
pub mod typos;

pub use ls_core;
use ls_core::classifier::Classifier;
use ls_core::controller::{Action, Config, Controller, TypedKey};
use ls_core::layouts::{scan, BuiltinLayouts};
use ls_core::ports::{FieldInfo, LayoutCatalog};
use ls_core::types::{InputEvent, KeyPos, LayoutId, Millis, Modifiers};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub struct Sim {
    pub ctl: Controller<BuiltinLayouts>,
    /// Содержимое поля ввода.
    pub doc: String,
    /// Раскладка, которая реально включена в «ОС».
    pub layout: LayoutId,
    pub field: Option<FieldInfo>,
    pub now: Millis,
    /// Все действия ядра за сценарий.
    pub actions: Vec<Action>,
    /// Перенабор «длится»: `RetypeDone` не отправляется, пока сценарий не вызовет
    /// `release_retype`. Так проверяется печать во время исправления.
    pub hold_retype: bool,
    /// Перехват не задержал клавишу, которая запускает исправление (ядро не успело выставить
    /// список `armed` до нажатия): клавиша уже в программе, исправление не выполняется, ядро
    /// получает `RetypeDone` без успеха.
    pub late: bool,
    /// Перенабор начат и ещё не завершён.
    retyping: bool,
    /// Клавиши человека, задержанные на время перенабора.
    held: VecDeque<(KeyPos, Modifiers)>,
}

static CHECK_ARMED: AtomicBool = AtomicBool::new(true);

/// Сверять ли перед каждым нажатием список `armed` с решением ядра. В тестах сверка включена
/// всегда. Большие замеры (`metrics`, `stream`) её выключают: список считается для всех клавиш
/// сразу, и на сотнях тысяч слов это в несколько раз дольше самого набора; на результат замера
/// сверка не влияет.
pub fn check_armed(on: bool) {
    CHECK_ARMED.store(on, Ordering::Relaxed);
}

fn key(scan: u16) -> KeyPos {
    KeyPos {
        scan,
        extended: false,
    }
}

impl Sim {
    pub fn new(classifier: Arc<Classifier>, start: &str) -> Self {
        let layouts = BuiltinLayouts.installed();
        let mut ctl = Controller::new(BuiltinLayouts, classifier, Config::new(layouts));
        let layout = LayoutId(start.to_string());
        ctl.handle(
            InputEvent::LayoutChanged {
                layout: layout.clone(),
                by_us: true,
                at: 0,
            },
            None,
        );
        Sim {
            ctl,
            doc: String::new(),
            layout,
            field: Some(FieldInfo {
                app: "notepad".into(),
                ..FieldInfo::default()
            }),
            now: 1000,
            actions: Vec::new(),
            hold_retype: false,
            late: false,
            retyping: false,
            held: VecDeque::new(),
        }
    }

    fn tick(&mut self, ms: Millis) -> Millis {
        self.now += ms;
        self.now
    }

    /// Нажать клавишу.
    pub fn press(&mut self, pos: KeyPos, mods: Modifiers) {
        if self.retyping {
            self.held.push_back((pos, mods));
            return;
        }
        let at = self.tick(60);
        // Перехват в Windows задерживает клавишу по списку `armed`, не спрашивая ядро (ADR-033):
        // список обязан совпадать с тем, что ядро решит на самом деле.
        let expected = CHECK_ARMED
            .load(Ordering::Relaxed)
            .then(|| self.ctl.armed(at, self.field.as_ref()).contains(pos, mods));
        let act = self.ctl.handle(
            InputEvent::KeyDown {
                pos,
                mods,
                at,
                injected_by_us: false,
            },
            self.field.as_ref(),
        );
        if let Some(expected) = expected {
            assert_eq!(
                act.is_some(),
                expected,
                "список armed разошёлся с решением ядра (клавиша {:#04x})",
                pos.scan
            );
        }
        match act {
            Some(_) if self.late => {
                self.pass_through(pos, mods);
                let at = self.tick(1);
                self.ctl.handle(
                    InputEvent::RetypeDone {
                        completed: false,
                        at,
                    },
                    self.field.as_ref(),
                );
            }
            Some(a) => {
                self.apply(&a);
                self.actions.push(a);
            }
            None => self.pass_through(pos, mods),
        }
        let at = self.tick(20);
        self.ctl.handle(
            InputEvent::KeyUp {
                pos,
                at,
                injected_by_us: false,
            },
            self.field.as_ref(),
        );
    }

    /// Клавиша дошла до программы без вмешательства.
    fn pass_through(&mut self, pos: KeyPos, mods: Modifiers) {
        match pos.scan {
            scan::BACKSPACE => {
                self.doc.pop();
            }
            scan::SPACE => self.doc.push(' '),
            scan::TAB => self.doc.push('\t'),
            scan::ENTER => self.doc.push('\n'),
            _ => {
                if let Some(s) = BuiltinLayouts.translate(&self.layout, pos, mods) {
                    self.doc.push_str(&s);
                }
            }
        }
    }

    fn erase(&mut self, n: usize) {
        for _ in 0..n {
            self.doc.pop();
        }
    }

    fn apply(&mut self, a: &Action) {
        self.retyping = true;
        match a {
            Action::Correct {
                backspaces,
                set_layout,
                keys,
                after,
                text,
                after_text,
            } => {
                self.erase(*backspaces);
                self.switch_and_confirm(set_layout);
                let word = self.replay(keys);
                assert_eq!(&word, text, "клавиши слова дают не тот текст");
                let sign = self.replay(&[*after]);
                if let Some(expected) = after_text {
                    assert_eq!(&sign, expected, "клавиша знака даёт не тот знак");
                }
            }
            Action::Undo {
                backspaces,
                set_layout,
                keys,
                text,
            } => {
                self.erase(*backspaces);
                self.switch_and_confirm(set_layout);
                let typed = self.replay(keys);
                assert_eq!(&typed, text, "клавиши отмены дают не тот текст");
            }
        }
        if !self.hold_retype {
            self.finish_retype();
        }
    }

    /// Исполнитель включил раскладку и дождался подтверждения.
    fn switch_and_confirm(&mut self, layout: &LayoutId) {
        self.layout = layout.clone();
        self.notify_layout(layout.clone());
    }

    /// Исполнитель нажимает клавиши заново; ядро видит их как свои. Возвращает напечатанное.
    fn replay(&mut self, keys: &[TypedKey]) -> String {
        let before = self.doc.len();
        for k in keys {
            let at = self.tick(1);
            let act = self.ctl.handle(
                InputEvent::KeyDown {
                    pos: k.pos,
                    mods: k.mods(),
                    at,
                    injected_by_us: true,
                },
                self.field.as_ref(),
            );
            assert!(
                act.is_none(),
                "ядро ответило действием на собственную клавишу"
            );
            self.pass_through(k.pos, k.mods());
        }
        self.doc[before..].to_string()
    }

    fn finish_retype(&mut self) {
        let at = self.tick(1);
        let act = self.ctl.handle(
            InputEvent::RetypeDone {
                completed: true,
                at,
            },
            self.field.as_ref(),
        );
        assert!(act.is_none());
        self.retyping = false;
        // Задержанные клавиши человека доходят до программы и ядра уже в новой раскладке.
        while !self.retyping {
            let Some((pos, mods)) = self.held.pop_front() else {
                break;
            };
            self.press(pos, mods);
        }
    }

    /// Перенабор закончился: ядро получает `RetypeDone`, задержанные клавиши идут дальше.
    pub fn release_retype(&mut self) {
        self.hold_retype = false;
        if self.retyping {
            self.finish_retype();
        }
    }

    /// Клавиши, которые ждут конца перенабора.
    pub fn held_keys(&self) -> usize {
        self.held.len()
    }

    fn notify_layout(&mut self, layout: LayoutId) {
        let at = self.tick(5);
        self.ctl.handle(
            InputEvent::LayoutChanged {
                layout,
                by_us: true,
                at,
            },
            self.field.as_ref(),
        );
    }

    /// Человек печатает `text`, нажимая клавиши, которые дают эти символы в раскладке `meant`.
    pub fn type_as(&mut self, text: &str, meant: &str) {
        let meant = LayoutId(meant.to_string());
        for ch in text.chars() {
            match ch {
                ' ' => self.press(key(scan::SPACE), Modifiers::default()),
                '\n' => self.press(key(scan::ENTER), Modifiers::default()),
                '\t' => self.press(key(scan::TAB), Modifiers::default()),
                c => {
                    let (pos, mods) = BuiltinLayouts::reverse(&meant, c)
                        .unwrap_or_else(|| panic!("нет клавиши для {c:?}"));
                    self.press(pos, mods);
                }
            }
        }
    }

    /// То же, что `type_as`, но при включённом Caps Lock.
    pub fn type_caps(&mut self, text: &str, meant: &str) {
        let meant = LayoutId(meant.to_string());
        for ch in text.chars() {
            let (pos, mut mods) = BuiltinLayouts::reverse(&meant, ch)
                .unwrap_or_else(|| panic!("нет клавиши для {ch:?}"));
            mods.caps = true;
            self.press(pos, mods);
        }
    }

    pub fn backspace(&mut self) {
        self.press(key(scan::BACKSPACE), Modifiers::default());
    }

    /// Горячая клавиша «Отменить исправление»: сама клавиша в поле не попадает.
    pub fn hotkey_undo(&mut self) {
        let at = self.tick(60);
        if let Some(a) = self.ctl.undo_now(at) {
            self.apply(&a);
            self.actions.push(a);
        }
    }

    pub fn click(&mut self) {
        let at = self.tick(300);
        self.ctl
            .handle(InputEvent::Mouse { at }, self.field.as_ref());
    }

    pub fn change_field(&mut self, app: &str) {
        let at = self.tick(300);
        self.doc.clear();
        self.field = Some(FieldInfo {
            app: app.into(),
            ..FieldInfo::default()
        });
        self.ctl
            .handle(InputEvent::FocusChanged { at }, self.field.as_ref());
    }

    /// Платформа с опозданием узнала, что человек перешёл в другое поле того же окна.
    pub fn field_entered(&mut self) {
        let at = self.tick(10);
        self.ctl
            .handle(InputEvent::FieldEntered { at }, self.field.as_ref());
    }

    /// Человек сам переключил раскладку.
    pub fn user_switches_layout(&mut self, to: &str) {
        self.layout = LayoutId(to.to_string());
        let at = self.tick(200);
        self.ctl.handle(
            InputEvent::LayoutChanged {
                layout: self.layout.clone(),
                by_us: false,
                at,
            },
            self.field.as_ref(),
        );
    }

    /// Раскладка сменилась не по воле человека (например, программа вернула свою): без ручной
    /// блокировки. В корпусах так задаётся исходное состояние и порядок «недавних» раскладок.
    pub fn force_layout(&mut self, to: &str) {
        self.layout = LayoutId(to.to_string());
        self.notify_layout(self.layout.clone());
    }

    pub fn wait(&mut self, ms: Millis) {
        self.tick(ms);
    }
}

/// Классификатор для замеров: встроенные словари, а правила ADR-040 и их пороги задаются
/// переменными среды. `LS_OFF=context,spelling,roman` выключает правила по отдельности;
/// `LS_TH=context_ratio=0.02,evident_ratio=10,context_words=1` меняет пороги.
pub fn measured_classifier() -> ls_core::classifier::Classifier {
    let mut c = ls_langdata::builtin_classifier();
    if let Ok(off) = std::env::var("LS_OFF") {
        for name in off.split(',') {
            match name.trim() {
                "context" => c.features.context = false,
                "spelling" => c.features.spelling = false,
                "roman" => c.features.roman = false,
                "unknown" => c.features.context_unknown = false,
                "permsg" => c.features.context_per_message = false,
                "typos" => c.features.typos = false,
                "" => {}
                other => panic!("LS_OFF: неизвестное правило {other}"),
            }
        }
    }
    if let Ok(th) = std::env::var("LS_TH") {
        for pair in th.split(',').filter(|p| !p.trim().is_empty()) {
            let (name, value) = pair.split_once('=').expect("LS_TH: имя=значение");
            let v: f64 = value.trim().parse().expect("LS_TH: число");
            let t = &mut c.thresholds;
            match name.trim() {
                "context_ratio" => t.context_ratio = v,
                "context_words" => t.context_words = v as usize,
                "evident_ratio" => t.evident_ratio = v,
                "evident_min_freq" => t.evident_min_freq = v,
                "steady_min_freq" => t.steady_min_freq = v,
                "twin_min_freq" => t.twin_min_freq = v,
                "typo_min_len" => t.typo_min_len = v as usize,
                "typo_ratio" => t.typo_ratio = v,
                "typo_ratio_sibling" => t.typo_ratio_sibling = v,
                "typo_ngram_min_freq" => t.typo_ngram_min_freq = v,
                other => panic!("LS_TH: неизвестный порог {other}"),
            }
        }
    }
    c
}
