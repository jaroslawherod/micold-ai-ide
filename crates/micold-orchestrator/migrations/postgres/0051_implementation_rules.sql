-- #3160 (postgres dialect). Never edited once shipped. Times are Unix seconds.

-- A project's implementation rules: the user's binding text on how its tasks are done.
CREATE TABLE implementation_rules (
    tenant_id TEXT NOT NULL,
    project TEXT NOT NULL,
    rules TEXT NOT NULL,
    updated_by TEXT NOT NULL,
    updated_at BIGINT NOT NULL,
    PRIMARY KEY (tenant_id, project)
);
