use poise::serenity_prelude as serenity;
use serenity::all::{ChannelId, CreateAllowedMentions, CreateMessage};

use crate::{embeds, Context, Error};

/// Recurrence choice shown as a dropdown in Discord, instead of a free-typed string --
/// removes the most common typo source in `/event-add`.
#[derive(Debug, poise::ChoiceParameter)]
pub enum RecurrenceChoice {
    #[name = "Tidak berulang"]
    None,
    #[name = "Harian"]
    Daily,
    #[name = "Mingguan"]
    Weekly,
    #[name = "Bulanan"]
    Monthly,
}

impl RecurrenceChoice {
    fn as_db_str(&self) -> &'static str {
        match self {
            RecurrenceChoice::None => "none",
            RecurrenceChoice::Daily => "daily",
            RecurrenceChoice::Weekly => "weekly",
            RecurrenceChoice::Monthly => "monthly",
        }
    }
}

/// This server's configured timezone, or the bot's default if `/event-setup` hasn't run yet.
/// Shared by the command body and the `start_time` autocomplete so both agree on the same zone.
async fn resolve_timezone(ctx: Context<'_>) -> String {
    let Some(guild_id) = ctx.guild_id() else {
        return ctx.data().default_timezone.clone();
    };
    match db::queries::get_guild_config(&ctx.data().pool, guild_id.get() as i64).await {
        Ok(Some(config)) => config.timezone,
        _ => ctx.data().default_timezone.clone(),
    }
}

/// Suggests a few ready-made "YYYY-MM-DD HH:MM" slots (today/tomorrow/day after, in this
/// server's timezone) so most users never have to type the exact format by hand. Poise builds
/// the actual `CreateAutocompleteResponse` itself from whatever iterator this returns -- it
/// does not accept the response builder directly.
async fn autocomplete_start_time(
    ctx: Context<'_>,
    _partial: &str,
) -> impl Iterator<Item = serenity::AutocompleteChoice> {
    let timezone = resolve_timezone(ctx).await;
    let suggestions = db::time::suggest_start_times(&timezone, chrono::Utc::now());

    suggestions
        .into_iter()
        .map(|(label, value)| serenity::AutocompleteChoice::new(label, value))
}

// Creates a new event: sends an announcement embed with RSVP buttons to the server's
// announcement channel (set via /event-setup), or to the channel this command was run
// in if none is configured yet.
//
// Note: the doc comment below (`///`) is used by poise/Discord as the slash command's
// description and must stay under 100 characters.
/// Creates a new event and posts the RSVP announcement.
#[poise::command(slash_command, guild_only, rename = "event-add")]
pub async fn event_add(
    ctx: Context<'_>,
    #[description = "Judul event"] title: String,
    #[description = "Deskripsi event"] description: String,
    #[description = "Waktu mulai, format: YYYY-MM-DD HH:MM (sesuai timezone server)"]
    #[autocomplete = "autocomplete_start_time"]
    start_time: String,
    #[description = "Berulang (default: Tidak berulang)"] recurrence: Option<RecurrenceChoice>,
    #[description = "Maksimal peserta (opsional)"] max_participants: Option<i64>,
    #[description = "Emoji/ikon event (opsional), contoh: ⭐"] icon: Option<String>,
) -> Result<(), Error> {
    let guild_id = ctx
        .guild_id()
        .ok_or("Command ini hanya bisa dipakai di dalam server")?;
    let guild_id_i64 = guild_id.get() as i64;

    if title.trim().is_empty() || title.chars().count() > 256 {
        ctx.say("Judul wajib diisi, maksimal 256 karakter.").await?;
        return Ok(());
    }
    if description.chars().count() > 2000 {
        ctx.say("Deskripsi terlalu panjang (maksimal 2000 karakter).")
            .await?;
        return Ok(());
    }

    let recurrence = recurrence
        .as_ref()
        .map(RecurrenceChoice::as_db_str)
        .unwrap_or("none")
        .to_string();

    let guild_config = db::queries::get_guild_config(&ctx.data().pool, guild_id_i64).await?;
    let timezone_str = guild_config
        .as_ref()
        .map(|c| c.timezone.clone())
        .unwrap_or_else(|| ctx.data().default_timezone.clone());

    let Some(start_time_utc) = db::time::local_to_utc(&timezone_str, &start_time) else {
        ctx.say(
            "Waktu tidak valid. Gunakan format `YYYY-MM-DD HH:MM`, contoh: 2026-12-05 20:00 \
             (sesuai timezone server dari /event-setup).",
        )
        .await?;
        return Ok(());
    };

    let reminder_offsets: Vec<i32> = guild_config
        .as_ref()
        .map(|c| c.default_reminder_minutes.clone())
        .unwrap_or_else(|| db::time::DEFAULT_REMINDER_MINUTES.to_vec());

    let announce_channel_id = guild_config
        .as_ref()
        .and_then(|c| c.announce_channel_id)
        .unwrap_or_else(|| ctx.channel_id().get() as i64);

    let event = db::queries::create_event(
        &ctx.data().pool,
        guild_id_i64,
        announce_channel_id,
        ctx.author().id.get() as i64,
        &title,
        &description,
        start_time_utc,
        &recurrence,
        max_participants.map(|v| v as i32),
        &reminder_offsets,
        icon.as_deref(),
    )
    .await?;

    let counts = db::models::RsvpCounts::default();
    let embed = embeds::build_announcement_embed(&event, &counts);
    let buttons = embeds::build_rsvp_buttons(event.id);

    let channel = ChannelId::new(announce_channel_id as u64);
    // `allowed_mentions` is explicitly empty: the title/description come from user input,
    // so don't let Discord parse @everyone/@here/role mentions out of them.
    let message = channel
        .send_message(
            ctx.serenity_context(),
            CreateMessage::new()
                .embed(embed)
                .components(vec![buttons])
                .allowed_mentions(CreateAllowedMentions::new()),
        )
        .await?;

    db::queries::set_announcement_message_id(&ctx.data().pool, event.id, message.id.get() as i64)
        .await?;

    ctx.say(format!(
        "Event **{title}** dibuat dan diumumkan di <#{announce_channel_id}>."
    ))
    .await?;

    Ok(())
}
