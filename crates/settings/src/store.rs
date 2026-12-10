//! Хранилище настроек: файл на диске, атомарная запись, подписка на изменения.
//! Изменение применяется сразу, без перезапуска (FR-21).

use crate::model::Settings;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};

pub struct SettingsStore {
    path: PathBuf,
    current: Mutex<Arc<Settings>>,
    subscribers: Mutex<Vec<Sender<Arc<Settings>>>>,
}

/// Как прошла загрузка.
#[derive(Debug, PartialEq, Eq)]
pub enum LoadNote {
    /// Файл прочитан (или его ещё нет и взяты значения по умолчанию).
    Ok,
    /// Файл был испорчен или новее программы: сохранён рядом как `.bad`, взяты значения по умолчанию.
    Recovered(String),
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl SettingsStore {
    pub fn open(path: impl Into<PathBuf>) -> (SettingsStore, LoadNote) {
        let path = path.into();
        let (settings, note) = match fs::read_to_string(&path) {
            Ok(text) => match Settings::from_json(&text) {
                Ok(s) => (s, LoadNote::Ok),
                Err(why) => {
                    // Не перезаписываем то, что не поняли: человек может вернуть файл вручную.
                    let _ = fs::rename(&path, path.with_extension("json.bad"));
                    (Settings::default(), LoadNote::Recovered(why))
                }
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => (Settings::default(), LoadNote::Ok),
            Err(e) => (Settings::default(), LoadNote::Recovered(e.to_string())),
        };
        let store = SettingsStore {
            path,
            current: Mutex::new(Arc::new(settings)),
            subscribers: Mutex::new(Vec::new()),
        };
        (store, note)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn get(&self) -> Arc<Settings> {
        lock(&self.current).clone()
    }

    /// Получать новые настройки после каждого изменения.
    pub fn subscribe(&self) -> Receiver<Arc<Settings>> {
        let (tx, rx) = channel();
        lock(&self.subscribers).push(tx);
        rx
    }

    /// Изменить настройки. Если `f` вернула ошибку, ничего не меняется. Запись на диск — до
    /// уведомления подписчиков: если диск недоступен, изменение не применяется.
    pub fn update<E: From<String>>(
        &self,
        f: impl FnOnce(&mut Settings) -> Result<(), E>,
    ) -> Result<Arc<Settings>, E> {
        let mut guard = lock(&self.current);
        let mut next = (**guard).clone();
        f(&mut next)?;
        next.normalize();
        if next == **guard {
            return Ok(guard.clone());
        }
        write_atomic(&self.path, &next.to_json())
            .map_err(|e| E::from(format!("не удалось сохранить настройки: {e}")))?;
        let next = Arc::new(next);
        *guard = next.clone();
        drop(guard);
        lock(&self.subscribers).retain(|tx| tx.send(next.clone()).is_ok());
        Ok(next)
    }

    /// Записать текущие настройки на диск, даже если они совпадают со значениями по умолчанию
    /// и файла ещё нет. Так установщик отличает «человек выбрал» от «выбора не было» (ADR-042).
    pub fn persist(&self) -> Result<(), String> {
        let guard = lock(&self.current);
        write_atomic(&self.path, &guard.to_json())
            .map_err(|e| format!("не удалось сохранить настройки: {e}"))
    }
}

/// Записать во временный файл рядом и переименовать: при сбое остаётся прежний файл целым.
fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, text)?;
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ls-settings-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir.join("settings.json")
    }

    #[test]
    fn missing_file_gives_defaults_and_first_update_creates_it() {
        let path = temp_path("create");
        let (store, note) = SettingsStore::open(&path);
        assert_eq!(note, LoadNote::Ok);
        assert!(!path.exists(), "пока ничего не меняли, файл не создаём");
        store
            .update::<String>(|s| {
                s.hide_badge = true;
                Ok(())
            })
            .unwrap();
        let (again, _) = SettingsStore::open(&path);
        assert!(again.get().hide_badge);
    }

    #[test]
    fn subscribers_get_changes_and_dead_ones_are_dropped() {
        let (store, _) = SettingsStore::open(temp_path("sub"));
        let rx = store.subscribe();
        let dead = store.subscribe();
        drop(dead);
        store
            .update::<String>(|s| {
                s.paused = true;
                Ok(())
            })
            .unwrap();
        assert!(rx.try_recv().unwrap().paused);
        assert_eq!(lock(&store.subscribers).len(), 1);
    }

    #[test]
    fn unchanged_update_writes_and_notifies_nothing() {
        let path = temp_path("noop");
        let (store, _) = SettingsStore::open(&path);
        let rx = store.subscribe();
        store.update::<String>(|_| Ok(())).unwrap();
        assert!(rx.try_recv().is_err());
        assert!(!path.exists());
    }

    #[test]
    fn failed_update_changes_nothing() {
        let (store, _) = SettingsStore::open(temp_path("fail"));
        let rx = store.subscribe();
        let err = store.update::<String>(|s| {
            s.paused = true;
            Err("нельзя".to_string())
        });
        assert_eq!(err.unwrap_err(), "нельзя");
        assert!(!store.get().paused);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn corrupted_file_is_kept_aside_and_defaults_used() {
        let path = temp_path("bad");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{ сломано").unwrap();
        let (store, note) = SettingsStore::open(&path);
        assert!(matches!(note, LoadNote::Recovered(_)));
        assert_eq!(*store.get(), Settings::default());
        assert!(path.with_extension("json.bad").exists());
        assert!(!path.exists());
    }

    #[test]
    fn save_failure_does_not_apply_the_change() {
        // Родитель — файл, а не папка: создать каталог под настройки нельзя.
        let blocker = temp_path("blocked");
        fs::create_dir_all(blocker.parent().unwrap()).unwrap();
        fs::write(&blocker, "x").unwrap();
        let (store, _) = SettingsStore::open(blocker.join("inner").join("settings.json"));
        let res = store.update::<String>(|s| {
            s.paused = true;
            Ok(())
        });
        assert!(res.unwrap_err().contains("не удалось сохранить"));
        assert!(!store.get().paused);
    }
}
