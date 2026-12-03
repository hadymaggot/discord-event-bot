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
    #[description = "ID event, lihat hasil /event-list"] event_id: String,
) -> Result<(), Error> {
    let guild_id = ctx
        .guild_id()
        .ok_or("Command ini hanya bisa dipakai di dalam server")?;

    let Ok(event_id) = Uuid::parse_str(event_id.trim()) else {
        ctx.say("ID event tidak valid. Salin persis dari hasil `/event-list`.")
            .await?;
        return Ok(());
    };

    let affected =
        db::queries::cancel_event(&ctx.data().pool, guild_id.get() as i64, event_id).await?;

    if affected == 0 {
        ctx.say("Event tidak ditemukan, atau bukan milik server ini.")
            .await?;
    } else {
        ctx.say("Event dibatalkan.").await?;
    }

    Ok(())
}
