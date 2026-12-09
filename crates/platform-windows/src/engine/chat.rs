//! Язык до первой буквы (функция 2; ADR-011, ADR-012, ADR-039) в потоке контроллера: когда
//! читать текст у места ввода и что делать с ответом. Само чтение идёт в другом потоке
//! (`context.rs`); правила — в ядре (`ls_core::chat`).
//!
//! Конфиденциальность: сюда приходит только итог чтения (код языка, число букв, отпечаток
//! чата). В журнал идут коды и числа (ADR-016).

use ls_core::chat::Reading;

/// Запрос на чтение текста у места ввода.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextRequest {
    /// Номер запроса: ответ возвращается с ним же.
    pub token: u64,
    /// Языки пользователя: языки включённых раскладок, по приоритету.
    pub langs: Vec<String>,
    /// Можно ли распознавать текст с экрана, если программа его не отдаёт.
    pub screen: bool,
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
        }
    }
}
