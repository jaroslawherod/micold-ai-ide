# Tasks: Limit what daemon pods can reach on the network

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md),
[contracts/](contracts/), [quickstart.md](quickstart.md)

**Tests**: mandatory (Constitution I). Every render, script and stub case is written first and seen failing before the code that makes
it pass. The cluster tests (`d1`, `d2`, `r1` to `r3`) come after that code: `d1` and `d2` are each seen failing once with the policy
off, locally on Calico, where Docker starts. `r1` to `r3` cannot pass on kind's network in a cloud session, where nothing enforces the
policy (research R13): their red is the seeded fault of their render twins, and their green comes from CI.

**Rows**: a new check lands with its rows in `scripts/ci/ci-kind-checks.txt` in the same task (a `full` row names its twin in
`scripts/tests/chart-policy.test.sh` and the seeded fault each twin saw), so `scripts/tests/e2e-inventory.test.sh` stays green.

`chart/` below is `deploy/helm/micold/`, `e2e/` is `crates/micold-e2e/`.

## Phase 1: Setup

No task: no new project, dependency or tool.

## Phase 2: Foundational

- [X] T001 Move the probe pods of `e2e/tests/policy/probe.rs` to `e2e/src/fleet/probe.rs` (export in `e2e/src/fleet/mod.rs`; adapt
  `e2e/tests/policy/main.rs`, `egress.rs`, `ingress.rs`); behaviour unchanged, the existing `policy` tests are the check (plan D6).
- [X] T002 Red case first: `scripts/tests/e2e-kind-outside.test.sh` runs `outside_up` and `outside_down` with a stand-in container runtime
  (every address and its route, TLS and the two plain ports in the server's configuration, the certificate for 203.0.113.10 signed by the
  exported CA, nothing left after `outside_down`), and unit tests in `outside.rs` for the commands it sends into a pod. Then the
  stand-ins outside the cluster (research R8): `scripts/e2e/e2e-kind-outside.sh` (sourced; `outside_up`, `outside_down`; one
  container on kind's network holding 203.0.113.10, 172.31.255.10, 192.168.255.10, 100.64.0.10 and 169.254.169.254, a route per address
  in the node, TLS on 443 with a throwaway CA exported as `MICOLD_E2E_OUTSIDE_CA`, plain 80 and 8443, the fake GitHub image behind it)
  and `e2e/src/fleet/outside.rs` (the addresses; one clone and one push from a pod, CA written in with `kubectl exec -i`,
  `git -c http.sslCAInfo`).

## Phase 3: User Story 1 - A tricked agent cannot reach the private network (P1)

**Independent test**: with the policy on, a daemon-labelled pod reaches only DNS, the orchestrator and public 443; an ordinary pod
reaches the rest.

- [X] T003 [US1] Red render cases in `scripts/tests/chart-policy.test.sh`: each switch alone, both, with node ports; off by default;
  selector `micold.dev/daemon`, no ingress rule, one and two namespaces; exactly the rules of
  [contracts/chart-values.md](contracts/chart-values.md) (DNS 53 UDP+TCP, `link.port` and 8444 only when enabled, no orchestrator rule
  when neither; 443 TCP only, no UDP 443, no IPv6 range); `clusterCIDRs` narrowed, extended (no duplicate) and IPv6 (left out of
  `except`); empty `networkPolicy.dns` refused (FR-001 to FR-005).
- [X] T004 [US1] `chart/templates/_daemon-policy.tpl` (the five fixed ranges, the value read that survives a release without
  `networkPolicy.daemons`, the blocked list) and `chart/templates/daemon-networkpolicy.yaml`; `networkPolicy.daemons.enabled: false` and
  `exceptions: []` with comment in `chart/values.yaml`, closed shape in `chart/values.schema.json`, the case in `chart/ci/policy.yaml`.
  `templates/networkpolicy.yaml` and `micold.nodePortChecks` stay unchanged.
- [X] T005 [US1] Calico: `policy` environment of `deploy/helmfile.yaml.gotmpl` gets `sessions: true` and `daemonPolicy: true` (red case
  first in `scripts/tests/helmfile.test.sh`); `scripts/e2e/e2e-kind-policy.sh` builds the `daemon` and `fake-github` images
  (`build_image`, `e2e_image`) and calls `outside_up`/`outside_down`; `e2e/tests/policy/daemons.rs` (+ `mod` in `main.rs`) test `d1`: a
  labelled and an ordinary pod against 203.0.113.10:443 and :8443, the database, another pod and the node; one clone and one push; pin
  what the node answers (R10). Rows `pr|policy|daemons::d1…`. `scripts/ci/ci-e2e-map.txt`: `crates/micold-e2e/src/fleet/probe.rs`,
  `.../outside.rs`, `.../network_policy.rs` and `scripts/e2e/e2e-kind-outside.sh`, each `policy,workers` (no line for the templates).

## Phase 4: User Story 2 - The administrator names a service (P2)

**Independent test**: two services, one named; only that one, on that port, answers a daemon pod.

- [X] T006 [US2] Red cases in `scripts/tests/chart-policy.test.sh` for exceptions (FR-007 to FR-009): `cidr` (IPv4, IPv6), `podLabels`
  with and without `namespace`, ports as numbers and `{port, endPort?, protocol?}`; each refusal of
  [contracts/chart-values.md](contracts/chart-values.md) with the exact text `networkPolicy.daemons.exceptions[<n>]: <fault>` (no
  destination, both, `namespace` with `cidr`, no or empty `ports`, not a range, port outside 1 to 65535, `endPort` below `port`,
  protocol not `TCP`/`UDP`), refused with the policy off too; unknown key refused by the schema.
- [X] T007 [US2] Validation and one egress rule per entry in `chart/templates/_daemon-policy.tpl` and `daemon-networkpolicy.yaml`; the
  entry's shape in `chart/values.schema.json`; example in the comment of `chart/values.yaml`.
- [X] T008 [US2] Red cases in `scripts/tests/helmfile.test.sh`, then `deploy/helmfile.yaml.gotmpl`: state value `daemonPolicy: true` of
  `e2e-workers` only turns the policy on; with `fakes` on (as in `e2e-workers`) the helmfile **adds** `{podLabels:
  {app.kubernetes.io/name: fake-github}, namespace: <release namespace>, ports: [8080]}` after the other entries, and `policy` renders
  no exception (a case of its own); `deploy/environments/e2e/workers.yaml` sets `orchestrator.api.nodePort`
  (R9); the other suites' environments stay off.
- [ ] T009 [US2] kind's network: `scripts/e2e/e2e-kind-workers.sh` calls `outside_up`/`outside_down`;
  `e2e/tests/workers/reach.rs` (+ `mod` in `main.rs`) test `r1`: from a worker's, a coordinator's and a user-added daemon's pod every row
  of FR-004, each beside an ordinary pod that gets through (`/dev/tcp` under `timeout`); the named fake GitHub on 8080 and no other port,
  a second service not named; nothing opens a port of a worker's pod; clone and push over TLS to 203.0.113.10; pin the node's answer
  (R10). W1 to W9 stay green. Row `full|workers|reach::r1…` with its renders as twins, seen failing on a fixed range left out.

## Phase 5: User Story 3 - The administrator checks that the block is real (P2)

**Independent test**: the command passes when enforced, says `NOT RESTRICTED: a daemon pod` when not, and `THE TEST DID NOT WORK`
when the test failed.

- [X] T010 [US3] Red cases in `scripts/tests/chart-policy.test.sh` (FR-010 to FR-012): the four hooks of
  [contracts/policy-check.md](contracts/policy-check.md) render with the policy and the provisioner off, with their annotations, labels
  and limits; the pods' script with a stand-in `nc` (passes; daemon reaches; target unreachable; reachable before and not after); the
  command taken from the notes run with a stand-in `helm` that prints a NOTES block holding the command (passes; `NOT RESTRICTED: a
  daemon pod`; a test pod does not start; does not finish). The last two must print the whole line `THE TEST DID NOT WORK`
  (`grep -x`) and the verdict case must not; nothing else in the notes holds `NOT RESTRICTED: a daemon pod`. The command is the one the
  notes render for a release and a namespace of the test's own, run as it is printed; with these two names put in the place of `micold`
  the command in `docs/user-guide/kubernetes-install.md` and `chart/README.md` is the same text (green with T019).
- [X] T011 [US3] `chart/templates/tests/daemon-policy-check.yaml` (three pods from one loop) and the check's command from the
  contract, with `{{ .Release.Name }}` and `{{ .Release.Namespace }}` for its two names, in `chart/templates/NOTES.txt` (target on port 8080); no `--hide-notes` (Helm 4.3.2 has none).
- [X] T012 [US3] `d2` in `e2e/tests/policy/daemons.rs`: the check passes; with the policy deleted it prints
  `NOT RESTRICTED: a daemon pod`. Row `pr|policy|daemons::d2…`.
- [ ] T013 [US3] `r3` in `e2e/tests/workers/reach.rs`: the check with the policy on, deleted, not enforced (kind's network pods away,
  put back by a guard) and target unreachable (a policy that lets nobody in); each time the message, the exit status and the unchanged
  list of daemons. Row `full|workers|reach::r3…`, twin seen failing on a check that passes after one failed try.

## Phase 6: User Story 4 - On, off and upgrade without surprise (P2)

**Independent test**: an upgrade leaves the policy off with a warning; on and off restarts no pod.

- [X] T014 [US4] Red cases in `scripts/tests/chart-policy.test.sh` (FR-013, FR-014): warning in the notes exactly when the provisioner
  is on and `daemons.enabled` is not, none when on; values of an old release (no `networkPolicy.daemons`) render as off; on and off
  differ only in the policy object, and so do no exception and one exception (FR-013).
- [X] T015 [US4] The warning with the guide's section in `chart/templates/NOTES.txt`.
- [ ] T016 [US4] `r2` in `e2e/tests/workers/reach.rs`: off and on through `helm upgrade --reuse-values` with a coordinator and a worker
  running: same pods and restart counts, open while off, a new connection refused within 1 minute after on (SC-003); then an
  exception for a service of the test, added by the same `helm upgrade`: its named port opens within a minute, and again the same pods and
  restart counts. Row
  `full|workers|reach::r2…`, twin seen failing on a label that changes the pod template with the switch.

## Phase 7: User Story 5 - The local stack is protected from the start (P3)

**Independent test**: a start prints the check's success; the owner's file changes the choice and `git status` stays clean.

- [ ] T017 [US5] Red cases: `scripts/tests/chart-local.test.sh` (the overlay turns the policy on, nothing else differs),
  `helmfile.test.sh` (the owner's `networkPolicyFile` over `local/micold.yaml`, fake GitHub entry after the owner's),
  `local-stack-kind.test.sh` (file allowed before the first start, never written, path passed; an invalid file stops the start and leaves
  the running stack; check after the listener, status ignored, its line last; the four lines and exits of
  [contracts/local-stack.md](contracts/local-stack.md), `NOT RESTRICTED: a daemon pod` told apart with a stand-in output that holds the
  NOTES' command; off skips the check), `local-stack-docs.test.sh` (command and file named).
- [ ] T018 [US5] `deploy/environments/local/micold.yaml`, `deploy/helmfile.yaml.gotmpl` (`networkPolicyFile`),
  `scripts/local-stack/local-stack-policy.sh` (new; reads `helm get values -a`), `scripts/local-stack/local-stack-kind.sh` (path, the
  exemption of `network-policy.yaml` in the look at a directory without `layout`, the call at the end), task `local-stack-policy` in
  `mise.toml`; row L26 in `scripts/e2e/e2e-kind-local.sh` part a (first start printed the success; policy deleted, the script warns; the
  rerun of L08 restores it) with `L26|local-a|…` in `scripts/e2e/e2e-inventory.txt` and `pr|e2e-kind-local.sh|L26`.

## Phase 8: Documentation

- [ ] T019 [US4] `docs/user-guide/kubernetes-install.md`, *Restrict the network*: copied values get `daemons.enabled: true`; new part
  *Limit coordinator and worker pods* (allowed and blocked, naming a service by the pods' port, the check and how to read it with Helm
  3.18 or newer, that the check tries a pod's port 8080 (not the ranges on 443) and says `NOT RESTRICTED` when an exception opens it,
  everything FR-019 lists with the node results of `d1`/`r1`, exceptions for node-local DNS and an outside orchestrator).
  `chart/README.md`: the two values, the check, *Network policy* (FR-018, FR-019).
- [ ] T020 [P] [US5] `docs/user-guide/web-client.md`, the local stack: the file, the command, the three kinds of line a start may print.
- [ ] T021 [P] Correct the statements that kind's own network enforces no policy (FR-020): `chart/values.yaml`, `chart/README.md`,
  `docs/user-guide/kubernetes-install.md`, `deploy/kind/policy.yaml`, `scripts/e2e/e2e-kind-policy.sh`, and any other a search finds;
  add the search to `scripts/tests/chart-policy.test.sh` first. `docs/development/kube-e2e.md`: the stand-ins and new rows.

## Phase 9: Polish

- [ ] T022 Run [quickstart.md](quickstart.md) §A, the changed scripts' suites, `cargo fmt --check` and
  `cargo test -p micold-e2e --no-run`; §B where Docker starts; §C and L26 are CI's.

## Dependencies

T001, T002 before the kind and Calico tests. US1 before US2 to US5. T009 needs T007 and T008. T010 to T013 need T004; T012 and T013
need T011. T015 follows T011 (same file). US5 needs T007 and T011. T010's same-text case goes green with T019. T021 follows T019
(same file).

Tasks in one test file or in `daemons.rs`/`reach.rs` run in order. Parallel only: T020, T021.

## Implementation Strategy

US1 alone is the MVP, but the run ships as one PR, so all stories go in together, in phase order.

## Milestones

The whole run ships as one PR, and a milestone is the unit that reaches `main`, so there is one. It is larger than the usual
about 800 changed lines, and it cannot be split: the user asked for the whole run as one PR, and a second milestone would need a second
PR. A unit that runs out of context hands over through the ledger.

### M1 — Daemon pods are limited on the network 🎯 MVP

- **Tasks**: T001–T022
- **Deliverable**: an administrator turns one setting on and daemon pods reach only DNS, the orchestrator, public 443 and named
  services, can check it with one command, and the local stack has it on from the start.
- **Satisfies**: US1 to US5; FR-001 to FR-020; SC-001 to SC-006; V-001 to V-006
- **Verify**: [quickstart.md](quickstart.md) §A locally; §B, §C and row L26 in the PR's CI
- **Depends on**: —
- **Tier**: full
