# Quickstart: validating the feature (Kubernetes pod only)

Prerequisites: `mise run check` for the fast loop; kind, kubectl, helm (`scripts/install-kube-tools.sh kind kubectl
helm`) for the cluster parts; `pnpm install` for the web client.

## A. Backend (M1, M3, M4)

1. `mise run test-core` and `scripts/build-lock.sh cargo test -p micold-daemon provisioning`: validation, state
   machine, supervisor, store, authz and audit pass (FR-001..FR-006, FR-010, FR-011).
2. Failure injection: the 100-repeat test over every step against the fake cluster leaves no pod, volume or
   Secret (SC-003).
3. Search API replies, logs, progress and the audit trail of a run for the token text: 0 hits (FR-023).

## B. Web client visual pass (M5)

1. Start the mock (`pnpm --filter client web`): Settings > Daemons as owner. Add a pod daemon, start it, watch
   the step list, reload mid-start (progress is still there), force a failure (mock switch), read the failed
   step and cause.
2. Repeat at 599 px and in the Firefox and Safari projects of Playwright (`pnpm --filter client e2e`).
3. As a viewer: no add, start, stop or remove control is rendered (FR-005).
4. A second browser sees an add without reload. Stop with a running session names the session; remove names
   what is deleted.

## C. Cluster (M2, M3, M4; through the client API until M5, then the web client)

1. `scripts/local-stack-kind.sh` with `--set provisioner.enabled=true`: add a pod daemon (client API request from the `micold-e2e` client until M5, the web client after); it
   reaches online; `kubectl -n <ns> get pods,pvc,secrets -l app.kubernetes.io/managed-by=micold` shows the
   attributable objects (FR-014); stop keeps the PVC; remove deletes all.
2. Install with default values: no provisioning ServiceAccount, Role or RoleBinding; the pod kind is not
   offered (US1 s6, SC-004).
3. With the provisioner token, read a pod in `kube-system`: refused (US1 s7).

## D. Restart and parity (M6)

Restart the orchestrator: every running provisioned daemon is online again within 60 s with no click (SC-007).
Each row of the parity matrix's "daemon provisioning" entry has a passing e2e spec named in the row (SC-006);
`docs/user-guide/provisioned-daemons.md` is linked from `docs/SUMMARY.md`.
