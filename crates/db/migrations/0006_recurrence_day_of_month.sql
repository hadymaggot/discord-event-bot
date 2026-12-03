-- Day of month (1-31) for monthly recurrence rules, so "every month on day N" can be
-- scheduled and matched precisely instead of the old "+30 days" approximation.
ALTER TABLE event_recurrence_rules ADD COLUMN IF NOT EXISTS day_of_month SMALLINT
    CHECK (day_of_month BETWEEN 1 AND 31);
