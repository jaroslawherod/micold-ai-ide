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
