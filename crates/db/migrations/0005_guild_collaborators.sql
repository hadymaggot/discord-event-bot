-- Grants dashboard access to a specific guild for a user who doesn't have Manage Server /
-- Administrator permission there on Discord itself -- an approved admin can add members to
-- help manage events on servers they already manage. The added member still needs a regular
-- approved dashboard_admins row (checked separately); this table only widens which GUILDS
-- they're allowed to manage once approved, independent of their Discord-side permissions.
CREATE TABLE IF NOT EXISTS guild_collaborators (
    guild_id BIGINT NOT NULL,
    discord_user_id BIGINT NOT NULL,
    added_by_discord_user_id BIGINT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (guild_id, discord_user_id)
);

CREATE INDEX IF NOT EXISTS idx_guild_collaborators_user ON guild_collaborators (discord_user_id);
