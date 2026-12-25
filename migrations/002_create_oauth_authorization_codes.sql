
CREATE TABLE oauth_authorization_codes (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),

    code_hash TEXT NOT NULL UNIQUE,

    client_id TEXT NOT NULL,

    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,

    redirect_uri TEXT NOT NULL,

    code_challenge TEXT NOT NULL,

    code_challenge_method VARCHAR(10) NOT NULL,

    resource TEXT NOT NULL,

    scope TEXT NOT NULL,

    expires_at TIMESTAMPTZ NOT NULL,

    used_at TIMESTAMPTZ,

    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
