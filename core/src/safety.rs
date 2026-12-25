//! Decides which addresses from messages may leave the app. Everything in a message, a bot's button or an
//! advertisement was written by somebody else, and the system would start whatever such an address names:
//! a program on this computer, a file on a stranger's server, or a hidden page of another app.

/// The address in the form that may be handed to the system, or nothing when it is not a web or Telegram link.
#[uniffi::export]
pub fn safe_link(url: String) -> Option<String> {
    let url = url.trim();
    if url.chars().any(char::is_control) {
        return None;
    }
    let (scheme, rest) = url.split_once(':')?;
    let scheme = scheme.to_ascii_lowercase();
    if !matches!(scheme.as_str(), "https" | "http" | "tg") {
        return None;
    }
    let rest = rest.strip_prefix("//")?;
    if rest.is_empty() || rest.starts_with(['/', '\\', '?', '#', ':', '@']) {
        return None;
    }
    let mut out = format!("{scheme}://");
    for c in rest.chars() {
        // Quotes and spaces could end the address early on a command line. The others turn the text around
        // or cannot be seen, so the address would read differently from what it is.
        let odd = c.is_whitespace()
            || matches!(c, '"' | '\'' | '<' | '>' | '`' | '\\' | '^' | '{' | '|' | '}')
            || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}');
        if odd {
            out.extend(c.encode_utf8(&mut [0; 4]).bytes().map(|b| format!("%{b:02X}")));
        } else {
            out.push(c);
        }
    }
    Some(out)
}

/// Where the app's own terms ("TERMS") and privacy policy ("PRIVACY") are.
#[uniffi::export]
pub fn paper(name: String) -> String {
    format!("{}/blob/main/{name}.md", env!("CARGO_PKG_REPOSITORY"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn safe(url: &str) -> Option<String> {
        safe_link(url.into())
    }

    #[test]
    fn web_and_telegram_links_pass() {
        for url in ["https://example.org/a?b=c#d", "http://example.org:8080/", "tg://resolve?domain=example", "https://пример.рф/"] {
            assert_eq!(safe(url).as_deref(), Some(url));
        }
        assert_eq!(safe(" HTTPS://Example.org ").as_deref(), Some("https://Example.org"));
    }

    #[test]
    fn nothing_else_does() {
        for url in [
            "", "example.org", "file:///C:/a.exe", "\\\\server\\share\\a.exe", "//server/share/a.exe", "C:\\a.exe",
            "javascript:x", "data:text/html,x", "intent://x#Intent;end", "content://app/x", "search-ms:query=x",
            "smb://server/x", "ftp://server/x", "tel:123", "https:", "https://", "https:///x", "https:\\\\server", "https://\\server", "https://a\n.b",
        ] {
            assert_eq!(safe(url), None, "{url}");
        }
    }

    #[test]
    fn an_address_cannot_break_out_or_lie() {
        assert_eq!(safe("https://a.b/\" --flag").as_deref(), Some("https://a.b/%22%20--flag"));
        assert_eq!(safe("https://a.b/\u{202E}gpj.exe").as_deref(), Some("https://a.b/%E2%80%AEgpj.exe"));
    }
}
