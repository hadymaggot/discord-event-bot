use db::models::{Event, RsvpCounts};
use serenity::all::{ButtonStyle, Colour, CreateActionRow, CreateButton, CreateEmbed};
use uuid::Uuid;

pub fn rsvp_custom_id(event_id: Uuid, status: &str) -> String {
    format!("rsvp:{event_id}:{status}")
}

pub fn build_rsvp_buttons(event_id: Uuid) -> CreateActionRow {
    CreateActionRow::Buttons(vec![
        CreateButton::new(rsvp_custom_id(event_id, "yes"))
            .label("Hadir")
            .style(ButtonStyle::Success),
        CreateButton::new(rsvp_custom_id(event_id, "maybe"))
            .label("Mungkin")
            .style(ButtonStyle::Secondary),
        CreateButton::new(rsvp_custom_id(event_id, "no"))
            .label("Tidak Hadir")
            .style(ButtonStyle::Danger),
    ])
}

fn rsvp_summary(counts: &RsvpCounts, max_participants: Option<i32>) -> String {
    match max_participants {
        Some(max) => format!(
            "Hadir: {}/{max}  •  Mungkin: {}  •  Tidak Hadir: {}",
            counts.yes, counts.maybe, counts.no
        ),
        None => format!(
            "Hadir: {}  •  Mungkin: {}  •  Tidak Hadir: {}",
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
        .field("Waktu Mulai", format!("<t:{unix}:F> (<t:{unix}:R>)"), false)
        .field("RSVP", rsvp_summary(counts, event.max_participants), false)
        .colour(Colour::BLURPLE);

    if event.recurrence() != db::models::Recurrence::None {
        embed = embed.footer(serenity::all::CreateEmbedFooter::new(format!(
            "Event berulang: {}",
            event.recurrence
        )));
    }

    embed
}

/// Reminder embed sent by the scheduler, optionally including translations.
pub fn build_reminder_embed(
    title: &str,
    description: &str,
    start_time_unix: i64,
    offset_minutes: i32,
    translations: &[(String, String, String)],
) -> CreateEmbed {
    let heading = if offset_minutes <= 0 {
        "Event dimulai sekarang!".to_string()
    } else if offset_minutes < 60 {
        format!("Pengingat: {offset_minutes} menit lagi")
    } else if offset_minutes < 1440 {
        format!("Pengingat: {} jam lagi", offset_minutes / 60)
    } else {
        format!("Pengingat: {} hari lagi", offset_minutes / 1440)
    };

    let mut embed = CreateEmbed::new()
        .title(format!("{heading}: {title}"))
        .description(description)
        .field(
            "Waktu Mulai",
            format!("<t:{start_time_unix}:F> (<t:{start_time_unix}:R>)"),
            false,
        )
        .colour(Colour::GOLD);

    for (lang_code, translated_title, translated_description) in translations {
        embed = embed.field(
            format!("Terjemahan ({lang_code})"),
            format!("**{translated_title}**\n{translated_description}"),
            false,
        );
    }

    embed
}
