/// Format milliseconds as `m:ss` or `h:mm:ss`.
pub fn format_time(ms: u64) -> String {
    let total_secs = ms / 1000;
    let hours = total_secs / 3600;
    let mins = (total_secs % 3600) / 60;
    let secs = total_secs % 60;
    if hours > 0 {
        format!("{hours}:{mins:02}:{secs:02}")
    } else {
        format!("{mins}:{secs:02}")
    }
}

/// Lowercase text for case-insensitive search.
pub fn matches_query(haystack: &[&str], query: &str) -> bool {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return true;
    }
    let mut parts_ok = true;
    for word in query.split_whitespace() {
        let mut found = false;
        for h in haystack {
            if h.to_lowercase().contains(word) {
                found = true;
                break;
            }
        }
        if !found {
            parts_ok = false;
            break;
        }
    }
    parts_ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_formatting() {
        assert_eq!(format_time(0), "0:00");
        assert_eq!(format_time(65_000), "1:05");
        assert_eq!(format_time(3_725_000), "1:02:05");
    }

    #[test]
    fn search_matches_all_words() {
        let hay = ["Bohemian Rhapsody", "Queen", "A Night at the Opera"];
        assert!(matches_query(&hay, ""));
        assert!(matches_query(&hay, "queen opera"));
        assert!(matches_query(&hay, "RHA"));
        assert!(!matches_query(&hay, "queen jazz"));
    }
}
