CREATE TABLE execute_command_regex_disallowment (
    id BIGSERIAL PRIMARY KEY,
    regex_command TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    disallowment BOOLEAN NOT NULL DEFAULT TRUE
);

CREATE INDEX idx_execute_command_regex_disallowment_active
ON execute_command_regex_disallowment (disallowment);

INSERT INTO execute_command_regex_disallowment (regex_command, disallowment)
VALUES
    ($$[;&|<>\x60$()\r\n]$$, TRUE),
    ($$(^|\s)(rm|sudo|su|shutdown|reboot|mkfs|dd|chmod|chown|curl|wget|powershell|cmd\.exe|bash|sh)(\s|$)$$, TRUE);

CREATE TABLE mcp_command (
    session_id VARCHAR(100) PRIMARY KEY REFERENCES mcp_sessions(session_id) ON DELETE CASCADE,
    project_name VARCHAR(100) NOT NULL,
    command_text TEXT NOT NULL,
    response_text_command TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    is_done BOOLEAN NOT NULL DEFAULT FALSE,
    is_error BOOLEAN NOT NULL DEFAULT FALSE
);