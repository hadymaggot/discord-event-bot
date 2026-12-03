use poise::serenity_prelude as serenity;

use crate::{Context, Error};

/// Common IANA timezone names suggested by the `timezone` parameter's autocomplete, so most
/// users can pick one instead of typing the exact IANA name by hand (any other valid IANA
/// name can still be typed manually, since the parameter stays a plain string).
const COMMON_TIMEZONES: &[&str] = &[
    "Asia/Jakarta",
    "Asia/Makassar",
    "Asia/Jayapura",
    "Asia/Singapore",
    "Asia/Kuala_Lumpur",
    "Asia/Bangkok",
    "Asia/Manila",
    "Asia/Tokyo",
    "Asia/Seoul",
    "Asia/Shanghai",
    "Asia/Hong_Kong",
    "Asia/Kolkata",
    "Asia/Dubai",
    "Europe/London",
    "Europe/Paris",
    "Europe/Berlin",
    "Europe/Moscow",
    "America/New_York",
    "America/Chicago",
    "America/Denver",
    "America/Los_Angeles",
    "America/Sao_Paulo",
    "Australia/Sydney",
    "Pacific/Auckland",
    "UTC",
];

async fn autocomplete_timezone(
    _ctx: Context<'_>,
    partial: &str,
) -> impl Iterator<Item = serenity::AutocompleteChoice> {
    let partial_lower = partial.to_lowercase();
    COMMON_TIMEZONES
        .iter()
        .filter(move |tz| tz.to_lowercase().contains(&partial_lower))
        .take(25)
        .map(|tz| serenity::AutocompleteChoice::new(*tz, *tz))
}

// Sets the announcement channel, the role to mention, the timezone, and the default
// reminder tiers for this server. Only admins (Manage Server) can run this.
//
// Note: the doc comment below (`///`) is used by poise/Discord as the slash command's
// description and must stay under 100 characters.
/// Configures event announcement settings for this server.
#[poise::command(
    slash_command,
    guild_only,
    rename = "event-setup",
    required_permissions = "MANAGE_GUILD"
)]
pub async fn event_setup(
    ctx: Context<'_>,
    #[description = "Channel untuk pengumuman & pengingat event"]
    announce_channel: serenity::Channel,
    #[description = "Role yang di-mention saat ada event baru (opsional)"] mention_role: Option<
        serenity::Role,
    >,
    #[description = "Timezone, contoh: Asia/Jakarta"]
    #[autocomplete = "autocomplete_timezone"]
    timezone: Option<String>,
    #[description = "Reminder default dalam menit, pisah koma. Contoh: 1440,60,10,0"]
    reminders: Option<String>,
) -> Result<(), Error> {
    let guild_id = ctx
        .guild_id()
        .ok_or("Command ini hanya bisa dipakai di dalam server")?;

    let timezone = timezone.unwrap_or_else(|| ctx.data().default_timezone.clone());
    if !db::time::is_valid_timezone(&timezone) {
        ctx.say(format!(
            "Timezone `{timezone}` tidak dikenali. Gunakan nama IANA, contoh: Asia/Jakarta."
        ))
        .await?;
        return Ok(());
    }

    let reminder_minutes = match reminders {
        Some(raw) => match db::time::parse_reminder_minutes(&raw) {
            Some(values) => values,
            None => {
                ctx.say("Format reminder tidak valid. Contoh: 1440,60,10,0")
                    .await?;
                return Ok(());
            }
        },
        None => db::time::DEFAULT_REMINDER_MINUTES.to_vec(),
    };

    db::queries::upsert_guild_config(
        &ctx.data().pool,
        guild_id.get() as i64,
        Some(announce_channel.id().get() as i64),
        mention_role.map(|r| r.id.get() as i64),
        &timezone,
        &reminder_minutes,
        &[],
    )
    .await?;

    ctx.say(format!(
        "Pengaturan event server ini disimpan.\nChannel pengumuman: <#{}>\nTimezone: `{timezone}`\nReminder default (menit): {:?}",
        announce_channel.id(),
        reminder_minutes
    ))
    .await?;

    Ok(())
}
