use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, Utc};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conversion {
    pub id: &'static str,
    pub title: String,
    pub detail: String,
    /// Text placed on the clipboard. Empty when there is nothing to copy.
    pub text: String,
}

/// Every conversion that applies to `input`, including hashes.
pub fn conversions(input: &str) -> Vec<Conversion> {
    let trimmed = input.trim();
    if input.is_empty() {
        return Vec::new();
    }

    let mut out = Vec::new();
    if let Some(json) = parse_json(trimmed) {
        out.push(Conversion {
            id: "json-pretty",
            title: "Format JSON".into(),
            detail: preview(&json.pretty),
            text: json.pretty,
        });
        out.push(Conversion {
            id: "json-mini",
            title: "Minify JSON".into(),
            detail: preview(&json.mini),
            text: json.mini,
        });
    } else if looks_like_json(trimmed) {
        out.push(Conversion {
            id: "json-error",
            title: "JSON".into(),
            detail: json_error(trimmed),
            text: String::new(),
        });
    }

    if let Some(jwt) = decode_jwt(trimmed) {
        out.push(jwt);
    }

    if let Some(stamp) = decode_unix(trimmed) {
        out.extend(stamp);
    } else if let Some(parsed) = parse_local_datetime(trimmed) {
        out.extend(parsed);
    }

    if let Some(regex) = test_regex(trimmed) {
        out.push(regex);
    }

    out.extend(hashes(input));
    out
}

/// Panel contents. An empty field explains what can be pasted.
pub fn panel_results(input: &str) -> Vec<Conversion> {
    let results = conversions(input);
    if results.is_empty() {
        vec![Conversion {
            id: "hint",
            title: "Paste or type a value".into(),
            detail: "JSON, a JWT, a unix timestamp, a local date, or a regex. Hashes are always shown once there is text.".into(),
            text: String::new(),
        }]
    } else {
        results
    }
}

struct JsonText {
    pretty: String,
    mini: String,
}

fn looks_like_json(text: &str) -> bool {
    let start = text.trim_start();
    start.starts_with('{') || start.starts_with('[')
}

fn parse_json(text: &str) -> Option<JsonText> {
    if !looks_like_json(text) {
        return None;
    }
    let value: Value = serde_json::from_str(text).ok()?;
    Some(JsonText {
        pretty: serde_json::to_string_pretty(&value).ok()?,
        mini: serde_json::to_string(&value).ok()?,
    })
}

fn json_error(text: &str) -> String {
    match serde_json::from_str::<Value>(text) {
        Err(err) => format!("Not valid JSON: {err}"),
        Ok(_) => "Not valid JSON".into(),
    }
}

fn decode_jwt(text: &str) -> Option<Conversion> {
    let mut parts = text.split('.');
    let header = parts.next()?;
    let payload = parts.next()?;
    let signature = parts.next()?;
    if parts.next().is_some() || header.is_empty() || payload.is_empty() || signature.is_empty() {
        return None;
    }
    let header_json = decode_segment(header)?;
    let header_value: Value = serde_json::from_str(&header_json).ok()?;
    header_value.get("alg")?;
    let payload_json = decode_segment(payload).unwrap_or_else(|| payload.to_string());
    let payload_pretty = serde_json::from_str::<Value>(&payload_json)
        .ok()
        .and_then(|value| serde_json::to_string_pretty(&value).ok())
        .unwrap_or(payload_json);
    let header_pretty = serde_json::to_string_pretty(&header_value).unwrap_or(header_json);
    let text = format!(
        "header\n{header_pretty}\n\npayload\n{payload_pretty}\n\nsignature (not verified)\n{signature}"
    );
    Some(Conversion {
        id: "jwt",
        title: "Decode JWT".into(),
        detail: preview(&payload_pretty),
        text,
    })
}

fn decode_segment(segment: &str) -> Option<String> {
    let bytes = URL_SAFE_NO_PAD.decode(segment).ok()?;
    String::from_utf8(bytes).ok()
}

fn decode_unix(text: &str) -> Option<Vec<Conversion>> {
    if !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let (seconds, nanos) = match text.len() {
        10 => {
            let seconds: i64 = text.parse().ok()?;
            if !(946_684_800..=4_102_444_800).contains(&seconds) {
                return None;
            }
            (seconds, 0)
        }
        13 => {
            let millis: i64 = text.parse().ok()?;
            let seconds = millis.div_euclid(1000);
            let nanos = (millis.rem_euclid(1000) as u32) * 1_000_000;
            if !(946_684_800..=4_102_444_800).contains(&seconds) {
                return None;
            }
            (seconds, nanos)
        }
        _ => return None,
    };
    let utc = DateTime::<Utc>::from_timestamp(seconds, nanos)?;
    Some(time_results(utc))
}

fn parse_local_datetime(text: &str) -> Option<Vec<Conversion>> {
    if text.len() > 40 || text.chars().any(|ch| ch.is_control()) {
        return None;
    }
    if let Ok(utc) = DateTime::parse_from_rfc3339(text) {
        return Some(time_results(utc.with_timezone(&Utc)));
    }
    let naive = NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S")
        .or_else(|_| NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S"))
        .or_else(|_| {
            NaiveDate::parse_from_str(text, "%Y-%m-%d")
                .map(|date| date.and_hms_opt(0, 0, 0).expect("midnight"))
        })
        .ok()?;
    let local = naive.and_local_timezone(Local).single()?;
    Some(time_results(local.with_timezone(&Utc)))
}

fn time_results(utc: DateTime<Utc>) -> Vec<Conversion> {
    let local = utc.with_timezone(&Local);
    let seconds = utc.timestamp().to_string();
    let millis = utc.timestamp_millis().to_string();
    let local_text = local.format("%Y-%m-%d %H:%M:%S %Z").to_string();
    let utc_text = utc.format("%Y-%m-%d %H:%M:%S UTC").to_string();
    vec![
        Conversion {
            id: "time-local",
            title: "Local time".into(),
            detail: local_text.clone(),
            text: local_text,
        },
        Conversion {
            id: "time-utc",
            title: "UTC time".into(),
            detail: utc_text.clone(),
            text: utc_text,
        },
        Conversion {
            id: "unix-seconds",
            title: "Unix seconds".into(),
            detail: seconds.clone(),
            text: seconds,
        },
        Conversion {
            id: "unix-millis",
            title: "Unix milliseconds".into(),
            detail: millis.clone(),
            text: millis,
        },
    ]
}

fn test_regex(input: &str) -> Option<Conversion> {
    let (pattern, subject) = split_regex(input)?;
    let (expr, case_insensitive, multi, dot_all) = parse_pattern(&pattern)?;
    let mut builder = regex::RegexBuilder::new(&expr);
    builder
        .case_insensitive(case_insensitive)
        .multi_line(multi)
        .dot_matches_new_line(dot_all);
    let re = match builder.build() {
        Ok(re) => re,
        Err(err) => {
            return Some(Conversion {
                id: "regex",
                title: "Regex".into(),
                detail: format!("Invalid pattern: {err}"),
                text: String::new(),
            });
        }
    };
    let matches: Vec<String> = re
        .captures_iter(&subject)
        .map(|captures| {
            let full = captures
                .get(0)
                .map(|item| item.as_str())
                .unwrap_or("")
                .to_string();
            let groups: Vec<String> = captures
                .iter()
                .skip(1)
                .flatten()
                .map(|item| item.as_str().to_string())
                .collect();
            if groups.is_empty() {
                full
            } else {
                format!("{full}  ({})", groups.join(", "))
            }
        })
        .collect();
    let count = matches.len();
    let detail = if count == 0 {
        "No matches".to_string()
    } else {
        format!(
            "{count} match{}: {}",
            if count == 1 { "" } else { "es" },
            matches
                .iter()
                .take(8)
                .cloned()
                .collect::<Vec<_>>()
                .join(" · ")
        )
    };
    let text = if matches.is_empty() {
        String::new()
    } else {
        matches.join("\n")
    };
    Some(Conversion {
        id: "regex",
        title: "Regex test".into(),
        detail: preview(&detail),
        text,
    })
}

fn split_regex(input: &str) -> Option<(String, String)> {
    let trimmed = input.trim();
    if let Some((pattern, subject)) = trimmed.split_once(":::") {
        let pattern = pattern.trim();
        if !pattern.is_empty() && !subject.trim().is_empty() {
            return Some((pattern.to_string(), subject.trim().to_string()));
        }
    }
    if let Some((pattern, subject)) = trimmed.split_once("\n\n") {
        let pattern = pattern.trim();
        if !pattern.is_empty() && !subject.trim().is_empty() {
            return Some((
                pattern.to_string(),
                subject.trim_start_matches('\n').to_string(),
            ));
        }
    }
    None
}

fn parse_pattern(pattern: &str) -> Option<(String, bool, bool, bool)> {
    let trimmed = pattern.trim();
    if let Some(rest) = trimmed.strip_prefix('/') {
        if let Some(index) = rest.rfind('/') {
            let expr = rest[..index].to_string();
            let flags = &rest[index + 1..];
            if expr.is_empty() || !flags.chars().all(|ch| matches!(ch, 'i' | 'm' | 's')) {
                return None;
            }
            return Some((
                expr,
                flags.contains('i'),
                flags.contains('m'),
                flags.contains('s'),
            ));
        }
    }
    Some((trimmed.to_string(), false, false, false))
}

fn hashes(text: &str) -> Vec<Conversion> {
    let md5 = {
        use md5::{Digest, Md5};
        hex::encode(Md5::digest(text.as_bytes()))
    };
    let sha256 = {
        use sha2::{Digest, Sha256};
        hex::encode(Sha256::digest(text.as_bytes()))
    };
    vec![
        Conversion {
            id: "md5",
            title: "MD5".into(),
            detail: md5.clone(),
            text: md5,
        },
        Conversion {
            id: "sha256",
            title: "SHA-256".into(),
            detail: sha256.clone(),
            text: sha256,
        },
    ]
}

pub fn preview(text: &str) -> String {
    let one_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    const LIMIT: usize = 96;
    if one_line.chars().count() <= LIMIT {
        one_line
    } else {
        let truncated: String = one_line.chars().take(LIMIT).collect();
        format!("{truncated}…")
    }
}

/// How long ago `at_ms` was, for clipboard subtitles.
pub fn ago(at_ms: i64, now_ms: i64) -> String {
    let elapsed = Duration::from_millis(now_ms.saturating_sub(at_ms).max(0) as u64);
    let seconds = elapsed.as_secs();
    if seconds < 5 {
        "just now".into()
    } else if seconds < 60 {
        format!("{seconds}s ago")
    } else if seconds < 3600 {
        format!("{}m ago", seconds / 60)
    } else if seconds < 86_400 {
        format!("{}h ago", seconds / 3600)
    } else {
        format!("{}d ago", seconds / 86_400)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn by_id<'a>(items: &'a [Conversion], id: &str) -> &'a Conversion {
        items.iter().find(|item| item.id == id).expect(id)
    }

    #[test]
    fn formats_and_minifies_json() {
        let items = conversions(r#"{"b":1,"a":2}"#);
        let pretty = by_id(&items, "json-pretty");
        assert!(pretty.text.contains('\n'));
        assert!(pretty.text.contains("\"a\""));
        let mini = by_id(&items, "json-mini");
        assert!(!mini.text.contains('\n'));
        assert!(mini.text.contains("\"b\":1"));
    }

    #[test]
    fn reports_broken_json() {
        let items = conversions("{not json");
        assert_eq!(by_id(&items, "json-error").text, "");
    }

    #[test]
    fn decodes_a_jwt_without_verifying() {
        let header = URL_SAFE_NO_PAD.encode(r#"{"alg":"none","typ":"JWT"}"#);
        let payload = URL_SAFE_NO_PAD.encode(r#"{"sub":"ada"}"#);
        let token = format!("{header}.{payload}.sig");
        let items = conversions(&token);
        let jwt = by_id(&items, "jwt");
        assert!(jwt.text.contains("\"sub\": \"ada\""));
        assert!(jwt.text.contains("not verified"));
    }

    #[test]
    fn converts_unix_seconds() {
        let items = conversions("1700000000");
        let utc = by_id(&items, "time-utc");
        assert!(utc.text.contains("2023-11-14"));
        assert_eq!(by_id(&items, "unix-seconds").text, "1700000000");
    }

    #[test]
    fn converts_a_calendar_date() {
        let items = conversions("2023-11-14 22:13:20");
        assert!(items.iter().any(|item| item.id == "unix-seconds"));
        assert!(items.iter().any(|item| item.id == "time-local"));
    }

    #[test]
    fn tests_a_regex() {
        let items = conversions("/a(\\d+)/i\n\nxx A9 yy");
        let regex = by_id(&items, "regex");
        assert!(regex.detail.contains("A9"));
        assert!(regex.text.contains("A9"));
    }

    #[test]
    fn hashes_known_inputs() {
        let items = conversions("abc");
        assert_eq!(
            by_id(&items, "md5").text,
            "900150983cd24fb0d6963f7d28e17f72"
        );
        assert!(by_id(&items, "sha256").text.starts_with("ba7816bf8f01cfea"));
    }

    #[test]
    fn hashes_include_whitespace() {
        let items = conversions("abc\n");
        assert_eq!(
            by_id(&items, "md5").text,
            "0bee89b07a248e27c83fc3d5951213c1"
        );
        assert_eq!(
            by_id(&items, "sha256").text,
            "edeaaff3f1774ad2888673770c6d64097e391bc362d7d6fb34982ddf0efd18cb"
        );
        let whitespace = conversions(" ");
        assert_eq!(
            by_id(&whitespace, "md5").text,
            "7215ee9c7d9dc229d2921a40e899ec5f"
        );
        assert_eq!(whitespace.len(), 2);
    }

    #[test]
    fn regex_copies_all_matches() {
        let items = conversions("\\d+:::1 2 3 4 5 6 7 8 9 10");
        let regex = by_id(&items, "regex");
        assert!(regex.detail.starts_with("10 matches:"));
        assert_eq!(regex.text, "1\n2\n3\n4\n5\n6\n7\n8\n9\n10");
    }

    #[test]
    fn empty_panel_explains_itself() {
        assert_eq!(panel_results("")[0].id, "hint");
    }
}
