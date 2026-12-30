//! Numbers, times and small texts the way people read them.

use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};

pub const GB: f64 = (1u64 << 30) as f64;

pub fn memory(bytes: u64) -> String {
    let mb = bytes as f64 / (1 << 20) as f64;
    // 999.5 MB and more would read as 1000 MB.
    if mb >= 999.5 {
        format!("{:.1} GB", bytes as f64 / GB)
    } else if mb >= 1.0 {
        format!("{mb:.0} MB")
    } else if bytes == 0 {
        "0 MB".into()
    } else {
        "under 1 MB".into()
    }
}

pub fn percent(value: f32) -> String {
    if value >= 9.95 {
        format!("{value:.0}%")
    } else if value >= 0.05 {
        format!("{value:.1}%")
    } else {
        "0%".into()
    }
}

pub fn count(n: usize, one: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") }
}

/// Local time of a moment in Windows' 100 ns units.
pub fn local(at: i64) -> SYSTEMTIME {
    let file = FILETIME { dwLowDateTime: at as u32, dwHighDateTime: (at >> 32) as u32 };
    let (mut utc, mut here) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        let _ = FileTimeToSystemTime(&file, &mut utc);
        let _ = SystemTimeToTzSpecificLocalTime(None, &utc, &mut here);
    }
    here
}

pub fn clock(at: i64) -> String {
    let t = local(at);
    let half = if t.wHour < 12 { "AM" } else { "PM" };
    format!("{}:{:02} {half}", (t.wHour + 11) % 12 + 1, t.wMinute)
}

/// "at 2:00 AM", "yesterday at 8:43 PM" or "on December 27 at 9:00 AM".
pub fn when(at: i64, now: i64) -> String {
    const DAY: i64 = 24 * 3600 * 10_000_000;
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let same = |a: &SYSTEMTIME, b: &SYSTEMTIME| (a.wYear, a.wMonth, a.wDay) == (b.wYear, b.wMonth, b.wDay);
    let day = local(at);
    if same(&day, &local(now)) {
        format!("at {}", clock(at))
    } else if same(&day, &local(now - DAY)) {
        format!("yesterday at {}", clock(at))
    } else {
        format!("on {} {} at {}", MONTHS[(day.wMonth as usize).clamp(1, 12) - 1], day.wDay, clock(at))
    }
}

/// The text a JSON file gives for `key`, at any depth: enough for the small files read here.
pub fn json_text(json: &str, key: &str) -> Option<String> {
    let after = json.split_once(&format!("\"{key}\""))?.1.trim_start().strip_prefix(':')?.trim_start();
    let mut letters = after.strip_prefix('"')?.chars();
    let mut found = String::new();
    let mut wide = Vec::new();
    loop {
        let c = letters.next()?;
        if c == '\\' {
            let escaped = letters.next()?;
            if escaped == 'u' {
                let code: String = letters.by_ref().take(4).collect();
                wide.push(u16::from_str_radix(&code, 16).ok()?);
                continue;
            }
            found += &String::from_utf16_lossy(&wide);
            wide.clear();
            found.push(match escaped { 'n' | 'r' | 't' => ' ', other => other });
            continue;
        }
        found += &String::from_utf16_lossy(&wide);
        wide.clear();
        if c == '"' {
            return Some(found);
        }
        found.push(c);
    }
}

/// The number a JSON file gives for `key`.
pub fn json_number(json: &str, key: &str) -> Option<i64> {
    let after = json.split_once(&format!("\"{key}\""))?.1.trim_start().strip_prefix(':')?.trim_start();
    after.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_reads_well() {
        for (bytes, text) in [(0, "0 MB"), (1000, "under 1 MB"), (1 << 20, "1 MB"), (820 << 20, "820 MB"), (999 << 20, "999 MB"), (1000 << 20, "1.0 GB"), (1 << 30, "1.0 GB"), (15 << 30, "15.0 GB"), ((4.53 * GB) as u64, "4.5 GB")] {
            assert_eq!(memory(bytes), text);
        }
    }

    #[test]
    fn percent_reads_well() {
        for (value, text) in [(0.0, "0%"), (0.04, "0%"), (0.05, "0.1%"), (4.26, "4.3%"), (9.94, "9.9%"), (9.96, "10%"), (57.4, "57%")] {
            assert_eq!(percent(value), text);
        }
    }

    #[test]
    fn times_are_near_or_dated() {
        let now = crate::sample::now();
        assert!(when(now, now).starts_with("at "));
        let day = 24 * 3600 * 10_000_000;
        assert!(when(now - day, now).starts_with("yesterday at "), "{}", when(now - day, now));
        assert!(when(now - 5 * day, now).starts_with("on "));
        assert!(clock(now).ends_with('M'));
    }

    #[test]
    fn reads_names_from_json() {
        let json = r#"{"pid":1,"name" : "Rohit\u2019s \"big\" chat \ud83d\ude00","status":"busy"}"#;
        assert_eq!(json_text(json, "name").unwrap(), "Rohit\u{2019}s \"big\" chat \u{1F600}");
        assert_eq!(json_text(json, "status").unwrap(), "busy");
        assert_eq!(json_text(json, "pid"), None, "a number is no text");
        assert_eq!(json_text(json, "missing"), None);
        assert_eq!((json_number(json, "pid"), json_number(json, "name"), json_number(json, "missing")), (Some(1), None, None));
        assert_eq!(json_text(r#"{"name":"cut o"#, "name"), None);
    }
}
