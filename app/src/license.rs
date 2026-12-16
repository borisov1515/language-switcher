//! Лицензия (ADR-046). Второй и последний модуль программы, который обращается в сеть
//! (NFR-05, первый — обновления): отправляет на typoglot.com ключ или промокод и случайный номер
//! установки, получает подписанную запись и хранит её в `%LOCALAPPDATA%\Typoglot\license.json`.
//!
//! Правила (подпись, сроки, тексты отказов) лежат в `ls_settings::license` и проверяются там
//! без сети. В запросе нет ничего о человеке и компьютере: ни набранного текста, ни имени
//! компьютера, ни названий программ.
//!
//! Пока владелец не решил, что делает программа без лицензии (ADR-046, «Открыто»), лицензия
//! ничего не выключает: окно только показывает её состояние.

use crate::{coordinator, ui};
use ls_settings::license::{
    self, LicenseFile, LicenseView, Reply, CHECK_EVERY, FIRST_CHECK_AFTER, RETRY_AFTER_FAILURE,
};
use ls_settings::Model;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};

/// Адрес сервера лицензий. Сборка для проверок задаёт свой через `TYPOGLOT_LICENSE_URL`.
const DEFAULT_URL: &str = "https://typoglot.com/api/license";
const TIMEOUT: Duration = Duration::from_secs(30);

struct Licence {
    file: LicenseFile,
    busy: bool,
    message: Option<String>,
}

static STATE: Mutex<Licence> = Mutex::new(Licence {
    file: LicenseFile {
        install: String::new(),
        key: None,
        token: None,
        checked_at: None,
    },
    busy: false,
    message: None,
});

fn state() -> MutexGuard<'static, Licence> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Открытый ключ сервера лицензий. Его зашивает в программу только сборка выпуска
/// (переменная `TYPOGLOT_LICENSE_PUBKEY` при сборке): без него раздела «Лицензия» нет.
fn public_key() -> Option<&'static [u8; 32]> {
    static KEY: OnceLock<Option<[u8; 32]>> = OnceLock::new();
    KEY.get_or_init(|| {
        option_env!("TYPOGLOT_LICENSE_PUBKEY").and_then(license::public_key_from_hex)
    })
    .as_ref()
}

fn url() -> &'static str {
    option_env!("TYPOGLOT_LICENSE_URL").unwrap_or(DEFAULT_URL)
}

pub fn configured() -> bool {
    public_key().is_some()
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn note(what: &'static str) {
    coordinator::note("license", what);
}

fn save(file: &LicenseFile) -> std::io::Result<()> {
    let path = crate::platform::license_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, file.to_json())?;
    std::fs::rename(&tmp, &path)
}

/// Прочитать файл лицензии при запуске.
pub fn init() {
    if !configured() {
        return;
    }
    let text = std::fs::read_to_string(crate::platform::license_path()).unwrap_or_default();
    state().file = LicenseFile::parse(&text);
}

/// Номер этой установки; если его ещё нет, сделать и сохранить.
fn install_id() -> Result<String, String> {
    let mut s = state();
    if !s.file.install_ok() {
        let mut bytes = [0u8; 16];
        getrandom::fill(&mut bytes)
            .map_err(|e| format!("Не удалось получить случайное число: {e}"))?;
        s.file.install = license::install_from(bytes);
        save(&s.file).map_err(|e| format!("Не удалось сохранить файл лицензии: {e}"))?;
    }
    Ok(s.file.install.clone())
}

/// Состояние лицензии для окна настроек.
pub fn view() -> LicenseView {
    let s = state();
    LicenseView::new(
        configured(),
        &s.file,
        public_key(),
        s.busy,
        s.message.clone(),
        unix_now(),
    )
}

fn changed(app: &AppHandle) {
    let model = app.state::<Arc<Model>>();
    let _ = app.emit("state-changed", ui::snapshot(&model));
}

/// Один запрос к серверу. Ошибка — связи нет или сервер ответил не так, как ждёт программа.
async fn send(action: &str, key: &str, install: &str) -> Result<Reply, String> {
    let client = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .build()
        .map_err(|_| "Не удалось подготовить соединение.".to_string())?;
    let body = serde_json::json!({ "action": action, "key": key, "install": install });
    let response =
        client.post(url()).json(&body).send().await.map_err(|_| {
            "Нет связи с typoglot.com. Проверьте подключение к интернету.".to_string()
        })?;
    response
        .json::<Reply>()
        .await
        .map_err(|_| "Сервер лицензий ответил не так, как ждёт программа.".to_string())
}

/// Принять ответ: удача сохраняет ключ и запись, отказ — объяснение словами.
fn accept(reply: Reply, from_person: bool) -> Result<(), String> {
    let mut s = state();
    if reply.result == "ok" {
        let (Some(key), Some(token)) = (reply.key, reply.token) else {
            return Err("Сервер лицензий ответил без ключа.".into());
        };
        let pk = public_key().ok_or("В этой сборке нет ключа проверки лицензии.")?;
        license::verify(&token, pk, &s.file.install)
            .map_err(|_| "Ответ сервера лицензий не прошёл проверку подписи.".to_string())?;
        s.file.key = Some(key);
        s.file.token = Some(token);
        s.file.checked_at = Some(unix_now());
        s.message = None;
        save(&s.file).map_err(|e| format!("Не удалось сохранить файл лицензии: {e}"))?;
        return Ok(());
    }
    let why = license::explain(&reply.result, reply.devices);
    // Ключ, который сервер больше не признаёт, убирается; при занятом сервере и при ошибке
    // набора у человека прежняя лицензия остаётся.
    if !from_person && license::drops_licence(&reply.result) {
        s.file.token = None;
        let _ = save(&s.file);
    }
    Err(why)
}

/// Человек ввёл ключ или промокод и нажал «Активировать».
pub async fn activate(app: &AppHandle, key: String) -> Result<(), String> {
    let key = key.trim().to_string();
    if key.is_empty() {
        return Err("Введите ключ или промокод.".into());
    }
    if !configured() {
        return Err("В этой сборке лицензия не используется.".into());
    }
    let install = install_id()?;
    note("activate_begin");
    state().busy = true;
    changed(app);
    let result = match send("activate", &key, &install).await {
        Ok(reply) => accept(reply, true),
        Err(e) => Err(e),
    };
    {
        let mut s = state();
        s.busy = false;
        s.message = result.as_ref().err().cloned();
    }
    note(if result.is_ok() {
        "activate_ok"
    } else {
        "activate_failed"
    });
    changed(app);
    result
}

/// Подтвердить лицензию: раз в сутки в фоне или по кнопке «Проверить сейчас».
pub async fn refresh(app: &AppHandle) -> bool {
    let (key, install) = {
        let s = state();
        match (&s.file.key, s.file.install_ok()) {
            (Some(k), true) if s.file.token.is_some() => (k.clone(), s.file.install.clone()),
            _ => return true,
        }
    };
    note("refresh_begin");
    let result = match send("refresh", &key, &install).await {
        Ok(reply) => accept(reply, false),
        Err(e) => Err(e),
    };
    let ok = result.is_ok();
    state().message = result.err();
    note(if ok { "refresh_ok" } else { "refresh_failed" });
    changed(app);
    ok
}

/// Освободить ключ на этом компьютере, чтобы активировать его на другом.
pub async fn release(app: &AppHandle) -> Result<(), String> {
    let (key, install) = {
        let s = state();
        match &s.file.key {
            Some(k) => (k.clone(), s.file.install.clone()),
            None => return Ok(()),
        }
    };
    note("release_begin");
    let reply = send("release", &key, &install).await?;
    if reply.result != "ok" && reply.result != "unknown" {
        return Err(license::explain(&reply.result, reply.devices));
    }
    {
        let mut s = state();
        s.file.key = None;
        s.file.token = None;
        s.message = None;
        save(&s.file).map_err(|e| format!("Не удалось сохранить файл лицензии: {e}"))?;
    }
    note("release_ok");
    changed(app);
    Ok(())
}

/// Фоновая проверка: первая через полторы минуты после запуска, потом раз в сутки, после
/// неудачной связи через час. Без ключа в сеть не ходит.
pub fn start(app: AppHandle) {
    if !configured() {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("ls-license".into())
        .spawn(move || {
            std::thread::sleep(FIRST_CHECK_AFTER);
            loop {
                let ok = tauri::async_runtime::block_on(refresh(&app));
                std::thread::sleep(if ok { CHECK_EVERY } else { RETRY_AFTER_FAILURE });
            }
        });
}

#[tauri::command]
pub async fn license_activate(
    app: AppHandle,
    model: State<'_, Arc<Model>>,
    key: String,
) -> Result<ui::Snapshot, String> {
    activate(&app, key).await?;
    Ok(ui::snapshot(&model))
}

#[tauri::command]
pub async fn license_refresh(
    app: AppHandle,
    model: State<'_, Arc<Model>>,
) -> Result<ui::Snapshot, String> {
    refresh(&app).await;
    Ok(ui::snapshot(&model))
}

#[tauri::command]
pub async fn license_release(
    app: AppHandle,
    model: State<'_, Arc<Model>>,
) -> Result<ui::Snapshot, String> {
    release(&app).await?;
    Ok(ui::snapshot(&model))
}
