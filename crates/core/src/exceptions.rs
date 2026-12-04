//! Правила исключений по токену (ADR-014, FR-05, FR-06). Работают по строке, как её видит человек.

use crate::diag::Reason;

/// `Some(причина)` — токен трогать нельзя.
pub fn check(token: &str) -> Option<Reason> {
    check_soft(token).map(|(r, _)| r)
}

/// То же с признаком «мягкого» правила. Мягкое правило уступает уверенному словарному
/// кандидату: `@` и `#` в EN — это кавычка и «№» русской раскладки, а `\` — буква «ґ».
pub fn check_soft(token: &str) -> Option<(Reason, bool)> {
    if token.chars().any(|c| c.is_ascii_digit()) {
        return Some((Reason::HasDigits, false));
    }
    let lower = token.to_lowercase();
    if lower.contains("://") || lower.starts_with("www.") || is_email_like(token) {
        return Some((Reason::UrlOrEmail, false));
    }
    if token.starts_with('@') || token.starts_with('#') {
        return Some((Reason::MentionOrHashtag, true));
    }
    if has_inner(token, |c| c == '/') || token.matches('\\').count() >= 2 || lower.contains(":\\") {
        return Some((Reason::Path, false));
    }
    if token.starts_with('\\') {
        return Some((Reason::Path, true)); // `\alpha`, `\n` — или «ґрунт»
    }
    if looks_like_domain_or_file(&lower) {
        return Some((Reason::UrlOrEmail, false));
    }
    // camelCase проверяет классификатор — по клавишам самого слова, без знаков по краям.
    if has_inner(token, |c| c == '_') {
        return Some((Reason::Identifier, false));
    }
    None
}

/// «file.txt», «example.com», «a.b.c»: точка между буквами и известное окончание либо несколько точек.
/// Одной внутренней точки мало: на ней стоит буква «ю» (`k.,jdm` → «любовь»).
fn looks_like_domain_or_file(lower: &str) -> bool {
    const TAIL: &[&str] = &[
        "com", "org", "net", "io", "ru", "ua", "su", "dev", "app", "me", "tv", "info", "txt", "md",
        "rs", "js", "ts", "py", "json", "toml", "yaml", "yml", "exe", "dll", "pdf", "doc", "docx",
        "xls", "xlsx", "png", "jpg", "html", "css", "cs", "cpp", "h", "c", "go", "sh", "ps1",
        "bat", "zip", "log", "ini", "cfg", "rb", "php", "kt",
    ];
    let t = lower.trim_end_matches('.');
    if t.matches('.').count() >= 2 && has_inner(t, |c| c == '.') {
        return true;
    }
    match t.rsplit_once('.') {
        Some((head, tail)) => {
            !head.is_empty()
                && head.chars().last().is_some_and(|c| c.is_alphanumeric())
                && TAIL.contains(&tail)
        }
        None => false,
    }
}

fn is_email_like(token: &str) -> bool {
    match token.find('@') {
        Some(i) if i > 0 => token[i + 1..].chars().any(|c| c.is_alphabetic()),
        _ => false,
    }
}

/// Есть символ, удовлетворяющий `p`, между двумя буквами/цифрами.
fn has_inner(token: &str, p: impl Fn(char) -> bool) -> bool {
    let cs: Vec<char> = token.chars().collect();
    (1..cs.len().saturating_sub(1))
        .any(|i| p(cs[i]) && cs[i - 1].is_alphanumeric() && cs[i + 1].is_alphanumeric())
}

/// camelCase: строчная буква, сразу за ней заглавная.
pub fn is_camel(token: &str) -> bool {
    let cs: Vec<char> = token.chars().collect();
    cs.windows(2)
        .any(|w| w[0].is_lowercase() && w[1].is_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks() {
        for t in [
            "snake_case",
            "a@b.com",
            "https://x.y",
            "C:\\dir\\f",
            "a/b",
            "file.txt",
            "#tag",
            "@user",
            "abc123",
            "www.site.ru",
        ] {
            assert!(check(t).is_some(), "{t}");
        }
        assert!(is_camel("userId"));
        assert!(!is_camel("GHbdtn"));
    }

    #[test]
    fn passes_plain_words() {
        for t in [
            "ghbdtn",
            "Ghbdtn",
            "GHBDTN",
            "cgfcb,j",
            "hello.",
            "привет",
            "don't",
        ] {
            assert!(check(t).is_none(), "{t}");
        }
    }
}
