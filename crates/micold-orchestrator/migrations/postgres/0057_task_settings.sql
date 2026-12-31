-- #3247 (postgres dialect). Never edited once shipped. Changes no value.

-- One value of a coordinator; no row: none.
CREATE TABLE coordinator_settings (
    tenant_id TEXT NOT NULL,
    coordinator TEXT NOT NULL,
    setting TEXT NOT NULL,
    value TEXT NOT NULL,
    PRIMARY KEY (tenant_id, coordinator, setting)
);

-- One override of a task; no row: none.
CREATE TABLE task_settings (
    tenant_id TEXT NOT NULL,
    task TEXT NOT NULL,
    setting TEXT NOT NULL,
    value TEXT NOT NULL,
    PRIMARY KEY (tenant_id, task, setting)
);

-- A pull request (`<repository>#<number>`) of a task; never deleted.
CREATE TABLE task_prs (
    tenant_id TEXT NOT NULL,
    task TEXT NOT NULL,
    pr TEXT NOT NULL,
    PRIMARY KEY (tenant_id, task, pr)
);

-- Which level held a decision's approval; null: decided before the upgrade or by the owner.
ALTER TABLE task_decisions ADD COLUMN approval_source TEXT;
