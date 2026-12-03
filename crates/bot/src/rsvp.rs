use poise::serenity_prelude as serenity;
use serenity::{
    ComponentInteraction, CreateAllowedMentions, CreateInteractionResponse,
    CreateInteractionResponseMessage, Interaction,
};
use uuid::Uuid;

use crate::{embeds, Data, Error};

/// Global poise event handler. The only thing we need here is catching RSVP button
/// clicks (slash commands themselves are already handled automatically by poise).
pub async fn handle_event(
    ctx: &serenity::Context,
    event: &serenity::FullEvent,
    _framework: poise::FrameworkContext<'_, Data, Error>,
    data: &Data,
) -> Result<(), Error> {
    if let serenity::FullEvent::InteractionCreate { interaction } = event {
        if let Interaction::Component(component) = interaction {
            if let Some((event_id, status)) = parse_custom_id(&component.data.custom_id) {
                handle_rsvp_click(ctx, component, data, event_id, &status).await?;
            }
        }
    }
    Ok(())
}

fn parse_custom_id(custom_id: &str) -> Option<(Uuid, String)> {
    let mut parts = custom_id.split(':');
    if parts.next()? != "rsvp" {
        return None;
    }
    let event_id = Uuid::parse_str(parts.next()?).ok()?;
    let status = parts.next()?.to_string();
    Some((event_id, status))
}

async fn handle_rsvp_click(
    ctx: &serenity::Context,
    component: &ComponentInteraction,
    data: &Data,
    event_id: Uuid,
    status: &str,
) -> Result<(), Error> {
    let Some(rsvp_status) = db::models::RsvpStatus::parse(status) else {
        return Ok(());
    };

    let Some(event) = db::queries::get_event(&data.pool, event_id).await? else {
        component
            .create_response(
                ctx,
                CreateInteractionResponse::Message(
                    CreateInteractionResponseMessage::new()
                        .ephemeral(true)
                        .content("Event tidak ditemukan (mungkin sudah dihapus)."),
                ),
            )
            .await?;
        return Ok(());
    };

    db::queries::upsert_rsvp(
        &data.pool,
        event_id,
        component.user.id.get() as i64,
        rsvp_status.as_str(),
    )
    .await?;
    let counts = db::queries::rsvp_counts(&data.pool, event_id).await?;

    let embed = embeds::build_announcement_embed(&event, &counts);
    component
        .create_response(
            ctx,
            CreateInteractionResponse::UpdateMessage(
                CreateInteractionResponseMessage::new()
                    .embed(embed)
                    .components(vec![embeds::build_rsvp_buttons(event_id)])
                    .allowed_mentions(CreateAllowedMentions::new()),
            ),
        )
        .await?;

    Ok(())
}
