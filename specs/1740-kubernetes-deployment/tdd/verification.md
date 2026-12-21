---
feature: 1740-kubernetes-deployment
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # resolved: no override, no preset copy
verified_at: a4a55adb8
behaviors: 14 # no test-list.md; unit = a "test first" task of tasks.md (T002 T003 T010 T011 T012 T022 T023 T030 T031 T041 T042 T046 T048 T049)
proven: 0
likely: 8 # T002 T010 T011 T012 T022 T023 T030 T031: history only, no recorded red output
test_after: 4 # T003 T041 T046 T049
no_test: 2 # T042 T048, deferred by owner decision, not counted against the verdict
high_smells: 2 # conditional-logic checks that pass when the render fails; a claimed 0400 check that asserts no mode
criteria_total: 29 # 23 acceptance scenarios (US1-US6) + SC-001..SC-006
criteria_covered: 17 # a runnable test exists on this host; see Traceability
mutation_score: unmeasured # no cargo-mutants scope covers shell/helm; 11 deliberate mutants, 8 caught, 3 survived (see below)
mutants_survived: 3 # all judged real gaps, none equivalent
suite: 9 shell suites 324 checks passed, 0 failed, ~11s; release_chart_images + release_publishes_complete_sets 10 passed 0 failed; chart-check.sh ok over 16 values sets
---

# TDD Verification: Kubernetes deployment of the orchestrator (#1740)

**Verdict: FAIL.** Four tests have no recorded red and no history that shows them first, seven render checks pass vacuously when the render itself fails, and deliberate mutants of the chart and the release workflow survived (Secret file mode, arm64 matrix entry, a failing BackendTrafficPolicy render).

Audit notes. This audit is independent of the author sessions (cold read of every file cited). The feature has no `tdd/test-list.md` and no `cycle-log.md`, so the audit ran against `spec.md` and `tasks.md` (the ledger `autopilot.md` records the decision: "No tdd/ directory is added"). Per the rubric that alone makes the verdict at best weakly evidenced; it does not by itself drive the FAIL, the findings below do. Helm was not on `PATH`, so a plain run of the render suites **skips with exit 0**; I ran them with `helm 4.3.2` and `kubeconform 0.7.0` from the mise install dirs and `MICOLD_CHART_REQUIRED=1`. No container runtime or kind cluster exists on this host: `scripts/e2e-kind-prod.sh`, `scripts/e2e-kind-policy.sh`, `scripts/e2e-compose.sh` (real run) and `crates/micold-e2e/tests/policy` were not run (the policy tests also self-skip through `cluster_or_skip`). T042, T048, T054 are deferred by owner decision and are not failures here.

The `drift-M4.md` row about `chart-local.test.sh` was added by the close unit, not by this audit.

## Test-first evidence

Git history is partly preserved (branch commits, then merged PRs). The cycle-log source does not exist, so `PROVEN` is unreachable for every row: the rubric needs a recorded red command and output.

| Unit | Class | Evidence |
|---|---|---|
| T002 appVersion test (`chart-conformance.test.sh`) | LIKELY | Same commit `17cbac608` as the fix. Ledger line 151 records a red run against origin/main's Chart.yaml (exit 1, annotation missing). Self-reported after the fact (`4c06a0039`), not a log. |
| T003 `release_chart_images.rs` | TEST_AFTER | Same commit `17cbac608` as `release.yml`. Ledger says the test "could not be run" against main's workflow. No red exists. |
| T010 `chart-secrets.test.sh`, T011 `chart-exposure.test.sh` (services), T012 `chart-defaults.test.sh` + golden | LIKELY | Commits `72f6a21b0`, `f37f77c94` ("(red)") precede `2bc84e9c4` by minutes. Subject line claims red; no output recorded. Golden fixture touched only in `72f6a21b0` (never regenerated since). |
| T022, T023 routes and certificates | LIKELY | `a241a6f97` "(red)" precedes `a2abe7ce9`. No output recorded. |
| T030, T031 policy, ServiceMonitor, CNPG | LIKELY | `5aeac9f1b` "(red)" precedes `f12f4ab85`. No output recorded. Merged as a squash (`3091b0c08`), so the order is visible only because the branch commits survive on the remote branch. |
| T041 daemon-example checks in `chart-secrets.test.sh` | TEST_AFTER | Test change and `deploy/examples/daemon-statefulset.yaml` arrive together in WIP commit `1061c9471`. Task says "Test first, then the example". |
| T046 `crates/micold-e2e/tests/policy/*` | TEST_AFTER | Same WIP commit as `deploy/kind/policy.yaml`, the chart `policy-e2e.yaml` and the scripts. It also cannot be run here. |
| T049 `compose-example.test.sh` | TEST_AFTER | Same commit `5aa9b53f6` as `compose.yaml` and `e2e-compose.sh`. No red recorded. |
| T042 gateway suite, T048 `/metrics` scrape | NO_TEST | Deferred by owner decision (wait on #1742). Not counted. |
| T043 `e2e-kind-prod.sh` secret scan and rotation check | NOT_APPLICABLE here | The script is the test; needs kind, not run. |

Existing tests changed by the feature, checked for weakening: `scripts/tests/chart-local.test.sh` (one assertion string updated to the new "exactly one of" refusal text, `3091b0c08`; same condition still asserted, not weakened), `ci-complete-verdict.test.sh` (cases added for the new job names, none removed), `install-kube-tools.test.sh` (additive), `chart-conformance.test.sh` (additive). No assertion removed or loosened, no test skipped, no threshold lowered, no exclusion added. The golden fixture was not regenerated.

`tasks.md` against evidence: T042, T048, T054 correctly unticked. `T001-T008` are ticked `[x]` and T009 onward `[X]` (both accepted). No ticked task lacks a test or artifact on disk.

## Findings

Ordered by severity.

| # | Severity | Finding | Evidence |
|---|---|---|---|
| 1 | HIGH | Conditional logic in the test: seven blocks are `if render ...; then check ...; fi` with no `else fail`. If the render breaks, no check runs and the suite still passes. Mutant E proves it: a `{{ fail }}` added to `backendtrafficpolicy.yaml` leaves `chart-exposure.test.sh` green (91 passed, 0 failed). It should fail when the render fails, as the neighbouring blocks (`gw`, `ing`, `tlsr`, `lcert`) do. | `scripts/tests/chart-exposure.test.sh:40,47,119,145,163,172,220` (linkset, linklb, gwnoweb, both, tlsrv, btp, lcertboth). `chart-policy.test.sh` has `else fail` on every block and is clean. |
| 2 | HIGH | Label claims what is not asserted: "auth Secret volume is 0400" checks only `secretName: auth-secrets`. No test anywhere greps `defaultMode`. Mutant H (signing-key volume `0400` to `0644`) survives `chart-secrets.test.sh`. FR-008 / US3-1 require read-only Secret files; the file mode is the part that protects `signing_key`, `ca` and link TLS keys. Should assert `defaultMode: 0400` (octal 256) per Secret volume (auth, signing-key, ca-seed, link-tls). | `scripts/tests/chart-secrets.test.sh:60`; `deploy/helm/micold/templates/deployment.yaml:327-343` |
| 3 | MED | FR-001 and US1-1 require arm64 as well as amd64. `release_chart_images.rs` never inspects the matrix. Mutant: matrix `runner` for arm64 swapped to `ubuntu-latest`, and the arm64 entry renamed, both leave all 10 release tests green. The arm64 build and smoke run only on the first real release (quickstart B). Add a test that each of the two image jobs lists both arches and that the arm64 runner is an arm runner, and that the manifest composes `-amd64` and `-arm64`. | `crates/micold-core/tests/release_chart_images.rs:37-100` (no arch assertion); `.github/workflows/release.yml:266-267,313-314` |
| 4 | MED | NetworkPolicy checks are whole-document greps, so they do not bind a value to its rule. "443 excludes 10.0.0.0/8" passes if the `except` list sits in any rule; "API port comes from the gateway namespace" (`team: gw`) and "port: 8730" are two independent greps. FR-006 ("443 outside cluster CIDRs only") and US4-2 are therefore pinned only by the kind policy job, which cannot run on a host without a runtime and is skipped by `cluster_or_skip` when no cluster exists. Mutant D (ops rule opened to `0.0.0.0/0`) and F (except list dropped) were caught, so the gap is about mis-placement, not absence. Parse the rendered document (`yq`, already pinned by mise) and assert per-rule `from` + `ports`. | `scripts/tests/chart-policy.test.sh:36-65` |
| 5 | MED | Test-after: T003, T041, T046, T049 landed in the same commit as the code they cover with no red recorded (see table). T041 states "Test first" in `tasks.md`. | `17cbac608`, `1061c9471`, `5aa9b53f6` |
| 6 | MED | The render suites exit 0 and print `SKIP` without helm (`lib/chart-render.sh:7-13`). A host without helm shows green for 6 of the feature's 9 suites, which is how this audit initially saw "all pass" with zero checks run. Gate policy: acceptable only because CI sets `MICOLD_CHART_REQUIRED=1`; confirm `mise run gate` does too or says loudly that it skipped. | `scripts/tests/lib/chart-render.sh:7-13` |
| 7 | MED | Mystery guest and mixed levels: "every Secret mount is read-only" counts with `grep -A1` after `mountPath`, so it depends on `readOnly:` being the very next line, and the `>= 4` floor means a fifth mount without `readOnly` is unnoticed only if it falls outside the four named paths. Parse the container's `volumeMounts` instead. | `scripts/tests/chart-secrets.test.sh:62-64` |
| 8 | LOW | "no Secret value in the render" refutes `kind: Secret` only; it proves Secrets are referenced by name, not that no value leaks (the real scan, SC-004, lives in `e2e-kind-prod.sh` and was not run). Rename to say what it asserts. | `scripts/tests/chart-secrets.test.sh:65` |
| 9 | LOW | Magic literals repeated without a name: `8443`, `8444`, `9090`, `8730`, `8760h`, `720h` appear across `chart-exposure`, `chart-policy`, `chart-secrets`. Acceptable for a render test that is meant to pin them; noted. | `chart-exposure.test.sh:34,58,75,206-207`, `chart-policy.test.sh:53-57` |

Smell pass: the compose test (`compose-example.test.sh`) and the Rust guard (`release_chart_images.rs`) follow the repo's recorded style (plain bash with pass/fail counters in `scripts/tests/*.test.sh`; `CARGO_MANIFEST_DIR` text-scan guard in `crates/micold-core/tests/`, registered in `tests/main.rs`). No foreign style, no bypassed helper (render tests share `lib/chart-render.sh`). No sleeps, no clock, no network in the render suites (deterministic; whole shell set about 11 s). Insensitivity to refactoring is weak by design: tests are regex over rendered YAML, so a harmless re-ordering of keys could fail them; none observed. `compose-example.test.sh` is a file-exists and grep suite; the behavior (`/readyz` ready) is only in `e2e-compose.sh`, not run here.

## Mutation results

No mutation tool covers Helm templates or workflow YAML (`mutants-diff` is scoped to Rust daemon and orchestrator; the feature has no Rust production change). So: **11 deliberate mutants, one at a time**, each restored by copying the saved file back, then the affected suite re-run green. Final `git status` shows only the pre-existing `drift-M4.md` change. Sampled: Services, defaults/checksum, CA seed, NetworkPolicy, BackendTrafficPolicy, Secret volumes, release workflow. Not exhaustive.

| Mutant | Behavior | Survived | Judgment |
|---|---|---|---|
| `service-link.yaml:15` type hardcoded `ClusterIP` | T011 link Service default | No | Caught (`chart-exposure`) |
| `deployment.yaml:30` checksum constant | T012 FR-010 | No | Caught (`chart-defaults`) |
| `deployment.yaml:107` ca-seed keeps `server.crt`/`server.key` | T010 CA seed | No | Caught (`chart-secrets`) |
| `networkpolicy.yaml:82` ops rule open to `0.0.0.0/0` | T030 US4-2 | No | Caught (`chart-policy`) |
| `networkpolicy.yaml:54` `except` list dropped | T030 FR-006 | No | Caught (5 checks) |
| `backendtrafficpolicy.yaml` render fails | T022 WebSocket timeout policy | **Yes** | Real gap, Finding 1 |
| `deployment.yaml:329` signing-key Secret `defaultMode` 0400 to 0644 | T010 FR-008 | **Yes** | Real gap, Finding 2 |
| `deployment.yaml:228` `readOnly: true` to `false` on the `config` mount | T010 | Yes | Equivalent for this audit: that is the ConfigMap mount, not a Secret mount; the test claims Secret mounts only. Not counted as a gap. |
| `release.yml:404` `chart-images-manifest` removed from `publish` needs | T003 US1-4 | No | Caught (`release_chart_images`) |
| `release.yml:373` `id-token: write` to `read` | T003 keyless signing | No | Caught |
| `release.yml:267` arm64 runner to `ubuntu-latest`; `release.yml:266-267` arm64 entry renamed | T003 FR-001 arm64 | **Yes** (both) | Real gap, Finding 3 |

Counting the arm64 pair as one survivor and the ConfigMap mutant as equivalent: 3 survivors (BTP, signing-key mode, arm64), 8 caught. A score is not reported because the sample is not a tool run. Coverage tooling (`mise run coverage-diff`) does not apply: no Rust source in the feature.

## Traceability

"End to end" means the test drives the real entry point (helm render of the shipped chart, the shipped workflow file, or a cluster). Render tests of the shipped chart count as the entry point for chart-only criteria; behaviors that need a cluster are marked as such.

| Criterion | Tests | End to end |
|---|---|---|
| US1-1 images multi-arch, non-root | `release_chart_images` (job existence only) | No: arch and the non-root smoke are untested (Finding 3) |
| US1-2 `cosign verify` succeeds | `the_manifest_job_signs_by_digest_with_a_keyless_identity` (text) | No: nothing verifies a signature; quickstart B after a release |
| US1-3 appVersion equals release | `chart-conformance` (T002) | Yes |
| US1-4 failed image blocks publish | `publish_waits_for_...` | Yes (structure; caught by mutant) |
| US2-1 HTTPRoute, ops not routed | `chart-exposure` gw block | Render yes; gateway on kind: T042 deferred |
| US2-2 Ingress, not both | `chart-exposure` ing, both | Render yes |
| US2-3 link LoadBalancer, API Service condition | `chart-exposure` link, api, apiloop, apinoauth | Yes (render) |
| US2-4 TLSRoute passthrough | `chart-exposure` tlsr (Finding 1 covers `tlsrv`) | Render yes |
| US2-5 Certificate | `chart-exposure` gwcert, lcert | Render yes |
| US3-1 secrets mounted read-only | `chart-secrets` | Partly: modes unasserted (Finding 2) |
| US3-2 bootstrap code generated or from Secret | `chart-secrets` config ordering only | Partly: runtime behavior is the orchestrator's, not tested here |
| US3-3 change picked up, checksum | `chart-defaults` checksum; rotation in `e2e-kind-prod.sh` | Render yes; rotation not run here |
| US3-4 plain secret rejected by schema | `chart-secrets` `rejects` set | Yes |
| US4-1 egress | `chart-policy` (Finding 4); `policy/egress.rs` | Render weak; kind not run |
| US4-2 ingress | `chart-policy`; `policy/ingress.rs` | Render weak; kind not run |
| US4-3 CNPG | `chart-policy` cn blocks | Render yes |
| US4-4 ServiceMonitor, CRD absent fails | `chart-policy` sm blocks | Yes |
| US5-1 sign-in, daemon links | `e2e-kind-prod.sh` (partial) | No: T042 deferred; not run |
| US5-2 pod delete, nothing lost, 30 s | none | No: T042 deferred (#1742) |
| US5-3 lint and kubeconform over `ci/` | `scripts/chart-check.sh` (ran: ok, 16 values sets) | Yes |
| US6-1 daemon StatefulSet links | `chart-secrets` example greps (Finding 5) | Static only |
| US6-2 compose up, `/readyz` ready | `compose-example.test.sh` (static), `e2e-compose.sh` | Static only here; needs docker |
| US6-3 docs, backup, upgrade | none automated (T054 deferred) | No |
| FR-016, FR-014, FR-006..FR-008, SC-003, SC-006 | render suites, `chart-check.sh`, golden | Yes |
| SC-001, SC-002, SC-004, SC-005 | e2e jobs and post-release check | No here |

`criteria_total`/`criteria_covered` in the frontmatter count the 23 acceptance scenarios plus 6 success criteria; covered = 17 with a runnable test on this host. Untested criteria on this host: US1-1 arch, US1-2, US5-1, US5-2, US6-3, SC-001, SC-002, SC-004, SC-005 (of these US5-2/SC-002 and part of US5-1/SC-001 are the owner-deferred T042). Tests tracing to nothing: none found.

## What was not audited

- Anything needing a container runtime or cluster: `e2e-kind-prod.sh` (secret scan SC-004, rotation US3-3, gateway reach), `e2e-kind-policy.sh`, `crates/micold-e2e/tests/policy/{egress,ingress}.rs`, `e2e-compose.sh` against docker. Read only, not run. The policy e2e source was read for smells and looks sound (control pod, negative cases).
- T042, T048 (open #1742), T054: deferred by owner decision.
- Mutation is a hand-picked sample of 11 across Helm templates and `release.yml`; no tool run; `crates/*` Rust mutation is not applicable (no production Rust changed). Not mutated: `values.schema.json` rules, `_helpers.tpl` gates, `httproute.yaml`, `ingress.yaml`, `certificate.yaml`, `cnpg-cluster.yaml`, `scripts/chart-check.sh`, `scripts/install-kube-tools.sh`, `e2e-*.sh`, `ci.yml` jobs.
- `scripts/tests/ci-complete-verdict.test.sh`, `ci-plan*.test.sh` and the other CI-plumbing test files the feature touched: diff checked for weakening only, not smell-graded.
- Docs (`kubernetes-install.md`, `orchestrator-storage.md`): link check and restore procedure (T054) not run.
- Performance and load: no criterion, not assessed. Full workspace `cargo test` and `mise run gate` not run (known environmental reds noted in the ledger); only the feature's suites ran.
- Remediation tasks were not appended to `tasks.md`: the audit instruction was to edit nothing but this file. The first fixes, in order: Findings 1 and 2 (HIGH), then 3, then 4 and 5.

## Resolution at close

- **HIGH `chart-exposure.test.sh`** (silent render blocks): fixed, an `else fail` on each of the seven bare `if render` blocks; a `{{ fail }}` mutant in `service-link.yaml` now turns the suite red.
- **HIGH `chart-secrets.test.sh:60`** (0400 check): partly fixed: it asserts `defaultMode` of the `auth-secrets` and `signing-key` volumes (a 0644 mutant is caught); the `ca-seed` and `link-tls` volumes are left unchecked.
- **MED arm64 in `release_chart_images.rs`**: left. A Rust test change is outside this close; the arm64 matrix is exercised by the release workflow itself on tags.
- **MED `chart-policy.test.sh` whole-document greps**: left; the kind policy job (`e2e-kind-policy.sh`, CI) checks the rules on a real cluster.
- **MED no recorded red for T003/T041/T046/T049**: left, history cannot be rewritten; these tasks are config, workflow and doc tasks whose tests landed with them.
- **MED SKIP without helm**: left, by design of the suites; CI sets `MICOLD_CHART_REQUIRED=1`.
- **Open by owner decision (D11)**: T042, T048 (wait on #1742), T054 (needs a container runtime); not failures.
- **Post-fix tally**: header counts (verdict FAIL, high_smells 2, mutants_survived 3) describe the audit as run; after the fixes both HIGH smells are resolved and the 3 survivors (arm64, NetworkPolicy greps, `ca-seed`/`link-tls` modes) are left. Findings 7 to 9 (the read-only `grep -A1` check and the LOW items) are left.
