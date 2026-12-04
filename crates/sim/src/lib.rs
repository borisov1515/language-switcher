//! Симулятор (уровень L1): поддельная ОС с одним полем ввода и управляемыми часами.
//! Человек «нажимает клавиши» по позициям; симулятор печатает в поле символы текущей раскладки,
//! передаёт события ядру и выполняет его действия так же, как исполнитель ввода (ADR-005).

pub mod eval;

pub use ls_core;
use ls_core::classifier::Classifier;
use ls_core::controller::{Action, After, Config, Controller};
use ls_core::layouts::{scan, BuiltinLayouts};
use ls_core::ports::{FieldInfo, LayoutCatalog};
use ls_core::types::{InputEvent, KeyPos, LayoutId, Millis, Modifiers};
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
        }
    }

    fn tick(&mut self, ms: Millis) -> Millis {
        self.now += ms;
        self.now
    }

    /// Нажать клавишу.
    pub fn press(&mut self, pos: KeyPos, mods: Modifiers) {
        let at = self.tick(60);
        let act = self.ctl.handle(
            InputEvent::KeyDown {
                pos,
                mods,
                at,
                injected_by_us: false,
            },
            self.field.as_ref(),
        );
        match act {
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
        match a {
            Action::Correct {
                backspaces,
                text,
                after,
                set_layout,
            } => {
                self.erase(*backspaces);
                self.doc.push_str(text);
                self.layout = set_layout.clone();
                match after {
                    After::Key(k) => self.pass_through(
                        k.pos,
                        Modifiers {
                            shift: k.shift,
                            caps: k.caps,
                            ..Modifiers::default()
                        },
                    ),
                    After::Text(t) => self.doc.push_str(t),
                }
                self.notify_layout(set_layout.clone());
            }
            Action::Undo {
                backspaces,
                text,
                set_layout,
            } => {
                self.erase(*backspaces);
                self.doc.push_str(text);
                self.layout = set_layout.clone();
                self.notify_layout(set_layout.clone());
            }
        }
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
