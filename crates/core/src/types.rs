//! Базовые типы событий и состояния (ADR-004).

/// Позиция физической клавиши: скан-код (набор 1, как в Windows) и признак расширенной клавиши.
/// Платформа macOS приводит свои коды клавиш к этой же нумерации.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyPos {
    pub scan: u16,
    pub extended: bool,
}

/// Состояние модификаторов в момент нажатия.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub caps: bool,
    pub altgr: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub win: bool,
}

/// Идентификатор раскладки, непрозрачный для ядра (HKL в Windows, id источника ввода в macOS).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LayoutId(pub String);

/// Монотонное время в миллисекундах; источник задаёт платформа или симулятор.
pub type Millis = u64;

/// Входное событие для контроллера.
#[derive(Debug, Clone, PartialEq)]
pub enum InputEvent {
    KeyDown {
        pos: KeyPos,
        mods: Modifiers,
        at: Millis,
        injected_by_us: bool,
    },
    KeyUp {
        pos: KeyPos,
        at: Millis,
        injected_by_us: bool,
    },
    Mouse {
        at: Millis,
    },
    FocusChanged {
        at: Millis,
    },
    /// Человек сам перешёл в другое поле того же окна, а платформа узнала об этом с опозданием:
    /// набранное после перехода относится уже к новому полю. Слово не сбрасывается, ручной выбор
    /// раскладки (ADR-009) перестаёт действовать, как при любой смене фокуса.
    FieldEntered {
        at: Millis,
    },
    LayoutChanged {
        layout: LayoutId,
        by_us: bool,
        at: Millis,
    },
    /// Исполнитель закончил перенабор, начатый по `Action::Correct` или `Action::Undo`: слово
    /// стёрто, раскладка подтверждена, клавиши нажаты заново. До этого события ядро не выдаёт
    /// новых действий. Клавиши, которые человек нажал во время перенабора, платформа задерживает
    /// и передаёт ядру уже после этого события как обычные `KeyDown` (`injected_by_us: false`).
    /// `completed: false` — перенабор не удался (раскладка не подтвердилась, сменился фокус):
    /// отмена для него недоступна, а фактическую раскладку платформа сообщает `LayoutChanged`.
    RetypeDone {
        completed: bool,
        at: Millis,
    },
}

impl InputEvent {
    /// Время события.
    pub fn at(&self) -> Millis {
        match self {
            InputEvent::KeyDown { at, .. }
            | InputEvent::KeyUp { at, .. }
            | InputEvent::Mouse { at }
            | InputEvent::FocusChanged { at }
            | InputEvent::FieldEntered { at }
            | InputEvent::LayoutChanged { at, .. }
            | InputEvent::RetypeDone { at, .. } => *at,
        }
    }
}

/// Номер поколения решения (ADR-012). Любое действие человека увеличивает его.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Generation(pub u64);

impl Generation {
    pub fn next(self) -> Self {
        Generation(self.0 + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generation_increments() {
        assert_eq!(Generation::default().next(), Generation(1));
    }
}
