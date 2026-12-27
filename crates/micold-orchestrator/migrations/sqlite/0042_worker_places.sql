-- #2968. Never edited once shipped.
-- Where the pod of a worker is: 'present', 'suspending', 'away' or 'resuming'. One that is 'away'
-- takes no place, and its files stay on its volume.
ALTER TABLE worker_pods ADD COLUMN pod TEXT NOT NULL DEFAULT 'present';
-- Since when it has had none, when a turn was last seen in it, and since when somebody wants it back.
ALTER TABLE worker_pods ADD COLUMN away_since BIGINT;
ALTER TABLE worker_pods ADD COLUMN active_at BIGINT;
ALTER TABLE worker_pods ADD COLUMN wanted_since BIGINT;
-- 1: a user's Start session brings or brought it back.
ALTER TABLE worker_pods ADD COLUMN by_hand BIGINT NOT NULL DEFAULT 0;
-- JSON: the labels of the repositories it was given. Null: not known.
ALTER TABLE worker_pods ADD COLUMN received TEXT;
