use crate::{Context, Error};

/// Lists active events (not yet passed/cancelled) belonging to this server.
#[poise::command(slash_command, guild_only, rename = "event-list")]
pub async fn event_list(ctx: Context<'_>) -> Result<(), Error> {
    let guild_id = ctx
        .guild_id()
        .ok_or("This command can only be used inside a server")?;

    let events =
        db::queries::list_events_for_guild(&ctx.data().pool, guild_id.get() as i64).await?;

    if events.is_empty() {
        ctx.say("No events scheduled in this server yet. Use `/event-add` to create one.")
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
        "**Scheduled events:**\n{}\n\nUse `/event-delete` with the ID above to cancel an event.",
        lines.join("\n")
    ))
    .await?;

    Ok(())
}
