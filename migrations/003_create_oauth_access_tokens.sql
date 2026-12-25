CREATE TABLE oauth_access_tokens (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),

    token_hash TEXT NOT NULL UNIQUE,

    user_id UUID NOT NULL
        REFERENCES users(id) ON DELETE CASCADE,

    client_id TEXT NOT NULL,

    resource TEXT NOT NULL,

    scope TEXT NOT NULL,

    expires_at TIMESTAMPTZ NOT NULL,

    revoked_at TIMESTAMPTZ,

    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_oauth_access_tokens_user_id
    ON oauth_access_tokens(user_id);

CREATE INDEX idx_oauth_access_tokens_expires_at
    ON oauth_access_tokens(expires_at);