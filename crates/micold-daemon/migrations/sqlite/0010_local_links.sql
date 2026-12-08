-- One-time local access links (#1733, FR-015), SQLite dialect. Never edited once shipped. Only the
-- hash of the link token is stored.
CREATE TABLE local_links (
  tenant_id TEXT NOT NULL, token_hash TEXT NOT NULL, created_at BIGINT NOT NULL,
  expires_at BIGINT NOT NULL, redeemed_at BIGINT,
  PRIMARY KEY (tenant_id, token_hash));
