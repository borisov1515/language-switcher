//! Служба исправления набора (функция 1): запускает потоки перехвата, контроллера, наблюдателя
//! фокуса и чтения поля и связывает их (ADR-003, ADR-033).

use crate::context::ContextReader;
use crate::diaglog::{self, DiagFile};
use crate::engine::{ContextAnswer, Engine, EngineConfig, Probe};
use crate::gate::{Gate, GateStats};
use crate::hook::{self, HookThread};
use crate::inspect::Inspector;
use crate::os::{SyncStats, WinOs};
use crate::tables::WinCatalog;
use crate::watch::FocusWatch;
use ls_core::classifier::Classifier;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread::{JoinHandle, Thread};
use std::time::{Duration, Instant};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL,
};

enum Msg {
    FocusHint,
    Probe(u64, Probe),
    /// Ответ чтения текста у места ввода (функция 2).
    Context(Box<ContextAnswer>),
    Config(Box<EngineConfig>),
    UndoHotkey,
    /// Поток перехвата запущен: его номер нужен сторожу.
    Hook(u32),
    /// Журнал включён, выключен или перенесён настройкой.
    Journal(Option<Journal>),
    /// Человек отметил горячей клавишей: «сейчас программа сработала неправильно».
    Mark,
    /// Шаг другой части программы (например, обновления, ADR-045). Только постоянные коды:
    /// строки из сети, имена файлов и текст сюда не попадают.
    Note(&'static str, &'static str),
    /// Завершить работу; причина (`quit`, `session_end`, `drop`) уходит в строку `stop` журнала.
    Stop(&'static str),
}

/// Где и как вести журнал работы (ADR-016).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Journal {
    pub path: PathBuf,
    /// Предел размера файла; `None` — файл не делится (журнал для опытов, заданный ключом запуска).
    pub max_bytes: Option<u64>,
}

impl Journal {
    /// Журнал, который программа ведёт сама: с пределом размера и одним прошлым файлом.
    pub fn rotating(path: PathBuf) -> Journal {
        Journal {
            path,
            max_bytes: Some(diaglog::JOURNAL_MAX_BYTES),
        }
    }

    /// Журнал для опытов: один файл без предела.
    pub fn plain(path: PathBuf) -> Journal {
        Journal {
            path,
            max_bytes: None,
        }
    }

    fn open(&self) -> Option<DiagFile> {
        match self.max_bytes {
            Some(max) => DiagFile::open_rotating(&self.path, max),
            None => DiagFile::open(&self.path),
        }
        .ok()
    }
}

/// Строка о запуске: версия, время по календарю и чем закончился прошлый запуск.
fn start_line(prev: diaglog::PrevEnd) -> String {
    format!(
        "{{\"ev\":\"start\",\"version\":\"{}\",\"at\":{},\"prev\":\"{}\"}}",
        env!("CARGO_PKG_VERSION"),
        diaglog::unix_now(),
        prev.code()
    )
}

/// Как часто контроллер просыпается без событий (сторож, признак жизни).
const IDLE_EVERY: Duration = Duration::from_millis(500);
/// Как часто в журнал диагностики пишутся счётчики перехвата.
const STATS_EVERY: Duration = Duration::from_secs(60);
/// Круг работы контроллера дольше этого (или сон дольше назначенного на столько же) считается
/// молчанием: сведения об окне после него устарели (`Engine::on_stall`).
const STALL_AFTER: Duration = Duration::from_millis(1000);

fn ms(d: Duration) -> u64 {
    d.as_millis() as u64
}

pub struct TypingService {
    tx: Sender<Msg>,
    engine: Mutex<Option<JoinHandle<()>>>,
    engine_thread: Thread,
    gate: Arc<Gate>,
    hook: Mutex<Option<HookThread>>,
    _watch: Option<FocusWatch>,
}

/// `uia`: сколько длились пробное и первое обращение к UI Automation, мс (0 — ещё не было).
/// `mod_settles`: сколько задержанных Shift и Ctrl подано после перенабора.
/// `sync`: ожидания окна при перенаборе (опыт `EngineConfig::sync_ms`).
/// `chat_*`: сколько раз функция 2 включила раскладку и сколько раз читала текст у места ввода.
/// `at`: время по календарю, секунды с 1970 года. `why`: причина завершения (только у `stop`).
#[allow(clippy::too_many_arguments)]
fn stats_line(
    what: &str,
    why: Option<&str>,
    s: &GateStats,
    reinstalls: u32,
    respawns: u32,
    (uia_warmup_ms, uia_first_ms): (u64, u64),
    mod_settles: u32,
    sync: SyncStats,
    (chat_switches, chat_reads): (u32, u32),
    reader_respawns: u32,
) -> String {
    let why = why.map_or(String::new(), |w| format!("\"why\":\"{w}\","));
    let at = diaglog::unix_now();
    format!(
        "{{\"ev\":\"{what}\",{why}\"at\":{at},\"hook_calls\":{},\"hook_max_us\":{},\"hook_over_1ms\":{},\"hold_trips\":{},\"overflows\":{},\"hook_reinstalls\":{reinstalls},\"inspector_respawns\":{respawns},\"uia_warmup_ms\":{uia_warmup_ms},\"uia_first_ms\":{uia_first_ms},\"mod_settles\":{mod_settles},\"sync_calls\":{},\"sync_total_ms\":{},\"sync_max_ms\":{},\"sync_timeouts\":{},\"chat_switches\":{chat_switches},\"chat_reads\":{chat_reads},\"reader_respawns\":{reader_respawns}}}",
        s.hook_calls,
        s.hook_max_us,
        s.hook_over_1ms,
        s.hold_trips,
        s.overflows,
        sync.calls,
        sync.total_ms,
        sync.max_ms,
        sync.timeouts
    )
}

/// Строка журнала о шаге другой части программы. Коды постоянные и из латиницы, поэтому
/// экранировать нечего.
fn note_line(t: u64, at: u64, ev: &str, what: &str) -> String {
    format!("{{\"t\":{t},\"ev\":\"{ev}\",\"what\":\"{what}\",\"at\":{at}}}")
}

/// Строка счётчиков (`stats` раз в минуту, `stop` при завершении) по состоянию контроллера.
fn counters_line(
    what: &str,
    why: Option<&str>,
    gate: &Gate,
    engine: &Engine<WinOs, WinCatalog>,
) -> String {
    stats_line(
        what,
        why,
        &gate.stats(),
        engine.reinstalls,
        engine.os().inspector_respawns(),
        engine.os().inspector_warm_times(),
        engine.os().mod_settles(),
        engine.os().sync_stats(),
        engine.chat_counts(),
        engine.os().reader_respawns(),
    )
}

fn run(
    rx: Receiver<Msg>,
    probe_tx: Sender<Msg>,
    gate: Arc<Gate>,
    classifier: Arc<Classifier>,
    cfg: EngineConfig,
    journal: Option<Journal>,
) {
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
    }
    // Номер потока перехвата приходит первым сообщением.
    let hook_thread = loop {
        match rx.recv() {
            Ok(Msg::Hook(id)) => break id,
            Ok(Msg::Stop(_)) | Err(_) => return,
            Ok(_) => {}
        }
    };
    let me = std::thread::current();
    let (context_tx, me2) = (probe_tx.clone(), me.clone());
    let inspector = Inspector::start(move |token, probe| {
        let _ = probe_tx.send(Msg::Probe(token, probe));
        me.unpark();
    });
    let reader = ContextReader::start(classifier.clone(), move |answer| {
        let _ = context_tx.send(Msg::Context(Box::new(answer)));
        me2.unpark();
    });
    // Чем закончился прошлый запуск, видно по журналу до того, как в него начнёт писать этот.
    let prev = journal
        .as_ref()
        .map_or(diaglog::PrevEnd::First, |j| diaglog::previous_end(&j.path));
    let diag = journal.as_ref().and_then(Journal::open);
    let os = WinOs::new(gate.clone(), inspector, reader, hook_thread, diag);
    let mut engine = Engine::new(os, WinCatalog::new(), classifier, gate.clone(), cfg);
    engine.os_mut().log_raw(&start_line(prev));
    // Окно, которое уже в фокусе при запуске: событий о нём не будет.
    engine.on_focus_hint();
    let mut last_idle = Instant::now();
    let mut last_stats = Instant::now();
    // Сколько длился прошлый сон и сколько был назначен.
    let (mut napped, mut nap_asked) = (Duration::ZERO, Duration::ZERO);
    loop {
        let woke = Instant::now();
        // Сначала клавиши: они должны быть обработаны раньше, чем придёт следующая.
        engine.pump();
        let pump_ms = ms(woke.elapsed());
        let mut hint = false;
        loop {
            match rx.try_recv() {
                Ok(Msg::FocusHint) => hint = true,
                Ok(Msg::Probe(token, probe)) => engine.on_probe(token, probe),
                Ok(Msg::Context(answer)) => engine.on_context(*answer),
                Ok(Msg::Config(cfg)) => engine.set_config(*cfg),
                Ok(Msg::UndoHotkey) => engine.undo_hotkey(),
                Ok(Msg::Hook(_)) => {}
                Ok(Msg::Mark) => {
                    // Отметка стоит в журнале между записями о решениях: по `t` видно, что
                    // программа делала в секунды до неё. Текста в отметке нет.
                    let line = format!(
                        "{{\"t\":{},\"ev\":\"mark\",\"at\":{}}}",
                        unsafe { GetTickCount64() },
                        diaglog::unix_now()
                    );
                    engine.os_mut().log_raw(&line);
                }
                Ok(Msg::Note(ev, what)) => {
                    let line =
                        note_line(unsafe { GetTickCount64() }, diaglog::unix_now(), ev, what);
                    engine.os_mut().log_raw(&line);
                }
                Ok(Msg::Journal(journal)) => {
                    // Выключение: последняя строка говорит, что журнал закрыт настройкой, а не
                    // программа пропала. Включение: запись начинается с новой строки о запуске.
                    engine
                        .os_mut()
                        .log_raw("{\"ev\":\"stop\",\"why\":\"journal_off\"}");
                    let diag = journal.as_ref().and_then(Journal::open);
                    engine.os_mut().set_diag(diag);
                    engine
                        .os_mut()
                        .log_raw(&start_line(diaglog::PrevEnd::Stopped));
                }
                Ok(Msg::Stop(why)) => {
                    let line = counters_line("stop", Some(why), &gate, &engine);
                    engine.os_mut().log_raw(&line);
                    return;
                }
                Err(TryRecvError::Disconnected) => {
                    let line = counters_line("stop", Some("drop"), &gate, &engine);
                    engine.os_mut().log_raw(&line);
                    return;
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        let msgs_ms = ms(woke.elapsed()) - pump_ms;
        if hint {
            engine.pump();
            engine.on_focus_hint();
        }
        engine.pump();
        let hint_ms = ms(woke.elapsed()) - pump_ms - msgs_ms;
        engine.chat_tick();
        let tick_ms = ms(woke.elapsed()) - pump_ms - msgs_ms - hint_ms;
        if last_idle.elapsed() >= IDLE_EVERY {
            last_idle = Instant::now();
            engine.idle();
        }
        let work = woke.elapsed();
        let overslept = napped.saturating_sub(nap_asked);
        if work >= STALL_AFTER || overslept >= STALL_AFTER {
            // Контроллер молчал: система не давала ему работать или вызов системы надолго
            // застрял. В журнал идут времена частей круга (только числа): по ним видно, где.
            let idle_ms = ms(work) - pump_ms - msgs_ms - hint_ms - tick_ms;
            let log_max_ms = engine.os_mut().take_log_max_ms();
            let line = format!(
                "{{\"ev\":\"stall_parts\",\"pump\":{pump_ms},\"msgs\":{msgs_ms},\"hint\":{hint_ms},\"tick\":{tick_ms},\"idle\":{idle_ms},\"nap\":{},\"nap_asked\":{},\"log_max\":{log_max_ms}}}",
                ms(napped),
                ms(nap_asked)
            );
            engine.os_mut().log_raw(&line);
            // Сначала то, что накопилось за время молчания (оно относится к прежнему состоянию),
            // затем окно считается открытым заново.
            engine.pump();
            engine.on_stall(ms(work.max(overslept)));
        }
        if last_stats.elapsed() >= STATS_EVERY {
            last_stats = Instant::now();
            let line = counters_line("stats", None, &gate, &engine);
            engine.os_mut().log_raw(&line);
        }
        // Чтение текста у места ввода назначено на определённый момент: просыпаемся к нему.
        let nap = engine.chat_wait().map_or(IDLE_EVERY, |ms| {
            IDLE_EVERY.min(Duration::from_millis(ms.max(1)))
        });
        let parked = Instant::now();
        std::thread::park_timeout(nap);
        (napped, nap_asked) = (parked.elapsed(), nap);
    }
}

impl TypingService {
    /// Запустить исправление набора. `diag` — файл журнала для опытов (без текста, ADR-016),
    /// один файл без предела размера; `None` — журнал не ведётся.
    pub fn start(
        classifier: Arc<Classifier>,
        cfg: EngineConfig,
        diag: Option<PathBuf>,
    ) -> Result<TypingService, String> {
        Self::start_with(classifier, cfg, diag.map(Journal::plain))
    }

    /// То же с явным описанием журнала (программа ведёт свой журнал с пределом размера).
    pub fn start_with(
        classifier: Arc<Classifier>,
        cfg: EngineConfig,
        journal: Option<Journal>,
    ) -> Result<TypingService, String> {
        let gate = Arc::new(Gate::new());
        let (tx, rx) = channel();
        let (gate2, probe_tx) = (gate.clone(), tx.clone());
        let engine = std::thread::Builder::new()
            .name("ls-engine".into())
            .spawn(move || run(rx, probe_tx, gate2, classifier, cfg, journal))
            .map_err(|e| e.to_string())?;
        let engine_thread = engine.thread().clone();
        let hook = match HookThread::start(gate.clone(), engine_thread.clone()) {
            Ok(h) => h,
            Err(why) => {
                let _ = tx.send(Msg::Stop("hook_failed"));
                engine_thread.unpark();
                let _ = engine.join();
                return Err(why);
            }
        };
        let _ = tx.send(Msg::Hook(hook.thread_id()));
        let watch = {
            let (tx, thread) = (tx.clone(), engine_thread.clone());
            FocusWatch::start(move || {
                let _ = tx.send(Msg::FocusHint);
                thread.unpark();
            })
            .ok()
        };
        Ok(TypingService {
            tx,
            engine: Mutex::new(Some(engine)),
            engine_thread,
            gate,
            hook: Mutex::new(Some(hook)),
            _watch: watch,
        })
    }

    fn send(&self, msg: Msg) {
        let _ = self.tx.send(msg);
        self.engine_thread.unpark();
    }

    /// Новые настройки: действуют со следующего нажатия, перезапуск не нужен.
    pub fn configure(&self, cfg: EngineConfig) {
        self.send(Msg::Config(Box::new(cfg)));
    }

    /// Журнал включён, выключен или перенесён: действует сразу.
    pub fn set_journal(&self, journal: Option<Journal>) {
        self.send(Msg::Journal(journal));
    }

    /// Горячая клавиша «сейчас сработало неправильно»: отметка в журнале работы.
    pub fn mark(&self) {
        self.send(Msg::Mark);
    }

    /// Записать в журнал работы шаг другой части программы: `ev` — какая часть (`update`),
    /// `what` — что случилось (`check_begin`, `install_failed_signature`…). Принимаются только
    /// постоянные строки, поэтому ни текст, ни ответ сервера в журнал попасть не могут.
    pub fn note(&self, ev: &'static str, what: &'static str) {
        self.send(Msg::Note(ev, what));
    }

    /// Горячая клавиша «Отменить исправление».
    pub fn undo_hotkey(&self) {
        self.send(Msg::UndoHotkey);
    }

    /// Известно ли, что за поле в фокусе. Пока нет, исправления не будет (ADR-013).
    pub fn field_known(&self) -> bool {
        self.gate.field_known()
    }

    pub fn stats(&self) -> GateStats {
        self.gate.stats()
    }

    /// Снять перехват, как это молча делает Windows: для проверки сторожа (NFR-07).
    pub fn drop_hooks_for_test(&self) {
        let hook = self.hook.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(h) = hook.as_ref() {
            hook::drop_for_test(h.thread_id());
        }
    }

    /// Завершить работу и дождаться, пока в журнал ляжет строка `stop` с причиной `why`
    /// (`quit` — человек выбрал «Выход», `session_end` — Windows завершает сеанс). Повторный
    /// вызов ничего не делает: в журнале остаётся первая причина.
    pub fn shutdown(&self, why: &'static str) {
        // Сначала перехват: после него новых клавиш не будет и задержанных не останется.
        self.hook.lock().unwrap_or_else(|e| e.into_inner()).take();
        let engine = self.engine.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(h) = engine {
            self.send(Msg::Stop(why));
            let _ = h.join();
        }
    }
}

impl Drop for TypingService {
    fn drop(&mut self) {
        self.shutdown("drop");
    }
}

#[cfg(test)]
mod note_tests {
    use super::note_line;

    #[test]
    fn note_line_is_one_json_object_with_fixed_codes() {
        let line = note_line(12, 34, "update", "check_begin");
        assert_eq!(
            line,
            r#"{"t":12,"ev":"update","what":"check_begin","at":34}"#
        );
    }
}
