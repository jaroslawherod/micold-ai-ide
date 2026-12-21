-- The orchestrator's handover notes (#2309, FR-010): which token (id and name) and which upstream
-- credential names it handed to each running task, kept so a token replaced or removed after the
-- orchestrator restarted still reaches the task that holds it. Ids and names only, never a
-- value. An empty token_id means no token was handed, only upstream names. SQLite dialect.
-- Never edited once shipped.
CREATE TABLE handover_notes (
  tenant_id TEXT NOT NULL, daemon_id TEXT NOT NULL, task_id TEXT NOT NULL,
  token_id TEXT NOT NULL, token_name TEXT NOT NULL, upstreams TEXT NOT NULL,
  PRIMARY KEY (tenant_id, daemon_id, task_id));
