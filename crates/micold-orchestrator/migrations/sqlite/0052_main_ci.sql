-- #2905. Never edited once shipped.
-- What is known of CI on the default branch of a repository on GitHub, one row for each.
CREATE TABLE main_ci (
    tenant_id TEXT NOT NULL,
    -- owner/name, lower case.
    repository TEXT NOT NULL,
    -- JSON: the results of its jobs, and what each coordinator was told. Null: not read yet.
    state TEXT,
    -- JSON: when requests about it were sent.
    requests TEXT NOT NULL,
    PRIMARY KEY (tenant_id, repository)
);
