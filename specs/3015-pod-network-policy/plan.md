# Implementation Plan: Limit what daemon pods can reach on the network

**Branch**: `claude/project-thread-zrqqdd` | **Date**: 2026-12-25 | **Spec**: [spec.md](spec.md)

**Input**: [spec.md](spec.md); the *Plan* section of #3014 (M1, Decisions, Risks, the defaults of Q1 and Q2) is binding.

## Summary

The chart gets one more NetworkPolicy, with a switch and a list of exceptions of its own under `networkPolicy.daemons`. It selects the
daemon pods by the label they already carry, so no pod changes and none restarts. `helm test` tells whether the block is real, with one pod
that must fail and an ordinary one that must succeed before and after it. The local stack turns the policy on, takes the owner's choice from
a file in its data directory and runs the check at each start. No Rust product code, no CRD, no API and no web client change.

The design was tried on real kind clusters before it was written down: see [research.md](research.md), R5, R8 and R10.

## Technical Context

**Language/Version**: Helm templates (Helm 4.3.2, templates kept valid for Helm 3), Bash, the shell of busybox 1.37; Rust stable for the
end-to-end tests only

**Primary Dependencies**: none new. Kubernetes `networking.k8s.io/v1` NetworkPolicy; the images busybox (already the chart's), nginx-unprivileged
1.29-alpine (already in the policy environment) and `micold-fake-github` (the repository's)

**Storage**: none; the local stack reads one optional file of the owner in its data directory

**Testing**: `scripts/tests/*.test.sh` (render and stub tests), `crates/micold-e2e` suites `workers` and `policy` on kind, row L27 of
`scripts/e2e/e2e-kind-local.sh`

**Target Platform**: any Kubernetes cluster whose network enforces NetworkPolicy; kind's own network (since kind 0.24) and Calico are tested

**Project Type**: Helm chart, scripts, end-to-end tests, user guide

**Performance Goals**: the check answers within 3 minutes (20 s when enforced, 40 s when not, measured); a change applies within 1 minute

**Constraints**: no pod restarts; off by default; a CI shard stays under its cap of 25 minutes; small overlap with PR #3009

**Scale/Scope**: about 15 tasks; one PR at the end of the whole run

No NEEDS CLARIFICATION is left. One fact is settled by the tests: whether kind's network lets a pod reach its own node (R10 expects not).

## Constitution Check

*Checked before Phase 0 and again after Phase 1: no violation.*

- [x] **I. Test-First**: PASS. Each template, script and stand-in starts with a failing case in its suite; see *Test strategy*. The end-to-end
  tests use a real worker's pod, a real policy engine and real sockets; the fakes stand only for GitHub and for addresses outside.
- [x] **II. Multi-Session Support**: PASS. No state. One rule set keeps daemon pods, and so their sessions, from connecting to each other.
- [x] **III. Worktree Integration**: PASS. Worktrees are untouched; clone and push over HTTPS are tested with the policy on.
- [x] **IV. Kubernetes Runtime, User-Owned Data**: PASS. Only pods and a NetworkPolicy, in the user's cluster; nothing new is sent out. The
  containers outside the node are test stand-ins, not part of a stack.
- [x] **V. TypeScript + React Native Client, Rust Core**: PASS. Neither changes.
- [x] **VI. Linux Daemons, Web Client Reach**: PASS. Linux pods; no browser difference.
- [x] **VII. Documentation First-Class**: PASS. The install guide, the local stack's page and the chart's README change in the same PR.
- [x] **VIII. Reusable UI Component Foundation**: PASS. No UI. `ui-design` was not run: no planned path is under `apps/client/src`.
- [x] **IX. Standard, Domain-Named Layout**: PASS. Everything goes into existing folders; the policy is installed by the chart through the helmfile.

## Design

### D1. The policy (`templates/daemon-networkpolicy.yaml`, `templates/_daemon-policy.tpl`)

As [contracts/chart-values.md](contracts/chart-values.md). One object in `micold.provisionerNamespace`. The template file holds the object;
the helper file holds the fixed ranges, the value read that survives an old release (R6), the list of blocked ranges, the validation of
exceptions and their rules. DNS goes through the existing `micold.npPeer`, the orchestrator through `micold.selectorLabels` with the
release's namespace, so one and two namespaces render the same rule. `networkpolicy.yaml` and `micold.nodePortChecks` do not change.

### D2. The check (`templates/tests/daemon-policy-check.yaml`)

As [contracts/policy-check.md](contracts/policy-check.md). The three pods come from one loop, so "the same connection" is the same text.
The hooks render in every installation, so with the policy off the command fails and never passes for want of a test.

### D3. Notes, values and schema

`NOTES.txt` gets the warning and, with the policy on, the check's command ([contracts/policy-check.md](contracts/policy-check.md)). `values.yaml` gets `networkPolicy.daemons` with its comment, and
loses the sentence that kind's network does not enforce policies (FR-020). `values.schema.json` gets the closed shape.

### D4. The helmfile and the environments

- `local`: `local/micold.yaml` turns the policy on; the helmfile puts the owner's file over it and adds the fake GitHub's entry with `fakes`.
- `e2e-workers`: a state value `daemonPolicy: true` turns the policy on; its `fakes` add the fake GitHub's entry; `e2e/workers.yaml` sets
  `orchestrator.api.nodePort` (R9). The other suites' environments stay as they are, off.
- `policy`: `sessions: true` and `daemonPolicy: true`, so the policy sits in a sessions namespace of its own, with no exception. The
  provisioner stays off there: the suite makes the labelled pods itself.
- `prod/micold.yaml` does not change.

### D5. The local stack

As [contracts/local-stack.md](contracts/local-stack.md): `scripts/local-stack/local-stack-policy.sh`, a mise task beside
`local-stack-link`, and in `local-stack-kind.sh` the file's path, the exemption in the look at a directory without `layout`, and the call at
the end of the start.

### D6. Stand-ins and suites

- `scripts/e2e/e2e-kind-outside.sh` (new, sourced): `outside_up` and `outside_down` (R8), used by the policy and the workers scripts.
  `outside_up` makes a throwaway CA and the certificate for 203.0.113.10 with `openssl` and exports the CA's path as
  `MICOLD_E2E_OUTSIDE_CA`.
- Images: `e2e-kind-policy.sh` gets `daemon` and `fake-github` the way the workers runs do, through `build_image` and `e2e_image` (in CI
  the prebuilt ones of the `e2e-images` artifact, which the job loads already). The daemon image, which has `git`, runs the client pods
  that clone and push (with `sleep` as command); the fake GitHub image runs in the stand-in container, outside kind.
- Trust: a suite writes the CA into the pod with `kubectl exec -i` (a worker's pod takes no extra volume) and runs
  `git -c http.sslCAInfo=<that file>`. Connection tries from a real daemon pod use bash's `/dev/tcp` under `timeout`.
- `crates/micold-e2e/src/fleet/probe.rs`: the probe pods of `tests/policy/probe.rs`, moved so both suites use them.
  `crates/micold-e2e/src/fleet/outside.rs`: the stand-ins' addresses, and one clone and one push from a pod.
  `crates/micold-e2e/src/fleet/network_policy.rs`: the check's command as the release's notes print it, and the policy deleted and put back.
- `tests/workers/reach.rs`, on kind's own network:
  - `r1`: from the pod of a worker, of its coordinator and of a daemon a user added, every row of FR-004's table, each beside an ordinary pod that gets through; the
    named fake GitHub on its port and not on another, a second service not named; nothing opens a port of a worker's pod; clone and push over TLS
    to 203.0.113.10; what the pod's own node answers (R10).
  - `r2`: off and on again through `helm upgrade --reuse-values` with a coordinator and a worker running: the same pods and restart counts,
    open while off, refused within a minute after on; an exception added the same way opens its port and restarts nothing.
  - `r3`: the check with the policy on, deleted, not enforced (kind's network pods away for the moment, put back by a guard) and with the
    target unreachable (a policy that lets nobody in); each time the message, the exit status and the unchanged list of daemons.
- `tests/policy/daemons.rs`, on Calico, `pr` rows:
  - `d1`: a labelled and an ordinary pod against 203.0.113.10 on 443 and 8443, the database, another pod and the node; one clone and one push.
  - `d2`: the check passes, and says `NOT RESTRICTED` once the policy is deleted.
- `e2e-kind-local.sh`: row L27 in part a, just before L08 so that the other rows run with the policy: the first start printed the success; the
  policy is deleted and `local-stack-policy.sh` warns; the rerun of L08 brings it back and prints the success again.

### D7. Documentation

- `docs/user-guide/kubernetes-install.md`, *Restrict the network*: the copied values get `daemons.enabled: true`; a new part *Limit coordinator
  and worker pods* with what is allowed and blocked, how to name a service, the check and how to read it, what the policy does not stop
  (FR-018, FR-019), and the cases that need an exception: node-local DNS, an orchestrator reached at a private address or another port.
- `docs/user-guide/web-client.md`, the local stack: the file, the command and the three lines a start may print.
- `deploy/helm/micold/README.md`: the two values, the check, *Network policy*. `docs/development/kube-e2e.md`: the stand-ins and new rows.
- The five statements of FR-020, and any other a search for them finds.

## Requirements to design

| Requirement | Where | Tested by |
|---|---|---|
| FR-001 | D1, D3 | chart-policy: each switch alone, both, with node ports |
| FR-002 | R2, D1 | chart-policy: selector, namespace; r1 (three kinds of pods, an ordinary pod untouched) |
| FR-003 | D1 | chart-policy; r1 |
| FR-004 | contract chart-values | chart-policy: the exact rules, no UDP 443, no IPv6 range; r1, d1 |
| FR-005 | R3 | chart-policy: narrowed, extended and IPv6 `clusterCIDRs` |
| FR-006 | D1 | W1 to W9 and r1 (clone, push), d1 (clone, push) |
| FR-007, FR-008, FR-009 | R4 | chart-policy: each shape and each refusal; r1 (named port, other port, other service) |
| FR-010, FR-011 | D2, D3, D7 | chart-policy: the pods' script with a stand-in `nc`, four cases; the command taken from the notes with a stand-in `helm` (passes; `NOT RESTRICTED: a daemon pod`; a test pod does not start; does not finish: both print the line `THE TEST DID NOT WORK`, although the stand-in prints a NOTES block that holds the command, as Helm 3.18+ does), the same text in guide and README apart from the two names; hooks rendered with the policy and the provisioner off; r3, d2 |
| FR-012 | D2, R2 | chart-policy: hook annotations, labels; r3: a second run, the daemons unchanged |
| FR-013 | R2 | chart-policy: on and off, and with and without an exception, differ only in the policy; r2 (on, off, an exception added) |
| FR-014 | R6, D3 | chart-policy: defaults, values of an old release, the notes |
| FR-015, FR-016 | D5 | chart-local, helmfile and local-stack-kind suites; L27 |
| FR-017 | D4 | helmfile suite: both entries; every row of part a runs with it |
| FR-018, FR-019 | D7 | documentation gate and links; local-stack-docs suite for the command and the file |
| FR-020 | D3, D7 | a search in chart-policy.test.sh that finds none of the old statements |
| V-001 to V-006 | D6 | r1 to r3; d1 and r1; d1; `ci-kind-checks.txt`; the two chart suites; L27 |

## Test strategy

1. **Render and stub tests** (no cluster) carry the rules, the refusals, the notes, the check's logic, the local stack's order and the
   stand-ins' setup (`scripts/tests/e2e-kind-outside.test.sh`). They run on
   every pull request that touches these files and are written first, red, for each piece.
2. **Calico** on pull requests proves enforcement, the open 443 and the check in both directions.
3. **kind's own network** in the full set, and on a pull request that changes the workers files or a twin of their rows, proves the same
   from real daemon pods. This PR changes them, so it runs them all.
4. **Local stack** row L27.
5. No core unit, client, geometry or visual test: no such code changes.

The rows of the new tests: `pr|policy|daemons::d1…`, `pr|policy|daemons::d2…`, `pr|e2e-kind-local.sh|L27`, and `full|workers|reach::r1…` to `r3…`
with renders of chart-policy.test.sh as twins, each seen failing on its seeded fault: a fixed range left out, a label that changes the
template with the switch, and a check that passes after one failed try.

`scripts/ci/ci-e2e-map.txt` gets four lines, each `policy,workers`: `crates/micold-e2e/src/fleet/probe.rs`, `.../network_policy.rs`,
`.../outside.rs` and `scripts/e2e/e2e-kind-outside.sh`. The new templates get no line: product code may not
select a shard of the full set (`scripts/tests/ci-plan.test.sh`). `deploy/helm/*` already selects `policy`, which proves enforcement on
Calico, and a change to `chart-policy.test.sh`, the rows' twin, already runs `workers`.

## Risks

- **The workers shard's time.** r1 to r3 add some minutes to a cap of 25. If a run passes 20, `reach` moves to a shard of its own:
  `MICOLD_E2E_ARGS_workers`, set from the matrix as `tokens_args` is in `ci.yml`.
- **The local stack's start** grows by about 20 s, within L01's 300 s; a check that cannot work costs up to 3 minutes and then warns.
- **kind's network fails open**: its engine being down looks like no policy. r3 shows that the check sees it.
- **CI's network and the stand-ins**: the probe shows them on Docker 29 with Calico; on kind's own network they are seen first in CI.
- **PR #3009** may merge first: merge main, keep both sides (R12).

## Project Structure

### Documentation (this feature)

```text
specs/3015-pod-network-policy/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── chart-values.md
│   ├── policy-check.md
│   └── local-stack.md
└── tasks.md             # by /speckit-tasks
```

### Source Code (repository root)

```text
deploy/helm/micold/
├── templates/_daemon-policy.tpl               new
├── templates/daemon-networkpolicy.yaml        new
├── templates/tests/daemon-policy-check.yaml   new
├── templates/NOTES.txt, values.yaml, values.schema.json, README.md, ci/policy.yaml
deploy/helmfile.yaml.gotmpl
deploy/environments/{local/micold.yaml, e2e/workers.yaml}
deploy/kind/policy.yaml                        comment (FR-020)
scripts/local-stack/local-stack-policy.sh      new
scripts/local-stack/local-stack-kind.sh, mise.toml
scripts/e2e/e2e-kind-outside.sh                new
scripts/e2e/{e2e-kind-policy.sh, e2e-kind-workers.sh, e2e-kind-local.sh, e2e-inventory.txt}
scripts/ci/{ci-kind-checks.txt, ci-e2e-map.txt}
scripts/tests/{chart-policy, chart-local, helmfile, local-stack-kind, local-stack-docs}.test.sh
crates/micold-e2e/src/fleet/{probe.rs (moved), outside.rs (new), network_policy.rs (new), mod.rs}
crates/micold-e2e/tests/policy/{daemons.rs (new), main.rs, egress.rs, ingress.rs}
crates/micold-e2e/tests/workers/{reach.rs (new), main.rs}
docs/user-guide/{kubernetes-install.md, web-client.md}, docs/development/kube-e2e.md
```

**Structure Decision**: the chart, the scripts and the suites keep their layout. New files are used where PR #3009 edits the existing one.

## Complexity Tracking

| Violation | Why needed | Simpler alternative rejected because |
|---|---|---|
| One milestone of 22 tasks, over the task-size gate | the user asked for the whole run as one PR (ledger `input`), and a milestone is what one PR brings to `main` | several milestones need several PRs |
