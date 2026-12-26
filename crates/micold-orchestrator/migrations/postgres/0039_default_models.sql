-- #2992. Never edited once shipped.
-- The models that Settings holds for a coordinator's session and for a worker's, used at a start that
-- is given no closer one. `role` is `coordinator` or `worker`; no row, or null, is "Default".
CREATE TABLE default_models (
    tenant_id TEXT NOT NULL,
    role TEXT NOT NULL,
    model TEXT,
    PRIMARY KEY (tenant_id, role)
);
