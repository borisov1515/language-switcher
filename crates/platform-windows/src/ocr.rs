//! Распознавание текста с экрана (функция 2, запасной путь; ADR-011): снимок области экрана в
//! память и встроенный распознаватель Windows (`Windows.Media.Ocr`). Вызывается из потока
//! чтения контекста (`context.rs`), когда программа текст не отдаёт.
//!
//! Конфиденциальность: снимок и распознанные строки живут только в памяти на время одного
//! вызова. На диск и в журналы не попадает ничего (NFR-06).

use crate::nearby::{pick_recognizer, Recognizer, Rect};
use std::sync::Mutex;
use windows::core::HSTRING;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, GetDC,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
    SRCCOPY,
};

/// Наибольшая сторона снимка, если система своего предела не сообщила.
const MAX_SIDE: i32 = 2600;

/// Последний созданный распознаватель и языки пользователя, для которых он выбран. Создание
/// занимает заметное время, а распознаватель годится для любого потока. Замок держится только
/// на время копирования ссылки: зависшее распознавание его не занимает.
static ENGINE: Mutex<Option<(Vec<String>, OcrEngine)>> = Mutex::new(None);

/// Метки языков, для которых в системе установлен распознаватель («en-US», «ru»).
pub fn recognizers() -> Vec<String> {
    let mut tags = Vec::new();
    let Ok(list) = OcrEngine::AvailableRecognizerLanguages() else {
        return tags;
    };
    for i in 0..list.Size().unwrap_or(0) {
        if let Ok(tag) = list.GetAt(i).and_then(|lang| lang.LanguageTag()) {
            tags.push(tag.to_string_lossy());
        }
    }
    tags
}

/// Каким распознавателем читался бы экран для этих языков пользователя; `None` — подходящего
/// в системе нет, и шаг распознавания пропускается (для окна диагностики, ADR-011).
pub fn choice(langs: &[String]) -> Option<Recognizer> {
    pick_recognizer(langs, &recognizers())
}

/// Распознаватель для языков пользователя; `None` — подходящего нет.
pub fn engine(langs: &[String]) -> Option<OcrEngine> {
    if let Ok(cache) = ENGINE.lock() {
        if let Some((for_langs, engine)) = cache.as_ref() {
            if for_langs == langs {
                return Some(engine.clone());
            }
        }
    }
    let engine = match choice(langs)? {
        Recognizer::Tag(tag) => Language::CreateLanguage(&HSTRING::from(tag.as_str()))
            .and_then(|lang| OcrEngine::TryCreateFromLanguage(&lang))
            .ok()?,
        Recognizer::Profile => OcrEngine::TryCreateFromUserProfileLanguages().ok()?,
    };
    if let Ok(mut cache) = ENGINE.lock() {
        *cache = Some((langs.to_vec(), engine.clone()));
    }
    Some(engine)
}

/// Распознать текст в области экрана. Строки идут сверху вниз; `None` — снять или распознать
/// не удалось.
pub fn read(engine: &OcrEngine, region: Rect) -> Option<Vec<String>> {
    let max = OcrEngine::MaxImageDimension()
        .ok()
        .and_then(|m| i32::try_from(m).ok())
        .filter(|m| *m > 0)
        .unwrap_or(MAX_SIDE);
    // Слишком большая область обрезается: по высоте остаётся низ (он ближе к полю ввода).
    let region = Rect {
        left: region.left,
        top: region.top.max(region.bottom.saturating_sub(max)),
        right: region.right.min(region.left.saturating_add(max)),
        bottom: region.bottom,
    };
    if region.is_empty() {
        return None;
    }
    let pixels = capture(&region)?;
    let lines = recognize(engine, &pixels, region.width(), region.height()).ok();
    drop(pixels);
    lines
}

/// Снимок области экрана: точки BGRA, строки сверху вниз. Только в память.
fn capture(region: &Rect) -> Option<Vec<u8>> {
    let (w, h) = (region.width(), region.height());
    let len = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return None;
        }
        let mem = CreateCompatibleDC(Some(screen));
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let Ok(bitmap) = CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0)
        else {
            let _ = DeleteDC(mem);
            ReleaseDC(None, screen);
            return None;
        };
        let old = SelectObject(mem, HGDIOBJ(bitmap.0));
        let copied = BitBlt(
            mem,
            0,
            0,
            w,
            h,
            Some(screen),
            region.left,
            region.top,
            SRCCOPY,
        );
        let _ = GdiFlush();
        let mut pixels = Vec::new();
        if copied.is_ok() && !bits.is_null() {
            pixels.extend_from_slice(std::slice::from_raw_parts(bits as *const u8, len));
        }
        SelectObject(mem, old);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        if pixels.is_empty() {
            return None;
        }
        // Снимок экрана прозрачности не несёт: четвёртый байт заполняется, иначе картинка
        // считалась бы полностью прозрачной.
        for alpha in pixels.iter_mut().skip(3).step_by(4) {
            *alpha = 255;
        }
        Some(pixels)
    }
}

fn recognize(
    engine: &OcrEngine,
    pixels: &[u8],
    width: i32,
    height: i32,
) -> windows::core::Result<Vec<String>> {
    let writer = DataWriter::new()?;
    writer.WriteBytes(pixels)?;
    let buffer = writer.DetachBuffer()?;
    let bitmap = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        width,
        height,
        BitmapAlphaMode::Premultiplied,
    )?;
    // Ожидание идёт в рабочем потоке чтения контекста: если распознавание зависнет, поток
    // будет брошен вместе с ним (`ContextReader`).
    let result = engine.RecognizeAsync(&bitmap)?.join();
    let _ = bitmap.Close();
    let _ = writer.Close();
    let found = result?.Lines()?;
    let mut lines = Vec::new();
    for i in 0..found.Size()? {
        lines.push(found.GetAt(i)?.Text()?.to_string_lossy());
    }
    Ok(lines)
}
