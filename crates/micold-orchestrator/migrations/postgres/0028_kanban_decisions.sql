-- The approval gate (#2814 M3, specs/2814-kanban-phase-capacity/data-model.md).
-- What was decided about an item in REVIEW/SHIP. heads (JSON): the pull requests it covers, and what became of each.
-- merging_at and merging_pr: the claim of the one merge request that is under way.
CREATE TABLE task_decisions (
    tenant_id TEXT NOT NULL,
    id TEXT NOT NULL,
    task_id TEXT NOT NULL,
    kind TEXT NOT NULL,
    by_user TEXT,
    by_name TEXT,
    note TEXT,
    heads TEXT NOT NULL,
    decided_at BIGINT NOT NULL,
    void_at BIGINT,
    void_cause TEXT,
    merging_at BIGINT,
    merging_pr TEXT,
    finished_at BIGINT,
    error TEXT,
    PRIMARY KEY (tenant_id, id)
);
-- The first decision wins.
CREATE UNIQUE INDEX task_decisions_open ON task_decisions (tenant_id, task_id)
    WHERE void_at IS NULL AND finished_at IS NULL;
-- How often the item was started over, and why it was sent back to TODO.
ALTER TABLE queue_tasks ADD COLUMN attempt BIGINT NOT NULL DEFAULT 1;
ALTER TABLE queue_tasks ADD COLUMN reject_note TEXT;
-- The clock of the reminder: when it was sent, since when it runs, and the seconds before that.
ALTER TABLE queue_tasks ADD COLUMN review_reminded_at BIGINT;
ALTER TABLE queue_tasks ADD COLUMN review_since BIGINT;
ALTER TABLE queue_tasks ADD COLUMN review_waited BIGINT NOT NULL DEFAULT 0;
ALTER TABLE queue_tasks ADD COLUMN merged_without_approval BIGINT NOT NULL DEFAULT 0;
-- Whether a merge needs the owner's approval; only the owner changes it.
ALTER TABLE project_registry ADD COLUMN require_approval BIGINT NOT NULL DEFAULT 1;
-- GitHub waits for a review that a rule requires.
ALTER TABLE pr_monitors ADD COLUMN review_required BIGINT NOT NULL DEFAULT 0;
