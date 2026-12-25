CREATE TABLE mcp_sessions (
    session_id VARCHAR(100) PRIMARY KEY,
    project_name VARCHAR(100),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    last_activity_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    expires_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX idx_mcp_sessions_expires_at
ON mcp_sessions (expires_at);