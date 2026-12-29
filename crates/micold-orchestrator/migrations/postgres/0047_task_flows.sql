-- #3060 (postgres dialect). Never edited once shipped. Times are Unix seconds.

-- The flow that a task got at its start, and the facts of the task that go with it. A start replaces the
-- row in the transaction that claims the task; nothing else writes it.
CREATE TABLE task_flows (
    tenant_id TEXT NOT NULL,
    task_id TEXT NOT NULL,
    -- Counts the starts of the task.
    start_no BIGINT NOT NULL,
    -- The label of the harness repository, and the commit every file was read from.
    harness TEXT NOT NULL,
    commit_sha TEXT NOT NULL,
    -- The major version of the flow framework, and the release of Micold that had it.
    framework BIGINT NOT NULL,
    release TEXT NOT NULL,
    -- The SHA-256 of bundle followed by context.
    digest TEXT NOT NULL,
    -- JSON, as the framework and the orchestrator wrote them.
    bundle TEXT NOT NULL,
    context TEXT NOT NULL,
    created_at BIGINT NOT NULL,
    PRIMARY KEY (tenant_id, task_id)
);

-- JSON: why the flow of its project kept the task from starting; NULL without one.
ALTER TABLE queue_tasks ADD COLUMN flow_refusal TEXT;

-- The turn after a task is Done, in which its worker settles the issue.
CREATE TABLE task_hand_offs (
    tenant_id TEXT NOT NULL,
    task_id TEXT NOT NULL,
    -- 'due', 'running', 'ended' or 'given_up'.
    state TEXT NOT NULL,
    tries BIGINT NOT NULL DEFAULT 0,
    -- Since when this try waits for its session, and when its prompt was delivered.
    due_since BIGINT NOT NULL,
    prompted_at BIGINT,
    -- What the worker reported, or why it was given up.
    outcome TEXT,
    note TEXT,
    -- Whether the coordinator was told of an open issue or of a hand-off that was given up.
    told BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (tenant_id, task_id)
);

-- Since when a session runs in the unit that a person started by hand after its task was over.
ALTER TABLE units ADD COLUMN person_since BIGINT;
