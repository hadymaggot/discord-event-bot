use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

use crate::models::{
    DashboardAdmin, DueReminder, Event, EventRecurrenceRule, EventReminder, EventTranslation,
    GuildCollaborator, GuildConfig, RsvpCounts, WebauthnCredentialRow,
};

// ---------- guild_configs ----------

pub async fn get_guild_config(pool: &PgPool, guild_id: i64) -> sqlx::Result<Option<GuildConfig>> {
    sqlx::query_as::<_, GuildConfig>("SELECT * FROM guild_configs WHERE guild_id = $1")
        .bind(guild_id)
        .fetch_optional(pool)
        .await
}

pub async fn upsert_guild_config(
    pool: &PgPool,
    guild_id: i64,
    announce_channel_id: Option<i64>,
    mention_role_id: Option<i64>,
    timezone: &str,
    default_reminder_minutes: &[i32],
    translate_languages: &[String],
) -> sqlx::Result<GuildConfig> {
    sqlx::query_as::<_, GuildConfig>(
        r#"
        INSERT INTO guild_configs (guild_id, announce_channel_id, mention_role_id, timezone, default_reminder_minutes, translate_languages)
        VALUES ($1, $2, $3, $4, $5, $6)
        ON CONFLICT (guild_id) DO UPDATE SET
            announce_channel_id = EXCLUDED.announce_channel_id,
            mention_role_id = EXCLUDED.mention_role_id,
            timezone = EXCLUDED.timezone,
            default_reminder_minutes = EXCLUDED.default_reminder_minutes,
            translate_languages = EXCLUDED.translate_languages
        RETURNING *
        "#,
    )
    .bind(guild_id)
    .bind(announce_channel_id)
    .bind(mention_role_id)
    .bind(timezone)
    .bind(default_reminder_minutes)
    .bind(translate_languages)
    .fetch_one(pool)
    .await
}

// ---------- events ----------

#[allow(clippy::too_many_arguments)]
pub async fn create_event(
    pool: &PgPool,
    guild_id: i64,
    channel_id: i64,
    creator_id: i64,
    title: &str,
    description: &str,
    start_time_utc: DateTime<Utc>,
    recurrence: &str,
    max_participants: Option<i32>,
    reminder_offsets: &[i32],
    icon: Option<&str>,
) -> sqlx::Result<Event> {
    let mut tx = pool.begin().await?;

    let event = sqlx::query_as::<_, Event>(
        r#"
        INSERT INTO events (guild_id, channel_id, creator_id, title, description, start_time_utc, recurrence, max_participants, icon)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
        RETURNING *
        "#,
    )
    .bind(guild_id)
    .bind(channel_id)
    .bind(creator_id)
    .bind(title)
    .bind(description)
    .bind(start_time_utc)
    .bind(recurrence)
    .bind(max_participants)
    .bind(icon)
    .fetch_one(&mut *tx)
    .await?;

    for offset in reminder_offsets {
        sqlx::query("INSERT INTO event_reminders (event_id, offset_minutes) VALUES ($1, $2)")
            .bind(event.id)
            .bind(offset)
            .execute(&mut *tx)
            .await?;
    }

    tx.commit().await?;
    Ok(event)
}

pub async fn set_announcement_message_id(
    pool: &PgPool,
    event_id: Uuid,
    message_id: i64,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE events SET announcement_message_id = $1 WHERE id = $2")
        .bind(message_id)
        .bind(event_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn list_events_for_guild(pool: &PgPool, guild_id: i64) -> sqlx::Result<Vec<Event>> {
    sqlx::query_as::<_, Event>(
        "SELECT * FROM events WHERE guild_id = $1 AND status = 'scheduled' ORDER BY start_time_utc ASC",
    )
    .bind(guild_id)
    .fetch_all(pool)
    .await
}

pub async fn get_event(pool: &PgPool, event_id: Uuid) -> sqlx::Result<Option<Event>> {
    sqlx::query_as::<_, Event>("SELECT * FROM events WHERE id = $1")
        .bind(event_id)
        .fetch_optional(pool)
        .await
}

/// Cancels an event belonging to a specific guild. Returns the number of affected rows
/// so the caller can distinguish "not found" from "success".
pub async fn cancel_event(pool: &PgPool, guild_id: i64, event_id: Uuid) -> sqlx::Result<u64> {
    let result = sqlx::query(
        "UPDATE events SET status = 'cancelled' WHERE id = $1 AND guild_id = $2 AND status = 'scheduled'",
    )
    .bind(event_id)
    .bind(guild_id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

pub async fn mark_event_completed(pool: &PgPool, event_id: Uuid) -> sqlx::Result<()> {
    sqlx::query("UPDATE events SET status = 'completed' WHERE id = $1")
        .bind(event_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Recurring events whose start time has passed and are still scheduled -- used by the
/// scheduler to generate the next occurrence. Matches events using either the legacy
/// single-column `recurrence` or the newer `event_recurrence_rules` table.
pub async fn due_recurring_events(pool: &PgPool) -> sqlx::Result<Vec<Event>> {
    sqlx::query_as::<_, Event>(
        r#"
        SELECT * FROM events
        WHERE status = 'scheduled'
          AND start_time_utc <= now()
          AND (
            recurrence <> 'none'
            OR EXISTS (SELECT 1 FROM event_recurrence_rules r WHERE r.event_id = events.id)
          )
        "#,
    )
    .fetch_all(pool)
    .await
}

/// Non-recurring events whose start time passed more than an hour ago -- marked completed
/// so they stop showing up in /event-list.
pub async fn due_one_off_events(pool: &PgPool) -> sqlx::Result<Vec<Event>> {
    sqlx::query_as::<_, Event>(
        "SELECT * FROM events WHERE status = 'scheduled' AND recurrence = 'none' AND start_time_utc <= now() - interval '1 hour'",
    )
    .fetch_all(pool)
    .await
}

// ---------- event_reminders ----------

pub async fn clone_reminders_for_new_event(
    pool: &PgPool,
    source_event_id: Uuid,
    new_event_id: Uuid,
) -> sqlx::Result<()> {
    sqlx::query(
        r#"
        INSERT INTO event_reminders (event_id, offset_minutes)
        SELECT $2, offset_minutes FROM event_reminders WHERE event_id = $1
        "#,
    )
    .bind(source_event_id)
    .bind(new_event_id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn list_reminders_for_event(
    pool: &PgPool,
    event_id: Uuid,
) -> sqlx::Result<Vec<EventReminder>> {
    sqlx::query_as::<_, EventReminder>(
        "SELECT * FROM event_reminders WHERE event_id = $1 ORDER BY offset_minutes DESC",
    )
    .bind(event_id)
    .fetch_all(pool)
    .await
}

/// Claims due, unsent reminders, locking the rows (SKIP LOCKED) so this is safe to call
/// from multiple worker instances at once without sending duplicate notifications.
pub async fn claim_due_reminders(pool: &PgPool, limit: i64) -> sqlx::Result<Vec<DueReminder>> {
    let mut tx = pool.begin().await?;

    let due = sqlx::query_as::<_, DueReminder>(
        r#"
        SELECT
            er.id AS reminder_id,
            er.offset_minutes,
            e.id AS event_id,
            e.guild_id,
            e.channel_id,
            e.title,
            e.description,
            e.start_time_utc,
            e.icon
        FROM event_reminders er
        JOIN events e ON e.id = er.event_id
        WHERE er.sent_at IS NULL
          AND e.status = 'scheduled'
          AND e.start_time_utc - (er.offset_minutes * interval '1 minute') <= now()
        ORDER BY e.start_time_utc ASC
        LIMIT $1
        FOR UPDATE OF er SKIP LOCKED
        "#,
    )
    .bind(limit)
    .fetch_all(&mut *tx)
    .await?;

    for reminder in &due {
        sqlx::query("UPDATE event_reminders SET sent_at = now() WHERE id = $1")
            .bind(reminder.reminder_id)
            .execute(&mut *tx)
            .await?;
    }

    tx.commit().await?;
    Ok(due)
}

// ---------- event_recurrence_rules ----------

/// Replaces an event's recurrence rules with the given set, inside one transaction.
/// Passing an empty slice simply clears all rules for the event.
pub async fn replace_recurrence_rules(
    pool: &PgPool,
    event_id: Uuid,
    rules: &[(String, Option<i16>, Option<i16>, i16)],
) -> sqlx::Result<()> {
    let mut tx = pool.begin().await?;

    sqlx::query("DELETE FROM event_recurrence_rules WHERE event_id = $1")
        .bind(event_id)
        .execute(&mut *tx)
        .await?;

    for (frequency, weekday, day_of_month, time_minutes) in rules {
        sqlx::query(
            "INSERT INTO event_recurrence_rules (event_id, frequency, weekday, day_of_month, time_minutes) VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(event_id)
        .bind(frequency)
        .bind(weekday)
        .bind(day_of_month)
        .bind(time_minutes)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(())
}

/// All recurrence rules for every scheduled event in a guild, in one query -- used by the
/// weekly digest instead of one query per event.
pub async fn list_recurrence_rules_for_guild(
    pool: &PgPool,
    guild_id: i64,
) -> sqlx::Result<Vec<EventRecurrenceRule>> {
    sqlx::query_as::<_, EventRecurrenceRule>(
        r#"
        SELECT r.* FROM event_recurrence_rules r
        JOIN events e ON e.id = r.event_id
        WHERE e.guild_id = $1 AND e.status = 'scheduled'
        "#,
    )
    .bind(guild_id)
    .fetch_all(pool)
    .await
}

pub async fn list_recurrence_rules_for_event(
    pool: &PgPool,
    event_id: Uuid,
) -> sqlx::Result<Vec<EventRecurrenceRule>> {
    sqlx::query_as::<_, EventRecurrenceRule>(
        "SELECT * FROM event_recurrence_rules WHERE event_id = $1 ORDER BY created_at ASC",
    )
    .bind(event_id)
    .fetch_all(pool)
    .await
}

pub async fn clone_recurrence_rules_for_new_event(
    pool: &PgPool,
    source_event_id: Uuid,
    new_event_id: Uuid,
) -> sqlx::Result<()> {
    sqlx::query(
        r#"
        INSERT INTO event_recurrence_rules (event_id, frequency, weekday, day_of_month, time_minutes)
        SELECT $2, frequency, weekday, day_of_month, time_minutes FROM event_recurrence_rules WHERE event_id = $1
        "#,
    )
    .bind(source_event_id)
    .bind(new_event_id)
    .execute(pool)
    .await?;
    Ok(())
}

// ---------- event_rsvps ----------

pub async fn upsert_rsvp(
    pool: &PgPool,
    event_id: Uuid,
    user_id: i64,
    status: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        r#"
        INSERT INTO event_rsvps (event_id, user_id, status)
        VALUES ($1, $2, $3)
        ON CONFLICT (event_id, user_id) DO UPDATE SET status = EXCLUDED.status, responded_at = now()
        "#,
    )
    .bind(event_id)
    .bind(user_id)
    .bind(status)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn rsvp_counts(pool: &PgPool, event_id: Uuid) -> sqlx::Result<RsvpCounts> {
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT status, COUNT(*) FROM event_rsvps WHERE event_id = $1 GROUP BY status",
    )
    .bind(event_id)
    .fetch_all(pool)
    .await?;

    let mut counts = RsvpCounts::default();
    for (status, count) in rows {
        match status.as_str() {
            "yes" => counts.yes = count,
            "maybe" => counts.maybe = count,
            "no" => counts.no = count,
            _ => {}
        }
    }
    Ok(counts)
}

// ---------- event_translations ----------

// ---------- dashboard_admins ----------

pub async fn get_dashboard_admin(
    pool: &PgPool,
    discord_user_id: i64,
) -> sqlx::Result<Option<DashboardAdmin>> {
    sqlx::query_as::<_, DashboardAdmin>("SELECT * FROM dashboard_admins WHERE discord_user_id = $1")
        .bind(discord_user_id)
        .fetch_optional(pool)
        .await
}

/// Creates the admin row on first Discord login if it doesn't exist yet, refreshing the
/// username and refresh token either way. Never downgrades an already-approved/owner row.
pub async fn upsert_dashboard_admin_login(
    pool: &PgPool,
    discord_user_id: i64,
    username: &str,
    is_owner: bool,
    discord_refresh_token: &str,
) -> sqlx::Result<DashboardAdmin> {
    sqlx::query_as::<_, DashboardAdmin>(
        r#"
        INSERT INTO dashboard_admins (discord_user_id, username, is_owner, approved, discord_refresh_token, approved_at)
        VALUES ($1, $2, $3, $3, $4, CASE WHEN $3 THEN now() ELSE NULL END)
        ON CONFLICT (discord_user_id) DO UPDATE SET
            username = EXCLUDED.username,
            discord_refresh_token = EXCLUDED.discord_refresh_token
        RETURNING *
        "#,
    )
    .bind(discord_user_id)
    .bind(username)
    .bind(is_owner)
    .bind(discord_refresh_token)
    .fetch_one(pool)
    .await
}

pub async fn set_discord_refresh_token(
    pool: &PgPool,
    discord_user_id: i64,
    discord_refresh_token: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE dashboard_admins SET discord_refresh_token = $1 WHERE discord_user_id = $2",
    )
    .bind(discord_refresh_token)
    .bind(discord_user_id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn list_dashboard_admins(pool: &PgPool) -> sqlx::Result<Vec<DashboardAdmin>> {
    sqlx::query_as::<_, DashboardAdmin>("SELECT * FROM dashboard_admins ORDER BY created_at ASC")
        .fetch_all(pool)
        .await
}

pub async fn approve_dashboard_admin(pool: &PgPool, discord_user_id: i64) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE dashboard_admins SET approved = true, approved_at = now() WHERE discord_user_id = $1",
    )
    .bind(discord_user_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// Revokes an admin's approval. Also enforced by the caller, but kept here as a second
/// line of defense since this is a destructive action.
pub async fn revoke_dashboard_admin(pool: &PgPool, discord_user_id: i64) -> sqlx::Result<()> {
    sqlx::query("UPDATE dashboard_admins SET approved = false WHERE discord_user_id = $1 AND is_owner = false")
        .bind(discord_user_id)
        .execute(pool)
        .await?;
    Ok(())
}

// ---------- webauthn_credentials ----------

pub async fn insert_webauthn_credential(
    pool: &PgPool,
    credential_id: &[u8],
    discord_user_id: i64,
    passkey_data: &serde_json::Value,
    label: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        r#"
        INSERT INTO webauthn_credentials (credential_id, discord_user_id, passkey_data, label)
        VALUES ($1, $2, $3, $4)
        "#,
    )
    .bind(credential_id)
    .bind(discord_user_id)
    .bind(passkey_data)
    .bind(label)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn get_webauthn_credential(
    pool: &PgPool,
    credential_id: &[u8],
) -> sqlx::Result<Option<WebauthnCredentialRow>> {
    sqlx::query_as::<_, WebauthnCredentialRow>(
        "SELECT * FROM webauthn_credentials WHERE credential_id = $1",
    )
    .bind(credential_id)
    .fetch_optional(pool)
    .await
}

pub async fn list_webauthn_credentials_for_user(
    pool: &PgPool,
    discord_user_id: i64,
) -> sqlx::Result<Vec<WebauthnCredentialRow>> {
    sqlx::query_as::<_, WebauthnCredentialRow>(
        "SELECT * FROM webauthn_credentials WHERE discord_user_id = $1 ORDER BY created_at ASC",
    )
    .bind(discord_user_id)
    .fetch_all(pool)
    .await
}

pub async fn update_webauthn_credential_counter(
    pool: &PgPool,
    credential_id: &[u8],
    passkey_data: &serde_json::Value,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE webauthn_credentials SET passkey_data = $1, last_used_at = now() WHERE credential_id = $2",
    )
    .bind(passkey_data)
    .bind(credential_id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn delete_webauthn_credential(
    pool: &PgPool,
    discord_user_id: i64,
    credential_id: &[u8],
) -> sqlx::Result<u64> {
    let result = sqlx::query(
        "DELETE FROM webauthn_credentials WHERE discord_user_id = $1 AND credential_id = $2",
    )
    .bind(discord_user_id)
    .bind(credential_id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

// ---------- guild_collaborators ----------

pub async fn add_guild_collaborator(
    pool: &PgPool,
    guild_id: i64,
    discord_user_id: i64,
    added_by_discord_user_id: i64,
) -> sqlx::Result<()> {
    sqlx::query(
        r#"
        INSERT INTO guild_collaborators (guild_id, discord_user_id, added_by_discord_user_id)
        VALUES ($1, $2, $3)
        ON CONFLICT (guild_id, discord_user_id) DO NOTHING
        "#,
    )
    .bind(guild_id)
    .bind(discord_user_id)
    .bind(added_by_discord_user_id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn remove_guild_collaborator(
    pool: &PgPool,
    guild_id: i64,
    discord_user_id: i64,
) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM guild_collaborators WHERE guild_id = $1 AND discord_user_id = $2")
        .bind(guild_id)
        .bind(discord_user_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn list_collaborators_for_guild(
    pool: &PgPool,
    guild_id: i64,
) -> sqlx::Result<Vec<GuildCollaborator>> {
    sqlx::query_as::<_, GuildCollaborator>(
        "SELECT * FROM guild_collaborators WHERE guild_id = $1 ORDER BY created_at ASC",
    )
    .bind(guild_id)
    .fetch_all(pool)
    .await
}

/// Every guild id a user was added to as a collaborator (not based on their own Discord
/// permissions) -- used to extend their "servers you manage" list on the home page.
pub async fn list_collaborator_guild_ids_for_user(
    pool: &PgPool,
    discord_user_id: i64,
) -> sqlx::Result<Vec<i64>> {
    let rows: Vec<(i64,)> =
        sqlx::query_as("SELECT guild_id FROM guild_collaborators WHERE discord_user_id = $1")
            .bind(discord_user_id)
            .fetch_all(pool)
            .await?;
    Ok(rows.into_iter().map(|(id,)| id).collect())
}

pub async fn is_guild_collaborator(
    pool: &PgPool,
    guild_id: i64,
    discord_user_id: i64,
) -> sqlx::Result<bool> {
    let row: Option<(i32,)> = sqlx::query_as(
        "SELECT 1 FROM guild_collaborators WHERE guild_id = $1 AND discord_user_id = $2",
    )
    .bind(guild_id)
    .bind(discord_user_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.is_some())
}

pub async fn get_cached_translation(
    pool: &PgPool,
    event_id: Uuid,
    lang_code: &str,
) -> sqlx::Result<Option<EventTranslation>> {
    sqlx::query_as::<_, EventTranslation>(
        "SELECT * FROM event_translations WHERE event_id = $1 AND lang_code = $2",
    )
    .bind(event_id)
    .bind(lang_code)
    .fetch_optional(pool)
    .await
}

pub async fn cache_translation(
    pool: &PgPool,
    event_id: Uuid,
    lang_code: &str,
    title: &str,
    description: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        r#"
        INSERT INTO event_translations (event_id, lang_code, title, description)
        VALUES ($1, $2, $3, $4)
        ON CONFLICT (event_id, lang_code) DO UPDATE SET title = EXCLUDED.title, description = EXCLUDED.description
        "#,
    )
    .bind(event_id)
    .bind(lang_code)
    .bind(title)
    .bind(description)
    .execute(pool)
    .await?;
    Ok(())
}
