# Quickstart: validating #1731

## A. Automated
1. `scripts/build-lock.sh cargo test -p micold-core provisioning` (render, state).
2. `scripts/build-lock.sh cargo test -p micold-daemon --test provision_daemon --test startup_enroll` (per-kind fake placements, startup enrollment, secret scan).
3. `mise run test-sandbox` (needs a runtime): the session probe for key and token.
4. Client component tests for `DaemonConnections` and `ProvisionDaemon`.
5. `mise run gate` before pushing.

## B. Manual visual pass
Run the orchestrator with `--enroll-listen`, open Settings → Daemons as Owner, provision a daemon for each placement you have. Expect: row "pending enrollment" with expiry, then the certificate state without reload; revoke the token to see "enrollment revoked" with "Provision again"; repeat in the three browsers, keyboard only, and with a screen reader reading the state text. Confirm no token or key text appears on the page or in logs.
