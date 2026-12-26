CREATE INDEX idx_mcp_sessions_project_name_created_at
ON mcp_sessions (project_name, created_at DESC)
WHERE project_context_id IS NOT NULL;