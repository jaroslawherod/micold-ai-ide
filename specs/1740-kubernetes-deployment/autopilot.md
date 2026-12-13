# Autopilot ledger — #1740 kubernetes-deployment

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Kubernetes deployment of the orchestrator (issue #1740, scope as rewritten 2026-12-07); labels: effort:high, flow:feature
- **Kind**: feature
- **Effort**: high
- **Supervised**: no
- **Issue**: #1740
- **Worktree branch**: feat/1740_triage-kubernetes-deployment
- **Started**: 2026-12-08
- **Phase**: close (T042, T048, T054 open per D11; #1740 stays open)
- **Next step**: merge the close PR; then a later small unit finishes T042/T048/T054 after #1742 merges (owner, D11); #1740 stays open

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2293 | Design | merged | f1439b894644badddebf8946292d7603f596dca0 |
| #2323 | M1 | merged | 129e3214b0652d088d4a87c16ab7b5c025ed7303 |
| #2334 | M2 | merged | 96ee8979a78637f479d17ea54448262bfb42fead |
| #2361 | M3 | merged | 03f61a8ce70bd0a9aa2ac7bfa452adb5c3eafa6c |
| #2498 | M4 | merged | 3091b0c08295f1313c5ca3c1cfb60bd70550673f |
| #2504 | M5 | merged | 7badca9b7b293ee8a850dbd3a4eaaa1e7b1da4f5 |
| #2508 | M6 | merged | 256cb6173fda929a4cd3700572ea08a464fe156f |
| #2510 | Close | open | |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T008 | full | Signed orchestrator and web images; appVersion follows release | #2323 | merged |
| M2 | T009–T020 | full | Link listener, secret files, CA seed, Services, checksum | #2334 | merged |
| M3 | T021–T029 | full | HTTPRoute, Ingress, TLSRoute, Certificates | #2361 | merged |
| M4 | T030–T037 | full | NetworkPolicy, ServiceMonitor, CloudNativePG | #2498 | merged |
| M5 | T038–T048, T058 (T042, T048 deferred, see Follow-ups) | full | kind prod and policy CI jobs, daemon example (needs #1742 at T042/T048) | #2504 | merged |
| M6 | T049–T053 (T054 open, see Follow-ups) | full | Compose example and user-guide docs | #2508 | merged |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | clarify | API Service port | 8080 -> targetPort orchestrator.api.port (8730) | agent-resolved | config.rs#api_addr, values.yaml |
| D2 | clarify | Link TLS | orchestrator terminates it (mTLS); passthrough only; Certificate issues server cert files | agent-resolved | config.rs#LinkListenerSettings |
| D3 | clarify | OCI chart publish | out of scope, later issue | agent-resolved | issue #1740 scope |
| D4 | clarify | FR-016 | kept | agent-resolved | values.yaml#orchestrator.api.bindAll |
| D5 | plan | Link LoadBalancer Service under defaults | renders only with `link.enabled` (default false); spec US2-3, FR-003, SC-006 corrected | agent-resolved | plan R6; constitution IV |
| D6 | plan | CA key from a Secret | init container copies it into the writable `<data_dir>/ca/` (a read-only mount breaks server.crt reissue); `link.enabled` needs `ca.secret` | agent-resolved | plan R3, R4; ca_files.rs |
| D7 | plan | Enrollment listener | port 8444, ClusterIP Service, default public URL the in-cluster Service name | agent-resolved | plan R7 |
| D8 | plan | SIGTERM drain and /metrics | owned by open #1742 (no SIGTERM code in the orchestrator today); M5 depends on it | agent-resolved | plan R11, Risks |
| D9 | plan | Link cert issuer | must chain to the orchestrator CA (daemon trusts only that CA); chart renders a CA Issuer over the CA Secret; FR-008 amended for the CA copy; ca-seed also deletes server.crt/key | agent-resolved | plan R3, R4; tls.rs, ca_files.rs |
| D10 | tasks | M2 size (12 tasks) | kept whole: US3 and US2-link share deployment.yaml, values, schema, helpers and link requires ca.secret; plan's six milestones kept. Daemon example moved from M6 to M5 (the gateway suite applies it); plan rows edited | agent-resolved | milestones.md rule 3; plan R12 |
| D11 | M5 | #1742 is still open: T042 and T048 depend on it (T038) | run M5 and M6 now without T042 and T048; leave both unticked and open on #1740 until #1742 merges, a later small unit finishes them; keep #1740 open. T038 is satisfied by this decision | owner | owner reply to the M5 dispatch (option 1) |
- M4 push: decided by user: rebase onto origin/main, push with "Local gate: scoped only, full gate left to CI" (`mise run gate` never started: build lock held by another worktree for 25+ minutes). Scoped chart tests after rebase: chart-policy 85, exposure 91, conformance 75, secrets 28, defaults 5, check 6 cases, daemon-pods 14, all pass (helm via `mise exec`); chart-local fails only on missing python yaml (same on main).
- M3 push: decided by user: rebase onto origin/main, rerun the full gate, push with "Local gate: scoped only (full gate red only on the known environmental failures: process::tests, unix 0700 file mode, git_credential, session_extras, supervisor, gh_token shims, daemon cold start and others), full gate left to CI". Rebased gate: GATE_EXIT=100, 94 FAILED, none in chart files, no Rust in the diff.
- M2 push: decided by user: record HEAD tree in autopilot-gate-ok and push with "Local gate: scoped only, full gate left to CI" (full gate red outside the diff: Rust tests untouched by this chart-only diff, and one script test red on origin/main).
- M1 push: decided by user: record HEAD tree in autopilot-gate-ok and push with "Local gate: scoped only, full gate left to CI" (full gate blocked by 2 process::tests failures that also fail on origin/main).

## T001 record (R1: what the new jobs copy)

`image`/`image-manifest` pattern: GHCR login by `docker login` (no login action), per-arch native
matrix pushing `:<version>-<arch>`, manifest job composing `:<version>` with `buildx imagetools
create`, `publish` `needs` the manifest job. New jobs copy that, with `scripts/chart-check.sh --image`
(env `MICOLD_ORCHESTRATOR_IMAGE`) as the orchestrator smoke and an inline equivalent for web. Both
Dockerfiles' last stages already set `USER 65532:65532`. The `release_*` tests are modules of
`crates/micold-core/tests/main.rs`: `cargo test -p micold-core --test main -- <name>` (tasks.md and
quickstart.md Verify lines corrected). Cosign: installer v4.1.4 by commit, `cosign-release: v3.1.5`
(installer checks the download against its bundled checksum).

## T009 record (facts for M2, T020 decision)

- `LinkListener::bind` loads cert, key and client CA eagerly (`orchestrator/config.rs` `LinkListenerSettings`, `link_listener.rs`): `link.enabled` requires `orchestrator.ca.secret` (schema rule).
- `[link_listener]` keys `listen`, `cert_file`, `key_file`, `client_ca_file` (`daemon_config/mod.rs` `LinkListenerConfig`); `signing_key_file` and `bootstrap_code_file` exist in `[auth]`; `ca_files.rs` keeps `ca/` with `server.crt`/`server.key` beside the CA.
- `config_snippet` in `enroll.rs` writes `[orchestrator] url` from the enroll URL origin (the enrollment listener), no link URL in the reply.
- SIGTERM: `platform/unix.rs` has a stop signal future; no drain constant found (drain is #1742), so the grace period stays 30 (Kubernetes default, not rendered).
- **T020 decision**: no `--link-url` flag. The daemon example sets `[orchestrator] url` to the link Service itself (documented in `docs/user-guide/kubernetes-install.md`). T020 ticked as the ledger record.
- M2 scope notes: `gateway.enabled`/`ingress.enabled` exist as booleans with the FR-016 schema rule; their other keys and templates are M3. `link.enabled` requires `link.tls.secret` until `certManager.link.enabled` exists (M3). `terminationGracePeriodSeconds` renders only when not 30, to keep the default render equal to the golden. helm/kubeconform were installed to the scratchpad with `scripts/install-kube-tools.sh` to run the render tests.

## T021 record (R8: public API paths)

- The API origin serves `/api/ws` (WebSocket) and `/auth/*`: `/auth/providers`, `/refresh`, `/logout`, `/local` (loopback only), `/start`, `/callback`, `/token`, `/link/start` (`auth_http.rs` ROUTES). The web client calls only `/auth/*` (`providers`, `start`, `token`, `refresh`, `logout`, `local`) and `/api/ws`; no other API-origin path. Routes: PathPrefix `/api` and `/auth` to the API Service, `/` to web.
- M3 decisions: `capabilityChecks` (default true) gates the CRD checks because `helm lint` has no `--api-versions`; `ci/exposure.yaml` sets it false and the render test turns the checks on with `--api-versions`. `certManager.link.caSecret` is a separate `tls` Secret (cert-manager's CA Issuer needs `tls.crt`/`tls.key`, the orchestrator seed has `ca.crt`/`ca.key`). `link.tls.secret` is optional with `certManager.link.enabled`.

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Review A M1 | 1 | M1 | f708a0e5b2a9809018abd15cbe4f1ba682174c7e | af3c17537225d94207c2fd12a85b05030009d591:f708a0e5b2a9809018abd15cbe4f1ba682174c7e | 1 important (web URL baked in: declined), 5 nits; no fix needed |
| Review B M1 | 1 | M1 | f708a0e5b2a9809018abd15cbe4f1ba682174c7e | af3c17537225d94207c2fd12a85b05030009d591:f708a0e5b2a9809018abd15cbe4f1ba682174c7e | CHANGES: 3 MAJOR: F2 fixed (prose only), F1 declined, F3 verified by me |
| Review spec | 1 | spec | b0022281af4f9512acd8d15410054a95e0c2f6b4 | f5c87062206a1a3efd7b7fee54dfaf260a39294b:b7a7f81b6677452b108c125e0d2a6a1a48823227 | CHANGES: 4 MAJOR (fixed) |
| Review spec | 2 | spec | b0022281af4f9512acd8d15410054a95e0c2f6b4 | 0a94e34ecebae8351951149633f644f461250fa0:b7a7f81b6677452b108c125e0d2a6a1a48823227 | CHANGES: 2 MAJOR (fixed) |
| Review plan | 1 | plan | (snapshot not recorded; fixes committed 66ffa433a) | n/a | CHANGES: 1 BLOCKER + 3 MAJOR + 3 MINOR (fixed) |
| Review plan | 2 | plan | 66ffa433a802a1014fdb90b2abef8f313a5a4a24 | 213fa89a22002ef77a9fbf4278b2c03cc49aa17d:66ffa433a802a1014fdb90b2abef8f313a5a4a24 | CHANGES: 3 MAJOR (fixed), full round (r1 snapshot missing) |
| Review plan | 3 | plan | 02c0324142c70005b93caac764619af6d362a10f | 4fac1c1665141e683cd7f000534258eabe83ad71:16fa53cd811bc6a3a6df6798681b166d804dfadc | CLEAN (2 MINOR scope-text, fixed prose only) |
| Review tasks | 1 | tasks | bdc2539a19cad9284380a739244f81d14e3d7c02 | d620d88aa0897cbe7cac928646c7c5e67b7b32cd:bdc2539a19cad9284380a739244f81d14e3d7c02 | CHANGES: 3 MAJOR (user-guide tasks per milestone, [P] same file, e2e suite paths) + 3 MINOR, all fixed (task text only, checked by me, prose only) |
| Review spec | 3 | spec | b0022281af4f9512acd8d15410054a95e0c2f6b4 | c09ba0d46385bc24cc2d0b6bebfb0079e86b1bf3 | CHANGES: 1 BLOCKER + 1 MAJOR, both from one failed edit (FR-016 text not saved); fixed and checked by grep, no round 4 |
| Review plan | 3 | plan | 02c0324142c70005b93caac764619af6d362a10f | 4fac1c1665141e683cd7f000534258eabe83ad71:16fa53cd811bc6a3a6df6798681b166d804dfadc | CLEAN |
| Review tasks (design) | 2 | 2293 | 262327e8306ad625814f51b8f46fe0601f6b9428 | d3b6cacf008e7cbe4bea48386607a97be957a76b:446a0831a11f29a74cafaec153dd05b723752578 | CLEAN (3 MINOR fixed, prose only) |
| Review A M1 | 2 | M1 | 1e1d7a93e1a3308656e8c0069b9db39f68c2b5be | f7934650ea29b65083c80a500b68ac227e5b3dd6:1e1d7a93e1a3308656e8c0069b9db39f68c2b5be | CLEAN (web URL decline stands) |
| Review B M1 | 2 | M1 | 1e1d7a93e1a3308656e8c0069b9db39f68c2b5be | f7934650ea29b65083c80a500b68ac227e5b3dd6:1e1d7a93e1a3308656e8c0069b9db39f68c2b5be | CHANGES: 2 MAJOR fixed (drift-M1.md, red evidence), see round 3 |
| Review B M1 | 3 | M1 | 1e1d7a93e1a3308656e8c0069b9db39f68c2b5be | f7934650ea29b65083c80a500b68ac227e5b3dd6:1e1d7a93e1a3308656e8c0069b9db39f68c2b5be | CLEAN (2 MINOR reworded, prose only) |
| Review A M2 | 1 | M2 | 031ab6f7ee553e3f18edd6eed82001750e72d4af | 7c626b5caf78464673372287642e0ce6b143b162:031ab6f7ee553e3f18edd6eed82001750e72d4af | CHANGES: 1 important (inline client_secret regex) fixed in fd8a958a0, nits fixed or declined; see round 2 |
| Review A M2 | 2 | M2 | 031ab6f7ee553e3f18edd6eed82001750e72d4af | 7c626b5caf78464673372287642e0ce6b143b162:031ab6f7ee553e3f18edd6eed82001750e72d4af | CLEAN (fix commit fd8a958a0 re-reviewed by sonnet; 1 MINOR regex hardening, accepted as a guard not a boundary) |
| Review B M2 | 1 | M2 | 031ab6f7ee553e3f18edd6eed82001750e72d4af | 7c626b5caf78464673372287642e0ce6b143b162:031ab6f7ee553e3f18edd6eed82001750e72d4af | CLEAN |
| Review A M3 | 1 | M3 | f04efd0c0cf10244cc521c2bdd31652575e8e799 | f8730e3e018e8d2bc8b23b447744b6df4887f066:66b8ede5b56abf5c4dba91b6d81559593e0d5ba6 | CHANGES: 1 MAJOR (empty route-host guard), 1 MAJOR (vacuous mount test), 2 MINOR (priority, kind-level CRD check), all fixed |
| Review A M3 | 2 | M3 | f04efd0c0cf10244cc521c2bdd31652575e8e799 | 30ea824f14889ff0115c20e92f1276552d33d1db:f04efd0c0cf10244cc521c2bdd31652575e8e799 | CLEAN (fix diff re-reviewed by sonnet; 1 MINOR comment fixed, prose only) |
| Review B M3 | 1 | M3 | f04efd0c0cf10244cc521c2bdd31652575e8e799 | f8730e3e018e8d2bc8b23b447744b6df4887f066:66b8ede5b56abf5c4dba91b6d81559593e0d5ba6 | CHANGES: 1 MAJOR (stray evals files from a test run, restored), 1 MINOR; Verify passed (exposure 88 checks, chart-check ok); fix covered by round-2 re-review |
| Review B M3 | 2 | M3 | ef7b315ee3b9f105494879b96ff88923da40e355 | f970378bb05426a5604785547ba25d3d8a042265:ef7b315ee3b9f105494879b96ff88923da40e355 | CLEAN (sonnet; Verify: exposure 91 checks, chart-check ok 12 sets; no evals/ file in diff; plan drift none; run after rebase) |
| Review A M3 | 2 | M3 | ef7b315ee3b9f105494879b96ff88923da40e355 | f970378bb05426a5604785547ba25d3d8a042265:ef7b315ee3b9f105494879b96ff88923da40e355 | CLEAN |
| Review B M3 | 2 | M3 | ef7b315ee3b9f105494879b96ff88923da40e355 | f970378bb05426a5604785547ba25d3d8a042265:ef7b315ee3b9f105494879b96ff88923da40e355 | CLEAN |
| Review A M3 | 2 | M3 | 6f13fcf60e34b181939702013c255a0233e0a878 | f970378bb05426a5604785547ba25d3d8a042265:6f13fcf60e34b181939702013c255a0233e0a878 | CLEAN |
| Review B M3 | 2 | M3 | 6f13fcf60e34b181939702013c255a0233e0a878 | f970378bb05426a5604785547ba25d3d8a042265:6f13fcf60e34b181939702013c255a0233e0a878 | CLEAN |
| Review A M4 | 1 | M4 | 35e358a0f127765e089824770f79eafc3eee0cf0 | ed918c145116b4f44bc1907864044cf820a19a6e:d28b68aa5545cf2652df0c87006e2da62e992794 | CHANGES (opus): 1 BLOCKER (stale refusal text in chart-local test), 1 MAJOR (CNPG Cluster kept on uninstall), 3 MINOR; BLOCKER and MAJOR fixed in 55a9861d7, MINORs fixed or declined |
| Review A M4 | 2 | M4 | 35e358a0f127765e089824770f79eafc3eee0cf0 | b5c7ce891cba15c798c6f269e168bd85e0ad2e84:35e358a0f127765e089824770f79eafc3eee0cf0 | CLEAN (sonnet; 1 MINOR message wording fixed after) |
| Review B M4 | 1 | M4 | 35e358a0f127765e089824770f79eafc3eee0cf0 | ed918c145116b4f44bc1907864044cf820a19a6e:d28b68aa5545cf2652df0c87006e2da62e992794 | CLEAN (sonnet; Verify: chart-policy 85 checks, chart-check ok 13 sets; drift in drift-M4.md; 1 MINOR enroll port hardcoded, declined, same as deployment.yaml and service-enroll.yaml) |
| Review B M4 (post-rebase) | 2 | M4 | 550362e528788590682c8813566aba70539ba9d4 | 57aa31a88a8a26cd513aea2c46010d07af55668e:8a1cf938a66e2008754f7b2072a1cb175207f8f2 | CLEAN (sonnet; rebase onto main with daemons.mode=pod; chart-policy 85, chart-daemon-pods 14; 1 MINOR README note on pod-mode daemons not selected by policy, fixed prose only) |
| Review A M4 | 3 | 2498 | 8f4456dfc6aaff77753fc6bfbdaf928bf7e3281b | a234c5704db58ade59ff7e2be6faf83722637e41:8f4456dfc6aaff77753fc6bfbdaf928bf7e3281b | CLEAN (opus, full round: snapshot stale after rebase; 3 MINOR left: two weak greps in chart-policy.test.sh lines 37/41, docs omit namespaceSelector for networkPolicy.database; listed in Follow-ups) |
| Review B M4 | 3 | 2498 | 550362e528788590682c8813566aba70539ba9d4 | 57aa31a88a8a26cd513aea2c46010d07af55668e:8a1cf938a66e2008754f7b2072a1cb175207f8f2 | CLEAN (sonnet post-rebase; head differs from PR head only in the ledger) |
| Review A M4 | 3 | M4 | 8f4456dfc6aaff77753fc6bfbdaf928bf7e3281b | a234c5704db58ade59ff7e2be6faf83722637e41:8f4456dfc6aaff77753fc6bfbdaf928bf7e3281b | CLEAN (opus full round after rebase; 3 MINOR left, see Follow-ups) |
| Review B M4 | 3 | M4 | 550362e528788590682c8813566aba70539ba9d4 | 57aa31a88a8a26cd513aea2c46010d07af55668e:8a1cf938a66e2008754f7b2072a1cb175207f8f2 | CLEAN (sonnet post-rebase; head differs from PR head only in the ledger) |
| Review A M5 | 1 | M5 | 0035f9066298014751d7e8628a25559cecd3bafe | 4bc5e13c546df0a62d1adaeab4298894bb1bf7e4:9a1d6ebe42179b79e1c2bf2dba70e05bb5a728d5 | CHANGES (opus): 1 MAJOR vacuous env scan (distroless has no env), 1 MINOR port-80 assertion; fixed in 48234d7b9; five unproven spots judged OK as written |
| Review B M5 | 1 | M5 | 0035f9066298014751d7e8628a25559cecd3bafe | 4bc5e13c546df0a62d1adaeab4298894bb1bf7e4:9a1d6ebe42179b79e1c2bf2dba70e05bb5a728d5 | CHANGES (sonnet): 2 MAJOR (no drift-M5.md; same env scan), 1 MAJOR trap exit status found by A; fixed; unproven spots judged OK |
| Review A+B M5 fix diff | 2 | M5 | 0035f9066298014751d7e8628a25559cecd3bafe | 3776f7ff4ef89b5208dcffb701f527ef2ec612b4:48234d7b948c6d28fb38b6463453871a28cde727 | CHANGES (sonnet): 1 MAJOR drift-M5 paths not literal, fixed and plan-drift.sh prints no drift; 2 MINOR (env marker guard, error text) fixed; env scan and trap fixes confirmed; no round 3 (limit rule: prose/guard fixes only) |
| Review A+B M5 ci-plan-miss fix | 3 | 2504 | 8cc882156c1c649b09b26821da422fb3545574c3 | 0886c23120981244656f1e900d0f1285ab62581e:8cc882156c1c649b09b26821da422fb3545574c3 | CLEAN (sonnet; red CI: ci-plan-miss maps the two new job names to kube; 1 MINOR long case line left) |
| Review A M5 | 3 | 2504 | 5ea63ac9584d329791e3f0fbee31663b4c17067b | e79f8741369b6f806cd65fecaf951446820f69e1:5ea63ac9584d329791e3f0fbee31663b4c17067b | CHANGES (sonnet, fix diff since 48234d7b9): 1 MAJOR drift-M5 lacks ci-plan-miss row, 1 MINOR env marker; fixed in 045113b49 |
| Review A M5 | 4 | 2504 | 045113b499d28ab2261c77039bc8344e9714c9dd | e79f8741369b6f806cd65fecaf951446820f69e1:045113b499d28ab2261c77039bc8344e9714c9dd | CLEAN (sonnet, fix diff 045113b49; plan-drift clean, RUST_LOG marker verified by helm template) |
| Review B M5 | 3 | 2504 | 5ea63ac9584d329791e3f0fbee31663b4c17067b | e79f8741369b6f806cd65fecaf951446820f69e1:5ea63ac9584d329791e3f0fbee31663b4c17067b | CHANGES (sonnet, fix diff since 48234d7b9): 1 MAJOR drift-M5 lacks ci-plan-miss row, 1 MINOR env marker; fixed in 045113b49 |
| Review B M5 | 4 | 2504 | 045113b499d28ab2261c77039bc8344e9714c9dd | e79f8741369b6f806cd65fecaf951446820f69e1:045113b499d28ab2261c77039bc8344e9714c9dd | CLEAN (sonnet, fix diff 045113b49; plan-drift clean, RUST_LOG marker verified by helm template) |
| Review A M5 | 4 | M5 | 045113b499d28ab2261c77039bc8344e9714c9dd | e79f8741369b6f806cd65fecaf951446820f69e1:045113b499d28ab2261c77039bc8344e9714c9dd | CLEAN (sonnet, fix diff 045113b49 after round 3 CHANGES; plan-drift clean, RUST_LOG marker verified) |
| Review B M5 | 4 | M5 | 045113b499d28ab2261c77039bc8344e9714c9dd | e79f8741369b6f806cd65fecaf951446820f69e1:045113b499d28ab2261c77039bc8344e9714c9dd | CLEAN (sonnet, fix diff 045113b49 after round 3 CHANGES; plan-drift clean, RUST_LOG marker verified) |
| Review A+B M5 fix diff | 3 | M5 | 045113b499d28ab2261c77039bc8344e9714c9dd | e79f8741369b6f806cd65fecaf951446820f69e1:045113b499d28ab2261c77039bc8344e9714c9dd | CLEAN (sonnet, 045113b49: round 2 and 3 findings fixed and confirmed) |
| Review A+B M5 ci-plan-miss fix | 4 | 2504 | a0655281e4d47ca7f08563661683e7e1048e4c34 | bdb19ecba51a79efe23b36150fcd4fb28cc33b86:a0655281e4d47ca7f08563661683e7e1048e4c34 | CLEAN (sonnet, fresh reviewer, diff 8cc882156..HEAD plus ci-plan-miss mapping and test) |
| Review A+B M5 ci-plan-miss fix | 4 | M5 | a0655281e4d47ca7f08563661683e7e1048e4c34 | bdb19ecba51a79efe23b36150fcd4fb28cc33b86:a0655281e4d47ca7f08563661683e7e1048e4c34 | CLEAN (sonnet, fresh reviewer, diff 8cc882156..HEAD plus ci-plan-miss mapping and test) |
| Review A M6 | 1 | M6 | 734406a9b8ce0470b3288df0dd1cedf4e8c4ac8d | 6c0c2aab371c59873748980869dedd079c9c5267:734406a9b8ce0470b3288df0dd1cedf4e8c4ac8d | CHANGES (opus): 1 MAJOR pg_restore --no-owner, 2 MINOR; fixed in 806fe121b393ef49825b0ebab9d672f1a178aa37 |
| Review B M6 | 1 | M6 | 734406a9b8ce0470b3288df0dd1cedf4e8c4ac8d | 6c0c2aab371c59873748980869dedd079c9c5267:734406a9b8ce0470b3288df0dd1cedf4e8c4ac8d | CLEAN (sonnet; plan drift clean) |
| Review A+B M6 fix diff | 2 | M6 | 806fe121b393ef49825b0ebab9d672f1a178aa37 | 42e1ed464c4cb6a411f51854ab93a077e17dc52f:806fe121b393ef49825b0ebab9d672f1a178aa37 | CLEAN (sonnet; F1-F3 fixes confirmed) |
| Review A M6 | 1 | 2508 | 734406a9b8ce0470b3288df0dd1cedf4e8c4ac8d | 6c0c2aab371c59873748980869dedd079c9c5267:734406a9b8ce0470b3288df0dd1cedf4e8c4ac8d | CHANGES (opus): 1 MAJOR pg_restore --no-owner, 2 MINOR; fixed in 806fe121b393ef49825b0ebab9d672f1a178aa37 |
| Review B M6 | 1 | 2508 | 734406a9b8ce0470b3288df0dd1cedf4e8c4ac8d | 6c0c2aab371c59873748980869dedd079c9c5267:734406a9b8ce0470b3288df0dd1cedf4e8c4ac8d | CLEAN (sonnet; plan drift clean) |
| Review A+B M6 fix diff | 2 | 2508 | 806fe121b393ef49825b0ebab9d672f1a178aa37 | 42e1ed464c4cb6a411f51854ab93a077e17dc52f:806fe121b393ef49825b0ebab9d672f1a178aa37 | CLEAN (sonnet; F1-F3 fixes confirmed) |
| Review A M6 | 2 | 2508 | 178a926979088ec90b6f5a4f97f6310d5e8683dd | 7a8cfcb181c1e4ad29f3a361fce366baf37d423e:178a926979088ec90b6f5a4f97f6310d5e8683dd | CLEAN (sonnet; fix diff F1-F3 confirmed; 1 MINOR: double blank line in e2e-compose.sh, not fixed) |
| Review A M6 | 2 | M6 | 178a926979088ec90b6f5a4f97f6310d5e8683dd | 7a8cfcb181c1e4ad29f3a361fce366baf37d423e:178a926979088ec90b6f5a4f97f6310d5e8683dd | CLEAN (sonnet; fix diff F1-F3 confirmed; 1 MINOR: double blank line in e2e-compose.sh, not fixed) |
| Review B M6 | 2 | 2508 | b7e32fe54801b97ba2ce4f1447de67f22b868090 | 7a8cfcb181c1e4ad29f3a361fce366baf37d423e:b7e32fe54801b97ba2ce4f1447de67f22b868090 | CLEAN (sonnet; fix diff conforms, bash -n ok; 1 MINOR: compose() defined after trap, not fixed) |
| Review B M6 | 2 | M6 | b7e32fe54801b97ba2ce4f1447de67f22b868090 | 7a8cfcb181c1e4ad29f3a361fce366baf37d423e:b7e32fe54801b97ba2ce4f1447de67f22b868090 | CLEAN (sonnet; fix diff conforms, bash -n ok; 1 MINOR: compose() defined after trap, not fixed) |
| Review A close | 1 | close | 37eb52b453401fe72f50a53c6abbfddee33f3ac0 | 8a7e298fe2a0b9641dbe689935df06325ff47375:37eb52b453401fe72f50a53c6abbfddee33f3ac0 | CLEAN (sonnet; MINORs fixed, prose only) |
| Review B close | 1 | close | 37eb52b453401fe72f50a53c6abbfddee33f3ac0 | 8a7e298fe2a0b9641dbe689935df06325ff47375:37eb52b453401fe72f50a53c6abbfddee33f3ac0 | CLEAN (sonnet; MINORs fixed, prose only) |
| Review A close | 1 | 2510 | 37eb52b453401fe72f50a53c6abbfddee33f3ac0 | 8a7e298fe2a0b9641dbe689935df06325ff47375:37eb52b453401fe72f50a53c6abbfddee33f3ac0 | CLEAN (sonnet; MINORs fixed, prose only) |
| Review B close | 1 | 2510 | 37eb52b453401fe72f50a53c6abbfddee33f3ac0 | 8a7e298fe2a0b9641dbe689935df06325ff47375:37eb52b453401fe72f50a53c6abbfddee33f3ac0 | CLEAN (sonnet; MINORs fixed, prose only) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| spec | Review spec r1 | F5-F7 MINOR | fixed in prose, not declined |
| M1 | Review A | web image bakes ws://127.0.0.1:8730 | pre-existing Dockerfile.web behaviour, outside M1 (FR-001 publishes the image); runtime URL belongs to the web Deployment milestone |
| M1 | Review B F1 | no tdd/ cycle-log | the 1740 design has no tdd/ test-list or cycle-log (the repo's tdd-profile exists) (no test-list); tests are first by task order (T002/T003 before T006/T007). Review B r2 did not accept this alone (tests and implementation share commit ea2d45de5), so red evidence was produced: with origin/main's Chart.yaml, `scripts/tests/chart-conformance.test.sh` exits 1 (`appVersion ... lacks the '# x-release-please-version' annotation`); with origin/main's release.yml the `release_chart_images` test could not be run (`build-lock.sh` waited on another worktree's build past 240 s), but it asserts the three image jobs that main's release.yml lacks. Green: ledger gate run, 10 passed. No tdd/ directory is added. |
| M1 | Review B r2 F2 | (see row above) | red evidence produced for the chart half only |
| M1 | Review B r2 F3 (MINOR) | web image URL | stands; follow-up listed below |

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- **T054 left open (M6)**: its kind-cluster rehearsal (quickstart section A on kind, a restore of the database dump and the CA key from the backup section of orchestrator-storage.md) needs a container runtime; this host has none and no CI job rehearses the backup section. Done here: the docs link check (`scripts/tests/links.test.sh` skips without lychee; page-checks and documentation-set pass). Run it with T042/T048 on a host with kind, and fix what fails. The commands in the backup section were checked by reading against the chart templates and orchestrator-ca.md only.
- The compose example is render-checked (`scripts/tests/compose-example.test.sh`) but its `docker compose up` run is CI's `compose-example` job, on demand (run-e2e label); first real run is on the M6 PR if labelled.

<Defects found outside this flow's work, scope deliberately cut, etc. Copied into the handoff.>

- **Deferred (D11, owner): T042 and T048, depend on open #1742** (SIGTERM drain, `/metrics`). T042: `crates/micold-e2e/tests/gateway/main.rs` + `[[test]] gateway` (sign-in via the fake IdP, daemon enrolled and linked through the in-cluster Services using `deploy/examples/daemon-statefulset.yaml`, a structured session over `/api/ws`, orchestrator pod delete, nothing lost, clients back within 30 s; SC-002, US5-2). `scripts/e2e-kind-prod.sh` already runs it when the directory exists and passes `MICOLD_E2E_HOST`, `MICOLD_E2E_GATEWAY_URL`, `MICOLD_E2E_GH_SECRET`, `MICOLD_E2E_ENROLL_TOKEN`. T048: the `/metrics` scrape check in that suite. A later small unit finishes both after #1742 merges; #1740 stays open until then; the close unit and handoff must list them.

- Web image `Dockerfile.web` bakes `EXPO_PUBLIC_ORCHESTRATOR_URL=ws://127.0.0.1:8730/api/ws`; release.yml passes no build arg. The web Deployment milestone must set the URL (Review A and B r2: decline stands for M1).
- Review A M4 r3 MINORs, not fixed (a fix would change the reviewed head): scripts/tests/chart-policy.test.sh:37 and :41 greps match more than they claim ("orchestrator policy selects the orchestrator pod" matches metadata.labels; "egress allows DNS over TCP" matches any `protocol: TCP`); README and user guide say `cidr or podSelector` for networkPolicy.database but namespaceSelector alone is accepted.
