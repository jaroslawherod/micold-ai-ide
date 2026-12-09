# Quickstart: validating the feature

Prerequisites: `mise run gate` for unit and integration; docker or podman for the container kind; an sshd test
host (`mise run test-ssh` provides one); kind, kubectl, helm (`scripts/install-kube-tools.sh kind kubectl helm`)
for the pod kind; `pnpm install` for the web client.

## A. Backend (M1 to M4)

1. `mise run test-core` and `cargo test -p micold-daemon provisioning`: validation, state machine, supervisor,
   store, authz and audit pass (FR-001..FR-006, FR-010, FR-011).
2. Failure injection: the 100-repeat test over every step against the fakes leaves no container, process, pod or
   secret (SC-003).
3. `mise run test-sandbox` (M1: add, start, online; M4: stop, remove leave nothing) then `mise run test-ssh` (M3, M4): a real container and a real sshd host provision, link and
   show online; stop and remove leave nothing (US1, US2).
4. Search API replies, logs, progress and the audit trail of a run for the key text and token values: 0 hits
   (FR-023).

## B. Web client visual pass (M5)

1. Start the mock (`pnpm --filter client web`): open Settings > Daemons as owner. Add a container daemon,
   start it, watch the step list, reload mid-start (progress is still there), force a failure (mock switch) and
   read the failed step and cause.
2. Repeat at 599 px and in Firefox and Safari projects of Playwright (`pnpm --filter client e2e`).
3. As a viewer: no add, start, stop or remove control is rendered (FR-005).
4. Open a second browser: an add in one appears in the other without reload.
5. Stop with a running session: the dialog names the session. Remove: the dialog names what is deleted.

## C. Cluster (M6 and M7)

1. `scripts/local-stack-kind.sh` with `--set provisioner.enabled=true`: add a pod daemon in the web client; it
   reaches online; `kubectl -n <ns> get pods,pvc,secrets -l app.kubernetes.io/managed-by=micold` shows the
   attributable objects (FR-014).
2. Install with default values: no provisioning ServiceAccount, Role or RoleBinding; the pod kind is not
   offered (US3 s2, SC-004).
3. With the provisioner token, read a pod in `kube-system`: refused (US3 s4).
4. Restart the orchestrator: every running provisioned daemon is online again within 60 s with no click (SC-007).

## D. Parity and restart (M8)

Each row of the parity matrix's "daemon provisioning" entry has a passing `apps/client/e2e` spec or a
`micold-e2e` test named in the row (SC-006); `docs/user-guide/provisioned-daemons.md` exists and is linked from
`docs/SUMMARY.md`.
