---
feature: 3015-pod-network-policy
verdict: PASS_WITH_GAPS
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md
verified_at: 47e6c492a
test_list: none # audited against spec.md, by functional requirement
criteria_total: 20
criteria_covered: 20
criteria_waiting_for_ci: 6 # FR-002, FR-006, FR-007, FR-013, FR-015, FR-017: their cluster half
high_smells: 0
mutation_score: 14/15 # deliberate mutants, sampled; the survivor's case was added afterwards
suite: every suite of quickstart part A passes; micold-e2e unit tests 46 passed
---

# TDD verification: Limit what daemon pods can reach on the network

**Verdict: PASS_WITH_GAPS.** No high smell, two checks widened on purpose and no requirement without a test. The gaps: `r1` to `r3` and the local
stack's row L27 had not run on a cluster when this was written, and the red runs are recorded by the ledger's words, not by a cycle log.

The audit was made by the close unit, from the files, and not by the unit that wrote the tests. It was not a session apart from the
one that fixed finding 1.

## Test-first evidence

There is no test list and no cycle log, so nothing is `PROVEN`. The history shows each test in the commit of its code.

| Behaviour | Class | Evidence |
|---|---|---|
| Policy, exceptions, check, notes (T003 to T015) | LIKELY | ledger, gate *red before green*; `4d20a1a50`, `ca0a9a06c`, `e0aa0f6dd` hold test and chart together |
| Helmfile and local stack (T008, T017, T018) | LIKELY | ledger: 38 failing conditions before T018; `d50684c90`, `2f0024f0c` |
| Stand-ins (T002) | LIKELY | `4face4de0` holds test and script together |
| `d1`, `d2` | LIKELY | ledger: pass on Calico, fail with the policy deleted. Written after the chart, as tasks.md says |
| `r1` to `r3` | LIKELY | the faults seeded in their render twins, in `scripts/ci/ci-kind-checks.txt`; not seen green yet |
| Probe pods moved (T001) | NOT_APPLICABLE | behaviour unchanged |

**Changed existing tests.** `chart-conformance`, `chart-defaults`, `chart-provisioner` and the comparison with the base in `chart-local`
now render with `--skip-tests`. That takes the hooks of `helm test` out of what they compare, and in `chart-conformance` out of its
rules too; `chart-policy.test.sh` checks those hooks, their image, `readOnlyRootFilesystem` and `runAsNonRoot` (not the rest of their
security context). Two checks were widened on purpose: `local-stack-kind.test.sh` now lets the stack call `helm get values` and
`helm test` (held by the new `helm test` call and order case), and `chart-local.test.sh` allows `NetworkPolicy/micold-daemons` as a
difference (held by the case that the switch changes that one object). No assertion was removed.

## Findings

| # | Severity | Finding | State |
|---|---|---|---|
| 1 | MED | no case had an `endPort` equal to its `port`, so refusing such a range went unseen (`_daemon-policy.tpl`, `lt $end $port`) | fixed: *a range of one port is taken*, seen failing on the mutant |
| 2 | LOW | `d1` and `r1` each check many targets in one test | accepted: a cluster run costs minutes, and each assertion names its target |

## Deliberate mutants

One at a time in a separate worktree, which was removed. No mutation tool covers templates and shell.

| Mutant | Suite | Caught |
|---|---|---|
| the metadata range not blocked | chart-policy | yes, 6 |
| port 65536 accepted | chart-policy | yes, 2 |
| `endPort` equal to `port` refused | chart-policy | **no**; yes since finding 1 |
| ingress open | chart-policy | yes |
| `Egress` missing from `policyTypes` | chart-policy | yes |
| 8444 open without the enrolment listener | chart-policy | yes |
| the policy in the release's namespace | chart-policy | yes |
| a bad entry accepted while the policy is off | chart-policy | yes, 23 |
| the check passes after two failed tries | chart-policy | yes, 2 |
| failed tries not counted anew after a success | chart-policy | yes |
| the warning where no daemon pods are made | chart-policy | yes |
| the policy off in the local stack | chart-local | yes, 3 |
| the notes read as the verdict | local-stack-kind | yes, 4 |
| "not restricted" ends with status 0 | local-stack-kind | yes |
| the stand-ins' routes left behind | e2e-kind-outside | yes |

## Traceability

| Requirement | Without a cluster | On a cluster |
|---|---|---|
| FR-001, FR-005 | chart-policy | `d1` (Calico), `r1` |
| FR-007, FR-009 (exceptions) | chart-policy | `r1`, `r2` (waiting for CI) |
| FR-008 | chart-policy | — |
| FR-002, FR-003, FR-004 | chart-policy | `d1`, `r1` |
| FR-006 | — | `d1` (clone and push); `W1` to `W9`, `r1` |
| FR-010 to FR-012 | chart-policy (the pods' script and the printed command) | `d2`, `r3` |
| FR-013 | chart-policy (only the policy object differs) | `r2` |
| FR-014 | chart-policy (notes, old values) | — |
| FR-015, FR-016 | chart-local, helmfile, local-stack-kind | L27, S2 |
| FR-017 | helmfile (the fake GitHub's exception) | L16, L17, L26 before L27 deletes the policy; L18 on a new stack |
| FR-018, FR-019 | chart-policy (the guide's command is the notes'), local-stack-docs; the wording by review | — |
| FR-020 | chart-policy (search over the repository) | — |

No test traces to nothing.

## What was not audited

- `r1` to `r3`, `W1` to `W9` with the policy on, and L27: kind's own network enforces nothing in a cloud session (research R13).
- `d1` and `d2` on the real images; they ran with stand-in images. The older `egress` and `ingress` tests of the `policy` suite, whose
  probe pods moved, were compiled and not run.
- The mutants are a sample of 15, not a measure of the whole feature.
- No session with the real Claude API (FR-006): the workers suite uses its fakes.
