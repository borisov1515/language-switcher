//! Чтение сведений о поле с фокусом через UI Automation (ADR-013, ADR-027): пароль, выделение,
//! номер элемента (чтобы заметить смену поля внутри окна), тип и признаки элемента (чтобы
//! отличить поле от подсказки, ADR-033). Отдельный поток: чужое окно может не отвечать, и тогда
//! поток бросается, а вместо него создаётся новый (ADR-003). Текст поля отсюда никуда не
//! передаётся: считается только длина выделения.

use crate::engine::{Guard, Probe};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTextPattern,
    IUIAutomationValuePattern, UIA_TextPatternId, UIA_ValuePatternId,
};

/// Поток считается зависшим, если один запрос выполняется дольше.
const STUCK_AFTER: Duration = Duration::from_millis(1000);
/// Первое обращение к UI Automation в процессе бывает долгим: система поднимает свою часть, и
/// на загруженной машине это занимает секунды (в CI наблюдалось больше 4 с). Пока в процессе не
/// выполнен первый запрос, поток зависшим не считается: новый поток ждал бы того же, а при
/// замене раз в секунду ответа не дождался бы никто.
const WARMUP_LIMIT: Duration = Duration::from_secs(20);
/// Длина выделения считается не дальше этого числа знаков: нужен только ответ «есть или нет».
const SELECTION_LIMIT: i32 = 500;
/// Сколько последних элементов с фокусом помним, чтобы узнать элемент, на который фокус
/// вернулся.
const KNOWN_ELEMENTS: usize = 8;

enum Request {
    Probe(u64),
    Guard(Sender<Guard>),
}

type OnProbe = Arc<dyn Fn(u64, Probe) + Send + Sync>;

/// Разогрев UI Automation в этом процессе; общий для всех рабочих потоков.
#[derive(Default)]
pub struct Warm {
    /// Первый запрос о поле выполнен: дальше действует обычный предел `STUCK_AFTER`.
    done: AtomicBool,
    /// Сколько длилось пробное обращение при запуске потока, мс (самое долгое).
    warmup_ms: AtomicU64,
    /// Сколько длился первый выполненный запрос, мс.
    first_ms: AtomicU64,
}

impl Warm {
    /// (пробное обращение, первый запрос), мс; 0 — ещё не было.
    pub fn times(&self) -> (u64, u64) {
        (
            self.warmup_ms.load(Ordering::Relaxed),
            self.first_ms.load(Ordering::Relaxed),
        )
    }
}

/// После какого времени занятый поток считается зависшим.
fn stuck_limit(warm: bool) -> Duration {
    if warm {
        STUCK_AFTER
    } else {
        WARMUP_LIMIT
    }
}

pub struct Inspector {
    tx: Sender<Request>,
    on_probe: OnProbe,
    /// Когда рабочий поток начал текущий запрос (мс от `epoch`, 0 — свободен).
    busy_since: Arc<AtomicU64>,
    epoch: Instant,
    warm: Arc<Warm>,
    /// Сколько раз поток пришлось заменить.
    pub respawns: u32,
}

fn focused(uia: &IUIAutomation) -> Option<IUIAutomationElement> {
    unsafe { uia.GetFocusedElement().ok() }
}

/// Недавние элементы с фокусом и их номера; самый свежий — первый.
struct Known {
    items: Vec<(u32, IUIAutomationElement)>,
    next: u32,
}

impl Known {
    fn new() -> Known {
        Known {
            items: Vec::new(),
            next: 1,
        }
    }

    /// Номер элемента: прежний, если элемент уже встречался, иначе новый. 0 — элемента нет.
    fn id(&mut self, uia: &IUIAutomation, el: Option<&IUIAutomationElement>) -> u32 {
        let Some(el) = el else {
            return 0;
        };
        let same = |known: &IUIAutomationElement| unsafe {
            uia.CompareElements(known, el).map(|same| same.as_bool())
        };
        let mut found = self.items.iter().position(|(_, k)| same(k) == Ok(true));
        if found.is_none() && self.items.first().is_some_and(|(_, k)| same(k).is_err()) {
            // Сравнить с прошлым элементом не удалось: считаем его прежним. Лишний сброс слова
            // хуже пропущенного.
            found = Some(0);
        }
        let id = match found {
            Some(i) => self.items.remove(i).0,
            None => {
                let id = self.next;
                self.next = self.next.wrapping_add(1).max(1);
                id
            }
        };
        self.items.insert(0, (id, el.clone()));
        self.items.truncate(KNOWN_ELEMENTS);
        id
    }
}

/// Тип элемента (число из UI Automation) для журнала.
fn control_type(el: &IUIAutomationElement) -> u32 {
    unsafe { el.CurrentControlType().map_or(0, |t| t.0 as u32) }
}

/// Признаки элемента (`Probe::traits`): есть ли у него значение и текст, можно ли значение
/// менять. Само значение и текст не читаются.
fn element_traits(el: &IUIAutomationElement) -> u32 {
    unsafe {
        let mut traits = 0;
        if let Ok(value) = el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) {
            traits |= Probe::VALUE;
            // Не удалось узнать, можно ли менять: считаем, что нельзя.
            if value.CurrentIsReadOnly().map_or(true, |b| b.as_bool()) {
                traits |= Probe::READ_ONLY;
            }
        }
        if el
            .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
            .is_ok()
        {
            traits |= Probe::TEXT;
        }
        if el.CurrentIsKeyboardFocusable().is_ok_and(|b| b.as_bool()) {
            traits |= Probe::FOCUSABLE;
        }
        traits
    }
}

fn is_password(el: &IUIAutomationElement) -> Option<bool> {
    unsafe { el.CurrentIsPassword().ok().map(|b| b.as_bool()) }
}

/// Длина выделения в поле; `None`, если поле не отдаёт текстовый образец.
fn selection_len(el: &IUIAutomationElement) -> Option<usize> {
    unsafe {
        let pattern: IUIAutomationTextPattern = el.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
        let ranges = pattern.GetSelection().ok()?;
        let mut len = 0usize;
        for i in 0..ranges.Length().ok()? {
            if let Ok(range) = ranges.GetElement(i) {
                // Текст выделения живёт только здесь и сразу превращается в число.
                len += range.GetText(SELECTION_LIMIT).map(|t| t.len()).unwrap_or(0);
            }
        }
        Some(len)
    }
}

fn worker(
    rx: Receiver<Request>,
    on_probe: OnProbe,
    busy_since: Arc<AtomicU64>,
    epoch: Instant,
    warm: Arc<Warm>,
) {
    let uia: Option<IUIAutomation> = unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()
    };
    if !warm.done.load(Ordering::SeqCst) {
        // Пробное обращение: долгий первый вызов проходит до первого настоящего запроса.
        // Об элементе ничего не читаем.
        let started = Instant::now();
        busy_since.store(epoch.elapsed().as_millis() as u64 + 1, Ordering::SeqCst);
        let _ = uia.as_ref().and_then(focused);
        warm.warmup_ms
            .fetch_max(started.elapsed().as_millis() as u64 + 1, Ordering::Relaxed);
        busy_since.store(0, Ordering::SeqCst);
    }
    let mut known = Known::new();
    let mut queued: Option<Request> = None;
    loop {
        let req = match queued.take() {
            Some(r) => r,
            None => match rx.recv() {
                Ok(r) => r,
                Err(_) => break,
            },
        };
        // Несколько запросов о фокусе подряд: отвечаем только на последний. Запрос перед
        // исправлением (`Guard`) в очереди не обгоняем и не теряем.
        let req = match req {
            Request::Probe(mut token) => {
                loop {
                    match rx.try_recv() {
                        Ok(Request::Probe(newer)) => token = newer,
                        Ok(other) => {
                            queued = Some(other);
                            break;
                        }
                        Err(_) => break,
                    }
                }
                Request::Probe(token)
            }
            other => other,
        };
        let started = Instant::now();
        busy_since.store(epoch.elapsed().as_millis() as u64 + 1, Ordering::SeqCst);
        match req {
            Request::Probe(token) => {
                let el = uia.as_ref().and_then(focused);
                let password = el.as_ref().and_then(is_password);
                let element = match &uia {
                    Some(uia) => known.id(uia, el.as_ref()),
                    None => 0,
                };
                let kind = el.as_ref().map_or(0, control_type);
                let traits = el.as_ref().map_or(0, element_traits);
                on_probe(
                    token,
                    Probe {
                        password,
                        element,
                        kind,
                        traits,
                    },
                );
            }
            Request::Guard(reply) => {
                let el = uia.as_ref().and_then(focused);
                let password = el.as_ref().and_then(is_password);
                let selection = match (&el, password) {
                    // В поле пароля выделение не читаем вовсе.
                    (Some(el), Some(false)) => selection_len(el),
                    _ => None,
                };
                let _ = reply.send(Guard {
                    password,
                    selection,
                });
            }
        }
        busy_since.store(0, Ordering::SeqCst);
        if !warm.done.swap(true, Ordering::SeqCst) {
            warm.first_ms
                .store(started.elapsed().as_millis() as u64 + 1, Ordering::Relaxed);
        }
    }
}

impl Inspector {
    /// `on_probe` вызывается в рабочем потоке: делайте в нём только отправку события дальше.
    pub fn start(on_probe: impl Fn(u64, Probe) + Send + Sync + 'static) -> Inspector {
        let on_probe: OnProbe = Arc::new(on_probe);
        let epoch = Instant::now();
        let warm = Arc::new(Warm::default());
        let (tx, busy_since) = Self::spawn(on_probe.clone(), epoch, warm.clone());
        Inspector {
            tx,
            on_probe,
            busy_since,
            epoch,
            warm,
            respawns: 0,
        }
    }

    fn spawn(
        on_probe: OnProbe,
        epoch: Instant,
        warm: Arc<Warm>,
    ) -> (Sender<Request>, Arc<AtomicU64>) {
        let (tx, rx) = channel();
        let busy = Arc::new(AtomicU64::new(0));
        let busy2 = busy.clone();
        let _ = std::thread::Builder::new()
            .name("ls-inspect".into())
            .spawn(move || worker(rx, on_probe, busy2, epoch, warm));
        (tx, busy)
    }

    /// Времена разогрева UI Automation для журнала (только числа).
    pub fn warm_times(&self) -> (u64, u64) {
        self.warm.times()
    }

    /// Если рабочий поток застрял в чужом окне, бросить его и завести новый.
    fn replace_if_stuck(&mut self) {
        let since = self.busy_since.load(Ordering::SeqCst);
        let now = self.epoch.elapsed().as_millis() as u64 + 1;
        let limit = stuck_limit(self.warm.done.load(Ordering::SeqCst));
        if since != 0 && now.saturating_sub(since) > limit.as_millis() as u64 {
            let (tx, busy) = Self::spawn(self.on_probe.clone(), self.epoch, self.warm.clone());
            // Старый поток завершится сам, когда чужое окно ответит: его канал закрыт.
            self.tx = tx;
            self.busy_since = busy;
            self.respawns += 1;
        }
    }

    /// Прочитать сведения о поле; ответ придёт в `on_probe`.
    pub fn probe(&mut self, token: u64) {
        self.replace_if_stuck();
        let _ = self.tx.send(Request::Probe(token));
    }

    /// Пароль и выделение прямо сейчас; ждём не дольше `timeout`.
    pub fn guard(&mut self, timeout: Duration) -> Guard {
        self.replace_if_stuck();
        let (tx, rx) = channel();
        if self.tx.send(Request::Guard(tx)).is_err() {
            return Guard::default();
        }
        rx.recv_timeout(timeout).unwrap_or_default()
    }
}
