use poise::serenity_prelude as serenity;
use serenity::{
    Colour, ComponentInteractionDataKind, CreateActionRow, CreateEmbed, CreateInteractionResponse,
    CreateInteractionResponseMessage, CreateSelectMenu, CreateSelectMenuKind,
    CreateSelectMenuOption, HttpError, Interaction,
};

/// Discord API error codes (not HTTP status codes) returned when the bot's role lacks
/// permission to view the channel or read its message history.
const DISCORD_ERROR_MISSING_ACCESS: isize = 50001;
const DISCORD_ERROR_MISSING_PERMISSIONS: isize = 50013;

/// Kept under Discord's 4096-character embed description limit, with headroom for the
/// truncation note appended below.
const MAX_TRANSLATION_CHARS: usize = 4000;

use crate::{Data, Error};

/// Target languages offered by the "Translate" message command -- a subset of LibreTranslate's
/// supported languages, kept at or under Discord's 25-option select menu limit.
const LANGUAGE_CHOICES: &[(&str, &str)] = &[
    ("id", "Indonesian"),
    ("en", "English"),
    ("zh", "Chinese"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("es", "Spanish"),
    ("pt", "Portuguese"),
    ("fr", "French"),
    ("de", "German"),
    ("ru", "Russian"),
    ("ar", "Arabic"),
    ("hi", "Hindi"),
    ("vi", "Vietnamese"),
    ("it", "Italian"),
    ("nl", "Dutch"),
    ("pl", "Polish"),
    ("tr", "Turkish"),
    ("uk", "Ukrainian"),
    ("sv", "Swedish"),
    ("fi", "Finnish"),
];

/// Collects the translatable text of a message: its plain `content`, plus -- since many
/// announcement/webhook messages carry all their text inside an embed instead -- the title,
/// description and field name/value of every embed attached to it. Returns `None` when there's
/// nothing to translate at all (e.g. an image-only or embed-only-with-no-text message).
pub fn extract_text(message: &serenity::Message) -> Option<String> {
    let mut parts = Vec::new();
    if !message.content.trim().is_empty() {
        parts.push(message.content.trim().to_string());
    }
    for embed in &message.embeds {
        if let Some(title) = &embed.title {
            if !title.trim().is_empty() {
                parts.push(title.trim().to_string());
            }
        }
        if let Some(description) = &embed.description {
            if !description.trim().is_empty() {
                parts.push(description.trim().to_string());
            }
        }
        for field in &embed.fields {
            if !field.name.trim().is_empty() {
                parts.push(field.name.trim().to_string());
            }
            if !field.value.trim().is_empty() {
                parts.push(field.value.trim().to_string());
            }
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("\n\n"))
    }
}

fn language_name(code: &str) -> &str {
    LANGUAGE_CHOICES
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, name)| *name)
        .unwrap_or(code)
}

/// Builds the "pick a target language" select menu, keyed to one specific message so the
/// follow-up selection (handled in `handle_event` below) knows which message to re-fetch and
/// translate. Fetching by ID via the REST API (rather than reading it off the Gateway) works
/// regardless of the bot's lack of the privileged `MESSAGE_CONTENT` intent.
pub fn build_language_select(
    channel_id: serenity::ChannelId,
    message_id: serenity::MessageId,
) -> CreateActionRow {
    let custom_id = format!("translate_select:{channel_id}:{message_id}");
    let options = LANGUAGE_CHOICES
        .iter()
        .map(|(code, name)| CreateSelectMenuOption::new(*name, *code))
        .collect();
    CreateActionRow::SelectMenu(
        CreateSelectMenu::new(custom_id, CreateSelectMenuKind::String { options })
            .placeholder("Pick a target language..."),
    )
}

fn parse_custom_id(custom_id: &str) -> Option<(serenity::ChannelId, serenity::MessageId)> {
    let mut parts = custom_id.split(':');
    if parts.next()? != "translate_select" {
        return None;
    }
    let channel_id: u64 = parts.next()?.parse().ok()?;
    let message_id: u64 = parts.next()?.parse().ok()?;
    Some((
        serenity::ChannelId::new(channel_id),
        serenity::MessageId::new(message_id),
    ))
}

/// Handles a language pick from the select menu built above. Open to whoever clicks it --
/// translating a message any member can already see in this channel has no permission
/// implications, and the result is ephemeral (visible only to that member) either way.
pub async fn handle_event(
    ctx: &serenity::Context,
    event: &serenity::FullEvent,
    _framework: poise::FrameworkContext<'_, Data, Error>,
    data: &Data,
) -> Result<(), Error> {
    let serenity::FullEvent::InteractionCreate { interaction } = event else {
        return Ok(());
    };
    let Interaction::Component(component) = interaction else {
        return Ok(());
    };
    let Some((channel_id, message_id)) = parse_custom_id(&component.data.custom_id) else {
        return Ok(());
    };
    let ComponentInteractionDataKind::StringSelect { values } = &component.data.kind else {
        return Ok(());
    };
    let Some(lang_code) = values.first().cloned() else {
        return Ok(());
    };

    // The translated text can be far longer than Discord's 2000-character message content
    // limit (a long bot/webhook announcement, for example), so a successful translation goes
    // into an embed description (4096-character limit) instead of plain content; every other
    // outcome here is a short status line and stays plain content.
    enum ReplyBody {
        Text(String),
        Translation { lang_code: String, text: String },
    }

    let body = match channel_id.message(&ctx.http, message_id).await {
        Ok(message) => match extract_text(&message) {
            Some(text) => match data.translator.translate(&text, &lang_code).await {
                Ok(translated) => ReplyBody::Translation {
                    lang_code: lang_code.clone(),
                    text: translated,
                },
                Err(err) => {
                    tracing::warn!("failed to translate message {message_id}: {err:?}");
                    ReplyBody::Text("Failed to translate this message, try again.".to_string())
                }
            },
            None => ReplyBody::Text("This message has no text to translate.".to_string()),
        },
        Err(serenity::Error::Http(HttpError::UnsuccessfulRequest(resp)))
            if resp.error.code == DISCORD_ERROR_MISSING_ACCESS
                || resp.error.code == DISCORD_ERROR_MISSING_PERMISSIONS =>
        {
            tracing::warn!(
                "missing permission to fetch message {message_id} for translation: {:?}",
                resp.error
            );
            ReplyBody::Text(
                "The bot doesn't have permission to read this channel's message history. \
                 Ask a server admin to grant 'View Channel' and 'Read Message History' to the bot's role."
                    .to_string(),
            )
        }
        Err(err) => {
            tracing::warn!("failed to fetch message {message_id} for translation: {err:?}");
            ReplyBody::Text("Original message not found (it may have been deleted).".to_string())
        }
    };

    // An interaction UPDATE_MESSAGE response behaves like editing the message: set content and
    // embeds explicitly on every branch (even to empty) so a leftover embed/text from a
    // previous language pick on this same message never lingers behind the new one.
    let reply = CreateInteractionResponseMessage::new()
        .components(vec![build_language_select(channel_id, message_id)]);
    let reply = match body {
        ReplyBody::Text(text) => reply.content(text).embeds(vec![]),
        ReplyBody::Translation { lang_code, text } => {
            let description = if text.chars().count() > MAX_TRANSLATION_CHARS {
                let mut truncated: String = text.chars().take(MAX_TRANSLATION_CHARS).collect();
                truncated.push_str("\n\n*(truncated -- translation is too long to show in full)*");
                truncated
            } else {
                text
            };
            reply.content("").embeds(vec![CreateEmbed::new()
                .title(format!("Translation ({})", language_name(&lang_code)))
                .description(description)
                .colour(Colour::BLURPLE)])
        }
    };

    component
        .create_response(ctx, CreateInteractionResponse::UpdateMessage(reply))
        .await?;
    Ok(())
}
