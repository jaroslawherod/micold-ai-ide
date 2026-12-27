# Enrolling daemons with certificates

A daemon that links to its [orchestrator](orchestrator-mode.md) over the network proves who it is with
a certificate the orchestrator issued. This page says how a daemon gets one, how it is renewed and how
it is taken away.

## Enrolling a daemon with a token

A daemon that reaches an orchestrator over the network proves who it is with a certificate that
orchestrator's own certificate authority (CA) issued. Enrolling is how it gets the first one: you
give it a one-time token, it makes its own key, and it sends only a signing request and the token.
The private key never leaves the daemon's machine.

You need, from the orchestrator, the **enrollment URL** (`https://host:port/v1/enroll`, the host the
orchestrator was started with `--public-url`, see [Orchestrator mode](orchestrator-mode.md)), a
**token** (`mce_…`, shown once, valid 1 hour by default and between 5 minutes and 24 hours) and the
**CA fingerprint** (`ca_sha256`, 64 hexadecimal characters) or the CA certificate file. The
orchestrator's owner creates tokens in Settings: see
[Creating and revoking tokens in Settings](#creating-and-revoking-tokens-in-settings).

On the daemon's machine, put the token in a file only you can read, then run:

```sh
micold-daemon enroll --token-file ~/enroll.token \
  --enroll-url https://orch.example:8443/v1/enroll --ca-sha256 <the fingerprint>
```

Use `--ca-file <path>` instead of `--ca-sha256` when you have the CA certificate. Either way the
daemon checks the server against that CA **before** it sends the token, so a server from another CA,
or a wrong fingerprint, is refused and the token stays unspent. With only a fingerprint, the daemon
also checks that the CA certificate in the reply hashes to it before storing it.

It writes `daemon.key` (mode `0600`), `daemon.crt` and, when you gave a fingerprint, `ca.crt`, into
`enrollment/` in the daemon's data directory (change that with `--out-dir`, or `--key-file`,
`--cert-file` and `--ca-out`), then prints the `[orchestrator]` table to put in `daemon.toml` (see
[the `[orchestrator]` keys](daemon-configuration.md)) and a comment with the daemon id to set as `[daemon] id`. Delete the token file afterwards.

| Message | Meaning |
|---|---|
| `unknown_token`, `token_spent`, `token_expired`, `token_revoked` | The token was never issued, was already used, ran out, or was revoked. Ask for a new one. |
| `malformed_csr`, `bad_csr_signature`, `unsupported_key` | The signing request is damaged or its key is not ECDSA P-256, P-384 or Ed25519. The token is unspent: run the command again. |
| `id_mismatch` | The token was made for another daemon id. |
| `the server was not verified against the pinned CA` | The server is not the orchestrator you pinned. Nothing was sent. |
| `rate_limited` | Too many failed attempts from this address; wait a minute. |

### Renewal and identity on the link

With `cert_file`, `key_file` and `ca_file` set in `[orchestrator]`, the daemon presents its
certificate when its link to the orchestrator opens and signs a fresh challenge with its key, so a
copied certificate without the key does not link. The orchestrator takes the daemon id from the
certificate: an id announced in `[daemon] id` that differs is ignored, logged and recorded in the
audit trail as `link.identity_mismatch`. The daemon refuses a challenge that names another CA than
the one in `ca_file`, and a renewed certificate that does not chain to it. On the local socket the
orchestrator is trusted as the socket's owner; over the network, the TLS link proves the server.

Certificates are short-lived (24 hours by default, see `--cert-lifetime`). Two thirds into its
lifetime the daemon asks for a new one over the open link, with a new key: the link and every
session stay up, and the new key and certificate replace the files. When the orchestrator is down
the daemon tries again when it links back, then after 1, 2, 4 … seconds, at most 5 minutes apart.
A certificate that expired while the daemon was away cannot be renewed, and the link refuses it:

- **A daemon that the orchestrator provisioned** comes back by itself. At its next dial it asks the
  enrollment listener for a new certificate, with a new key, and proves with the key of the expired
  certificate that it is that daemon. It keeps its id and its volume. The orchestrator agrees only for a
  daemon that it provisioned and that is meant to run, that is not revoked, and only for its newest
  certificate, or the one before while no link has shown the newest (its reply may have been lost). An older
  copy, from a snapshot or a backup, is refused, and so is a request signed more than 5 minutes ago: keep the
  clocks in step. The audit trail records a return as `daemon.reenrolled`. Whoever holds a copy of the last key
  can come back as the daemon after the expiry too: revoke a daemon whose volume or key may have been copied.
- **A daemon that you run yourself** stays refused: enroll it again with a new token. The new certificate has a new
  daemon id, so to the orchestrator it is a new daemon. Its projects have to be added again; nothing on its disk is deleted, and
  the old entry goes away as described next. A machine that is off for a weekend is away longer than its certificate lasts.

### Daemons that are gone for 30 days

The orchestrator forgets a daemon that it has not seen for 30 days (30 times 24 hours). The daemon leaves the list with its projects and
sessions, in every open browser. A daemon is seen while it is linked, and whenever it dials with a valid certificate, also when
its version is then refused. One that is listed but never linked counts from the day it was first listed.

- **Nothing is deleted.** Its volume and conversations stay, and its certificate is not revoked.
- **It can come back.** When it links again it is listed again, with its projects and sessions. A daemon that the
  orchestrator provisioned comes back even after its certificate expired: start it again, if you stopped it. One that
  you run yourself has to be enrolled again by then, and so is a new daemon.
- **Not at once after a start.** The orchestrator forgets nothing in its first hour, so an orchestrator that was off for a month gives its
  daemons time to link.
- **A coordinator's daemon and its workers' daemons** are never forgotten while the coordinator exists.

The orchestrator's log has one line for each forgotten daemon: its id, its name and when it was last seen.

## Creating and revoking tokens in Settings

Open **Settings → Daemons**. Below the daemon list, **Enrollment tokens** is for the orchestrator's
owner; any other user sees no token control, and the orchestrator refuses their requests as
`forbidden`. An orchestrator started without `--enroll-listen` has no CA: the section
shows "Enrollment tokens unavailable" and offers no **Create token**.

1. Press **Create token**. A dialog shows the token (`mce_…`), the `micold-daemon enroll` command
   with the enrollment URL and the CA fingerprint filled in, the same as `[orchestrator]` keys for
   `daemon.toml`, and when the token expires (1 hour). **Copy** puts a value on the clipboard; if
   the browser does not allow that, select the text and copy it yourself.
2. Copy the token **now**. It is shown only in this dialog: closing it removes it from the page, and
   neither the list nor any later request shows it again. Lost it? Revoke the token and create
   another.
3. On the new daemon's machine, put the token in a file only you can read and run the command (see
   [Enrolling a daemon with a token](#enrolling-a-daemon-with-a-token)). The daemon is in the list
   within seconds of the command, once it is started with the files it wrote.

The list under the button has one row per token, newest first: **Pending**, **Used** (with the daemon
that used it), **Revoked** or **Expired**, who created it and when it was created and expires. A row
never carries the token. **Revoke** on a pending row stops it from being redeemed at once: presented
afterwards it is refused as `token_revoked`. A used, revoked or expired token cannot be revoked
("only a pending token can be revoked").

Each enrolled daemon's row also says **Certificate valid until …**, **expired** or **revoked**. A
valid certificate in the last hours of its lifetime shows **renewing**: the daemon asks for a new one
over its link by itself, so that is a hint, not a state you can set. **Expired** means the daemon was
away past its expiry: a provisioned daemon that is started again gets a new certificate by itself, any
other you enroll again. The settings screen is in English and Polish.

## Revoking a daemon

Revoking a daemon is permanent: its id and every certificate it holds that has not expired are
revoked in one step, with the reason you give, and the step is recorded in the audit trail. Its
link closes within 5 seconds on every orchestrator replica sharing the database, and every later
link or renewal from it is refused as `revoked`; the daemon reports `refused (revoked)`. A daemon id
that enrolled can no longer link without its certificate either.

To bring the machine back, enroll it again with a new token: it gets a new daemon id.

To revoke from the web client, owners press **Revoke** on the daemon's row in **Settings →
Daemons** (shown for a daemon with a certificate that is not revoked yet), confirm the question, and
the row then says **Certificate revoked** and the daemon goes offline. Other users have no such
button.
