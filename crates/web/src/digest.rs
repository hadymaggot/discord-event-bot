//! Builds the weekly event digest: a single Discord message (or a few, if it overflows
//! Discord's 2000-character limit) that lists every event in a guild grouped by day for one
//! calendar week, mirroring how alliance/guild admins in games like this usually hand-write a
//! weekly schedule post.

use std::collections::HashMap;

use chrono::{Datelike, Duration, NaiveDate};
use db::models::{Event, EventRecurrenceRule, Recurrence};
use uuid::Uuid;

use crate::i18n::{t, Lang};

/// Monday of the calendar week containing `today`.
pub fn week_start_monday(today: NaiveDate) -> NaiveDate {
    let offset = today.weekday().num_days_from_monday();
    today - Duration::days(offset as i64)
}

struct DayEntry {
    icon: Option<String>,
    title: String,
    /// Minutes since local midnight, sorted ascending. Always has at least one entry.
    times_minutes: Vec<i32>,
}

fn format_time(minutes: i32) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

fn render_day_entry(e: &DayEntry) -> String {
    let icon_prefix = e
        .icon
        .as_deref()
        .map(|i| format!("{i} "))
        .unwrap_or_default();
    if e.times_minutes.len() <= 1 {
        let time = e.times_minutes.first().copied().unwrap_or(0);
        format!("> {icon_prefix}{} @ {}", e.title, format_time(time))
    } else {
        let times = e
            .times_minutes
            .iter()
            .map(|m| format!("[{}]", format_time(*m)))
            .collect::<Vec<_>>()
            .join(" ; ");
        format!("> {icon_prefix}{}: {times}", e.title)
    }
}

/// Which, if any, of `event`'s occurrences land on `date` (in the guild's timezone), and at
/// what local time(s). Events with rows in `event_recurrence_rules` are matched rule-by-rule
/// (monthly rules match by `day_of_month`, so this is calendar-accurate); events without any
/// rows (one-off, or created before that table existed) fall back to the legacy single-column
/// `recurrence`, which has no day-of-month to match against, so monthly is skipped there.
fn day_entry_for_event(
    date: NaiveDate,
    event: &Event,
    rules: Option<&Vec<EventRecurrenceRule>>,
    tz_str: &str,
) -> Option<DayEntry> {
    let weekday = date.weekday().num_days_from_sunday() as i16;
    let day_of_month = date.day() as i16;

    let times_minutes: Vec<i32> = match rules {
        Some(rules) if !rules.is_empty() => {
            let mut times: Vec<i32> = rules
                .iter()
                .filter(|r| match r.frequency.as_str() {
                    "daily" => true,
                    "weekly" => r.weekday == Some(weekday),
                    "monthly" => r.day_of_month == Some(day_of_month),
                    _ => false,
                })
                .map(|r| r.time_minutes as i32)
                .collect();
            times.sort_unstable();
            times
        }
        _ => {
            let (event_date, event_minutes) =
                db::time::utc_to_local_date_and_minutes(tz_str, event.start_time_utc)?;
            let occurs = match event.recurrence() {
                Recurrence::None => event_date == date,
                Recurrence::Daily => date >= event_date,
                Recurrence::Weekly => date >= event_date && date.weekday() == event_date.weekday(),
                Recurrence::Monthly => false,
            };
            if occurs {
                vec![event_minutes]
            } else {
                Vec::new()
            }
        }
    };

    if times_minutes.is_empty() {
        return None;
    }
    Some(DayEntry {
        icon: event.icon.clone(),
        title: event.title.clone(),
        times_minutes,
    })
}

const MAX_MESSAGE_LEN: usize = 1900;

/// Builds the digest as one or more ready-to-send message bodies (split so each stays under
/// Discord's message length limit), covering the calendar week starting at `week_start`
/// (Monday) through the following Sunday.
pub fn build_weekly_digest(
    lang: Lang,
    events: &[Event],
    rules_by_event: &HashMap<Uuid, Vec<EventRecurrenceRule>>,
    tz_str: &str,
    week_start: NaiveDate,
    mention_role_id: Option<i64>,
) -> Vec<String> {
    let week_end = week_start + Duration::days(6);
    let header = format!(
        "📢 **{} ({} - {})**",
        t(lang, "Event Schedule", "Jadwal Event"),
        week_start.format("%-m/%-d"),
        week_end.format("%-m/%-d"),
    );

    let weekday_names = [
        t(lang, "Monday", "Senin"),
        t(lang, "Tuesday", "Selasa"),
        t(lang, "Wednesday", "Rabu"),
        t(lang, "Thursday", "Kamis"),
        t(lang, "Friday", "Jumat"),
        t(lang, "Saturday", "Sabtu"),
        t(lang, "Sunday", "Minggu"),
    ];
    let no_events_label = t(lang, "No events.", "Tidak ada event.");

    let day_blocks: Vec<String> = (0..7i64)
        .map(|offset| {
            let date = week_start + Duration::days(offset);
            let mut entries: Vec<DayEntry> = events
                .iter()
                .filter_map(|event| {
                    day_entry_for_event(date, event, rules_by_event.get(&event.id), tz_str)
                })
                .collect();
            entries.sort_by(|a, b| a.times_minutes[0].cmp(&b.times_minutes[0]));

            let mut block = format!(
                "### __**```{}, {}```**__\n",
                weekday_names[offset as usize],
                date.format("%-m/%-d"),
            );
            if entries.is_empty() {
                block.push_str(&format!("> {no_events_label}\n"));
            } else {
                for entry in &entries {
                    block.push_str(&render_day_entry(entry));
                    block.push('\n');
                }
            }
            block
        })
        .collect();

    let footer = {
        let reminder = format!(
            "-# 📌 {}: {} {tz_str}. {}",
            t(lang, "Reminder", "Pengingat"),
            t(
                lang,
                "All times above are in",
                "Semua waktu di atas memakai"
            ),
            t(lang, "Schedule may change.", "Jadwal bisa berubah."),
        );
        match mention_role_id {
            Some(role_id) => format!("{reminder}\n<@&{role_id}>"),
            None => reminder,
        }
    };

    let mut messages = Vec::new();
    let mut current = format!("{header}\n\n");
    let mut current_has_content = false;
    for block in &day_blocks {
        if current_has_content && current.len() + block.len() > MAX_MESSAGE_LEN {
            messages.push(current.trim_end().to_string());
            current = String::new();
        }
        current.push_str(block);
        current.push('\n');
        current_has_content = true;
    }
    messages.push(current.trim_end().to_string());

    match messages.last_mut() {
        Some(last) if last.len() + footer.len() + 2 <= MAX_MESSAGE_LEN => {
            last.push_str("\n\n");
            last.push_str(&footer);
        }
        _ => messages.push(footer),
    }

    messages
}
