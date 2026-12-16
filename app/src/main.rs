//! Typoglot: фоновая программа. Трей, плашка раскладки, глобальные горячие клавиши и
//! окно настроек (Tauri 2). Окно создаётся при открытии и уничтожается при закрытии, чтобы не
//! держать память в фоне (NFR-04). Исправление слов запускает координатор (веха M3); язык чата
//! подключается на вехе M4.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod coordinator;
mod license;
mod platform;
mod tray;
mod ui;
mod update;

use ls_settings::{Model, SettingsStore};
use std::sync::Arc;
use tauri::RunEvent;

fn main() {
    platform::init_process();
    let (store, note) = SettingsStore::open(platform::settings_path());
    let model = Arc::new(Model::new(
        Arc::new(store),
        platform::installed_layouts(),
        Arc::new(|lang| ls_langdata::LANGS.contains(&lang)),
        platform::autostart(),
    ));
    // Установщик спрашивает и задаёт автозапуск через саму программу (ADR-042): формат записи
    // в реестре и файл настроек остаются в одном месте. Окна и трей при этом не создаются.
    if let Some(command) = ls_settings::autostart::setup_command(std::env::args().skip(1)) {
        let code = match command {
            Ok(command) => model.run_setup_command(command),
            Err(_) => ls_settings::autostart::exit_code::BAD_ARGUMENT,
        };
        std::process::exit(code);
    }
    model.repair_autostart();
    // Журнал работы и запись о сбоях (ADR-016). Чем кончился прошлый запуск, читается до того,
    // как в журнал начнёт писать этот.
    let journal = platform::journal_plan(model.store().get().journal);
    if platform::previous_end(journal.as_ref()) == platform::PrevEnd::Crash {
        ui::remember_crash();
    }
    platform::record_crashes(journal.as_ref());
    let background = std::env::args().any(|a| a == ls_settings::autostart::BACKGROUND_ARG);

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            ui::open_settings(app);
        }))
        // Обновления (ADR-045): проверка версии и подписи; уведомление Windows о новой версии.
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_notification::init())
        .manage(model.clone())
        .invoke_handler(tauri::generate_handler![
            ui::get_state,
            ui::set_layout_enabled,
            ui::move_layout,
            ui::set_flag,
            ui::set_hotkey,
            ui::add_excluded_app,
            ui::remove_excluded_app,
            ui::set_autostart,
            ui::running_apps,
            update::check_update,
            update::install_update,
            license::license_activate,
            license::license_refresh,
            license::license_release,
        ])
        .setup(move |app| {
            let updates = update::init(app.handle());
            let tray = tray::build(app.handle(), &model, updates)?;
            coordinator::start(app.handle().clone(), model.clone(), tray, journal.clone());
            update::start(app.handle().clone(), model.clone());
            license::init();
            license::start(app.handle().clone());
            if let ls_settings::store::LoadNote::Recovered(why) = &note {
                ui::remember_load_problem(why);
            }
            // Запуск вручную открывает окно; запуск при входе в систему остаётся в трее.
            if !background {
                ui::open_settings(app.handle());
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("не удалось запустить Tauri");

    app.run(|_app, event| match event {
        // Без окон программа продолжает работать: плашка и горячие клавиши живут в фоне.
        RunEvent::ExitRequested { api, code, .. } => {
            if code.is_none() {
                api.prevent_exit();
            }
        }
        // Программа закрывается: в журнале должна остаться строка о завершении. Если причину
        // уже записали («Выход» в меню, завершение сеанса Windows), остаётся она.
        RunEvent::Exit => coordinator::shutdown("exit"),
        _ => {}
    });
}
