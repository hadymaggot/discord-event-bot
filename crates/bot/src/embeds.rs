use db::models::{Event, RsvpCounts};
use serenity::all::{ButtonStyle, Colour, CreateActionRow, CreateButton, CreateEmbed};
use uuid::Uuid;

pub fn rsvp_custom_id(event_id: Uuid, status: &str) -> String {
    format!("rsvp:{event_id}:{status}")
}

pub fn build_rsvp_buttons(event_id: Uuid) -> CreateActionRow {
    CreateActionRow::Buttons(vec![
        CreateButton::new(rsvp_custom_id(event_id, "yes"))
            .label("Attending")
            .style(ButtonStyle::Success),
        CreateButton::new(rsvp_custom_id(event_id, "maybe"))
            .label("Maybe")
            .style(ButtonStyle::Secondary),
        CreateButton::new(rsvp_custom_id(event_id, "no"))
            .label("Not Attending")
            .style(ButtonStyle::Danger),
    ])
}

fn rsvp_summary(counts: &RsvpCounts, max_participants: Option<i32>) -> String {
    match max_participants {
        Some(max) => format!(
            "Attending: {}/{max}  •  Maybe: {}  •  Not Attending: {}",
            counts.yes, counts.maybe, counts.no
        ),
        None => format!(
            "Attending: {}  •  Maybe: {}  •  Not Attending: {}",
            counts.yes, counts.maybe, counts.no
        ),
    }
}

/// Main announcement embed (sent when the event is created, then edited on every new RSVP).
pub fn build_announcement_embed(event: &Event, counts: &RsvpCounts) -> CreateEmbed {
    let unix = event.start_time_utc.timestamp();
    let mut embed = CreateEmbed::new()
        .title(event.display_title())
        .description(&event.description)
        .field("Start Time", format!("<t:{unix}:F> (<t:{unix}:R>)"), false)
        .field("RSVP", rsvp_summary(counts, event.max_participants), false)
        .colour(Colour::BLURPLE);

    if event.recurrence() != db::models::Recurrence::None {
        embed = embed.footer(serenity::all::CreateEmbedFooter::new(format!(
            "Recurring event: {}",
            event.recurrence
        )));
    }

    embed
}

/// Flag/globe emoji shown next to a translation field, for the language codes offered in the
/// dashboard's "Announcement translation languages" picker.
fn language_flag(code: &str) -> &'static str {
    match code.to_ascii_lowercase().as_str() {
        "ar" => "🇸🇦",
        "az" => "🇦🇿",
        "zh" => "🇨🇳",
        "cs" => "🇨🇿",
        "nl" => "🇳🇱",
        "en" => "🇬🇧",
        "fi" => "🇫🇮",
        "fr" => "🇫🇷",
        "de" => "🇩🇪",
        "el" => "🇬🇷",
        "he" => "🇮🇱",
        "hi" => "🇮🇳",
        "hu" => "🇭🇺",
        "id" => "🇮🇩",
        "ga" => "🇮🇪",
        "it" => "🇮🇹",
        "ja" => "🇯🇵",
        "ko" => "🇰🇷",
        "fa" => "🇮🇷",
        "pl" => "🇵🇱",
        "pt" => "🇵🇹",
        "ru" => "🇷🇺",
        "sk" => "🇸🇰",
        "es" => "🇪🇸",
        "sv" => "🇸🇪",
        "tr" => "🇹🇷",
        "uk" => "🇺🇦",
        "vi" => "🇻🇳",
        _ => "🌐",
    }
}

/// Reminder embed sent by the scheduler, optionally including translations.
pub fn build_reminder_embed(
    title: &str,
    icon: Option<&str>,
    description: &str,
    start_time_unix: i64,
    offset_minutes: i32,
    translations: &[(String, String, String)],
) -> CreateEmbed {
    let (emoji, heading) = if offset_minutes <= 0 {
        ("🚀", "Event starting now!".to_string())
    } else if offset_minutes < 60 {
        ("⏰", format!("Reminder: {offset_minutes} minutes left"))
    } else if offset_minutes < 1440 {
        (
            "⏰",
            format!("Reminder: {} hours left", offset_minutes / 60),
        )
    } else {
        (
            "📅",
            format!("Reminder: {} days left", offset_minutes / 1440),
        )
    };
    let icon_prefix = icon.map(|i| format!("{i} ")).unwrap_or_default();

    let mut embed = CreateEmbed::new()
        .title(format!("{emoji} {heading}"))
        .description(format!("### {icon_prefix}{title}\n{description}"))
        .field(
            "🕒 Start Time",
            format!("<t:{start_time_unix}:F> (<t:{start_time_unix}:R>)"),
            false,
        )
        .colour(Colour::GOLD);

    for (lang_code, translated_title, translated_description) in translations {
        embed = embed.field(
            format!(
                "{} Translation ({})",
                language_flag(lang_code),
                lang_code.to_ascii_uppercase()
            ),
            format!("**{translated_title}**\n{translated_description}"),
            false,
        );
    }

    embed
}
