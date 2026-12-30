-- #3230 (postgres dialect). Never edited once shipped. Times are Unix seconds.
-- When `read_inbox` last returned the message to the coordinator.
ALTER TABLE message_state ADD COLUMN listed_at BIGINT;
-- When it left the coordinator's inbox as out of date; set once, never cleared.
ALTER TABLE message_state ADD COLUMN withdrawn_at BIGINT;
-- One row for each task of a `capacity_free` that still counts (FR-015); written with the message.
CREATE TABLE capacity_offers (
  tenant_id TEXT NOT NULL, message_id TEXT NOT NULL, task_id TEXT NOT NULL,
  coordinator_id TEXT NOT NULL,                             -- whose offer it is
  phase TEXT NOT NULL,                                      -- the phase the task would enter
  held BIGINT NOT NULL,   -- 1 while, before the acknowledgement, a task of the offer could be started
  PRIMARY KEY (tenant_id, message_id, task_id));
CREATE INDEX capacity_offers_by_coordinator ON capacity_offers (tenant_id, coordinator_id);
