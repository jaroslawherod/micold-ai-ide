# Quickstart: enrollment CA

## A. Enroll a remote daemon (local orchestrator)

1. Start the orchestrator with `--public-url https://orch.example:8443 --enroll-listen 0.0.0.0:8443`.
   First start creates `<data_dir>/ca/` (key 0600).
2. Web client → Settings → Daemons → **Create enrollment token** (Owner). Copy the command shown once.
3. On the daemon host: `micold-daemon enroll --enroll-url https://orch.example:8443/v1/enroll --ca-sha256 <h> --token-file ./token`.
4. The daemon appears in the Daemons list within 10 s, certificate `valid` with expiry.
5. Run the command again: refused `token_spent`.

## B. Revoke

Daemons → row → **Revoke**. Its link closes within 5 s; it shows `revoked`; reconnect and renew are refused.

## C. Back up and restore the CA (FR-023)

1. Stop the orchestrator; copy `<data_dir>/ca/` to protected storage (it is not in the DB backup).
2. Wipe and restore the directory and the DB; start. A daemon enrolled before still links.
3. Lost key: delete `<data_dir>/ca/`, start (new CA), and enroll every daemon again with new tokens.

## Results (close unit, 2026-12-06)

Not run by hand against a live orchestrator: the cloud thread has no browser, no `node_modules` and no second host. Each step is covered by a test that ran green in the milestone gates and CI:

- A1-A4 (start, token, enroll, daemon listed with a valid certificate): `crates/micold-daemon/tests/enroll_http.rs`, `enroll_cli.rs`, `ca_files.rs`; the Settings flow by `apps/client/e2e/enrollment.spec.ts` (mock) and `apps/client/e2e/stack/enrollment.spec.ts` (real orchestrator, daemon and TLS link, CI `client-e2e-stack`). The stack e2e is the only end-to-end run; it passed in M3.
- A5 (second use refused `token_spent`): `enroll_http.rs` (403 `token_spent`) and the stack e2e.
- B (revoke: link closes, `revoked`, reconnect and renew refused): `tests/revoke_disconnect.rs`, `tests/link_renew.rs`, the revocation tests in `enroll.rs`, and the stack e2e's revoke step.
- C (backup and restore the CA directory): `tests/ca_files.rs` (a second `load_or_create` reuses the CA; one of the two files alone is refused). Wiping the directory and re-enrolling follows from the same loader and is not separately tested.

Gaps: no manual walk-through; Postgres-backed variants need a database and run in CI only.
