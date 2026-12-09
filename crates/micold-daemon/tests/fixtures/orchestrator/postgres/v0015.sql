-- Schema version 15 seed (#1951 M1): version 14's rows with the local-mode columns filled.
-- Never edited once shipped: the chain test upgrades a database seeded with it to the newest schema.
INSERT INTO daemons VALUES ('default','d1','host','alpha',81,'["fs"]','online',100,'u1');
INSERT INTO projects VALUES ('default','p1','d1','proj','/srv/proj','u1',101);
INSERT INTO sessions VALUES ('default','s1','d1','p1','u1',102);
INSERT INTO users VALUES ('default','u1','Ada','owner',103,NULL,117);
INSERT INTO identities VALUES ('default','github','42','u1','ada@example.org',1);
INSERT INTO invites VALUES ('default','i1','ih','viewer','bob@example.org','u1',104,204,NULL,NULL);
INSERT INTO bootstrap VALUES ('default','ch',105,106);
INSERT INTO refresh_tokens VALUES ('default','rh','u1','f1',107,207,NULL,'bh');
INSERT INTO cert_serials VALUES ('default','0a','d1',108,208);
INSERT INTO cert_revocations VALUES ('default','0b',109,'superseded');
INSERT INTO enrollments (tenant_id, token_hash, token_id, created_by, created_at, expires_at, label, bound_daemon_id, redeemed_daemon_id, redeemed_at, revoked_at) VALUES ('default','eh','t1','u1',110,210,'edge box',NULL,'d1',111,NULL);
INSERT INTO enrolled_daemons VALUES ('default','d1',111,'t1','0a',208,NULL,NULL);
INSERT INTO audit_log (tenant_id, at, actor, action, target, detail) VALUES ('default',112,'u1','login','u1','{}');
INSERT INTO imports VALUES ('default','registry.json','sha256:00',113);
INSERT INTO github_tokens VALUES ('default','8f9c2b0e-1d2a-4c3b-9e4f-5a6b7c8d9e0f','acme','acme-org',114,'u1');
INSERT INTO project_tokens VALUES ('default','remote:github.com/acme-org/app','8f9c2b0e-1d2a-4c3b-9e4f-5a6b7c8d9e0f','u1');
INSERT INTO project_registry VALUES ('default','remote:github.com/acme-org/tool','tool','https://github.com/acme-org/tool.git','main','Ada','ada@example.org','u1','["SECRET_PROBE"]','{"connection":{"site":"https://acme.atlassian.net","project_key":"TOOL","email":"ada@example.org"},"base_url":"https://jira.example.org"}','Fix {issue_title} on {branch}');
INSERT INTO project_placements VALUES ('default','remote:github.com/acme-org/tool','d1','/srv/tool','u1');
INSERT INTO project_setup VALUES ('default','d1','p1','mise install','u1');
INSERT INTO env_notices VALUES ('default','d1','["AWS_SECRET"]');
INSERT INTO migrations VALUES ('default','6b1f0c3e-2a4d-4e5f-8a9b-0c1d2e3f4a5b','d1','confirmed','["remote:github.com/acme-org/tool"]','daemon-d1',0,'u1');
INSERT INTO upstream_credentials VALUES ('default','2b7e1c0a-3d4f-4a5b-8c6d-7e8f9a0b1c2d','metrics','https://mcp.example.com/mcp','{"kind":"header","name":"Authorization","scheme":"Bearer"}',115,'u1');
INSERT INTO project_upstreams VALUES ('default','remote:github.com/acme-org/app','2b7e1c0a-3d4f-4a5b-8c6d-7e8f9a0b1c2d');
INSERT INTO local_links VALUES ('default','lh',116,716,NULL,118);
INSERT INTO task_book_rows VALUES ('default','d1','t1','p1','remote:github.com/acme-org/tool','/srv/proj','','running',false);
INSERT INTO daemon_boots VALUES ('default','d1','boot-1');
INSERT INTO handover_notes VALUES ('default','d1','t1','8f9c2b0e-1d2a-4c3b-9e4f-5a6b7c8d9e0f','acme','["metrics"]');
