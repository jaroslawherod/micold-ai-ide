-- #2915 M1 (postgres dialect). Never edited once shipped.
-- One row per worker pod, from the accepted start until everything of the pod is gone. The unit's
-- row comes later than this one, so there is no foreign key to it. Times are Unix seconds.
CREATE TABLE worker_pods (
    tenant_id TEXT NOT NULL,
    unit_id TEXT NOT NULL,
    coordinator TEXT NOT NULL,
    project TEXT NOT NULL,
    branch TEXT NOT NULL,
    worktree TEXT NOT NULL,
    -- The queue task; null for a direct `create_worktree`.
    task_id TEXT,
    -- One per start: the key of its one message.
    start_id TEXT NOT NULL,
    -- 'starting', 'running', 'unreachable', 'checking', 'kept' or 'releasing'.
    state TEXT NOT NULL,
    -- While starting: 'pod', 'clone', 'workspace' or 'session'.
    step TEXT,
    -- The provisioned daemon of the current attempt, stored before its instance is made.
    instance TEXT,
    attempts BIGINT NOT NULL DEFAULT 0,
    -- The last cause key and its plain words; never a secret and never a daemon's name.
    cause TEXT,
    cause_detail TEXT,
    online_at BIGINT,
    -- 1 once the first prompt was sent.
    briefed BIGINT NOT NULL DEFAULT 0,
    running_since BIGINT,
    unlinked_since BIGINT,
    -- Why the unit is over: 'closed', 'deleted' or 'removed'. Null while it is not.
    over TEXT,
    over_at BIGINT,
    -- The user who confirmed the loss: a release with it is finished without a check.
    confirmed_by TEXT,
    -- JSON of the last `UnsavedWork`, and when it was read.
    unsaved TEXT,
    checked_at BIGINT,
    created_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL,
    PRIMARY KEY (tenant_id, unit_id)
);
CREATE INDEX worker_pods_by_project ON worker_pods (tenant_id, project);

-- How the last start of the task ended without a worker: 'failed', 'no_room' or null, and why.
ALTER TABLE queue_tasks ADD COLUMN last_start TEXT;
ALTER TABLE queue_tasks ADD COLUMN start_cause TEXT;
-- When its coordinator was told that it can start the task; null when it was not told.
ALTER TABLE queue_tasks ADD COLUMN told_at BIGINT;

-- After a start that found no room in the cluster nothing is announced until `quiet_until`.
-- `step` 0 to 4 is 5, 10, 20, 40 and 60 minutes.
CREATE TABLE room_backoff (
    tenant_id TEXT NOT NULL PRIMARY KEY,
    step BIGINT NOT NULL DEFAULT 0,
    quiet_until BIGINT
);

-- Whom a daemon was made for: 'coordinator', 'worker' or null for one an owner added; and the
-- coordinator of a worker's.
ALTER TABLE provisioned_daemons ADD COLUMN role TEXT COLLATE "C";
ALTER TABLE provisioned_daemons ADD COLUMN parent TEXT COLLATE "C";
