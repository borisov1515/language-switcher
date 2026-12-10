//! Служба исправления набора (функция 1): запускает потоки перехвата, контроллера, наблюдателя
//! фокуса и чтения поля и связывает их (ADR-003, ADR-033).

use crate::context::ContextReader;
use crate::diaglog::DiagFile;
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
use std::sync::Arc;
use std::thread::{JoinHandle, Thread};
use std::time::{Duration, Instant};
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
    Stop,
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
    engine: Option<JoinHandle<()>>,
    engine_thread: Thread,
    gate: Arc<Gate>,
    hook: Option<HookThread>,
    _watch: Option<FocusWatch>,
}

/// `uia`: сколько длились пробное и первое обращение к UI Automation, мс (0 — ещё не было).
/// `mod_settles`: сколько задержанных Shift и Ctrl подано после перенабора.
/// `sync`: ожидания окна при перенаборе (опыт `EngineConfig::sync_ms`).
/// `chat_*`: сколько раз функция 2 включила раскладку и сколько раз читала текст у места ввода.
#[allow(clippy::too_many_arguments)]
fn stats_line(
    what: &str,
    s: &GateStats,
    reinstalls: u32,
    respawns: u32,
    (uia_warmup_ms, uia_first_ms): (u64, u64),
    mod_settles: u32,
    sync: SyncStats,
    (chat_switches, chat_reads): (u32, u32),
    reader_respawns: u32,
) -> String {
    format!(
        "{{\"ev\":\"{what}\",\"hook_calls\":{},\"hook_max_us\":{},\"hook_over_1ms\":{},\"hold_trips\":{},\"overflows\":{},\"hook_reinstalls\":{reinstalls},\"inspector_respawns\":{respawns},\"uia_warmup_ms\":{uia_warmup_ms},\"uia_first_ms\":{uia_first_ms},\"mod_settles\":{mod_settles},\"sync_calls\":{},\"sync_total_ms\":{},\"sync_max_ms\":{},\"sync_timeouts\":{},\"chat_switches\":{chat_switches},\"chat_reads\":{chat_reads},\"reader_respawns\":{reader_respawns}}}",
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

fn run(
    rx: Receiver<Msg>,
    probe_tx: Sender<Msg>,
    gate: Arc<Gate>,
    classifier: Arc<Classifier>,
    cfg: EngineConfig,
    diag: Option<PathBuf>,
) {
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
    }
    // Номер потока перехвата приходит первым сообщением.
    let hook_thread = loop {
        match rx.recv() {
            Ok(Msg::Hook(id)) => break id,
            Ok(Msg::Stop) | Err(_) => return,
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
    let diag = diag.and_then(|p| DiagFile::open(&p).ok());
    let os = WinOs::new(gate.clone(), inspector, reader, hook_thread, diag);
    let mut engine = Engine::new(os, WinCatalog::new(), classifier, gate.clone(), cfg);
    engine.os_mut().log_raw(&format!(
        "{{\"ev\":\"start\",\"version\":\"{}\"}}",
        env!("CARGO_PKG_VERSION")
    ));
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
                Ok(Msg::Stop) | Err(TryRecvError::Disconnected) => {
                    let line = stats_line(
                        "stop",
                        &gate.stats(),
                        engine.reinstalls,
                        engine.os().inspector_respawns(),
                        engine.os().inspector_warm_times(),
                        engine.os().mod_settles(),
                        engine.os().sync_stats(),
                        engine.chat_counts(),
                        engine.os().reader_respawns(),
                    );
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
            let line = stats_line(
                "stats",
                &gate.stats(),
                engine.reinstalls,
                engine.os().inspector_respawns(),
                engine.os().inspector_warm_times(),
                engine.os().mod_settles(),
                engine.os().sync_stats(),
                engine.chat_counts(),
                engine.os().reader_respawns(),
            );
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
    /// Запустить исправление набора. `diag` — файл журнала диагностики (без текста, ADR-016);
    /// `None` — журнал не ведётся.
    pub fn start(
        classifier: Arc<Classifier>,
        cfg: EngineConfig,
        diag: Option<PathBuf>,
    ) -> Result<TypingService, String> {
        let gate = Arc::new(Gate::new());
        let (tx, rx) = channel();
        let (gate2, probe_tx) = (gate.clone(), tx.clone());
        let engine = std::thread::Builder::new()
            .name("ls-engine".into())
            .spawn(move || run(rx, probe_tx, gate2, classifier, cfg, diag))
            .map_err(|e| e.to_string())?;
        let engine_thread = engine.thread().clone();
        let hook = match HookThread::start(gate.clone(), engine_thread.clone()) {
            Ok(h) => h,
            Err(why) => {
                let _ = tx.send(Msg::Stop);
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
            engine: Some(engine),
            engine_thread,
            gate,
            hook: Some(hook),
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
        if let Some(h) = &self.hook {
            hook::drop_for_test(h.thread_id());
        }
    }
}

impl Drop for TypingService {
    fn drop(&mut self) {
        // Сначала перехват: после него новых клавиш не будет и задержанных не останется.
        self.hook.take();
        self.send(Msg::Stop);
        if let Some(h) = self.engine.take() {
            let _ = h.join();
        }
    }
}
