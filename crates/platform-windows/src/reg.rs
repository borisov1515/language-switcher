//! Тонкая обёртка над реестром: чтение и запись строк и двоичных значений.

use crate::wide::{from_buf, pcwstr, z};
use windows::core::PWSTR;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW,
    RegSetValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE,
    REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE,
};

#[derive(Clone, Copy)]
pub enum Hive {
    CurrentUser,
    LocalMachine,
}

impl Hive {
    fn raw(self) -> HKEY {
        match self {
            Hive::CurrentUser => HKEY_CURRENT_USER,
            Hive::LocalMachine => HKEY_LOCAL_MACHINE,
        }
    }
}

pub struct Key(HKEY);

impl Key {
    pub fn open(hive: Hive, path: &str) -> Option<Key> {
        let path = z(path);
        let mut key = HKEY::default();
        let status = unsafe { RegOpenKeyExW(hive.raw(), pcwstr(&path), None, KEY_READ, &mut key) };
        (status == ERROR_SUCCESS).then_some(Key(key))
    }

    /// Открыть для записи, создав раздел, если его нет.
    pub fn create(hive: Hive, path: &str) -> Result<Key, String> {
        let path = z(path);
        let mut key = HKEY::default();
        let status = unsafe {
            RegCreateKeyExW(
                hive.raw(),
                pcwstr(&path),
                None,
                PWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_READ | KEY_SET_VALUE,
                None,
                &mut key,
                None,
            )
        };
        if status == ERROR_SUCCESS {
            Ok(Key(key))
        } else {
            Err(format!(
                "реестр: не удалось открыть раздел (код {})",
                status.0
            ))
        }
    }

    pub fn open_sub(&self, name: &str) -> Option<Key> {
        let path = z(name);
        let mut key = HKEY::default();
        let status = unsafe { RegOpenKeyExW(self.0, pcwstr(&path), None, KEY_READ, &mut key) };
        (status == ERROR_SUCCESS).then_some(Key(key))
    }

    /// Сырые байты значения и его тип.
    pub fn raw(&self, value: &str) -> Option<(REG_VALUE_TYPE, Vec<u8>)> {
        let name = z(value);
        let mut kind = REG_VALUE_TYPE::default();
        let mut size = 0u32;
        let status = unsafe {
            RegQueryValueExW(
                self.0,
                pcwstr(&name),
                None,
                Some(&mut kind),
                None,
                Some(&mut size),
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        let status = unsafe {
            RegQueryValueExW(
                self.0,
                pcwstr(&name),
                None,
                Some(&mut kind),
                Some(buf.as_mut_ptr()),
                Some(&mut size),
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        buf.truncate(size as usize);
        Some((kind, buf))
    }

    pub fn string(&self, value: &str) -> Option<String> {
        let (_, bytes) = self.raw(value)?;
        let wide: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        Some(from_buf(&wide))
    }

    pub fn set_string(&self, value: &str, data: &str) -> Result<(), String> {
        let name = z(value);
        let wide = z(data);
        let bytes: Vec<u8> = wide.iter().flat_map(|c| c.to_le_bytes()).collect();
        let status = unsafe { RegSetValueExW(self.0, pcwstr(&name), None, REG_SZ, Some(&bytes)) };
        if status == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(format!(
                "реестр: не удалось записать значение {value} (код {})",
                status.0
            ))
        }
    }

    /// Удалить значение; отсутствие значения не ошибка.
    pub fn delete_value(&self, value: &str) -> Result<(), String> {
        let name = z(value);
        let status = unsafe { RegDeleteValueW(self.0, pcwstr(&name)) };
        if status == ERROR_SUCCESS || status == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(format!(
                "реестр: не удалось удалить значение {value} (код {})",
                status.0
            ))
        }
    }

    pub fn sub_keys(&self) -> Vec<String> {
        let mut out = Vec::new();
        for i in 0.. {
            let mut buf = [0u16; 256];
            let mut len = buf.len() as u32;
            let status = unsafe {
                RegEnumKeyExW(
                    self.0,
                    i,
                    Some(PWSTR(buf.as_mut_ptr())),
                    &mut len,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if status != ERROR_SUCCESS {
                break;
            }
            out.push(String::from_utf16_lossy(&buf[..len as usize]));
        }
        out
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}
