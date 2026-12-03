use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Recurrence {
    None,
    Daily,
    Weekly,
    Monthly,
}

impl Recurrence {
    pub fn as_str(&self) -> &'static str {
        match self {
            Recurrence::None => "none",
            Recurrence::Daily => "daily",
            Recurrence::Weekly => "weekly",
            Recurrence::Monthly => "monthly",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "none" => Some(Recurrence::None),
            "daily" => Some(Recurrence::Daily),
            "weekly" => Some(Recurrence::Weekly),
            "monthly" => Some(Recurrence::Monthly),
            _ => None,
        }
    }

    /// Computes the next occurrence's start time based on the previous start time.
    pub fn next_start(&self, previous_start: DateTime<Utc>) -> Option<DateTime<Utc>> {
        match self {
            Recurrence::None => None,
            Recurrence::Daily => Some(previous_start + chrono::Duration::days(1)),
            Recurrence::Weekly => Some(previous_start + chrono::Duration::weeks(1)),
            Recurrence::Monthly => {
                // Simple approach: add ~30 days. Good enough for a non-calendar-aware MVP.
                Some(previous_start + chrono::Duration::days(30))
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventStatus {
    Scheduled,
    Cancelled,
    Completed,
}

impl EventStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            EventStatus::Scheduled => "scheduled",
            EventStatus::Cancelled => "cancelled",
            EventStatus::Completed => "completed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RsvpStatus {
    Yes,
    Maybe,
    No,
}

impl RsvpStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            RsvpStatus::Yes => "yes",
            RsvpStatus::Maybe => "maybe",
            RsvpStatus::No => "no",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            RsvpStatus::Yes => "Hadir",
            RsvpStatus::Maybe => "Mungkin",
            RsvpStatus::No => "Tidak Hadir",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "yes" => Some(RsvpStatus::Yes),
            "maybe" => Some(RsvpStatus::Maybe),
            "no" => Some(RsvpStatus::No),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, sqlx::FromRow, Serialize, Deserialize)]
pub struct GuildConfig {
    pub guild_id: i64,
    pub announce_channel_id: Option<i64>,
    pub mention_role_id: Option<i64>,
    pub timezone: String,
    pub default_reminder_minutes: Vec<i32>,
    pub translate_languages: Vec<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, sqlx::FromRow, Serialize, Deserialize)]
pub struct Event {
    pub id: Uuid,
    pub guild_id: i64,
    pub channel_id: i64,
    pub creator_id: i64,
    pub title: String,
    pub description: String,
    pub start_time_utc: DateTime<Utc>,
    pub recurrence: String,
    pub max_participants: Option<i32>,
    pub status: String,
    pub announcement_message_id: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub icon: Option<String>,
}

impl Event {
    pub fn recurrence(&self) -> Recurrence {
        Recurrence::parse(&self.recurrence).unwrap_or(Recurrence::None)
    }

    /// Title prefixed with the event's icon/emoji, if one is set -- used anywhere the title is
    /// shown to end users (announcements, reminders, the weekly digest).
    pub fn display_title(&self) -> String {
        match &self.icon {
            Some(icon) if !icon.is_empty() => format!("{icon} {}", self.title),
            _ => self.title.clone(),
        }
    }
}

#[derive(Debug, Clone, sqlx::FromRow, Serialize, Deserialize)]
pub struct EventReminder {
    pub id: Uuid,
    pub event_id: Uuid,
    pub offset_minutes: i32,
    pub sent_at: Option<DateTime<Utc>>,
}

/// A due reminder row, joined with its parent event's data.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct DueReminder {
    pub reminder_id: Uuid,
    pub offset_minutes: i32,
    pub event_id: Uuid,
    pub guild_id: i64,
    pub channel_id: i64,
    pub title: String,
    pub description: String,
    pub start_time_utc: DateTime<Utc>,
    pub icon: Option<String>,
}

#[derive(Debug, Clone, sqlx::FromRow, Serialize, Deserialize)]
pub struct EventRecurrenceRule {
    pub id: Uuid,
    pub event_id: Uuid,
    pub frequency: String,
    pub weekday: Option<i16>,
    /// Only meaningful (and required) when `frequency` is "monthly".
    pub day_of_month: Option<i16>,
    pub time_minutes: i16,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, sqlx::FromRow, Serialize, Deserialize)]
pub struct EventRsvp {
    pub event_id: Uuid,
    pub user_id: i64,
    pub status: String,
    pub responded_at: DateTime<Utc>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct EventTranslation {
    pub event_id: Uuid,
    pub lang_code: String,
    pub title: String,
    pub description: String,
}

/// Summary of RSVP counts per status, used to render the announcement embed.
#[derive(Debug, Clone, Default)]
pub struct RsvpCounts {
    pub yes: i64,
    pub maybe: i64,
    pub no: i64,
}

#[derive(Debug, Clone, sqlx::FromRow, Serialize, Deserialize)]
pub struct DashboardAdmin {
    pub discord_user_id: i64,
    pub username: String,
    pub is_owner: bool,
    pub approved: bool,
    pub discord_refresh_token: Option<String>,
    pub created_at: DateTime<Utc>,
    pub approved_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, sqlx::FromRow, Serialize, Deserialize)]
pub struct GuildCollaborator {
    pub guild_id: i64,
    pub discord_user_id: i64,
    pub added_by_discord_user_id: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct WebauthnCredentialRow {
    pub credential_id: Vec<u8>,
    pub discord_user_id: i64,
    pub passkey_data: serde_json::Value,
    pub label: Option<String>,
    pub created_at: DateTime<Utc>,
    pub last_used_at: Option<DateTime<Utc>>,
}
