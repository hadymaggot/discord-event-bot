use std::sync::Arc;
use std::time::Duration;

use serenity::all::{ChannelId, CreateAllowedMentions, CreateMessage, Http};
use sqlx::PgPool;
use translate::Translator;

use crate::embeds;

const POLL_INTERVAL: Duration = Duration::from_secs(30);

/// Background loop running for the lifetime of the process: send due reminders, advance
/// recurring events to their next occurrence, and clean up old events that already passed.
pub async fn run_forever(pool: PgPool, http: Arc<Http>, translator: Arc<dyn Translator>) {
    let mut interval = tokio::time::interval(POLL_INTERVAL);
    loop {
        interval.tick().await;

        if let Err(err) = send_due_reminders(&pool, &http, &translator).await {
            tracing::error!("failed to send reminders: {err:?}");
        }
        if let Err(err) = advance_recurring_events(&pool).await {
            tracing::error!("failed to advance recurring events: {err:?}");
        }
        if let Err(err) = cleanup_one_off_events(&pool).await {
            tracing::error!("failed to clean up old events: {err:?}");
        }
    }
}

async fn send_due_reminders(
    pool: &PgPool,
    http: &Http,
    translator: &Arc<dyn Translator>,
) -> anyhow::Result<()> {
    let due = db::queries::claim_due_reminders(pool, 50).await?;

    for reminder in due {
        let guild_config = db::queries::get_guild_config(pool, reminder.guild_id).await?;
        let translate_languages = guild_config
            .map(|c| c.translate_languages)
            .unwrap_or_default();

        let mut translations = Vec::new();
        for lang in &translate_languages {
            match translate_cached(
                pool,
                translator,
                reminder.event_id,
                lang,
                &reminder.title,
                &reminder.description,
            )
            .await
            {
                Ok((title, description)) => translations.push((lang.clone(), title, description)),
                Err(err) => tracing::warn!("failed to translate to {lang}: {err:?}"),
            }
        }

        let embed = embeds::build_reminder_embed(
            &reminder.title,
            reminder.icon.as_deref(),
            &reminder.description,
            reminder.start_time_utc.timestamp(),
            reminder.offset_minutes,
            &translations,
        );

        let channel = ChannelId::new(reminder.channel_id as u64);
        if let Err(err) = channel
            .send_message(
                http,
                CreateMessage::new()
                    .embed(embed)
                    .allowed_mentions(CreateAllowedMentions::new()),
            )
            .await
        {
            tracing::error!(
                "failed to send reminder for event {} to channel {}: {err:?}",
                reminder.event_id,
                reminder.channel_id
            );
        }
    }

    Ok(())
}

async fn translate_cached(
    pool: &PgPool,
    translator: &Arc<dyn Translator>,
    event_id: uuid::Uuid,
    lang: &str,
    title: &str,
    description: &str,
) -> anyhow::Result<(String, String)> {
    if let Some(cached) = db::queries::get_cached_translation(pool, event_id, lang).await? {
        return Ok((cached.title, cached.description));
    }

    let translated_title = translator.translate(title, lang).await?;
    let translated_description = translator.translate(description, lang).await?;

    db::queries::cache_translation(
        pool,
        event_id,
        lang,
        &translated_title,
        &translated_description,
    )
    .await?;

    Ok((translated_title, translated_description))
}

/// Events whose recurrence start time has passed: create the next occurrence (clone the
/// event + reminder tiers with a new start_time), then mark the old occurrence completed.
/// Events with rows in `event_recurrence_rules` take the minimum next occurrence across all
/// their rules (so e.g. "every Monday 10:00 AND every Thursday 15:00" interleave correctly);
/// events without any rules fall back to the legacy single-column `recurrence` behavior.
async fn advance_recurring_events(pool: &PgPool) -> anyhow::Result<()> {
    let due = db::queries::due_recurring_events(pool).await?;

    for event in due {
        let rules = db::queries::list_recurrence_rules_for_event(pool, event.id).await?;

        let next_start = if rules.is_empty() {
            event.recurrence().next_start(event.start_time_utc)
        } else {
            let tz = db::queries::get_guild_config(pool, event.guild_id)
                .await?
                .map(|c| c.timezone)
                .unwrap_or_else(|| "UTC".to_string());
            rules
                .iter()
                .filter_map(|rule| {
                    db::time::next_rule_occurrence(
                        &rule.frequency,
                        rule.weekday,
                        rule.day_of_month,
                        rule.time_minutes,
                        &tz,
                        event.start_time_utc,
                    )
                })
                .min()
        };

        let Some(next_start) = next_start else {
            continue;
        };

        let reminder_offsets: Vec<i32> = db::queries::list_reminders_for_event(pool, event.id)
            .await?
            .into_iter()
            .map(|r| r.offset_minutes)
            .collect();

        let next_event = db::queries::create_event(
            pool,
            event.guild_id,
            event.channel_id,
            event.creator_id,
            &event.title,
            &event.description,
            next_start,
            &event.recurrence,
            event.max_participants,
            &reminder_offsets,
            event.icon.as_deref(),
        )
        .await?;

        if !rules.is_empty() {
            db::queries::clone_recurrence_rules_for_new_event(pool, event.id, next_event.id)
                .await?;
        }

        tracing::info!(
            "recurring event '{}' advanced: {} -> {}",
            event.title,
            event.id,
            next_event.id
        );

        db::queries::mark_event_completed(pool, event.id).await?;
    }

    Ok(())
}

/// One-off events whose start time passed more than 1 hour ago are marked completed,
/// so they don't keep lingering in /event-list.
async fn cleanup_one_off_events(pool: &PgPool) -> anyhow::Result<()> {
    let due = db::queries::due_one_off_events(pool).await?;
    for event in due {
        db::queries::mark_event_completed(pool, event.id).await?;
    }
    Ok(())
}
