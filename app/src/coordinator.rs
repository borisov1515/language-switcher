//! Фоновый поток: связывает настройки, раскладку системы, плашку, горячие клавиши, исправление
//! набора и окно.
//!
//! Раскладку окна в фокусе опрашивает десять раз в секунду (ADR-015), список клавиатур — раз в
//! секунду, поэтому новая клавиатура появляется в настройках без перезапуска (FR-19).
//! Решений здесь нет: поток только переносит состояние.

use crate::platform::{self, Badge, HotkeyAction, HotkeyRegistry, Typing};
use crate::tray::Tray;
use crate::ui;
use ls_settings::badge::{self, ActiveLayout};
use ls_settings::{Hotkeys, Model};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

const LAYOUT_POLL: Duration = Duration::from_millis(100);
const INSTALLED_POLL: Duration = Duration::from_secs(1);

pub fn start(app: AppHandle, model: Arc<Model>, tray: Tray) {
    let spawned = std::thread::Builder::new()
        .name("ls-coordinator".into())
        .spawn(move || run(app, model, tray));
    if let Err(e) = spawned {
        eprintln!("не удалось запустить координатор: {e}");
    }
}

/// Сочетания, которые реально регистрируются в системе (см. `HotkeyAction::wired`).
fn wired(hotkeys: Hotkeys) -> Hotkeys {
    let mut out = Hotkeys {
        toggle_pause: None,
        undo: None,
        force_fix: None,
    };
    for a in HotkeyAction::ALL.into_iter().filter(|a| a.wired()) {
        out.set(a, hotkeys.get(a));
    }
    out
}

fn run(app: AppHandle, model: Arc<Model>, tray: Tray) {
    let changes = model.store().subscribe();
    let badge = Badge::start()
        .map_err(|e| eprintln!("плашка не запущена: {e}"))
        .ok();
    // Исправление слов (функция 1). Если не запустилось, остальное продолжает работать.
    let typing = Typing::start(&model, platform::diag_log_path())
        .map_err(|e| eprintln!("исправление набора не запущено: {e}"))
        .ok()
        .map(Arc::new);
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
        })
        .map_err(|e| eprintln!("горячие клавиши не запущены: {e}"))
        .ok()
    };

    let mut settings = model.store().get();
    let mut active: Option<ActiveLayout> = None;
    let mut applied_hotkeys: Option<Hotkeys> = None;
    let mut last_installed = Instant::now();
    let mut dirty = true;

    loop {
        match changes.recv_timeout(LAYOUT_POLL) {
            Ok(s) => {
                settings = s;
                while let Ok(newer) = changes.try_recv() {
                    settings = newer;
                }
                dirty = true;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }

        let now_active = platform::active_layout();
        if now_active != active {
            active = now_active;
            dirty = true;
        }

        if last_installed.elapsed() >= INSTALLED_POLL {
            last_installed = Instant::now();
            if model.set_installed(platform::installed_layouts()) {
                dirty = true;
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
        let _ = app.emit("state-changed", ui::snapshot(&model));
    }
}
