//! Лицензия (ADR-046): файл лицензии, проверка подписанного ответа сервера и то, что видит
//! человек в окне настроек.
//!
//! Сети и вызовов ОС здесь нет. В сеть ходит модуль `license` программы (`app/src/license.rs`):
//! он отправляет на typoglot.com ключ (или промокод) и случайный номер установки, а в ответ
//! получает подписанную запись. Здесь эта запись проверяется открытым ключом, зашитым в сборку,
//! поэтому активированная программа работает без связи до срока `until` (30 дней от последней
//! удачной проверки) и не зависит от того, отвечает ли сервер прямо сейчас.

use base64::Engine;
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Первая проверка после запуска: не сразу, пока сеть поднимается после входа в Windows.
pub const FIRST_CHECK_AFTER: Duration = Duration::from_secs(90);
/// Обычный промежуток между проверками.
pub const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// Промежуток после неудачной проверки (нет сети, сервер не ответил).
pub const RETRY_AFTER_FAILURE: Duration = Duration::from_secs(60 * 60);
/// За сколько дней до конца срока без связи окно начинает предупреждать.
pub const WARN_DAYS: u64 = 7;
const DAY: u64 = 24 * 60 * 60;

/// Файл `%LOCALAPPDATA%\Typoglot\license.json`. В нём нет ничего о человеке и компьютере.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LicenseFile {
    /// Случайный номер этой установки: 32 шестнадцатеричных знака. Делается один раз.
    #[serde(default)]
    pub install: String,
    /// Ключ вида `TG-XXXXX-XXXXX-XXXXX-XXXXX`, который выдал сервер.
    #[serde(default)]
    pub key: Option<String>,
    /// Последний подписанный ответ сервера.
    #[serde(default)]
    pub token: Option<String>,
    /// Время последней удачной проверки, секунды Unix.
    #[serde(default)]
    pub checked_at: Option<u64>,
}

impl LicenseFile {
    pub fn parse(text: &str) -> LicenseFile {
        serde_json::from_str(text).unwrap_or_default()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// Номер установки годится: 32 шестнадцатеричных знака в нижнем регистре.
    pub fn install_ok(&self) -> bool {
        is_install(&self.install)
    }
}

pub fn is_install(s: &str) -> bool {
    s.len() == 32
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Номер установки из 16 случайных байтов (их даёт программа: здесь вызовов ОС нет).
pub fn install_from(bytes: [u8; 16]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Что подписал сервер.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Claims {
    pub v: u32,
    /// Начало отпечатка ключа (SHA-256), сам ключ в записи не повторяется.
    pub k: String,
    /// Номер установки, для которой выдана запись.
    pub i: String,
    pub plan: String,
    /// Конец лицензии, секунды Unix; 0 — бессрочная.
    pub ends: u64,
    /// До этого момента программа работает без связи с сервером.
    pub until: u64,
    /// Когда сервер выдал запись.
    pub at: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenError {
    Format,
    Signature,
    OtherInstall,
}

/// Проверить подпись записи и то, что она выдана этой установке.
pub fn verify(token: &str, public_key: &[u8; 32], install: &str) -> Result<Claims, TokenError> {
    let (body, sig) = token.split_once('.').ok_or(TokenError::Format)?;
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let sig = b64.decode(sig).map_err(|_| TokenError::Format)?;
    let sig = Signature::from_slice(&sig).map_err(|_| TokenError::Format)?;
    let key = VerifyingKey::from_bytes(public_key).map_err(|_| TokenError::Format)?;
    key.verify_strict(body.as_bytes(), &sig)
        .map_err(|_| TokenError::Signature)?;
    let json = b64.decode(body).map_err(|_| TokenError::Format)?;
    let claims: Claims = serde_json::from_slice(&json).map_err(|_| TokenError::Format)?;
    if claims.v != 1 {
        return Err(TokenError::Format);
    }
    if claims.i != install {
        return Err(TokenError::OtherInstall);
    }
    Ok(claims)
}

/// Открытый ключ из 64 шестнадцатеричных знаков (так его задаёт сборка выпуска).
pub fn public_key_from_hex(hex: &str) -> Option<[u8; 32]> {
    let hex = hex.trim();
    if hex.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    VerifyingKey::from_bytes(&out).ok()?;
    Some(out)
}

/// Состояние лицензии, как его понимает программа.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Status {
    /// Ключа нет.
    None,
    /// Лицензия действует. `ends` — конец лицензии (нет — бессрочная), `until` — до какого
    /// момента программа работает без связи.
    Active {
        plan: String,
        ends: Option<u64>,
        until: u64,
    },
    /// Срок лицензии кончился.
    Expired { plan: String, ends: u64 },
    /// Программа давно не связывалась с сервером: лицензию нужно подтвердить.
    NeedsCheck { plan: String },
    /// Запись повреждена, подпись не сходится или выдана другой установке.
    Invalid,
}

impl Status {
    pub fn is_active(&self) -> bool {
        matches!(self, Status::Active { .. })
    }
}

/// Состояние по файлу лицензии и текущему времени.
pub fn status(file: &LicenseFile, public_key: &[u8; 32], now: u64) -> Status {
    let (Some(_), Some(token)) = (&file.key, &file.token) else {
        return Status::None;
    };
    let Ok(c) = verify(token, public_key, &file.install) else {
        return Status::Invalid;
    };
    if c.ends != 0 && c.ends <= now {
        return Status::Expired {
            plan: c.plan,
            ends: c.ends,
        };
    }
    // Часы, переведённые назад, не продлевают работу без связи: запись из будущего
    // (выдана позже, чем «сейчас», больше чем на сутки) требует проверки.
    if c.until <= now || c.at > now + DAY {
        return Status::NeedsCheck { plan: c.plan };
    }
    Status::Active {
        plan: c.plan,
        ends: (c.ends != 0).then_some(c.ends),
        until: c.until,
    }
}

/// Ответ сервера одним словом: удача или причина, по которой ключ не принят.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Reply {
    pub result: String,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub token: Option<String>,
    #[serde(default)]
    pub devices: Option<u32>,
}

/// Отказ сервера словами для окна настроек.
pub fn explain(result: &str, devices: Option<u32>) -> String {
    match result {
        "bad_key" => "Ключ или промокод набран с ошибкой. Ключ выглядит так: TG-XXXXX-XXXXX-XXXXX-XXXXX.".into(),
        "unknown" => "Такого ключа нет. Проверьте, что он скопирован целиком.".into(),
        "revoked" => "Этот ключ отозван. Напишите на hello@typoglot.com.".into(),
        "expired" => "Срок этого ключа закончился.".into(),
        "limit" => match devices {
            Some(n) => format!(
                "Ключ уже работает на {n} компьютерах, больше нельзя. Освободите его на одном из них кнопкой «Освободить этот компьютер»."
            ),
            None => "Ключ уже работает на наибольшем числе компьютеров.".into(),
        },
        "released" => "Ключ освобождён на этом компьютере. Введите его снова, чтобы активировать.".into(),
        "promo_unknown" => "Такого промокода нет или он выключен.".into(),
        "promo_used_up" => "Промокод уже использован наибольшее число раз.".into(),
        "promo_ended" => "Срок действия промокода закончился.".into(),
        "busy" => "Сервер лицензий занят. Попробуйте ещё раз через минуту.".into(),
        "bad_request" => "Сервер лицензий не понял запрос программы.".into(),
        _ => "Сервер лицензий не справился с запросом. Попробуйте позже.".into(),
    }
}

/// Отказ, после которого запись лицензии на этом компьютере больше не действует.
pub fn drops_licence(result: &str) -> bool {
    matches!(result, "unknown" | "revoked" | "expired" | "released")
}

/// То, что уходит в окно настроек.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LicenseView {
    /// В сборку зашит открытый ключ сервера лицензий. Если нет (сборка разработчика и стендов),
    /// раздел «Лицензия» не показывается.
    pub configured: bool,
    #[serde(flatten)]
    pub status: Status,
    pub key: Option<String>,
    /// Идёт запрос к серверу.
    pub busy: bool,
    /// Последний отказ или сбой связи словами.
    pub message: Option<String>,
    pub checked_at: Option<u64>,
    /// Осталось меньше `WARN_DAYS` дней работы без связи.
    pub warn_offline: bool,
}

impl LicenseView {
    pub fn new(
        configured: bool,
        file: &LicenseFile,
        public_key: Option<&[u8; 32]>,
        busy: bool,
        message: Option<String>,
        now: u64,
    ) -> LicenseView {
        let status = match public_key {
            Some(pk) => status(file, pk, now),
            None => Status::None,
        };
        let warn_offline =
            matches!(&status, Status::Active { until, .. } if *until < now + WARN_DAYS * DAY);
        LicenseView {
            configured,
            status,
            key: file.key.clone(),
            busy,
            message,
            checked_at: file.checked_at,
            warn_offline,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    const INSTALL: &str = "0123456789abcdef0123456789abcdef";

    fn keypair() -> (SigningKey, [u8; 32]) {
        let sk = SigningKey::from_bytes(&[7u8; 32]);
        let pk = sk.verifying_key().to_bytes();
        (sk, pk)
    }

    fn token(sk: &SigningKey, install: &str, ends: u64, until: u64, at: u64) -> String {
        let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        let body = b64.encode(format!(
            r#"{{"v":1,"k":"abcd","i":"{install}","plan":"full","ends":{ends},"until":{until},"at":{at}}}"#
        ));
        let sig = b64.encode(sk.sign(body.as_bytes()).to_bytes());
        format!("{body}.{sig}")
    }

    fn file(tok: String) -> LicenseFile {
        LicenseFile {
            install: INSTALL.into(),
            key: Some("TG-AAAAA-BBBBB-CCCCC-DDDDD".into()),
            token: Some(tok),
            checked_at: Some(1000),
        }
    }

    #[test]
    fn действующая_бессрочная_лицензия() {
        let (sk, pk) = keypair();
        let f = file(token(&sk, INSTALL, 0, 5000, 1000));
        assert_eq!(
            status(&f, &pk, 2000),
            Status::Active {
                plan: "full".into(),
                ends: None,
                until: 5000
            }
        );
    }

    #[test]
    fn без_связи_дольше_срока_нужна_проверка() {
        let (sk, pk) = keypair();
        let f = file(token(&sk, INSTALL, 0, 5000, 1000));
        assert_eq!(
            status(&f, &pk, 5000),
            Status::NeedsCheck {
                plan: "full".into()
            }
        );
    }

    #[test]
    fn часы_назад_не_продлевают_работу() {
        let (sk, pk) = keypair();
        let f = file(token(&sk, INSTALL, 0, 10 * DAY, 5 * DAY));
        assert!(matches!(
            status(&f, &pk, 2 * DAY),
            Status::NeedsCheck { .. }
        ));
    }

    #[test]
    fn кончился_срок_лицензии() {
        let (sk, pk) = keypair();
        let f = file(token(&sk, INSTALL, 3000, 9000, 1000));
        assert_eq!(
            status(&f, &pk, 3000),
            Status::Expired {
                plan: "full".into(),
                ends: 3000
            }
        );
        assert!(status(&f, &pk, 2999).is_active());
    }

    #[test]
    fn чужая_подпись_правка_и_другая_установка() {
        let (sk, pk) = keypair();
        let other = SigningKey::from_bytes(&[9u8; 32]);
        assert_eq!(
            status(&file(token(&other, INSTALL, 0, 5000, 1000)), &pk, 2000),
            Status::Invalid
        );

        let good = token(&sk, INSTALL, 3000, 5000, 1000);
        let (body, sig) = good.split_once('.').unwrap();
        let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        let json = String::from_utf8(b64.decode(body).unwrap())
            .unwrap()
            .replace("3000", "0");
        let forged = format!("{}.{sig}", b64.encode(json));
        assert_eq!(status(&file(forged), &pk, 2000), Status::Invalid);

        let elsewhere = token(&sk, "ffffffffffffffffffffffffffffffff", 0, 5000, 1000);
        assert_eq!(
            verify(&elsewhere, &pk, INSTALL),
            Err(TokenError::OtherInstall)
        );
        assert_eq!(status(&file("мусор".into()), &pk, 2000), Status::Invalid);
    }

    /// Запись, которую сделал сервер сайта (`site/api/_license.js`, Node.js) ключом из 32 байтов
    /// со значением 7: программа и сервер понимают подпись и поля одинаково.
    #[test]
    fn запись_сервера_сайта_проверяется() {
        let (_, pk) = keypair();
        assert_eq!(
            public_key_from_hex("ea4a6c63e29c520abef5507b132ec5f9954776aebebe7b92421eea691446d22c"),
            Some(pk)
        );
        let from_node = "eyJ2IjoxLCJrIjoiMDE2OTI3YmU2ZjNjYTkzNSIsImkiOiIwMTIzNDU2Nzg5YWJjZGVmMDEyMzQ1Njc4OWFiY2RlZiIsInBsYW4iOiJwcm9tbyIsImVuZHMiOjAsInVudGlsIjoxODAwMDIyOTc4LCJhdCI6MTc5NzQzMDk3OH0.SSQZv9IjkR535hr6t1hbjHjiSMD9q9SNQdjSUMVG2UDGV3byAyMfqN-XlUdRTcK2xpZrk3DE9pR2kUkegvgCDw";
        let c = verify(from_node, &pk, INSTALL).expect("подпись сервера сайта");
        assert_eq!(
            (c.plan.as_str(), c.ends, c.until - c.at),
            ("promo", 0, 30 * DAY)
        );
    }

    #[test]
    fn без_ключа_нет_лицензии() {
        let (_, pk) = keypair();
        assert_eq!(status(&LicenseFile::default(), &pk, 1), Status::None);
    }

    #[test]
    fn предупреждение_за_неделю_до_конца_работы_без_связи() {
        let (sk, pk) = keypair();
        let f = file(token(&sk, INSTALL, 0, 20 * DAY, DAY));
        assert!(!LicenseView::new(true, &f, Some(&pk), false, None, 12 * DAY).warn_offline);
        assert!(LicenseView::new(true, &f, Some(&pk), false, None, 14 * DAY).warn_offline);
    }

    #[test]
    fn номер_установки_и_открытый_ключ() {
        let id = install_from([0xab; 16]);
        assert!(is_install(&id));
        assert!(!is_install("ABAB"));
        let (_, pk) = keypair();
        let hex: String = pk.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(public_key_from_hex(&hex), Some(pk));
        assert_eq!(public_key_from_hex("zz"), None);
    }

    #[test]
    fn файл_читается_и_пишется() {
        let f = file("a.b".into());
        assert_eq!(LicenseFile::parse(&f.to_json()), f);
        assert_eq!(LicenseFile::parse("не json"), LicenseFile::default());
    }

    #[test]
    fn ответ_сервера_словами() {
        assert!(explain("limit", Some(3)).contains("3 компьютерах"));
        assert!(drops_licence("revoked"));
        assert!(!drops_licence("busy"));
    }
}
