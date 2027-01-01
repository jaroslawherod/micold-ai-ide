-- A count of the changes of each table the periodic readers keep rows of (#3513): a trigger raises
-- it with every change, so a reader asks for a table's rows only after they changed. A table is
-- counted per tenant; the rows of tenant '' say which tables are counted at all.
CREATE TABLE table_versions (
    tenant_id TEXT NOT NULL,
    table_name TEXT NOT NULL,
    version BIGINT NOT NULL,
    writer BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (tenant_id, table_name)
);

INSERT INTO table_versions (tenant_id, table_name, version) VALUES
    ('', 'queue_tasks', 0),
    ('', 'task_blocks', 0),
    ('', 'task_settings', 0),
    ('', 'task_prs', 0),
    ('', 'task_plans', 0),
    ('', 'task_flows', 0),
    ('', 'task_decisions', 0),
    ('', 'task_hand_offs', 0),
    ('', 'task_steps', 0),
    ('', 'step_reports', 0),
    ('', 'messages', 0),
    ('', 'message_state', 0),
    ('', 'units', 0),
    ('', 'worker_pods', 0),
    ('', 'pr_monitors', 0),
    ('', 'pr_monitor_units', 0),
    ('', 'project_registry', 0),
    ('', 'room_backoff', 0),
    ('', 'coordinator_settings', 0),
    ('', 'coordinators', 0),
    ('', 'coordinator_runtime', 0),
    ('', 'coordinator_projects', 0),
    ('', 'projects', 0),
    ('', 'project_repositories', 0),
    ('', 'task_book_rows', 0),
    ('', 'board_moves', 0),
    ('', 'project_tokens', 0),
    ('', 'project_placements', 0);

-- Deferred to the commit, under one advisory lock: two writers can never wait for each other's
-- counts, and a count is seen only together with the rows it counts. One transaction raises a
-- count once.
CREATE FUNCTION bump_table_version() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    of_tenant TEXT;
BEGIN
    IF TG_OP = 'DELETE' THEN
        of_tenant := OLD.tenant_id;
    ELSE
        of_tenant := NEW.tenant_id;
    END IF;
    PERFORM pg_advisory_xact_lock(hashtext('micold.table_versions'));
    INSERT INTO table_versions AS v (tenant_id, table_name, version, writer)
        VALUES (of_tenant, TG_TABLE_NAME, 1, txid_current())
        ON CONFLICT (tenant_id, table_name)
        DO UPDATE SET version = v.version + 1, writer = txid_current()
        WHERE v.writer <> txid_current();
    RETURN NULL;
END
$$;

CREATE CONSTRAINT TRIGGER queue_tasks_version AFTER INSERT OR DELETE ON queue_tasks
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION bump_table_version();
CREATE CONSTRAINT TRIGGER queue_tasks_version_update AFTER UPDATE ON queue_tasks
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION bump_table_version();

CREATE CONSTRAINT TRIGGER task_blocks_version AFTER INSERT OR DELETE ON task_blocks
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION bump_table_version();
CREATE CONSTRAINT TRIGGER task_blocks_version_update AFTER UPDATE ON task_blocks
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION bump_table_version();

CREATE CONSTRAINT TRIGGER task_settings_version AFTER INSERT OR DELETE ON task_settings
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION bump_table_version();
CREATE CONSTRAINT TRIGGER task_settings_version_update AFTER UPDATE ON task_settings
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION bump_table_version();

CREATE CONSTRAINT TRIGGER task_prs_version AFTER INSERT OR DELETE ON task_prs
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION bump_table_version();
CREATE CONSTRAINT TRIGGER task_prs_version_update AFTER UPDATE ON task_prs
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION bump_table_version();

CREATE CONSTRAINT TRIGGER task_plans_version AFTER INSERT OR DELETE ON task_plans
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION bump_table_version();
CREATE CONSTRAINT TRIGGER task_plans_version_update AFTER UPDATE ON task_plans
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION bump_table_version();

CREATE CONSTRAINT TRIGGER task_flows_version AFTER INSERT OR DELETE ON task_flows
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION bump_table_version();
CREATE CONSTRAINT TRIGGER task_flows_version_update AFTER UPDATE ON task_flows
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION bump_table_version();

CREATE CONSTRAINT TRIGGER task_decisions_version AFTER INSERT OR DELETE ON task_decisions
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION bump_table_version();
CREATE CONSTRAINT TRIGGER task_decisions_version_update AFTER UPDATE ON task_decisions
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION bump_table_version();

CREATE CONSTRAINT TRIGGER task_hand_offs_version AFTER INSERT OR DELETE ON task_hand_offs
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION bump_table_version();
CREATE CONSTRAINT TRIGGER task_hand_offs_version_update AFTER UPDATE ON task_hand_offs
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION bump_table_version();

CREATE CONSTRAINT TRIGGER task_steps_version AFTER INSERT OR DELETE ON task_steps
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION bump_table_version();
CREATE CONSTRAINT TRIGGER task_steps_version_update AFTER UPDATE ON task_steps
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION bump_table_version();

CREATE CONSTRAINT TRIGGER step_reports_version AFTER INSERT OR DELETE ON step_reports
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION bump_table_version();
CREATE CONSTRAINT TRIGGER step_reports_version_update AFTER UPDATE ON step_reports
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION bump_table_version();

CREATE CONSTRAINT TRIGGER messages_version AFTER INSERT OR DELETE ON messages
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION bump_table_version();
CREATE CONSTRAINT TRIGGER messages_version_update AFTER UPDATE ON messages
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION bump_table_version();

CREATE CONSTRAINT TRIGGER message_state_version AFTER INSERT OR DELETE ON message_state
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION bump_table_version();
CREATE CONSTRAINT TRIGGER message_state_version_update AFTER UPDATE ON message_state
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION bump_table_version();

CREATE CONSTRAINT TRIGGER units_version AFTER INSERT OR DELETE ON units
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION bump_table_version();
CREATE CONSTRAINT TRIGGER units_version_update AFTER UPDATE ON units
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION bump_table_version();

CREATE CONSTRAINT TRIGGER worker_pods_version AFTER INSERT OR DELETE ON worker_pods
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION bump_table_version();
CREATE CONSTRAINT TRIGGER worker_pods_version_update AFTER UPDATE ON worker_pods
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION bump_table_version();

CREATE CONSTRAINT TRIGGER pr_monitors_version AFTER INSERT OR DELETE ON pr_monitors
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION bump_table_version();
CREATE CONSTRAINT TRIGGER pr_monitors_version_update AFTER UPDATE ON pr_monitors
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION bump_table_version();

CREATE CONSTRAINT TRIGGER pr_monitor_units_version AFTER INSERT OR DELETE ON pr_monitor_units
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION bump_table_version();
CREATE CONSTRAINT TRIGGER pr_monitor_units_version_update AFTER UPDATE ON pr_monitor_units
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION bump_table_version();

CREATE CONSTRAINT TRIGGER project_registry_version AFTER INSERT OR DELETE ON project_registry
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION bump_table_version();
CREATE CONSTRAINT TRIGGER project_registry_version_update AFTER UPDATE ON project_registry
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION bump_table_version();

CREATE CONSTRAINT TRIGGER room_backoff_version AFTER INSERT OR DELETE ON room_backoff
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION bump_table_version();
CREATE CONSTRAINT TRIGGER room_backoff_version_update AFTER UPDATE ON room_backoff
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION bump_table_version();

CREATE CONSTRAINT TRIGGER coordinator_settings_version AFTER INSERT OR DELETE ON coordinator_settings
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION bump_table_version();
CREATE CONSTRAINT TRIGGER coordinator_settings_version_update AFTER UPDATE ON coordinator_settings
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION bump_table_version();

CREATE CONSTRAINT TRIGGER coordinators_version AFTER INSERT OR DELETE ON coordinators
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION bump_table_version();
CREATE CONSTRAINT TRIGGER coordinators_version_update AFTER UPDATE ON coordinators
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION bump_table_version();

CREATE CONSTRAINT TRIGGER coordinator_runtime_version AFTER INSERT OR DELETE ON coordinator_runtime
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION bump_table_version();
CREATE CONSTRAINT TRIGGER coordinator_runtime_version_update AFTER UPDATE ON coordinator_runtime
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION bump_table_version();

CREATE CONSTRAINT TRIGGER coordinator_projects_version AFTER INSERT OR DELETE ON coordinator_projects
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION bump_table_version();
CREATE CONSTRAINT TRIGGER coordinator_projects_version_update AFTER UPDATE ON coordinator_projects
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION bump_table_version();

CREATE CONSTRAINT TRIGGER projects_version AFTER INSERT OR DELETE ON projects
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION bump_table_version();
CREATE CONSTRAINT TRIGGER projects_version_update AFTER UPDATE ON projects
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION bump_table_version();

CREATE CONSTRAINT TRIGGER project_repositories_version AFTER INSERT OR DELETE ON project_repositories
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION bump_table_version();
CREATE CONSTRAINT TRIGGER project_repositories_version_update AFTER UPDATE ON project_repositories
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION bump_table_version();

CREATE CONSTRAINT TRIGGER task_book_rows_version AFTER INSERT OR DELETE ON task_book_rows
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION bump_table_version();
CREATE CONSTRAINT TRIGGER task_book_rows_version_update AFTER UPDATE ON task_book_rows
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION bump_table_version();

CREATE CONSTRAINT TRIGGER board_moves_version AFTER INSERT OR DELETE ON board_moves
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION bump_table_version();
CREATE CONSTRAINT TRIGGER board_moves_version_update AFTER UPDATE ON board_moves
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION bump_table_version();

CREATE CONSTRAINT TRIGGER project_tokens_version AFTER INSERT OR DELETE ON project_tokens
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION bump_table_version();
CREATE CONSTRAINT TRIGGER project_tokens_version_update AFTER UPDATE ON project_tokens
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION bump_table_version();

CREATE CONSTRAINT TRIGGER project_placements_version AFTER INSERT OR DELETE ON project_placements
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION bump_table_version();
CREATE CONSTRAINT TRIGGER project_placements_version_update AFTER UPDATE ON project_placements
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD IS DISTINCT FROM NEW)
    EXECUTE FUNCTION bump_table_version();
