CREATE TABLE IF NOT EXISTS dashboard_admins (
    discord_user_id BIGINT PRIMARY KEY,
    username TEXT NOT NULL,
    is_owner BOOLEAN NOT NULL DEFAULT false,
    approved BOOLEAN NOT NULL DEFAULT false,
    discord_refresh_token TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    approved_at TIMESTAMPTZ
);

CREATE TABLE IF NOT EXISTS webauthn_credentials (
    credential_id BYTEA PRIMARY KEY,
    discord_user_id BIGINT NOT NULL REFERENCES dashboard_admins(discord_user_id) ON DELETE CASCADE,
    passkey_data JSONB NOT NULL,
    label TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_used_at TIMESTAMPTZ
);

CREATE INDEX IF NOT EXISTS idx_webauthn_credentials_discord_user_id ON webauthn_credentials (discord_user_id);
