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
CREATE INDEX row_changes_latest ON row_changes (version);

CREATE TRIGGER queue_tasks_row_insert AFTER INSERT ON queue_tasks
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (NEW.tenant_id, 'queue_tasks', NEW.id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER queue_tasks_row_update AFTER UPDATE ON queue_tasks
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (NEW.tenant_id, 'queue_tasks', NEW.id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER queue_tasks_row_delete AFTER DELETE ON queue_tasks
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (OLD.tenant_id, 'queue_tasks', OLD.id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER task_blocks_row_insert AFTER INSERT ON task_blocks
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (NEW.tenant_id, 'task_blocks', NEW.task_id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER task_blocks_row_update AFTER UPDATE ON task_blocks
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (NEW.tenant_id, 'task_blocks', NEW.task_id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER task_blocks_row_delete AFTER DELETE ON task_blocks
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (OLD.tenant_id, 'task_blocks', OLD.task_id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER task_settings_row_insert AFTER INSERT ON task_settings
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (NEW.tenant_id, 'task_settings', NEW.task, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER task_settings_row_update AFTER UPDATE ON task_settings
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (NEW.tenant_id, 'task_settings', NEW.task, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER task_settings_row_delete AFTER DELETE ON task_settings
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (OLD.tenant_id, 'task_settings', OLD.task, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER task_prs_row_insert AFTER INSERT ON task_prs
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (NEW.tenant_id, 'task_prs', NEW.task, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER task_prs_row_update AFTER UPDATE ON task_prs
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (NEW.tenant_id, 'task_prs', NEW.task, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER task_prs_row_delete AFTER DELETE ON task_prs
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (OLD.tenant_id, 'task_prs', OLD.task, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER task_plans_row_insert AFTER INSERT ON task_plans
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (NEW.tenant_id, 'task_plans', NEW.task_id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER task_plans_row_update AFTER UPDATE ON task_plans
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (NEW.tenant_id, 'task_plans', NEW.task_id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER task_plans_row_delete AFTER DELETE ON task_plans
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (OLD.tenant_id, 'task_plans', OLD.task_id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER task_decisions_row_insert AFTER INSERT ON task_decisions
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (NEW.tenant_id, 'task_decisions', NEW.task_id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER task_decisions_row_update AFTER UPDATE ON task_decisions
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (NEW.tenant_id, 'task_decisions', NEW.task_id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER task_decisions_row_delete AFTER DELETE ON task_decisions
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (OLD.tenant_id, 'task_decisions', OLD.task_id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER task_flows_row_insert AFTER INSERT ON task_flows
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (NEW.tenant_id, 'task_flows', NEW.task_id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER task_flows_row_update AFTER UPDATE ON task_flows
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (NEW.tenant_id, 'task_flows', NEW.task_id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER task_flows_row_delete AFTER DELETE ON task_flows
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (OLD.tenant_id, 'task_flows', OLD.task_id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER task_hand_offs_row_insert AFTER INSERT ON task_hand_offs
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (NEW.tenant_id, 'task_hand_offs', NEW.task_id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER task_hand_offs_row_update AFTER UPDATE ON task_hand_offs
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (NEW.tenant_id, 'task_hand_offs', NEW.task_id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER task_hand_offs_row_delete AFTER DELETE ON task_hand_offs
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (OLD.tenant_id, 'task_hand_offs', OLD.task_id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER task_steps_row_insert AFTER INSERT ON task_steps
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (NEW.tenant_id, 'task_steps', NEW.task_id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER task_steps_row_update AFTER UPDATE ON task_steps
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (NEW.tenant_id, 'task_steps', NEW.task_id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER task_steps_row_delete AFTER DELETE ON task_steps
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (OLD.tenant_id, 'task_steps', OLD.task_id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER step_reports_row_insert AFTER INSERT ON step_reports
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (NEW.tenant_id, 'step_reports', NEW.task_id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER step_reports_row_update AFTER UPDATE ON step_reports
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (NEW.tenant_id, 'step_reports', NEW.task_id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER step_reports_row_delete AFTER DELETE ON step_reports
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (OLD.tenant_id, 'step_reports', OLD.task_id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER units_row_insert AFTER INSERT ON units
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (NEW.tenant_id, 'units', NEW.id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER units_row_update AFTER UPDATE ON units
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (NEW.tenant_id, 'units', NEW.id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER units_row_delete AFTER DELETE ON units
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (OLD.tenant_id, 'units', OLD.id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER pr_monitors_row_insert AFTER INSERT ON pr_monitors
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (NEW.tenant_id, 'pr_monitors', NEW.id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER pr_monitors_row_update AFTER UPDATE ON pr_monitors
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (NEW.tenant_id, 'pr_monitors', NEW.id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER pr_monitors_row_delete AFTER DELETE ON pr_monitors
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (OLD.tenant_id, 'pr_monitors', OLD.id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER pr_monitor_units_row_insert AFTER INSERT ON pr_monitor_units
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (NEW.tenant_id, 'pr_monitor_units', NEW.monitor_id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER pr_monitor_units_row_update AFTER UPDATE ON pr_monitor_units
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (NEW.tenant_id, 'pr_monitor_units', NEW.monitor_id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

CREATE TRIGGER pr_monitor_units_row_delete AFTER DELETE ON pr_monitor_units
BEGIN
    INSERT INTO row_changes (tenant_id, table_name, changed_id, version)
        VALUES (OLD.tenant_id, 'pr_monitor_units', OLD.monitor_id, (SELECT COALESCE(MAX(version), 0) + 1 FROM row_changes))
        ON CONFLICT (tenant_id, table_name, changed_id) DO UPDATE SET version = excluded.version;
END;

-- The periodic queries that pick few rows of a table that grows with finished tasks.
CREATE INDEX task_plans_unposted ON task_plans (tenant_id) WHERE posted_version < plan_version;
CREATE INDEX queue_tasks_by_phase ON queue_tasks (tenant_id, phase);
