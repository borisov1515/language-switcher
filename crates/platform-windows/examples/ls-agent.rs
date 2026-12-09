//! Исправление набора без окна настроек, трея и плашки: для проверок в тестовой ВМ и в CI.
//!
//!   ls-agent [--diag-log <файл>] [--drop-hooks-after <сек>] [--pace <мс>] [--accept-injected]
//!            [--before-switch <мс>] [--after-switch <мс>] [--sync <мс>] [--sync-split] [--sync-barrier <n>]
//!            [--replay-pace <мс>]
//!            [--no-strict-apps] [--no-early]
//!            [--chat] [--chat-no-screen] [--chat-enter <мс>] [--chat-recheck <мс>]
//!
//! Включены все установленные раскладки, для языка которых есть словарь (EN, RU, UA), в порядке
//! EN, RU, UA. `--drop-hooks-after` снимает перехват, как это молча делает Windows: так
//! проверяется сторож (NFR-07). `--accept-injected` — только для стендов без аппаратной клавиатуры:
//! ввод через `SendInput` разбирается как набор человека. `--before-switch` и `--after-switch` (паузы до и после смены
//! раскладки) — для опытов в ВМ. `--no-strict-apps` ничего не меняет: список программ со строгим порогом
//! по умолчанию пуст (ADR-014); параметр оставлен ради старых команд стенда. Журнал диагностики не содержит текста (ADR-016).
//! `--chat` включает язык до первой буквы (функция 2, ADR-039): по умолчанию в агенте она выключена,
//! чтобы стенды исправления набора оставались сравнимыми. `--chat-no-screen` запрещает распознавание
//! с экрана; `--chat-enter` и `--chat-recheck` — паузы перед чтением текста после входа в окно и
//! после щелчка.

#[cfg(windows)]
fn main() {
    use ls_core::controller::Config;
    use ls_platform_windows::engine::EngineConfig;
    use ls_platform_windows::keyboards;
    use ls_platform_windows::service::TypingService;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::Duration;

    let args: Vec<String> = std::env::args().collect();
    let value = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let mut installed = keyboards::installed();
    installed.retain(|l| ls_langdata::LANGS.contains(&l.lang.as_str()));
    installed.sort_by_key(|l| ls_langdata::LANGS.iter().position(|x| *x == l.lang));
    let layouts = installed.into_iter().map(|l| l.id).collect();
    let mut cfg = EngineConfig::new(Config::new(layouts));
    if let Some(pace) = value("--pace").and_then(|p| p.parse().ok()) {
        cfg.pace_ms = pace;
    }
    // Опыты в тестовой ВМ: пауза после смены раскладки и обычный режим в редакторах кода.
    if let Some(ms) = value("--after-switch").and_then(|p| p.parse().ok()) {
        cfg.after_switch_ms = ms;
    }
    if let Some(ms) = value("--before-switch").and_then(|p| p.parse().ok()) {
        cfg.before_switch_ms = ms;
    }
    // Ждать окно после каждого нажатия при перенаборе не дольше стольких мс (по умолчанию 100,
    // 0 — не ждать); с `--sync-split` Shift подаётся отдельно от клавиши.
    if let Some(ms) = value("--sync").and_then(|p| p.parse().ok()) {
        cfg.sync_ms = ms;
    }
    cfg.sync_split = args.iter().any(|a| a == "--sync-split");
    // Сколько ответов окна подряд ждать перед стиранием, сменой раскладки и после них.
    if let Some(n) = value("--sync-barrier").and_then(|p| p.parse().ok()) {
        cfg.sync_barrier = n;
    }
    // Клавиши человека, задержанные на время перенабора, подавать с такой паузой.
    if let Some(ms) = value("--replay-pace").and_then(|p| p.parse().ok()) {
        cfg.replay_pace_ms = ms;
    }
    // Строгого списка по умолчанию больше нет; параметр оставлен, чтобы старые команды стенда
    // работали.
    if args.iter().any(|a| a == "--no-strict-apps") {
        cfg.core.strict_apps.clear();
    }
    // Для сравнения в ВМ: без исправления по началу слова (ADR-038), только на разделителе.
    if args.iter().any(|a| a == "--no-early") {
        cfg.core.fix_early = false;
    }
    // Язык до первой буквы (функция 2).
    cfg.chat.enabled = args.iter().any(|a| a == "--chat");
    if cfg.chat.enabled {
        // Как в приложении: без этого прямоугольники элементов и снимок экрана расходятся
        // при масштабе не 100 %.
        ls_platform_windows::dpi::enable_per_monitor_v2();
    }
    cfg.chat.screen = !args.iter().any(|a| a == "--chat-no-screen");
    if let Some(ms) = value("--chat-enter").and_then(|p| p.parse().ok()) {
        cfg.chat.enter_ms = ms;
    }
    if let Some(ms) = value("--chat-recheck").and_then(|p| p.parse().ok()) {
        cfg.chat.recheck_ms = ms;
    }
    if args.iter().any(|a| a == "--accept-injected") {
        ls_platform_windows::hook::accept_injected_for_test(true);
    }
    let classifier = Arc::new(ls_langdata::builtin_classifier());
    let service =
        match TypingService::start(classifier, cfg, value("--diag-log").map(PathBuf::from)) {
            Ok(s) => s,
            Err(why) => {
                eprintln!("ls-agent: {why}");
                std::process::exit(1);
            }
        };
    println!("ls-agent: работает");
    if let Some(sec) = value("--drop-hooks-after").and_then(|s| s.parse().ok()) {
        std::thread::sleep(Duration::from_secs(sec));
        service.drop_hooks_for_test();
        println!("ls-agent: перехват снят для проверки сторожа");
    }
    loop {
        std::thread::park();
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("ls-agent работает только в Windows");
}
