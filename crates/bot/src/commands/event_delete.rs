use uuid::Uuid;

use crate::{Context, Error};

/// Cancels an event belonging to this server by ID (see /event-list).
#[poise::command(
    slash_command,
    guild_only,
    rename = "event-delete",
    required_permissions = "MANAGE_GUILD"
)]
pub async fn event_delete(
    ctx: Context<'_>,
    #[description = "Event ID, see /event-list"] event_id: String,
) -> Result<(), Error> {
    let guild_id = ctx
        .guild_id()
        .ok_or("This command can only be used inside a server")?;

    let Ok(event_id) = Uuid::parse_str(event_id.trim()) else {
        ctx.say("Invalid event ID. Copy it exactly from `/event-list`.")
            .await?;
        return Ok(());
    };

    let affected =
        db::queries::cancel_event(&ctx.data().pool, guild_id.get() as i64, event_id).await?;

    if affected == 0 {
        ctx.say("Event not found, or it doesn't belong to this server.")
            .await?;
    } else {
        ctx.say("Event cancelled.").await?;
    }

    Ok(())
}
