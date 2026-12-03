use chrono::{DateTime, NaiveDateTime, TimeZone, Utc};

pub const DEFAULT_REMINDER_MINUTES: [i32; 4] = [1440, 60, 10, 0];

pub fn is_valid_timezone(tz_str: &str) -> bool {
    tz_str.parse::<chrono_tz::Tz>().is_ok()
}

/// Converts a local time (format "YYYY-MM-DD HH:MM") in a given timezone to UTC.
/// Shared by both the bot (slash commands) and web (dashboard forms) for consistent behavior.
pub fn local_to_utc(tz_str: &str, naive_str: &str) -> Option<DateTime<Utc>> {
    let tz: chrono_tz::Tz = tz_str.parse().ok()?;
    let naive = NaiveDateTime::parse_from_str(naive_str.trim(), "%Y-%m-%d %H:%M").ok()?;
    tz.from_local_datetime(&naive)
        .single()
        .map(|dt| dt.with_timezone(&Utc))
}

/// Parses a comma-separated list of reminder minutes, e.g. "1440,60,10,0".
pub fn parse_reminder_minutes(input: &str) -> Option<Vec<i32>> {
    let mut values = Vec::new();
    for part in input.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        values.push(part.parse::<i32>().ok()?);
    }
    if values.is_empty() {
        None
    } else {
        Some(values)
    }
}
