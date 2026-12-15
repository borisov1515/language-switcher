//! Обновления по воздуху (ADR-045). Единственный модуль программы, который обращается в сеть
//! (NFR-05): раз в сутки читает с сайта файл с номером последней версии и, если человек нажал
//! «Установить», скачивает установщик, проверяет его подпись и запускает.
//!
//! Правила (что показывать, когда проверять, что нельзя начать) лежат в
//! `ls_settings::update` и проверяются там без сети. Здесь только сеть, подпись и запуск
//! установщика, их выполняет `tauri-plugin-updater`. В запросе нет ничего о человеке и
//! компьютере: ни набранного текста, ни названий программ, ни идентификаторов.

use crate::{coordinator, tray, ui};
use ls_settings::update::{UpdateView, Updates, FIRST_CHECK_AFTER, RETRY_AFTER_FAILURE};
use ls_settings::Model;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_updater::{Error, Update, Updater, UpdaterExt};

/// Сколько ждать ответа о версии. Файл маленький: дольше ждать незачем.
const CHECK_TIMEOUT: Duration = Duration::from_secs(30);
/// Сколько может длиться загрузка установщика (около 15 МБ) на медленной связи.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(15 * 60);

/// Что известно о сборке: её версия и заданы ли в ней адрес обновлений и ключ подписи.
struct Build {
    version: String,
    configured: bool,
}

static BUILD: OnceLock<Build> = OnceLock::new();
static UPDATES: LazyLock<Mutex<Updates>> = LazyLock::new(|| Mutex::new(Updates::default()));
/// Найденная версия целиком (адрес установщика и подпись): нужна, когда человек нажмёт
/// «Установить».
static FOUND: Mutex<Option<Update>> = Mutex::new(None);

fn updates() -> MutexGuard<'static, Updates> {
    UPDATES.lock().unwrap_or_else(|e| e.into_inner())
}

fn found() -> MutexGuard<'static, Option<Update>> {
    FOUND.lock().unwrap_or_else(|e| e.into_inner())
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Запомнить версию сборки и то, настроены ли в ней обновления. Сборка разработчика и сборка
/// для стендов идут без адреса и ключа: в них проверок нет и раздел в окне не показывается.
pub fn init(app: &AppHandle) -> bool {
    BUILD
        .get_or_init(|| {
            let configured = app.config().plugins.0.get("updater").is_some_and(|c| {
                let pubkey = c.get("pubkey").and_then(|v| v.as_str()).unwrap_or("");
                let endpoints = c.get("endpoints").and_then(|v| v.as_array());
                !pubkey.trim().is_empty() && endpoints.is_some_and(|e| !e.is_empty())
            });
            Build {
                version: app.package_info().version.to_string(),
                configured,
            }
        })
        .configured
}

fn configured() -> bool {
    BUILD.get().is_some_and(|b| b.configured)
}

/// Состояние обновления для окна настроек.
pub fn view() -> UpdateView {
    let (configured, version) = match BUILD.get() {
        Some(b) => (b.configured, b.version.as_str()),
        None => (false, ""),
    };
    updates().view(configured, version)
}

/// Состояние изменилось: окно настроек и строка в меню значка показывают новое.
fn changed(app: &AppHandle) {
    let view = view();
    tray::show_update(&view.phase);
    let model = app.state::<Arc<Model>>();
    let _ = app.emit("state-changed", ui::snapshot(&model));
}

/// Причина неудачи словами для окна настроек. Библиотека отвечает по-английски и для
/// разработчика; человеку нужно знать, что случилось и что файл не был запущен.
fn explain(e: &Error) -> String {
    match e {
        Error::Minisign(_)
        | Error::Base64(_)
        | Error::SignatureUtf8(_)
        | Error::MissingSignedVersion => "Подпись файла не подтвердилась: он выпущен не \
            разработчиком Typoglot или повреждён при загрузке. Файл не запущен."
            .into(),
        Error::SignedVersionMismatch { .. } => "Файл подписан для другой версии, не для той, \
            что объявлена на сайте. Файл не запущен."
            .into(),
        Error::Reqwest(_) | Error::Network(_) => "Не удалось связаться с сайтом обновлений. \
            Проверьте подключение к интернету."
            .into(),
        Error::ReleaseNotFound
        | Error::Serialization(_)
        | Error::Semver(_)
        | Error::TargetNotFound(_)
        | Error::TargetsNotFound(_) => "Сайт обновлений ответил не так, как ждёт программа.".into(),
        Error::Io(e) => format!("Не удалось сохранить или запустить установщик: {e}"),
        other => format!("Ошибка обновления: {other}"),
    }
}

fn updater(app: &AppHandle) -> tauri_plugin_updater::Result<Updater> {
    let on_exit = app.clone();
    app.updater_builder()
        .timeout(CHECK_TIMEOUT)
        // Перед запуском установщика программа закрывается: в журнале остаётся причина
        // `update`, а значок убирается из области уведомлений.
        .on_before_exit(move || {
            coordinator::shutdown("update");
            on_exit.cleanup_before_exit();
        })
        .build()
}

/// Проверить, не вышла ли новая версия. Ничего не скачивает. `by_person` — проверку попросил
/// человек в окне настроек: тогда уведомление Windows не нужно, ответ он увидит в окне.
pub async fn check(app: &AppHandle, by_person: bool) {
    if !configured() || !updates().begin_check() {
        return;
    }
    changed(app);
    let result = match updater(app) {
        Ok(updater) => updater.check().await,
        Err(e) => Err(e),
    };
    let announce = match result {
        Ok(Some(update)) => {
            let is_news = updates().found(&update.version, update.body.as_deref(), unix_now());
            let version = update.version.clone();
            *found() = Some(update);
            is_news.then_some(version)
        }
        Ok(None) => {
            updates().up_to_date(unix_now());
            *found() = None;
            None
        }
        Err(e) => {
            updates().check_failed(&explain(&e));
            None
        }
    };
    changed(app);
    if let (Some(version), false) = (announce, by_person) {
        // Уведомление Windows не забирает фокус у окна, в котором человек печатает.
        let _ = app
            .notification()
            .builder()
            .title("Typoglot")
            .body(format!(
                "Доступна версия {version}. Чтобы установить её, откройте настройки Typoglot."
            ))
            .show();
    }
}

/// Человек нажал «Установить»: скачать установщик найденной версии, проверить подпись и
/// запустить. На Windows при удаче функция не возвращается: программа закрывается, установщик
/// ставит новую версию и запускает её снова.
pub async fn install(app: &AppHandle) -> Result<(), String> {
    let Some(mut update) = found().clone() else {
        return Err("Новой версии нет: сначала проверьте обновления".into());
    };
    if updates().begin_install().is_none() {
        return Err("Установка уже идёт или ставить нечего".into());
    }
    changed(app);
    update.timeout = Some(DOWNLOAD_TIMEOUT);
    let mut done: u64 = 0;
    let result = update
        .download_and_install(
            |chunk, total| {
                done += chunk as u64;
                if updates().progress(done, total) {
                    changed(app);
                }
            },
            || {
                updates().installing();
                changed(app);
            },
        )
        .await;
    if let Err(e) = result {
        let why = explain(&e);
        updates().install_failed(&why);
        changed(app);
        return Err(format!("Обновление не установлено: {why}"));
    }
    Ok(())
}

/// Фоновая проверка: первая через минуту после запуска, потом раз в сутки, после неудачи
/// через час. Выключается настройкой «Проверять обновления»; кнопка «Проверить сейчас» в окне
/// работает и при выключенной настройке, потому что её нажимает сам человек.
pub fn start(app: AppHandle, model: Arc<Model>) {
    if !init(&app) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("ls-updates".into())
        .spawn(move || {
            std::thread::sleep(FIRST_CHECK_AFTER);
            loop {
                let wait = if model.store().get().updates {
                    tauri::async_runtime::block_on(check(&app, false));
                    updates().next_check_in()
                } else {
                    // Настройку могут включить: заглядываем в неё раз в час, в сеть не ходим.
                    RETRY_AFTER_FAILURE
                };
                std::thread::sleep(wait);
            }
        });
    // Если поток не создался, фоновых проверок нет, но кнопка «Проверить сейчас» работает.
    // Значок «не работает» из-за этого не зажигаем: исправление слов тут ни при чём.
    let _ = spawned;
}

#[tauri::command]
pub async fn check_update(
    app: AppHandle,
    model: State<'_, Arc<Model>>,
) -> Result<ui::Snapshot, String> {
    check(&app, true).await;
    Ok(ui::snapshot(&model))
}

#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    install(&app).await
}
