-- Which rows changed (#3513), so that a reader takes those and not the whole table: one entry per
-- changed row of a table, with the number of its last change. A deleted row keeps its entry.
CREATE TABLE row_changes (
    tenant_id TEXT NOT NULL,
    table_name TEXT NOT NULL,
    changed_id TEXT NOT NULL,
    version BIGINT NOT NULL,
    PRIMARY KEY (tenant_id, table_name, changed_id)
);
CREATE INDEX row_changes_by_version ON row_changes (tenant_id, table_name, version);

-- Under the advisory lock of the table counts (0060), held to the commit: numbers are seen in order.
CREATE SEQUENCE row_changes_seq;

CREATE FUNCTION note_row_change() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    changed RECORD;
BEGIN
    IF TG_OP = 'DELETE' THEN
        changed := OLD;
    ELSE
        changed := NEW;
    END IF;
    PERFORM pg_advisory_xact_lock(hashtext('micold.table_versions'));
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (changed.tenant_id, TG_TABLE_NAME, to_jsonb(changed) ->> TG_ARGV[0], nextval('row_changes_seq'))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
    RETURN NULL;
END
$$;

CREATE CONSTRAINT TRIGGER queue_tasks_row AFTER INSERT OR DELETE ON queue_tasks
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION note_row_change('id');
CREATE CONSTRAINT TRIGGER queue_tasks_row_update AFTER UPDATE ON queue_tasks
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION note_row_change('id');

CREATE CONSTRAINT TRIGGER task_blocks_row AFTER INSERT OR DELETE ON task_blocks
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION note_row_change('task_id');
CREATE CONSTRAINT TRIGGER task_blocks_row_update AFTER UPDATE ON task_blocks
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION note_row_change('task_id');

CREATE CONSTRAINT TRIGGER task_settings_row AFTER INSERT OR DELETE ON task_settings
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION note_row_change('task');
CREATE CONSTRAINT TRIGGER task_settings_row_update AFTER UPDATE ON task_settings
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION note_row_change('task');

CREATE CONSTRAINT TRIGGER task_prs_row AFTER INSERT OR DELETE ON task_prs
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION note_row_change('task');
CREATE CONSTRAINT TRIGGER task_prs_row_update AFTER UPDATE ON task_prs
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION note_row_change('task');

CREATE CONSTRAINT TRIGGER task_plans_row AFTER INSERT OR DELETE ON task_plans
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION note_row_change('task_id');
CREATE CONSTRAINT TRIGGER task_plans_row_update AFTER UPDATE ON task_plans
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION note_row_change('task_id');

CREATE CONSTRAINT TRIGGER task_decisions_row AFTER INSERT OR DELETE ON task_decisions
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION note_row_change('task_id');
CREATE CONSTRAINT TRIGGER task_decisions_row_update AFTER UPDATE ON task_decisions
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION note_row_change('task_id');

CREATE CONSTRAINT TRIGGER task_flows_row AFTER INSERT OR DELETE ON task_flows
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION note_row_change('task_id');
CREATE CONSTRAINT TRIGGER task_flows_row_update AFTER UPDATE ON task_flows
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION note_row_change('task_id');

CREATE CONSTRAINT TRIGGER task_hand_offs_row AFTER INSERT OR DELETE ON task_hand_offs
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION note_row_change('task_id');
CREATE CONSTRAINT TRIGGER task_hand_offs_row_update AFTER UPDATE ON task_hand_offs
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION note_row_change('task_id');

CREATE CONSTRAINT TRIGGER task_steps_row AFTER INSERT OR DELETE ON task_steps
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION note_row_change('task_id');
CREATE CONSTRAINT TRIGGER task_steps_row_update AFTER UPDATE ON task_steps
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION note_row_change('task_id');

CREATE CONSTRAINT TRIGGER step_reports_row AFTER INSERT OR DELETE ON step_reports
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION note_row_change('task_id');
CREATE CONSTRAINT TRIGGER step_reports_row_update AFTER UPDATE ON step_reports
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION note_row_change('task_id');

CREATE CONSTRAINT TRIGGER units_row AFTER INSERT OR DELETE ON units
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION note_row_change('id');
CREATE CONSTRAINT TRIGGER units_row_update AFTER UPDATE ON units
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION note_row_change('id');

CREATE CONSTRAINT TRIGGER pr_monitors_row AFTER INSERT OR DELETE ON pr_monitors
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION note_row_change('id');
CREATE CONSTRAINT TRIGGER pr_monitors_row_update AFTER UPDATE ON pr_monitors
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION note_row_change('id');

CREATE CONSTRAINT TRIGGER pr_monitor_units_row AFTER INSERT OR DELETE ON pr_monitor_units
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION note_row_change('monitor_id');
CREATE CONSTRAINT TRIGGER pr_monitor_units_row_update AFTER UPDATE ON pr_monitor_units
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION note_row_change('monitor_id');

-- The periodic queries that pick few rows of a table that grows with finished tasks.
CREATE INDEX task_plans_unposted ON task_plans (tenant_id) WHERE posted_version < plan_version;
CREATE INDEX queue_tasks_by_phase ON queue_tasks (tenant_id, phase);
