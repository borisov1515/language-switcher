//! Журнал работы на настоящем Windows (CI на windows-latest): строки о запуске и завершении
//! с причиной, по которым следующий запуск узнаёт, чем кончился прошлый (ADR-016).
//!
//! Сборка: текущая из дерева. Программа: сам тест, служба исправления набора с настоящим
//! перехватом клавиатуры. Ввода нет. Результат читается из файла журнала и подтверждается
//! автоматически.
#![cfg(windows)]

use ls_core::controller::Config;
use ls_core::types::LayoutId;
use ls_platform_windows::diaglog::{previous_end, PrevEnd};
use ls_platform_windows::engine::EngineConfig;
use ls_platform_windows::service::{Journal, TypingService};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn lines(path: &Path) -> Vec<String> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

fn wait_for_line(path: &Path, what: &str) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) {
        if lines(path).iter().any(|l| l.contains(what)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("в журнале нет строки с {what}: {:?}", lines(path));
}

fn service(path: &Path) -> TypingService {
    let cfg = EngineConfig::new(Config::new(vec![
        LayoutId("en".into()),
        LayoutId("ru".into()),
    ]));
    TypingService::start_with(
        Arc::new(ls_langdata::builtin_classifier()),
        cfg,
        Some(Journal::rotating(path.to_path_buf())),
    )
    .expect("служба исправления")
}

#[test]
fn journal_tells_how_each_run_ended() {
    let dir = std::env::temp_dir().join(format!("ls-journal-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("journal").join("typoglot.jsonl");
    assert_eq!(previous_end(&path), PrevEnd::First);

    // Первый запуск: человек выбрал «Выход».
    let first = service(&path);
    wait_for_line(&path, "\"ev\":\"start\"");
    assert_eq!(
        previous_end(&path),
        PrevEnd::Lost,
        "программа работает, записи о завершении ещё нет: так выглядит снятый процесс"
    );
    first.shutdown("quit");
    first.shutdown("exit");
    drop(first);
    let all = lines(&path);
    assert!(all[0].contains("\"prev\":\"first\""), "{}", all[0]);
    assert!(all[0].contains("\"at\":"), "{}", all[0]);
    let last = all.last().unwrap();
    assert!(
        last.contains("\"ev\":\"stop\"") && last.contains("\"why\":\"quit\""),
        "{last}"
    );
    assert_eq!(
        all.iter().filter(|l| l.contains("\"ev\":\"stop\"")).count(),
        1,
        "повторное завершение не пишет вторую строку"
    );
    assert_eq!(previous_end(&path), PrevEnd::Quit);

    // Второй запуск знает, чем кончился первый; журнал выключают и включают настройкой.
    let second = service(&path);
    wait_for_line(&path, "\"prev\":\"quit\"");
    second.mark();
    wait_for_line(&path, "\"ev\":\"mark\"");
    second.set_journal(None);
    wait_for_line(&path, "\"why\":\"journal_off\"");
    let quiet = lines(&path).len();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(lines(&path).len(), quiet, "выключенный журнал не растёт");
    second.set_journal(Some(Journal::rotating(path.clone())));
    wait_for_line(&path, "\"prev\":\"stopped\"");
    second.shutdown("session_end");
    assert_eq!(previous_end(&path), PrevEnd::SessionEnd);
    drop(second);

    // В журнале только латиница: ни текста, ни имён окон.
    assert!(lines(&path).iter().all(|l| l.is_ascii()));
    let _ = std::fs::remove_dir_all(&dir);
}
