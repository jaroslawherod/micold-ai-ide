-- #3061 (postgres dialect). Never edited once shipped.

-- Which steps of a task's flow ran, as the daemon of its worker told last. One row for a task; a new start
-- of the task deletes it.
CREATE TABLE task_steps (
    tenant_id TEXT NOT NULL,
    task_id TEXT NOT NULL,
    -- That of the flow the steps are of; the row counts for no other one.
    digest TEXT NOT NULL,
    -- When the worker's journal was made, Unix milliseconds, and how often it changed: the order of what
    -- is told.
    began BIGINT NOT NULL,
    changes BIGINT NOT NULL,
    -- JSON: each step with its state, and the same in one line for the board.
    view TEXT NOT NULL,
    short TEXT NOT NULL,
    -- Unix seconds.
    told_at BIGINT NOT NULL,
    PRIMARY KEY (tenant_id, task_id),
    FOREIGN KEY (tenant_id, task_id) REFERENCES queue_tasks (tenant_id, id) ON DELETE CASCADE
);

-- What became of the reports of a task's pull requests in its present start.
CREATE TABLE step_reports (
    tenant_id TEXT NOT NULL,
    task_id TEXT NOT NULL,
    -- The repository's label in the project, and the pull request's number.
    repository TEXT NOT NULL,
    number BIGINT NOT NULL,
    digest TEXT NOT NULL,
    -- The commit of the last accepted report, empty when it was not read, and when its judgement began, Unix
    -- milliseconds; NULL without one.
    accepted_commit TEXT,
    accepted_at BIGINT,
    -- The standing refusal: the commit, the missing steps as JSON, Unix milliseconds; NULL without one.
    refused_commit TEXT,
    missing TEXT,
    refused_at BIGINT,
    PRIMARY KEY (tenant_id, task_id, repository, number),
    FOREIGN KEY (tenant_id, task_id) REFERENCES queue_tasks (tenant_id, id) ON DELETE CASCADE
);
