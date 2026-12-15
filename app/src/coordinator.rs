//! Фоновый поток: связывает настройки, раскладку системы, плашку, горячие клавиши, исправление
//! набора и окно.
//!
//! Раскладку окна в фокусе опрашивает десять раз в секунду (ADR-015), список клавиатур — раз в
//! секунду, поэтому новая клавиатура появляется в настройках без перезапуска (FR-19).
//! Решений здесь нет: поток только переносит состояние.

use crate::platform::{self, Badge, HotkeyAction, HotkeyRegistry, JournalPlan, Typing};
use crate::tray::Tray;
use crate::ui;
use ls_settings::badge::{self, ActiveLayout};
use ls_settings::{Hotkeys, Model};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

const LAYOUT_POLL: Duration = Duration::from_millis(100);
const INSTALLED_POLL: Duration = Duration::from_secs(1);

/// Исправление набора этого запуска: его надо уметь завершить из меню и при выключении Windows.
static TYPING: Mutex<Option<Arc<Typing>>> = Mutex::new(None);

/// Завершить исправление набора и записать в журнал, почему программа закрывается: `quit` —
/// человек выбрал «Выход», `session_end` — Windows завершает сеанс, `exit` — прочее.
/// Вызывать можно несколько раз: в журнале остаётся первая причина.
pub fn shutdown(why: &'static str) {
    let typing = TYPING.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(t) = typing {
        t.shutdown(why);
    }
}

/// Записать в журнал работы шаг другой части программы (например, обновления). Только
/// постоянные коды: текст и ответы сервера в журнал не попадают. Если исправление набора не
/// запущено или журнал выключен, ничего не пишется.
pub fn note(ev: &'static str, what: &'static str) {
    let typing = TYPING.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(t) = typing {
        t.note(ev, what);
    }
}

pub fn start(app: AppHandle, model: Arc<Model>, tray: Tray, journal: Option<JournalPlan>) {
    let spawned = std::thread::Builder::new()
        .name("ls-coordinator".into())
        .spawn(move || run(app, model, tray, journal));
    if let Err(e) = spawned {
        ui::report_problem(format!("Программа не запустилась: {e}"));
    }
}

/// Сочетания, которые реально регистрируются в системе (см. `HotkeyAction::wired`).
fn wired(hotkeys: Hotkeys) -> Hotkeys {
    let mut out = Hotkeys {
        toggle_pause: None,
        undo: None,
        force_fix: None,
        mark: None,
    };
    for a in HotkeyAction::ALL.into_iter().filter(|a| a.wired()) {
        out.set(a, hotkeys.get(a));
    }
    out
}

fn run(app: AppHandle, model: Arc<Model>, tray: Tray, mut journal: Option<JournalPlan>) {
    let changes = model.store().subscribe();
    ui::remember_journal(journal.as_ref().map(|j| j.path.as_path()));
    // Что не запустилось, человек видит в окне настроек и на значке в трее, а не только в
    // консоли, которой у программы нет.
    let badge = Badge::start()
        .map_err(|e| ui::report_problem(format!("Плашка раскладки не запущена: {e}")))
        .ok();
    // Исправление слов и язык по окну. Если не запустилось, остальное продолжает работать.
    let typing = Typing::start(&model, journal.clone())
        .map_err(|e| {
            ui::report_problem(format!(
                "Исправление слов и выбор языка по окну не запущены: {e}"
            ))
        })
        .ok()
        .map(Arc::new);
    *TYPING.lock().unwrap_or_else(|e| e.into_inner()) = typing.clone();
    if let Some(b) = &badge {
        b.on_session_end(|| shutdown("session_end"));
    }
    let hotkeys = {
        let m = model.clone();
        let typing = typing.clone();
        HotkeyRegistry::start(move |action| match action {
            HotkeyAction::TogglePause => {
                let _ = m.toggle_pause();
            }
            HotkeyAction::Undo => {
                if let Some(t) = &typing {
                    t.undo();
                }
            }
            HotkeyAction::ForceFix => {}
            HotkeyAction::Mark => {
                if let Some(t) = &typing {
                    t.mark();
                }
            }
        })
        .map_err(|e| ui::report_problem(format!("Горячие клавиши не запущены: {e}")))
        .ok()
    };
    tray.show_problems(&ui::problems());

    let mut settings = model.store().get();
    let mut active: Option<ActiveLayout> = None;
    let mut applied_hotkeys: Option<Hotkeys> = None;
    let mut last_installed = Instant::now();
    let mut dirty = true;
    // Почему окно настроек перерисовывается: постоянный код для журнала работы. Окно строит
    // страницу заново на каждое такое событие, и нажатие, пришедшее в этот момент, может
    // пропасть; по журналу видно, совпало ли оно с перерисовкой.
    let mut why: &'static str = "start";

    loop {
        match changes.recv_timeout(LAYOUT_POLL) {
            Ok(s) => {
                settings = s;
                while let Ok(newer) = changes.try_recv() {
                    settings = newer;
                }
                dirty = true;
                why = "settings";
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }

        let now_active = platform::active_layout();
        if now_active != active {
            why = match &now_active {
                None => "layout_none",
                Some(a) if a.elevated => "layout_elevated",
                Some(_) => "layout",
            };
            active = now_active;
            dirty = true;
        }

        if last_installed.elapsed() >= INSTALLED_POLL {
            last_installed = Instant::now();
            if model.set_installed(platform::installed_layouts()) {
                dirty = true;
                why = "installed";
            }
        }

        if !dirty {
            continue;
        }
        dirty = false;

        // Языки, исключения, пауза и горячие клавиши действуют со следующего нажатия.
        if let Some(t) = &typing {
            t.apply(&model);
        }
        // Журнал включили или выключили в настройках: действует сразу, вместе с записью о сбоях.
        let want = platform::journal_plan(settings.journal);
        if want != journal {
            journal = want;
            platform::record_crashes(journal.as_ref());
            if let Some(t) = &typing {
                t.set_journal(journal.clone());
            }
            ui::remember_journal(journal.as_ref().map(|j| j.path.as_path()));
        }

        if let Some(b) = &badge {
            b.show(badge::content(
                settings.hide_badge,
                settings.paused,
                active.as_ref(),
            ));
        }
        tray.show_paused(settings.paused);
        if let Some(h) = &hotkeys {
            let want = wired(settings.hotkeys);
            if applied_hotkeys != Some(want) {
                applied_hotkeys = Some(want);
                model.set_hotkey_problems(h.apply(want));
            }
        }
        note("ui", why);
        let _ = app.emit("state-changed", ui::snapshot(&model));
    }
}
