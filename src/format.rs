use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn format_xmr(pico: u128) -> String {
    let whole = pico / 1_000_000_000_000;
    let frac = pico % 1_000_000_000_000;
    if frac == 0 {
        return format!("{whole}");
    }
    let frac_str = format!("{frac:012}");
    let trimmed = frac_str.trim_end_matches('0');
    format!("{whole}.{trimmed}")
}

pub fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    let b = bytes as f64;
    if b >= KIB * KIB * KIB {
        format!("{:.2} GiB", b / (KIB * KIB * KIB))
    } else if b >= KIB * KIB {
        format!("{:.2} MiB", b / (KIB * KIB))
    } else if b >= KIB {
        format!("{:.2} KiB", b / KIB)
    } else {
        format!("{bytes} B")
    }
}

pub fn format_duration(seconds: u64) -> String {
    if seconds < 60 {
        format!("{seconds}s")
    } else if seconds < 3600 {
        let m = seconds / 60;
        let s = seconds % 60;
        if s == 0 {
            format!("{m}m")
        } else {
            format!("{m}m {s}s")
        }
    } else if seconds < 86400 {
        let h = seconds / 3600;
        let m = (seconds % 3600) / 60;
        if m == 0 {
            format!("{h}h")
        } else {
            format!("{h}h {m}m")
        }
    } else {
        let d = seconds / 86400;
        let h = (seconds % 86400) / 3600;
        if h == 0 {
            format!("{d}d")
        } else {
            format!("{d}d {h}h")
        }
    }
}

pub fn format_age(ts: u64, now: u64) -> String {
    if ts == 0 {
        return "—".into();
    }
    if now <= ts {
        "just now".into()
    } else {
        format!("{} ago", format_duration(now - ts))
    }
}

/// Convert a unix timestamp to `YYYY-MM-DD HH:MM:SS UTC`.
pub fn format_utc(ts: u64) -> String {
    let days = (ts / 86400) as i64;
    let secs_of_day = ts % 86400;
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    let hh = secs_of_day / 3600;
    let mm = (secs_of_day % 3600) / 60;
    let ss = secs_of_day % 60;
    format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}:{ss:02} UTC")
}

pub fn parse_utc(input: &str) -> Option<u64> {
    let s = input.strip_suffix('Z').unwrap_or(input);
    if !s.is_ascii() || !matches!(s.len(), 10 | 16 | 19) {
        return None;
    }
    let mut normalized = s.replace('T', " ");
    match s.len() {
        10 => normalized.push_str(" 00:00:00"),
        16 => normalized.push_str(":00"),
        _ => {}
    }
    let year = normalized[..4].parse::<u64>().ok()?;
    let month = normalized[5..7].parse::<u64>().ok()?;
    let day = normalized[8..10].parse::<u64>().ok()?;
    if !(1970..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let y = year - u64::from(month < 3);
    let m = (month + 9) % 12;
    let days = 365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + day - 1 - 719468;
    let seconds = days * 86400
        + normalized[11..13].parse::<u64>().ok()? * 3600
        + normalized[14..16].parse::<u64>().ok()? * 60
        + normalized[17..].parse::<u64>().ok()?;
    (format_utc(seconds) == format!("{normalized} UTC")).then_some(seconds)
}

pub fn commas(n: u128) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    let len = s.len();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub fn parse_hex_u128(s: &str) -> Option<u128> {
    let t = s.trim();
    if let Some(hexpart) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        u128::from_str_radix(hexpart, 16).ok()
    } else {
        t.parse::<u128>().ok()
    }
}

pub fn difficulty_value(wide: &str, base: u64) -> u128 {
    if !wide.is_empty()
        && let Some(v) = parse_hex_u128(wide)
        && v > 0
    {
        return v;
    }
    base as u128
}

pub fn format_hashrate(hps: u128) -> String {
    let v = hps as f64;
    if v >= 1e12 {
        format!("{:.2} TH/s", v / 1e12)
    } else if v >= 1e9 {
        format!("{:.2} GH/s", v / 1e9)
    } else if v >= 1e6 {
        format!("{:.2} MH/s", v / 1e6)
    } else if v >= 1e3 {
        format!("{:.2} kH/s", v / 1e3)
    } else {
        format!("{v:.0} H/s")
    }
}

pub fn short_hash(s: &str) -> String {
    if s.len() > 18 && s.is_ascii() {
        format!("{}…{}", &s[..10], &s[s.len() - 6..])
    } else {
        s.to_string()
    }
}

pub fn clean_hex(input: &str) -> Result<String, String> {
    let mut s: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    if let Some(stripped) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        s = stripped.to_string();
    }
    if s.is_empty() {
        return Err("empty hex input".into());
    }
    if !s.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("input contains non-hexadecimal characters".into());
    }
    if !s.len().is_multiple_of(2) {
        return Err("hex input has an odd number of characters".into());
    }
    Ok(s.to_ascii_lowercase())
}

pub fn valid_hash(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())
}

pub fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_xmr_and_dates() {
        assert_eq!(parse_utc("1970-01-01"), Some(0));
        assert_eq!(parse_utc("2026-12-14T17:56:12Z"), Some(1_797_270_972));
        assert!(parse_utc("2023-02-29").is_none());
        assert!(parse_utc("2024-02-29").is_some());
        assert!(parse_utc("2024-02-29T24:00").is_none());
        assert_eq!(format_xmr(0), "0");
        assert_eq!(format_xmr(34_980_000_000_000), "34.98");
        assert_eq!(format_xmr(1), "0.000000000001");
        assert_eq!(format_utc(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(format_utc(1_797_270_972), "2026-12-14 17:56:12 UTC");
    }

    #[test]
    fn cleans_hex() {
        assert_eq!(clean_hex("  0xAB cd \n").unwrap(), "abcd");
        assert!(clean_hex("xyz").is_err());
        assert!(clean_hex("abc").is_err());
        assert!(valid_hash(&"a".repeat(64)));
        assert!(!valid_hash(&"a".repeat(63)));
    }
}
