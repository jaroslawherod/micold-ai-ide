-- #2996, delivery 1 (postgres dialect). Never edited once shipped.
-- Times are Unix seconds. Every row of the four tables goes with its project.

-- Failures of workers and high uses of their limits. A record outlives its unit and its pod.
CREATE TABLE worker_evidence (
    tenant_id TEXT NOT NULL,
    id TEXT NOT NULL,
    project TEXT NOT NULL,
    coordinator TEXT NOT NULL,
    unit TEXT NOT NULL,
    -- The queue task; null for a direct `create_worktree`.
    task TEXT,
    -- 'out_of_memory', 'error', 'evicted', 'no_room', 'script_failed', 'could_not_start', 'unknown',
    -- 'memory_use' or 'cpu_use'.
    kind TEXT NOT NULL,
    measured TEXT NOT NULL,
    -- The limit that the worker had: its processor for 'cpu_use', else its memory; a quantity.
    value_in_force TEXT NOT NULL,
    exit_code BIGINT,
    count BIGINT NOT NULL DEFAULT 1,
    first_at BIGINT NOT NULL,
    last_at BIGINT NOT NULL,
    -- What the last one was read from, so that one event counts once.
    last_source TEXT NOT NULL,
    PRIMARY KEY (tenant_id, id)
);
CREATE UNIQUE INDEX worker_evidence_once ON worker_evidence (tenant_id, unit, kind, value_in_force);
CREATE INDEX worker_evidence_by_project ON worker_evidence (tenant_id, project);

-- A coordinator's proposals. `id` is also the id of its question.
CREATE TABLE worker_proposals (
    tenant_id TEXT NOT NULL,
    id TEXT NOT NULL,
    project TEXT NOT NULL,
    setting TEXT NOT NULL,
    old_value TEXT,
    -- Null: remove the value.
    new_value TEXT,
    reason TEXT NOT NULL,
    -- JSON: a copy, which outlives the records it was made from.
    evidence TEXT NOT NULL,
    user_asked BIGINT NOT NULL DEFAULT 0,
    above_limit TEXT,
    -- JSON: the limits when it was made.
    limits TEXT,
    coordinator TEXT NOT NULL,
    replaces TEXT,
    -- 'open', 'applying', 'confirmed', 'declined', 'withdrawn', 'outdated' or 'replaced'.
    state TEXT NOT NULL,
    answered_by TEXT,
    answered_at BIGINT,
    note TEXT,
    created_at BIGINT NOT NULL,
    PRIMARY KEY (tenant_id, id)
);
CREATE UNIQUE INDEX worker_proposals_one_open ON worker_proposals (tenant_id, project, setting)
    WHERE state IN ('open', 'applying');

-- What users confirmed and reverted. Never read to decide a value in force: the cluster's
-- `WorkerSettings` does. An empty value is "no value".
CREATE TABLE worker_changes (
    tenant_id TEXT NOT NULL,
    id TEXT NOT NULL,
    project TEXT NOT NULL,
    setting TEXT NOT NULL,
    old_value TEXT,
    old_above_limit TEXT,
    new_value TEXT,
    new_above_limit TEXT,
    proposal TEXT,
    reverts TEXT,
    coordinator TEXT,
    by_user TEXT NOT NULL,
    reason TEXT NOT NULL,
    at BIGINT NOT NULL,
    PRIMARY KEY (tenant_id, id)
);
CREATE INDEX worker_changes_by_project ON worker_changes (tenant_id, project, setting);

-- The write to the cluster that is under way, one per setting, with all that its change will say:
-- after a crash the cluster no longer has the value before it.
CREATE TABLE worker_settings_writes (
    tenant_id TEXT NOT NULL,
    project TEXT NOT NULL,
    setting TEXT NOT NULL,
    change_id TEXT NOT NULL,
    proposal TEXT,
    reverts TEXT,
    by_user TEXT NOT NULL,
    at BIGINT NOT NULL,
    -- The user's name; `by_user` is the id that the audit has.
    by_name TEXT NOT NULL DEFAULT '',
    old_value TEXT,
    old_above_limit TEXT,
    new_value TEXT,
    new_above_limit TEXT,
    PRIMARY KEY (tenant_id, project, setting)
);

-- The new start of a worker for more memory: 'none', 'holding', 'suspending', 'starting' or
-- 'waiting_for_room', and the size it is for.
ALTER TABLE worker_pods ADD COLUMN resize TEXT NOT NULL DEFAULT 'none';
ALTER TABLE worker_pods ADD COLUMN resize_memory TEXT;
ALTER TABLE worker_pods ADD COLUMN resize_cpu TEXT;
-- JSON of its last failure and of the last measured values; the highest memory in use, in MiB, over
-- all its pods, and when that was.
ALTER TABLE worker_pods ADD COLUMN failure TEXT;
ALTER TABLE worker_pods ADD COLUMN memory_peak BIGINT;
ALTER TABLE worker_pods ADD COLUMN memory_peak_at BIGINT;
ALTER TABLE worker_pods ADD COLUMN measurements TEXT;
-- Whether the model and the effort that its session started on are the project's confirmed ones.
ALTER TABLE worker_pods ADD COLUMN model_of_project BIGINT NOT NULL DEFAULT 0;
ALTER TABLE worker_pods ADD COLUMN effort_of_project BIGINT NOT NULL DEFAULT 0;

-- When a user last wrote to the coordinator.
ALTER TABLE coordinators ADD COLUMN last_user_prompt_at BIGINT;
