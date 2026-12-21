-- #2778 M3 (postgres dialect). Never edited once shipped.
-- Durable coordinator messages (FR-030..FR-039): immutable rows, and their mutable facts beside.
CREATE TABLE IF NOT EXISTS messages (
  tenant_id TEXT NOT NULL, id TEXT NOT NULL, kind TEXT NOT NULL, seq BIGINT NOT NULL,
  created_at BIGINT NOT NULL, coordinator_id TEXT NOT NULL, from_session TEXT NOT NULL,
  to_session TEXT, unit_id TEXT, request_id TEXT NOT NULL, reply_to TEXT,
  subject TEXT NOT NULL, body TEXT NOT NULL, options TEXT, outcome TEXT, prs TEXT,
  event_type TEXT,
  PRIMARY KEY (tenant_id, id));
CREATE UNIQUE INDEX IF NOT EXISTS messages_one_per_request
  ON messages (tenant_id, coordinator_id, from_session, request_id, kind);
CREATE INDEX IF NOT EXISTS messages_by_seq ON messages (tenant_id, coordinator_id, seq);
CREATE UNIQUE INDEX IF NOT EXISTS messages_one_seq ON messages (tenant_id, seq);
CREATE TABLE IF NOT EXISTS message_state (
  tenant_id TEXT NOT NULL, message_id TEXT NOT NULL, escalated_at BIGINT, answered_by TEXT,
  answer_id TEXT, dismissed_at BIGINT, asker_gone_at BIGINT, acked_at BIGINT,
  pointer_pending BIGINT NOT NULL DEFAULT 0,
  PRIMARY KEY (tenant_id, message_id));
