//! Контроллер: единственный, кто решает, исправлять ли слово, отменять ли исправление и когда
//! сбросить накопленное (ADR-004, 005, 009, 010, 012). Детерминирован и однопоточен.
//! Ничего не знает об ОС: вход — события, выход — действия для исполнителя.
//!
//! Конфиденциальность: буфер хранит позиции клавиш только пока слово набирается, в пароле — не
//! хранит вовсе; на диск и в журнал ничего из этого не попадает (NFR-06).

use crate::classifier::{core_of, Candidate, Classifier, Verdict};
use crate::diag::{DiagLog, Reason, Record};
use crate::layouts::{is_modifier_scan, is_printable_scan, scan};
use crate::ports::{FieldInfo, LayoutCatalog};
use crate::types::{Generation, InputEvent, KeyPos, LayoutId, Millis, Modifiers};
use std::collections::HashSet;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct Config {
    /// Функция 1 включена.
    pub enabled: bool,
    pub paused: bool,
    /// Раскладки, участвующие в автоматике, в порядке приоритета.
    pub layouts: Vec<LayoutId>,
    pub excluded_apps: Vec<String>,
    /// Приложения со строгим порогом (редакторы кода).
    pub strict_apps: Vec<String>,
    /// Исправлять ли «очевидное» при ручной блокировке (ADR-009).
    pub fix_obvious_when_locked: bool,
    /// Исправлять ли, если сведения о поле получить не удалось (ADR-013).
    pub allow_unknown_field: bool,
    /// Через сколько мс отмена перестаёт быть доступной.
    pub undo_ttl_ms: Millis,
}

impl Config {
    pub fn new(layouts: Vec<LayoutId>) -> Self {
        Config {
            enabled: true,
            paused: false,
            layouts,
            excluded_apps: Vec::new(),
            strict_apps: vec!["cursor".into(), "code".into()],
            fix_obvious_when_locked: false,
            allow_unknown_field: false,
            undo_ttl_ms: 10_000,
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
    fn mods(self) -> Modifiers {
        Modifiers {
            shift: self.shift,
            caps: self.caps,
            ..Modifiers::default()
        }
    }
}

/// Что должен сделать исполнитель ввода.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Задержать разделитель, стереть `backspaces` символов, напечатать `text`, затем
    /// отправить `separator`, и включить раскладку `set_layout`.
    Correct {
        backspaces: usize,
        text: String,
        separator: TypedKey,
        set_layout: LayoutId,
    },
    /// Поглотить нажатый Backspace; стереть `backspaces` символов (исправленное слово и
    /// разделитель), напечатать `text` (исходное слово и разделитель), включить `set_layout`.
    Undo {
        backspaces: usize,
        text: String,
        set_layout: LayoutId,
    },
}

#[derive(Debug, Clone)]
struct UndoLog {
    backspaces: usize,
    text: String,
    from: LayoutId,
    word: String,
    app: String,
    at: Millis,
}

pub struct Controller<C: LayoutCatalog> {
    catalog: C,
    classifier: Arc<Classifier>,
    pub config: Config,
    layout: Option<LayoutId>,
    buf: Vec<TypedKey>,
    /// В слове была клавиша без символа (мёртвая) — слово не трогаем.
    poisoned: bool,
    manual_lock: bool,
    generation: Generation,
    undo: Option<UndoLog>,
    remembered: HashSet<(String, String)>,
    diag: DiagLog,
}

fn separator_text(pos: KeyPos) -> Option<&'static str> {
    match pos.scan {
        scan::SPACE => Some(" "),
        scan::TAB => Some("\t"),
        scan::ENTER => Some(""),
        _ => None,
    }
}

impl<C: LayoutCatalog> Controller<C> {
    pub fn new(catalog: C, classifier: Arc<Classifier>, config: Config) -> Self {
        Controller {
            catalog,
            classifier,
            config,
            layout: None,
            buf: Vec::new(),
            poisoned: false,
            manual_lock: false,
            generation: Generation::default(),
            undo: None,
            remembered: HashSet::new(),
            diag: DiagLog::new(256),
        }
    }

    pub fn generation(&self) -> Generation {
        self.generation
    }

    /// Ответ по запросу контекста годится, только если поколение не изменилось и слово пусто.
    pub fn accepts_context_answer(&self, g: Generation) -> bool {
        g == self.generation && self.buf.is_empty() && !self.manual_lock
    }

    pub fn buffer_len(&self) -> usize {
        self.buf.len()
    }

    pub fn manual_lock(&self) -> bool {
        self.manual_lock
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

    fn reset_word(&mut self) {
        self.buf.clear();
        self.poisoned = false;
    }

    /// Любое действие человека: новое поколение, отмена гаснет.
    fn human_action(&mut self) {
        self.generation = self.generation.next();
        self.undo = None;
    }

    fn log(&mut self, at: Millis, reason: Reason, keys: usize) {
        self.diag.push(Record { at, reason, keys });
    }

    /// Обработать событие. `field` — сведения о поле в фокусе (платформа держит их в кэше).
    pub fn handle(&mut self, ev: InputEvent, field: Option<&FieldInfo>) -> Option<Action> {
        match ev {
            InputEvent::KeyDown {
                injected_by_us: true,
                ..
            }
            | InputEvent::KeyUp { .. }
            | InputEvent::LayoutChanged { by_us: true, .. } => {
                if let InputEvent::LayoutChanged { layout, .. } = ev {
                    self.layout = Some(layout);
                }
                None
            }
            InputEvent::Mouse { .. } => {
                self.reset_word();
                self.human_action();
                None
            }
            InputEvent::FocusChanged { .. } => {
                self.reset_word();
                self.human_action();
                self.manual_lock = false;
                None
            }
            InputEvent::LayoutChanged { layout, .. } => {
                self.layout = Some(layout);
                self.reset_word();
                self.human_action();
                self.manual_lock = true;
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
            self.reset_word();
            self.human_action();
            return None;
        }
        let chord = mods.ctrl || mods.alt || mods.win;
        if chord {
            self.reset_word();
            self.human_action();
            return None;
        }
        let ext_nav = pos.extended; // стрелки, Home/End, Delete и т. п.
        if ext_nav {
            // Enter на цифровом блоке — тоже extended; разделителем не считаем.
            self.reset_word();
            self.human_action();
            return None;
        }

        match pos.scan {
            scan::BACKSPACE => {
                if let Some(u) = self.undo.take() {
                    // Отмена: Backspace сразу после исправления.
                    self.remembered.insert((u.app.clone(), u.word.clone()));
                    self.generation = self.generation.next();
                    self.layout = Some(u.from.clone());
                    self.manual_lock = false;
                    self.reset_word();
                    self.log(at, Reason::Undone, 0);
                    return Some(Action::Undo {
                        backspaces: u.backspaces,
                        text: u.text,
                        set_layout: u.from,
                    });
                }
                self.generation = self.generation.next();
                self.buf.pop();
                if self.buf.is_empty() {
                    self.poisoned = false;
                }
                None
            }
            scan::SPACE | scan::TAB | scan::ENTER => {
                let out = self.on_separator(pos, mods, at, field);
                if out.is_none() {
                    self.reset_word();
                    self.human_action();
                }
                out
            }
            s if is_printable_scan(s) => {
                self.undo = None;
                self.generation = self.generation.next();
                if let Some(layout) = self.layout.clone() {
                    match self.catalog.translate(&layout, pos, mods) {
                        Some(_) => {}
                        None => self.poisoned = true,
                    }
                }
                self.buf.push(TypedKey {
                    pos,
                    shift: mods.shift,
                    caps: mods.caps,
                });
                None
            }
            _ => {
                self.reset_word();
                self.human_action();
                None
            }
        }
    }

    fn on_separator(
        &mut self,
        pos: KeyPos,
        mods: Modifiers,
        at: Millis,
        field: Option<&FieldInfo>,
    ) -> Option<Action> {
        let keys = self.buf.len();
        if keys == 0 {
            return None;
        }
        let skip = |me: &mut Self, r: Reason| {
            me.log(at, r, keys);
            None
        };
        if !self.config.enabled {
            return skip(self, Reason::Disabled);
        }
        if self.config.paused {
            return skip(self, Reason::Paused);
        }
        let Some(layout) = self.layout.clone() else {
            return skip(self, Reason::NoLayoutInfo);
        };
        let app = match field {
            Some(f) => {
                if f.is_password {
                    return skip(self, Reason::PasswordField);
                }
                if f.is_read_only {
                    return skip(self, Reason::ReadOnlyField);
                }
                if f.ime_composing {
                    return skip(self, Reason::ImeComposing);
                }
                if f.elevated {
                    return skip(self, Reason::ElevatedWindow);
                }
                let a = f.app.to_lowercase();
                if self
                    .config
                    .excluded_apps
                    .iter()
                    .any(|x| x.to_lowercase() == a)
                {
                    return skip(self, Reason::ExcludedApp);
                }
                a
            }
            None => {
                if !self.config.allow_unknown_field {
                    return skip(self, Reason::UnknownField);
                }
                String::new()
            }
        };
        if self.poisoned {
            return skip(self, Reason::DeadKey);
        }
        let strict_app = self
            .config
            .strict_apps
            .iter()
            .any(|x| x.to_lowercase() == app);
        if self.manual_lock && !self.config.fix_obvious_when_locked {
            return skip(self, Reason::NotConfident);
        }
        let strict = strict_app || self.manual_lock;

        let Some(cur_text) = self.render(&layout) else {
            return skip(self, Reason::DeadKey);
        };
        let mut cands = Vec::new();
        for l in &self.config.layouts {
            if *l == layout {
                continue;
            }
            if let Some(text) = self.render(l) {
                cands.push(Candidate {
                    layout: l.clone(),
                    lang: self.catalog.language(l),
                    text,
                });
            }
        }
        let cur = Candidate {
            layout: layout.clone(),
            lang: self.catalog.language(&layout),
            text: cur_text.clone(),
        };

        let word_key = core_of(&cur_text).to_lowercase();
        if self.remembered.contains(&(app.clone(), word_key.clone())) {
            return skip(self, Reason::RememberedByUser);
        }

        match self.classifier.decide(&cur, &cands, strict) {
            Verdict::Keep(r) => skip(self, r),
            Verdict::Switch { candidate, reason } => {
                let target = cands[candidate].clone();
                let sep_text = separator_text(pos);
                self.log(at, reason, keys);
                let chars_typed = cur_text.chars().count();
                let separator = TypedKey {
                    pos,
                    shift: mods.shift,
                    caps: mods.caps,
                };
                // Отмена доступна только если разделитель — печатный символ (пробел, Tab).
                self.undo = match sep_text {
                    Some(s) if !s.is_empty() => Some(UndoLog {
                        backspaces: target.text.chars().count() + s.chars().count(),
                        text: format!("{cur_text}{s}"),
                        from: layout.clone(),
                        word: word_key,
                        app,
                        at,
                    }),
                    _ => None,
                };
                self.generation = self.generation.next();
                self.layout = Some(target.layout.clone());
                self.reset_word();
                Some(Action::Correct {
                    backspaces: chars_typed,
                    text: target.text,
                    separator,
                    set_layout: target.layout,
                })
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
