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

CREATE TRIGGER queue_tasks_version_insert AFTER INSERT ON queue_tasks
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'queue_tasks', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER queue_tasks_version_update AFTER UPDATE ON queue_tasks
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'queue_tasks', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER queue_tasks_version_delete AFTER DELETE ON queue_tasks
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (OLD.tenant_id, 'queue_tasks', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER task_blocks_version_insert AFTER INSERT ON task_blocks
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'task_blocks', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER task_blocks_version_update AFTER UPDATE ON task_blocks
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'task_blocks', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER task_blocks_version_delete AFTER DELETE ON task_blocks
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (OLD.tenant_id, 'task_blocks', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER task_settings_version_insert AFTER INSERT ON task_settings
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'task_settings', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER task_settings_version_update AFTER UPDATE ON task_settings
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'task_settings', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER task_settings_version_delete AFTER DELETE ON task_settings
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (OLD.tenant_id, 'task_settings', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER task_prs_version_insert AFTER INSERT ON task_prs
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'task_prs', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER task_prs_version_update AFTER UPDATE ON task_prs
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'task_prs', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER task_prs_version_delete AFTER DELETE ON task_prs
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (OLD.tenant_id, 'task_prs', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER task_plans_version_insert AFTER INSERT ON task_plans
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'task_plans', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER task_plans_version_update AFTER UPDATE ON task_plans
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'task_plans', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER task_plans_version_delete AFTER DELETE ON task_plans
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (OLD.tenant_id, 'task_plans', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER task_flows_version_insert AFTER INSERT ON task_flows
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'task_flows', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER task_flows_version_update AFTER UPDATE ON task_flows
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'task_flows', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER task_flows_version_delete AFTER DELETE ON task_flows
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (OLD.tenant_id, 'task_flows', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER task_decisions_version_insert AFTER INSERT ON task_decisions
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'task_decisions', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER task_decisions_version_update AFTER UPDATE ON task_decisions
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'task_decisions', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER task_decisions_version_delete AFTER DELETE ON task_decisions
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (OLD.tenant_id, 'task_decisions', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER task_hand_offs_version_insert AFTER INSERT ON task_hand_offs
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'task_hand_offs', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER task_hand_offs_version_update AFTER UPDATE ON task_hand_offs
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'task_hand_offs', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER task_hand_offs_version_delete AFTER DELETE ON task_hand_offs
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (OLD.tenant_id, 'task_hand_offs', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER task_steps_version_insert AFTER INSERT ON task_steps
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'task_steps', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER task_steps_version_update AFTER UPDATE ON task_steps
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'task_steps', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER task_steps_version_delete AFTER DELETE ON task_steps
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (OLD.tenant_id, 'task_steps', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER step_reports_version_insert AFTER INSERT ON step_reports
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'step_reports', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER step_reports_version_update AFTER UPDATE ON step_reports
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'step_reports', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER step_reports_version_delete AFTER DELETE ON step_reports
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (OLD.tenant_id, 'step_reports', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER messages_version_insert AFTER INSERT ON messages
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'messages', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER messages_version_update AFTER UPDATE ON messages
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'messages', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER messages_version_delete AFTER DELETE ON messages
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (OLD.tenant_id, 'messages', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER message_state_version_insert AFTER INSERT ON message_state
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'message_state', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER message_state_version_update AFTER UPDATE ON message_state
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'message_state', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER message_state_version_delete AFTER DELETE ON message_state
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (OLD.tenant_id, 'message_state', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER units_version_insert AFTER INSERT ON units
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'units', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER units_version_update AFTER UPDATE ON units
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'units', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER units_version_delete AFTER DELETE ON units
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (OLD.tenant_id, 'units', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER worker_pods_version_insert AFTER INSERT ON worker_pods
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'worker_pods', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER worker_pods_version_update AFTER UPDATE ON worker_pods
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'worker_pods', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER worker_pods_version_delete AFTER DELETE ON worker_pods
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (OLD.tenant_id, 'worker_pods', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER pr_monitors_version_insert AFTER INSERT ON pr_monitors
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'pr_monitors', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER pr_monitors_version_update AFTER UPDATE ON pr_monitors
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'pr_monitors', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER pr_monitors_version_delete AFTER DELETE ON pr_monitors
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (OLD.tenant_id, 'pr_monitors', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER pr_monitor_units_version_insert AFTER INSERT ON pr_monitor_units
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'pr_monitor_units', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER pr_monitor_units_version_update AFTER UPDATE ON pr_monitor_units
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'pr_monitor_units', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER pr_monitor_units_version_delete AFTER DELETE ON pr_monitor_units
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (OLD.tenant_id, 'pr_monitor_units', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER project_registry_version_insert AFTER INSERT ON project_registry
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'project_registry', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER project_registry_version_update AFTER UPDATE ON project_registry
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'project_registry', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER project_registry_version_delete AFTER DELETE ON project_registry
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (OLD.tenant_id, 'project_registry', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER room_backoff_version_insert AFTER INSERT ON room_backoff
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'room_backoff', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER room_backoff_version_update AFTER UPDATE ON room_backoff
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'room_backoff', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER room_backoff_version_delete AFTER DELETE ON room_backoff
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (OLD.tenant_id, 'room_backoff', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER coordinator_settings_version_insert AFTER INSERT ON coordinator_settings
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'coordinator_settings', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER coordinator_settings_version_update AFTER UPDATE ON coordinator_settings
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'coordinator_settings', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER coordinator_settings_version_delete AFTER DELETE ON coordinator_settings
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (OLD.tenant_id, 'coordinator_settings', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER coordinators_version_insert AFTER INSERT ON coordinators
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'coordinators', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER coordinators_version_update AFTER UPDATE ON coordinators
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'coordinators', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER coordinators_version_delete AFTER DELETE ON coordinators
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (OLD.tenant_id, 'coordinators', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER coordinator_runtime_version_insert AFTER INSERT ON coordinator_runtime
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'coordinator_runtime', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER coordinator_runtime_version_update AFTER UPDATE ON coordinator_runtime
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'coordinator_runtime', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER coordinator_runtime_version_delete AFTER DELETE ON coordinator_runtime
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (OLD.tenant_id, 'coordinator_runtime', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER coordinator_projects_version_insert AFTER INSERT ON coordinator_projects
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'coordinator_projects', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER coordinator_projects_version_update AFTER UPDATE ON coordinator_projects
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'coordinator_projects', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER coordinator_projects_version_delete AFTER DELETE ON coordinator_projects
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (OLD.tenant_id, 'coordinator_projects', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER projects_version_insert AFTER INSERT ON projects
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'projects', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER projects_version_update AFTER UPDATE ON projects
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'projects', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER projects_version_delete AFTER DELETE ON projects
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (OLD.tenant_id, 'projects', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER project_repositories_version_insert AFTER INSERT ON project_repositories
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'project_repositories', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER project_repositories_version_update AFTER UPDATE ON project_repositories
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'project_repositories', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER project_repositories_version_delete AFTER DELETE ON project_repositories
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (OLD.tenant_id, 'project_repositories', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER task_book_rows_version_insert AFTER INSERT ON task_book_rows
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'task_book_rows', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER task_book_rows_version_update AFTER UPDATE ON task_book_rows
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'task_book_rows', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER task_book_rows_version_delete AFTER DELETE ON task_book_rows
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (OLD.tenant_id, 'task_book_rows', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER board_moves_version_insert AFTER INSERT ON board_moves
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'board_moves', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER board_moves_version_update AFTER UPDATE ON board_moves
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'board_moves', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER board_moves_version_delete AFTER DELETE ON board_moves
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (OLD.tenant_id, 'board_moves', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER project_tokens_version_insert AFTER INSERT ON project_tokens
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'project_tokens', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER project_tokens_version_update AFTER UPDATE ON project_tokens
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'project_tokens', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER project_tokens_version_delete AFTER DELETE ON project_tokens
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (OLD.tenant_id, 'project_tokens', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER project_placements_version_insert AFTER INSERT ON project_placements
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'project_placements', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER project_placements_version_update AFTER UPDATE ON project_placements
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (NEW.tenant_id, 'project_placements', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;

CREATE TRIGGER project_placements_version_delete AFTER DELETE ON project_placements
BEGIN
    INSERT INTO table_versions (tenant_id, table_name, version) VALUES (OLD.tenant_id, 'project_placements', 1)
        ON CONFLICT (tenant_id, table_name) DO UPDATE SET version = version + 1;
END;
