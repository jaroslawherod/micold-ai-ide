-- #2816 M2 (postgres dialect). Never edited once shipped.
-- The repositories (owner/name, lower case) a coordinator's session may write issues and comments
-- to: the user allowed it once. A row of another session of the coordinator is never read.
CREATE TABLE issue_approvals (
    tenant_id TEXT NOT NULL,
    coordinator_id TEXT NOT NULL,
    session_id TEXT NOT NULL,
    repository TEXT NOT NULL,
    approved_at BIGINT NOT NULL,
    PRIMARY KEY (tenant_id, coordinator_id, session_id, repository),
    FOREIGN KEY (tenant_id, coordinator_id) REFERENCES coordinators (tenant_id, id)
);
-- The drafts that ask whatever is approved, each by its SHA-256: the user was asked about it and has
-- not allowed it, or it was sent and no daemon had GitHub's answer yet. No text is kept.
CREATE TABLE issue_unknowns (
    tenant_id TEXT NOT NULL,
    coordinator_id TEXT NOT NULL,
    session_id TEXT NOT NULL,
    draft TEXT NOT NULL,
    sent_at BIGINT NOT NULL,
    PRIMARY KEY (tenant_id, coordinator_id, session_id, draft),
    FOREIGN KEY (tenant_id, coordinator_id) REFERENCES coordinators (tenant_id, id)
);
