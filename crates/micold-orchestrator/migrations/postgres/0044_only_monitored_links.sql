-- #2900. Never edited once shipped.
-- 1: a lookup at the end of a turn found the pull request, and its worker has not reported it. The
-- board does not read such a link. The links stored before are reports.
ALTER TABLE pr_monitor_units ADD COLUMN only_monitored BIGINT NOT NULL DEFAULT 0;
