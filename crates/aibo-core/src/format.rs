//! 時間の書式（00-common「時間の書式」）

use unicode_normalization::UnicodeNormalization;

pub const DURATION_ERROR: &str = "工数は 1h30m、45m、1:30 の形で入力してください";

/// 数字だけの入力をどの単位で読むか
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Hours,
    Minutes,
}

fn digits(s: &str) -> Option<i64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

fn decimal(s: &str) -> Option<f64> {
    let ok = s.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        && s.bytes().filter(|&b| b == b'.').count() <= 1
        && s.bytes().any(|b| b.is_ascii_digit());
    if ok {
        s.parse().ok()
    } else {
        None
    }
}

/// 読めなければ None。戻り値は分。
pub fn parse_duration(input: &str, unit: Unit) -> Option<i64> {
    let v: String = input.nfkc().collect::<String>().to_lowercase();
    let v: String = v.chars().filter(|c| !c.is_whitespace()).collect();
    let v = v.replace("時間", "h").replace('分', "m");

    if let Some((hours, rest)) = v.split_once('h') {
        if hours.starts_with('.') || hours.ends_with('.') {
            return None;
        }
        let minutes = match rest {
            "" => 0,
            _ => digits(rest.strip_suffix('m').unwrap_or(rest))?,
        };
        return Some((decimal(hours)? * 60.0).round() as i64 + minutes);
    }
    if let Some(minutes) = v.strip_suffix('m') {
        return digits(minutes);
    }
    if let Some((h, m)) = v.split_once(':') {
        let minutes = digits(m).filter(|&n| m.len() <= 2 && n < 60)?;
        return Some(digits(h)? * 60 + minutes);
    }
    let n = decimal(&v)?;
    Some(match unit {
        Unit::Hours => (n * 60.0).round() as i64,
        Unit::Minutes => n.round() as i64,
    })
}

/// `1h30m` `2h` `45m` `0h`。負の値は先頭に `-`。
pub fn format_duration(minutes: i64) -> String {
    let sign = if minutes < 0 { "-" } else { "" };
    let (h, m) = (minutes.abs() / 60, minutes.abs() % 60);
    match (h, m) {
        (0, 0) => "0h".to_string(),
        (0, m) => format!("{sign}{m}m"),
        (h, 0) => format!("{sign}{h}h"),
        (h, m) => format!("{sign}{h}h{m}m"),
    }
}
