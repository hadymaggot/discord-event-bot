-- Optional emoji/icon shown next to an event's title in announcements and the weekly digest.
ALTER TABLE events ADD COLUMN IF NOT EXISTS icon TEXT;
