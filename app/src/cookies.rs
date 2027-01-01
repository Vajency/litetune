//! Read YouTube cookies from browsers installed on the PC.
//! Only youtube.com cookies are read. Nothing is sent anywhere else.
use cookie_extract::{extract, Browser};

/// Build a `Cookie` header value from browser cookies.
pub fn read_youtube_cookies() -> Result<String, String> {
    let domains = ["youtube.com", ".youtube.com", "music.youtube.com"];
    let mut collected: Vec<cookie_extract::Cookie> = Vec::new();
    for browser in [Browser::Chrome, Browser::Edge, Browser::Brave, Browser::Firefox] {
        if let Ok(cookies) = extract(browser, &domains) {
            collected.extend(cookies);
        }
    }
    if collected.is_empty() {
        return Err(
            "No YouTube cookies found. Open YouTube in Chrome, Edge, Firefox or Brave and try again."
                .to_string(),
        );
    }
    // Keep the first value for each cookie name.
    let mut seen = std::collections::HashSet::new();
    let mut parts = Vec::new();
    for cookie in collected {
        if cookie.value.is_empty() {
            continue;
        }
        if !seen.insert(cookie.name.clone()) {
            continue;
        }
        parts.push(format!("{}={}", cookie.name, cookie.value));
    }
    if parts.is_empty() {
        return Err("The browsers returned empty YouTube cookies.".to_string());
    }
    Ok(parts.join("; "))
}

/// Pure helper used by tests: turn name/value pairs into a Cookie header.
pub fn join_cookie_pairs(pairs: &[(String, String)]) -> String {
    let mut seen = std::collections::HashSet::new();
    let mut parts = Vec::new();
    for (name, value) in pairs {
        if value.is_empty() {
            continue;
        }
        if !seen.insert(name.clone()) {
            continue;
        }
        parts.push(format!("{name}={value}"));
    }
    parts.join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_and_dedups_cookie_pairs() {
        let pairs = vec![
            ("VISITOR_INFO1_LIVE".to_string(), "abc".to_string()),
            ("YSC".to_string(), "def".to_string()),
            ("VISITOR_INFO1_LIVE".to_string(), "dup".to_string()),
            ("EMPTY".to_string(), String::new()),
        ];
        assert_eq!(
            join_cookie_pairs(&pairs),
            "VISITOR_INFO1_LIVE=abc; YSC=def"
        );
    }

    #[test]
    fn empty_pairs_give_empty_header() {
        assert_eq!(join_cookie_pairs(&[]), "");
    }
}
