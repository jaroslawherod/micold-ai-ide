-- Local mode (#1951): a pending link can be superseded by a newer one or by a restart (FR-010,
-- FR-011); `local reset` records when the owner's earlier sessions stop working (FR-013); a
-- refresh family can carry the SHA-256 of a 256-bit binding secret the client holds in web
-- storage, so a cookie replayed by another server on the host refreshes nothing (FR-015).
-- Only hashes are stored. PostgreSQL dialect (migrations/sqlite/ has the same version). Never
-- edited once shipped.
ALTER TABLE local_links ADD COLUMN superseded_at BIGINT;
ALTER TABLE users ADD COLUMN sessions_valid_after BIGINT;
ALTER TABLE refresh_tokens ADD COLUMN binding_hash TEXT COLLATE "C";
