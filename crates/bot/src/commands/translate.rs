use poise::serenity_prelude as serenity;

use crate::{translate_ui, Context, Error};

/// Right-click a message -> Apps -> Translate: shows a language picker, then replies with the
/// translation, visible only to whoever ran it. Open to every member, no permission required --
/// it only reads back a message they can already see in this channel and never posts publicly.
#[poise::command(context_menu_command = "Translate", guild_only)]
pub async fn translate(ctx: Context<'_>, message: serenity::Message) -> Result<(), Error> {
    if message.content.trim().is_empty() {
        ctx.send(
            poise::CreateReply::default()
                .content("Pesan ini tidak punya teks untuk diterjemahkan.")
                .ephemeral(true),
        )
        .await?;
        return Ok(());
    }

    ctx.send(
        poise::CreateReply::default()
            .content("Mau diterjemahkan ke bahasa apa?")
            .components(vec![translate_ui::build_language_select(
                message.channel_id,
                message.id,
            )])
            .ephemeral(true),
    )
    .await?;
    Ok(())
}
