-- #1731 (FR-009, FR-011): why an enroll with this token was refused (`refused_reason`, nullable text,
-- never a secret), and at most one live token per bound daemon id. A pending token is one neither
-- redeemed nor revoked. Duplicates that exist today are resolved first: the newest stays, older
-- unused ones are revoked at their own creation time. PostgreSQL dialect. Never edited once shipped.
ALTER TABLE enrollments ADD COLUMN refused_reason TEXT;
UPDATE enrollments SET revoked_at = created_at
 WHERE bound_daemon_id IS NOT NULL AND redeemed_at IS NULL AND revoked_at IS NULL
   AND EXISTS (SELECT 1 FROM enrollments e2
                WHERE e2.tenant_id = enrollments.tenant_id AND e2.bound_daemon_id = enrollments.bound_daemon_id
                  AND e2.redeemed_at IS NULL AND e2.revoked_at IS NULL
                  AND (e2.created_at > enrollments.created_at
                       OR (e2.created_at = enrollments.created_at AND e2.token_id > enrollments.token_id)));
CREATE UNIQUE INDEX enrollments_one_pending_per_daemon ON enrollments (tenant_id, bound_daemon_id)
 WHERE bound_daemon_id IS NOT NULL AND redeemed_at IS NULL AND revoked_at IS NULL;
