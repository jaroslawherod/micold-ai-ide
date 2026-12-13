# The orchestrator's certificate authority: backup, restore and loss

An orchestrator started with `--enroll-listen` runs its own certificate authority (CA). It signs the
short-lived certificates enrolled daemons prove who they are with (see
[Enrolling a daemon with a token](remote-daemons.md#enrolling-a-daemon-with-a-token)). Every daemon
pins this CA, so the CA key is the one file whose loss strands them all.

## Where it is

The first start creates `<data_dir>/ca/`, mode `0700`:

| File | What |
|---|---|
| `ca.key` | The CA's private key, mode `0600`. Secret. |
| `ca.crt` | The CA certificate daemons pin; its SHA-256 is the `ca_sha256` fingerprint. |
| `server.crt`, `server.key` | The enrollment listener's certificate and key, reissued from the CA as it ages. |

Later starts load the same CA, so the fingerprint stays the same. The CA is **not** in the database
or in its backups: the enrolled daemons, their certificate serials and the revocations are.

## Back up

1. Stop the orchestrator (or copy while nothing writes `<data_dir>/ca/`).
2. Copy the whole `<data_dir>/ca/` directory to storage only you can read. Treat `ca.key` like a
   password: anyone holding it can issue a certificate for any daemon id.
3. Back up the database as usual ([Orchestrator storage](orchestrator-storage.md)).

## Restore

1. Put the `ca/` directory back under the data directory, keeping its modes (`0700` and `0600`).
2. Restore the database from the same time or later.
3. Start the orchestrator. It loads the restored CA: the fingerprint is the old one, and a daemon
   enrolled before the backup links and renews as before.

A database restored from **before** a revocation forgets it: revoke those daemons again.

## When the CA key is lost

Without `ca.key` no certificate can be issued or renewed under the old CA, and every daemon's
certificate runs out within its lifetime. There is no recovery: create a new CA and enroll every
daemon again.

1. Stop the orchestrator and remove `<data_dir>/ca/`.
2. Start it: a new CA is created, with a new fingerprint.
3. For each daemon, create a new enrollment token and run `micold-daemon enroll` on its machine with
   the new `--ca-sha256` (or the new `ca.crt` as `--ca-file`). Each daemon gets a new id.

## Provisioning a daemon from Settings

An Owner starts a managed daemon with `provision_daemon` (Settings → Daemons). The orchestrator
makes one enrollment token bound to the daemon id, renders the daemon's `daemon.toml` (only the
`[orchestrator]` keys `url`, `enroll_url`, `ca_sha256` and `enrollment_token_file`) and delivers the
file and the token to the placement. The token is never shown: it is in the delivered token file
(mode `0600`, owned by the daemon's user) and nowhere else, not in the reply, a log line or the audit
entry. Provisioning again before the daemon enrolls revokes the unused token first and replaces both
files. A daemon id that is already enrolled is refused `daemon_enrolled` until you revoke it.

A host daemon is delivered to `<data_dir>/managed/<daemon id>/`; start it with
`micold-daemon --config <data_dir>/managed/<daemon id>/daemon.toml`.

Refusals have a stable reason: `enroll_not_configured` (start the orchestrator with
`--enroll-listen`), `invalid_placement` (an unknown kind or a missing field), `daemon_enrolled` and
`delivery_failed` (the step that failed is named and its token is revoked). The daemon list shows
each provisioned daemon as pending, enrolled, expired, revoked, refused or delivery failed.

## Rotating the CA

Rotating on purpose (the key may have leaked, or policy says so) is the same as a loss: remove
`<data_dir>/ca/`, start, and enroll every daemon again. Revoke the old daemon ids first, so a stolen
certificate cannot link while the old CA's certificates are still valid. Rotation with both CAs
trusted at once is not supported.
