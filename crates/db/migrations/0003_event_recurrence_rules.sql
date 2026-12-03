-- Multiple recurrence rules per event (e.g. "every Monday 10:00 AND every Thursday 15:00").
-- Events created before this migration keep using the single `events.recurrence` column
-- (handled as a fallback in the scheduler); new events created via the dashboard rely on
-- this table instead, leaving `events.recurrence` at its default 'none'.
CREATE TABLE IF NOT EXISTS event_recurrence_rules (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    event_id UUID NOT NULL REFERENCES events(id) ON DELETE CASCADE,
    frequency TEXT NOT NULL CHECK (frequency IN ('daily', 'weekly', 'monthly')),
    -- 0 = Sunday .. 6 = Saturday, only meaningful (and required) when frequency = 'weekly'
    weekday SMALLINT CHECK (weekday BETWEEN 0 AND 6),
    time_minutes SMALLINT NOT NULL CHECK (time_minutes BETWEEN 0 AND 1439),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_event_recurrence_rules_event_id ON event_recurrence_rules (event_id);
