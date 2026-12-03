use crate::{Context, Error};

/// Lists active events (not yet passed/cancelled) belonging to this server.
#[poise::command(slash_command, guild_only, rename = "event-list")]
pub async fn event_list(ctx: Context<'_>) -> Result<(), Error> {
    let guild_id = ctx
        .guild_id()
        .ok_or("Command ini hanya bisa dipakai di dalam server")?;

    let events =
        db::queries::list_events_for_guild(&ctx.data().pool, guild_id.get() as i64).await?;

    if events.is_empty() {
        ctx.say("Belum ada event terjadwal di server ini. Pakai `/event-add` untuk membuat satu.")
            .await?;
        return Ok(());
    }

    let mut lines = Vec::new();
    for event in events {
        let unix = event.start_time_utc.timestamp();
        lines.push(format!(
            "`{}` — **{}** — <t:{unix}:F> ({})",
            event.id, event.title, event.recurrence
        ));
    }

    ctx.say(format!(
        "**Event terjadwal:**\n{}\n\nGunakan `/event-delete` dengan ID di atas untuk membatalkan event.",
        lines.join("\n")
    ))
    .await?;

    Ok(())
}
