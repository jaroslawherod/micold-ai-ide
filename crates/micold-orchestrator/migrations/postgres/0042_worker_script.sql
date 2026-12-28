-- #2996, delivery 2 (postgres dialect). Never edited once shipped.
-- Times are Unix seconds. Every row of the two tables goes with its project.

-- What the worker's daemon said last of the settings of its project, masked, as JSON: how the
-- start-up script went, and which values its session does not have.
ALTER TABLE worker_pods ADD COLUMN script_result TEXT;
ALTER TABLE worker_pods ADD COLUMN not_in_effect TEXT;

-- A coordinator was told that this script failed. A change of the script deletes the rows.
CREATE TABLE worker_script_told (
    tenant_id TEXT NOT NULL,
    project TEXT NOT NULL,
    coordinator TEXT NOT NULL,
    script_hash TEXT NOT NULL,
    told_at BIGINT NOT NULL,
    PRIMARY KEY (tenant_id, project, coordinator, script_hash)
);

-- What the newest report of a worker with the values in force said of a setting. It outlives the
-- worker.
CREATE TABLE worker_setting_reports (
    tenant_id TEXT NOT NULL,
    project TEXT NOT NULL,
    setting TEXT NOT NULL,
    unit TEXT NOT NULL,
    -- The SHA-256 of the value that it is about: a row about another one is not shown.
    value_hash TEXT NOT NULL,
    reported_at BIGINT NOT NULL,
    -- JSON, of the script only.
    script_result TEXT,
    -- Why the sessions do not have the value; 'repository'.
    because TEXT,
    PRIMARY KEY (tenant_id, project, setting)
);
