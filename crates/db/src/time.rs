use chrono::{DateTime, Datelike, NaiveDate, NaiveDateTime, TimeZone, Timelike, Utc};

pub const DEFAULT_REMINDER_MINUTES: [i32; 4] = [1440, 60, 10, 0];

pub fn is_valid_timezone(tz_str: &str) -> bool {
    tz_str.parse::<chrono_tz::Tz>().is_ok()
}

/// Converts a local time (format "YYYY-MM-DD HH:MM", or "YYYY-MM-DDTHH:MM" as produced by
/// an HTML `datetime-local` input) in a given timezone to UTC. Shared by both the bot (slash
/// commands) and web (dashboard forms) for consistent behavior.
pub fn local_to_utc(tz_str: &str, naive_str: &str) -> Option<DateTime<Utc>> {
    let tz: chrono_tz::Tz = tz_str.parse().ok()?;
    let normalized = naive_str.trim().replacen('T', " ", 1);
    let naive = NaiveDateTime::parse_from_str(&normalized, "%Y-%m-%d %H:%M").ok()?;
    tz.from_local_datetime(&naive)
        .single()
        .map(|dt| dt.with_timezone(&Utc))
}

/// Computes the earliest occurrence of a recurrence rule strictly after `after_utc`.
/// `weekday` is 0 = Sunday .. 6 = Saturday (only used when `frequency` is "weekly").
/// `time_minutes` is minutes since local midnight (0..=1439). Monthly uses the same
/// non-calendar-aware "+30 days" approximation as `Recurrence::Monthly::next_start`.
pub fn next_rule_occurrence(
    frequency: &str,
    weekday: Option<i16>,
    time_minutes: i16,
    tz_str: &str,
    after_utc: DateTime<Utc>,
) -> Option<DateTime<Utc>> {
    let tz: chrono_tz::Tz = tz_str.parse().ok()?;
    let after_local = after_utc.with_timezone(&tz);
    let hour = (time_minutes / 60) as u32;
    let minute = (time_minutes % 60) as u32;
    let target_time = chrono::NaiveTime::from_hms_opt(hour, minute, 0)?;

    let to_utc = |date: chrono::NaiveDate| -> Option<DateTime<Utc>> {
        let naive = date.and_time(target_time);
        tz.from_local_datetime(&naive)
            .single()
            .map(|dt| dt.with_timezone(&Utc))
    };

    match frequency {
        "daily" => {
            for offset in 0..3 {
                let date = after_local.date_naive() + chrono::Duration::days(offset);
                if let Some(candidate) = to_utc(date) {
                    if candidate > after_utc {
                        return Some(candidate);
                    }
                }
            }
            None
        }
        "weekly" => {
            let target_weekday = weekday?;
            for offset in 0..9 {
                let date = after_local.date_naive() + chrono::Duration::days(offset);
                if date.weekday().num_days_from_sunday() as i16 != target_weekday {
                    continue;
                }
                if let Some(candidate) = to_utc(date) {
                    if candidate > after_utc {
                        return Some(candidate);
                    }
                }
            }
            None
        }
        "monthly" => {
            let date = after_local.date_naive() + chrono::Duration::days(30);
            to_utc(date)
        }
        _ => None,
    }
}

/// Converts a UTC instant to its local date and minutes-since-local-midnight in `tz_str`.
/// Used by the weekly digest to figure out which local day/time an event's `start_time_utc`
/// falls on.
pub fn utc_to_local_date_and_minutes(tz_str: &str, utc: DateTime<Utc>) -> Option<(NaiveDate, i32)> {
    let tz: chrono_tz::Tz = tz_str.parse().ok()?;
    let local = utc.with_timezone(&tz);
    let minutes = local.time().hour() as i32 * 60 + local.time().minute() as i32;
    Some((local.date_naive(), minutes))
}

/// Today's date in `tz_str`, used as the anchor for computing the weekly digest's window.
pub fn today_in_tz(tz_str: &str) -> Option<NaiveDate> {
    let tz: chrono_tz::Tz = tz_str.parse().ok()?;
    Some(Utc::now().with_timezone(&tz).date_naive())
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
