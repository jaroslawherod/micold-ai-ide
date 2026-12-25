-- Schema version 38 seed (#2996): version 37's rows, and one row in each table of the workers' values.
-- Never edited once shipped: the chain test upgrades a database seeded with it to the newest schema.
INSERT INTO daemons VALUES ('default','d1','host','alpha',81,'["fs"]','online',100,'u1');
INSERT INTO projects VALUES ('default','p1','d1','proj','/srv/proj','u1',101);
INSERT INTO sessions VALUES ('default','s1','d1','p1','u1',102);
INSERT INTO users VALUES ('default','u1','Ada','owner',103,NULL);
INSERT INTO identities VALUES ('default','github','42','u1','ada@example.org',1);
INSERT INTO invites VALUES ('default','i1','ih','viewer','bob@example.org','u1',104,204,NULL,NULL);
INSERT INTO bootstrap VALUES ('default','ch',105,106);
INSERT INTO refresh_tokens VALUES ('default','rh','u1','f1',107,207,NULL);
INSERT INTO cert_serials VALUES ('default','0a','d1',108,208);
INSERT INTO cert_revocations VALUES ('default','0b',109,'superseded');
INSERT INTO enrollments (tenant_id, token_hash, token_id, created_by, created_at, expires_at, label, bound_daemon_id, redeemed_daemon_id, redeemed_at, revoked_at) VALUES ('default','eh','t1','u1',110,210,'edge box',NULL,'d1',111,NULL);
INSERT INTO enrolled_daemons VALUES ('default','d1',111,'t1','0a',208,NULL,NULL);
INSERT INTO audit_log (tenant_id, at, actor, action, target, detail) VALUES ('default',112,'u1','login','u1','{}');
INSERT INTO imports VALUES ('default','registry.json','sha256:00',113);
INSERT INTO github_tokens VALUES ('default','8f9c2b0e-1d2a-4c3b-9e4f-5a6b7c8d9e0f','acme','acme-org',114,'u1');
INSERT INTO project_tokens VALUES ('default','remote:github.com/acme-org/app','8f9c2b0e-1d2a-4c3b-9e4f-5a6b7c8d9e0f','u1');
INSERT INTO project_registry VALUES ('default','remote:github.com/acme-org/tool','tool','https://github.com/acme-org/tool.git','main','Ada','ada@example.org','u1','["SECRET_PROBE"]','{"connection":{"site":"https://acme.atlassian.net","project_key":"TOOL","email":"ada@example.org"},"base_url":"https://jira.example.org"}','Fix {issue_title} on {branch}','{"kind":"jira","github":{},"origin":"migrated","notice":"githubIssuesTurnedOff","noticeDismissed":false}',1,'{"limits":{"plan":1}}',1);
INSERT INTO project_placements VALUES ('default','remote:github.com/acme-org/tool','d1','/srv/tool','u1','r1');
INSERT INTO project_setup VALUES ('default','d1','p1','mise install','u1');
INSERT INTO env_notices VALUES ('default','d1','["AWS_SECRET"]');
INSERT INTO migrations VALUES ('default','6b1f0c3e-2a4d-4e5f-8a9b-0c1d2e3f4a5b','d1','confirmed','["remote:github.com/acme-org/tool"]','daemon-d1',0,'u1');
INSERT INTO upstream_credentials VALUES ('default','2b7e1c0a-3d4f-4a5b-8c6d-7e8f9a0b1c2d','metrics','https://mcp.example.com/mcp','{"kind":"header","name":"Authorization","scheme":"Bearer"}',115,'u1');
INSERT INTO project_upstreams VALUES ('default','remote:github.com/acme-org/app','2b7e1c0a-3d4f-4a5b-8c6d-7e8f9a0b1c2d');
INSERT INTO local_links VALUES ('default','lh',116,716,NULL);
INSERT INTO task_book_rows VALUES ('default','d1','t1','p1','remote:github.com/acme-org/tool','/srv/proj','','running',false);
INSERT INTO daemon_boots VALUES ('default','d1','boot-1');
INSERT INTO handover_notes VALUES ('default','d1','t1','8f9c2b0e-1d2a-4c3b-9e4f-5a6b7c8d9e0f','acme','["metrics"]');
INSERT INTO tracker_reports VALUES ('default','d1','remote:github.com/acme-org/tool',true,false);
INSERT INTO provisioned_daemons VALUES ('default','pd1','build box','kubernetes','{"kind":"kubernetes","image":"registry.example.org/daemon:1","storage_size":"10Gi","cpu_milli":2000,"memory_bytes":4294967296}','stopped','{"state":"stopped"}',1,NULL,NULL,'u1',117,118,NULL,NULL);
INSERT INTO provision_attempts VALUES ('default','pd1',1,119,120,'[]','last line','{}','ok');
INSERT INTO coordinators (tenant_id, id, name, creator, created_at) VALUES ('default','implicit','implicit',NULL,0);
INSERT INTO coordinators (tenant_id, id, name, creator, created_at) VALUES ('default','c1','api','client:owner',122);
INSERT INTO coordinator_projects VALUES ('default','c1','remote:github.com/acme-org/tool');
INSERT INTO units VALUES ('default','8f9c2b0e-1d2a-4c3b-9e4f-5a6b7c8d9e0f','remote:github.com/acme-org/tool','w1','implicit',2,'running',12,'d1',121,'s1','{"repositories":["api","web"],"harness":"api","sources":[]}',131,NULL,0,0,NULL,1,1,1);
INSERT INTO coordinator_runtime (tenant_id, coordinator_id, placement, state, cause, cause_detail, instance, attempts, series_started_at, running_since, session_id, last_briefing, unlinked_since, updated_at) VALUES ('default','c1','none','running',NULL,NULL,NULL,0,123,123,'s1','You are the coordinator "api".',NULL,123);
INSERT INTO coordinator_areas VALUES ('default','c1','d1','present',123);
INSERT INTO coordinator_area_backups VALUES ('default','c1','0123456789abcdef0123456789abcdef01234567',3,'\x010203',124,NULL,124);
INSERT INTO project_repositories VALUES ('default','remote:github.com/acme-org/tool','r1','tool','https://github.com/acme-org/tool.git','main',1,TRUE);
INSERT INTO placement_reservations VALUES ('default','6b1f0c3e-2a4d-4e5f-8a9b-0c1d2e3f4a5c','d1','implicit/remote:github.com/acme-org/tool/w2',125,245);
INSERT INTO project_settings_warnings VALUES ('default','remote:github.com/acme-org/tool','ignored:web:hooks','ignored_item','{"repository":"web","item":"hooks"}',126);
INSERT INTO messages VALUES ('default','9a8b7c6d-5e4f-4a3b-8c2d-1e0f9a8b7c6d','question',1,127,'c1','s2',NULL,'8f9c2b0e-1d2a-4c3b-9e4f-5a6b7c8d9e0f','r1',NULL,'Which base?','main or next','["main","next"]',NULL,NULL,NULL);
INSERT INTO message_state VALUES ('default','9a8b7c6d-5e4f-4a3b-8c2d-1e0f9a8b7c6d',128,NULL,NULL,NULL,NULL,NULL,1);
INSERT INTO queue_tasks VALUES ('default','5c4b3a29-1807-4f6e-9d5c-4b3a29180700','c1','remote:github.com/acme-org/tool','Fix login','Fix the login form',0,NULL,'queued',NULL,1,NULL,129,129,NULL,'todo',129,NULL,NULL,NULL,1,'tool',7,0,NULL,NULL,NULL,1,'[{"pr":"tool#12","head":"0123456789abcdef","checks":[{"name":"build","url":"https://ci.example.org/1"}]}]','{"tool#12":{"checks":{"0123456789abcdef":"2026-12-01T10:00:00Z"}}}',0,NULL,2,'Do it over',NULL,NULL,0,0,'{"project":"tool","missing":[{"item":"author"}]}',1,'failed','worker.pod.image',140,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,0);
INSERT INTO task_decisions VALUES ('default','2f1e0d9c-8b7a-4695-8f43-2e1d0c9b8a70','5c4b3a29-1807-4f6e-9d5c-4b3a29180700','reject_todo','u1','ann','Do it over','[{"repository":"tool","number":12,"head":"0123456789abcdef","result":"closed"}]',132,NULL,NULL,NULL,NULL,133,NULL);
INSERT INTO capacity_versions VALUES ('default',1);
INSERT INTO pr_monitors VALUES ('default','7d6c5b4a-3928-4170-8f6e-5d4c3b2a1908','c1','remote:github.com/acme-org/tool','tool',12,'open','failing',NULL,'["build"]','none','0123456789abcdef','https://github.com/acme-org/tool/pull/12','0123456789abcdef',2,NULL,130,130,130000,'[{"name":"build","url":"https://ci.example.org/1"}]','2026-12-01T10:00:00Z',NULL,'mergeable','blocked',0,0);
INSERT INTO pr_monitor_units VALUES ('default','7d6c5b4a-3928-4170-8f6e-5d4c3b2a1908','8f9c2b0e-1d2a-4c3b-9e4f-5a6b7c8d9e0f',1);
INSERT INTO board_versions VALUES ('default',1);
INSERT INTO board_moves VALUES ('default',1,'5c4b3a29-1807-4f6e-9d5c-4b3a29180700','plan','todo','start_failed',129);
INSERT INTO task_blocks VALUES ('default','5c4b3a29-1807-4f6e-9d5c-4b3a29180700','project_unselected',NULL,129);
INSERT INTO task_plans VALUES ('default','5c4b3a29-1807-4f6e-9d5c-4b3a29180700','Read the form, then fix it',1,129,'77',1,NULL,NULL,NULL);
INSERT INTO issue_approvals VALUES ('default','c1','s1','acme-org/tool',134);
INSERT INTO issue_unknowns VALUES ('default','c1','s1','6e340b9cffb37a989ca544e6bb780a2c78901d3fb33738768511a30617afa01d',135);
INSERT INTO capacity_refusals VALUES ('default','c1',130);
-- #2915 M1: a worker pod whose start just began, and a tenant that is not silenced.
INSERT INTO worker_pods (tenant_id, unit_id, coordinator, project, branch, worktree, task_id,
  start_id, state, step, created_at, updated_at) VALUES
  ('default', 'unit-pod', 'c1', 'remote:github.com/acme-org/tool', 'feat/x', 'x', 'task-pod',
   'start-1', 'starting', 'pod', 100, 100);
INSERT INTO room_backoff (tenant_id, step, quiet_until) VALUES ('default', 1, 400);
UPDATE queue_tasks SET holds_slot = 0, on_hold_at = 134, on_hold_by = '{"user":"u1","name":"ann"}', orders = 1;
UPDATE worker_pods SET resize = 'holding', resize_memory = '8Gi', failure = '{"kind":"out_of_memory"}', memory_peak = 4000, memory_peak_at = 136;
UPDATE coordinators SET last_user_prompt_at = 137;
INSERT INTO worker_evidence VALUES ('default','e1','remote:github.com/acme-org/tool','c1','unit-pod','task-pod','out_of_memory','killed at 4Gi','4Gi',137,2,136,138,'end:2026-12-25T10:00:00Z');
INSERT INTO worker_proposals VALUES ('default','q1','remote:github.com/acme-org/tool','memory',NULL,'8Gi','its build was killed','[]',0,NULL,NULL,'c1',NULL,'applying',NULL,NULL,NULL,139);
INSERT INTO worker_changes VALUES ('default','h1','remote:github.com/acme-org/tool','cpu',NULL,NULL,'2',NULL,NULL,NULL,'c1','u1','slow builds',140);
INSERT INTO worker_settings_writes VALUES ('default','remote:github.com/acme-org/tool','memory','h2','q1',NULL,'u1',141);
