//! Чтение текста у места ввода (функция 2; ADR-011, ADR-039): текст в самом поле, видимый
//! текст над ним через UI Automation, запасной путь — распознавание с экрана. Отдельный поток:
//! чужое окно может не отвечать, и тогда поток бросается, а вместо него создаётся новый
//! (ADR-003).
//!
//! Конфиденциальность: прочитанный текст и снимок экрана живут только в памяти этого потока
//! на время одного запроса. Наружу уходит `ContextAnswer`: код языка, числа и отпечаток чата.
//! В журналы и на диск текст не попадает (NFR-06).

use crate::engine::{ContextAnswer, ContextRequest, ContextStatus, Focus};
use ls_core::chat::Reading;
use ls_core::classifier::Classifier;
use std::sync::Arc;

type OnAnswer = Arc<dyn Fn(ContextAnswer) + Send + Sync>;

pub struct ContextReader {
    on_answer: OnAnswer,
    _classifier: Arc<Classifier>,
    /// Сколько раз поток пришлось заменить.
    pub respawns: u32,
}

impl ContextReader {
    /// `on_answer` вызывается в рабочем потоке: делайте в нём только отправку события дальше.
    pub fn start(
        classifier: Arc<Classifier>,
        on_answer: impl Fn(ContextAnswer) + Send + Sync + 'static,
    ) -> ContextReader {
        ContextReader {
            on_answer: Arc::new(on_answer),
            _classifier: classifier,
            respawns: 0,
        }
    }

    /// Прочитать текст у места ввода в окне `focus`; ответ придёт в `on_answer`. Несколько
    /// запросов подряд: отвечать нужно только на последний.
    pub fn read(&mut self, _focus: &Focus, req: ContextRequest) {
        // Заготовка: чтение ещё не написано.
        (self.on_answer)(ContextAnswer {
            token: req.token,
            status: ContextStatus::Failed,
            reading: Reading::empty(),
            ms: 0,
            screen_ms: 0,
            nodes: 0,
        });
    }
}
