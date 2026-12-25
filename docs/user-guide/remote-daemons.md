# Running the session daemon on another computer over SSH

> **Removed.** Kubernetes is the only runtime a daemon starts in: a daemon set up as this page describes
> refuses to start. See [Running the session service in a Kubernetes cluster](kubernetes-daemons.md) and
> [When the daemon refuses to start](daemon-configuration.md#when-the-daemon-refuses-to-start).

To run it in a Kubernetes cluster instead, see [Kubernetes](kubernetes-daemons.md).

A daemon can run on a computer you reach with SSH, a build machine or a server, and your worktrees
bound to it run their sessions there. Micold uses the `ssh` you already have, with your own keys,
agent and `~/.ssh/config`; it stores no password or key.

## Adding one

1. Open **Settings > Daemons** and choose **Add daemon**.
2. Name it, and set **Runs in** to **Remote over SSH**.
3. The form has one section, **Connection**, open when the form opens (a section with an error opens itself; where a form has several sections, only one is open at a time); closed, it shows a one-line summary of its settings, and a `*` after its title when the host is empty. In it, choose the host. If `~/.ssh/config` (and the files it includes) names hosts, **Host from your SSH
   configuration** lists them: pick one and only the name needs entering, because the user, port and
   key come from your SSH configuration. For a host that is not there, type the **Host** (a name or an
   address) and, if you need them, the **User**, **Port** and **Key file**; what you leave blank still
   comes from your SSH configuration. Micold only reads the file and never changes it.
4. Leave **Connect when the application starts** on, or start it yourself from its row.

A second daemon for the same host, user and port is refused with `<host> is already used by daemon
<name>`. Two aliases that your SSH configuration points at the same computer and account count as
one. A blank or invalid field is refused with the field named: a blank host or one starting with
`-`, a user containing `@`, a port outside 1 to 65535, or a key file that does not exist.

## What you need

- **The computer you reach.** Linux, on Intel/AMD (`x86_64`) or Arm (`aarch64`), with an SSH
  server and a writable home directory.
- **The client** uses the `ssh` on its `PATH`. Linux is the only supported client platform.

## Which daemon is copied

When the host has the same system and CPU architecture as your computer, Micold copies its own
daemon. Otherwise it copies a build that ships with the app. Every package (the `.deb` and the
`.rpm`) carries static Linux builds for both `x86_64` and `aarch64`, so the app can start a daemon
on any Linux host or container, whatever its own architecture. A host
running anything else is refused with `no matching daemon build for <system>-<architecture>`, for
example `linux-riscv64`.

## What happens when it starts

The row shows **Starting** and, under it, the step it is in:

1. `connecting to the SSH server`
2. `checking the daemon build`
3. `copying the daemon (n%)`, only if the host has no daemon of this build yet: Micold copies its
   own daemon into `~/.micold/remote/` of your account
4. `starting the daemon`
5. `checking the daemon version`, only if the daemon refused the handshake over its version

Under the copy step Micold also puts the daemon's configuration on the host, every time it
connects: see [The configuration on the host](#the-configuration-on-the-host).

Each step is on its own timeout, apart from the copy, which shows its progress instead. When the handshake succeeds the row shows **Connected**, the daemon's version and
`user@host:port`. Nothing is listening on a network port on either machine: the connection is the
SSH session itself.

## The configuration on the host

Micold writes the daemon's settings to `~/.micold/remote/daemon.toml` on the host, and any secret
file that configuration names to `~/.micold/remote/secrets/`. The directories are readable by you
alone (`0700`) and the files are `0600`. A file is sent only when its content differs from the
one already there, so a rotated token replaces just its own file and nothing else is touched.

The application owns these files and rewrites them from its settings when it connects, so a hand
edit is overwritten. To change a setting, change it in the application. To look at the file, or
check one you prepared, read it on the host or run `micold-daemon config check
~/.micold/remote/daemon.toml`; the format is in [daemon-configuration.md](daemon-configuration.md).
No `MICOLD_*` environment variable is set on the host: the file is the only channel. A daemon release build ignores the old start-up variables and logs one warning naming the key that replaces each: `MICOLD_HOME` is `daemon.home`, `MICOLD_IMAGE_REFERENCE` is `daemon.image`, `MICOLD_LISTEN_ADDR` is `listen.tcp`, `MICOLD_IDLE_STOP` is `daemon.idle_stop`, `MICOLD_LOG` is `daemon.log`, `MICOLD_REPOS_ROOT` is `storage.clone_root`, `MICOLD_DATA_DIR` is `daemon.data_dir` and `MICOLD_TOKEN_PATH` is `auth.client_token_file`.

A hand edit does not survive the next connect: any file whose content differs from the one Micold
renders is replaced, and a file left readable by others is made `0600` again. The same holds for
the `daemon.toml` of a daemon on this computer. Adding a repository changes the rendered file, so
the connection to that daemon is restarted once and the new file is written.

## Adding a repository that lives on the host

Once the row shows **Connected**, a **Repository on the host** field appears under it. Type the
absolute path of a git repository on that computer (for example `/home/dev/project`) and choose
**Add repository**. Micold asks the host whether the folder is a git repository and, when it is,
adds it to your projects. A relative path, or a daemon that is not connected, is refused with a
sentence under the field. Nothing is read from your own disk for a remote repository.

The project, its worktrees and their sessions run on that daemon alone. Wherever a remote worktree
appears its path is the path on the host, and its tooltip names the daemon (`Remote over SSH:
/home/dev/project`). Creating a worktree, starting a session and opening a terminal work as for a
local project, on the host.

## When it does not connect

The row shows **Unreachable** with the reason: the host could not be found, refused the connection,
did not answer in time, did not accept your key (or no key was available), or has a host key that is
unknown or has changed (check it with `ssh <host>` once, then try again). "In time" is the
`ConnectTimeout` your SSH configuration sets for the host, or 15 seconds when it sets none. A failure
is never a hang and is never retried silently. Micold never accepts or records a host key on its own.
Choose **Reconnect** once it is fixed.

Open the row's details to see its recent connection errors, newest last.

The reason names the step that failed, for example `copying the daemon failed: the daemon build
could not be written in the target`, followed by the last lines of the tool's output when it printed
any. A step that runs too long reads `<step> failed: did not finish within <time>`.

Host key and permission problems need your action; the daemon is not retried until you start it.

## When the versions differ

The daemon on the host keeps running after you update Micold, so the two can end up as different
versions. When they do, the row shows **Version mismatch** and says so in one sentence that names
both versions, which side is older, and what to do, for example `daemon dev version mismatch:
client 0.5.3, daemon 0.5.2 (daemon is older)`. This is checked on every connection, in either
direction.

- **The daemon is newer than the app:** `Update this app.` Micold never offers to replace a newer
  daemon, because that would downgrade the host.
- **The daemon is older than the app:** when it has no running sessions, the row offers **Replace
  daemon**. Choosing it stops the old daemon on the host, copies the matching build, starts it and
  connects. The stop happens only when the host reports zero sessions at that moment; a session
  that started in the last fraction of a second before the stop may not be counted yet.
- **The daemon is older but has sessions:** Micold shows no Replace action and never ends running
  sessions on its own. Finish or stop the sessions (or stop the `micold-daemon` process on the host
  yourself), then choose **Reconnect**.
- **The host cannot say whether it has sessions** (a daemon too old to report it): no Replace action
  is shown; stop the daemon on the host yourself and choose **Reconnect**.

No session starts on a mismatched daemon: trying to start one is refused with the same sentence, and
sessions already running on the host are left alone. Your local daemon and your other remote daemons
are not affected.

## Work orders from an orchestrator

When daemons connect to an orchestrator (see [orchestrator-mode.md](orchestrator-mode.md)), the
orchestrator keeps the project registry: each project's repository, git author and GitHub token
mapping. A daemon of this version announces that it takes **work orders**. Creating a worktree on
it, from the web client or for an issue, sends the daemon one order that names the project, the
branch and the issue; the daemon does only the git work and starts the session if the order asks
for one.

The orchestrator builds the order from the registry with the token the project would use: its
mapping, or the one token whose owner is the repository's owner. When two or more tokens could
serve a project and none is mapped, the worktree is refused with `github_token_ambiguous`: map a
token to the project under **Settings**, then try again. No token value travels with an order yet;
handing the project's token to the daemon for the task comes in a later release.

### A daemon one version behind

An orchestrator of this version still accepts a daemon one protocol version older. Such a daemon
announces no work orders, so it is driven the old way: the orchestrator sends it the plain worktree
create it always got, makes no token choice for it, and the daemon keeps using its own GitHub token.
An orchestrator one version older than its daemons refuses them as a version mismatch: update the
orchestrator first.

## Managing a remote daemon

From its row you can **Start**, **Stop**, **Reconnect**, **Edit** and **Remove** a remote daemon, and
each applies to that daemon only. Editing the target of a connected daemon asks first, saying how
many sessions it will end; a change of name alone changes nothing else. Removal asks as it does for
any daemon and does not touch the host: the daemon there and its sessions keep running, and the
worktrees bound to it show that no daemon runs them until you add it again.

## When the network drops

If a connection that was working is lost (a laptop sleeps, Wi-Fi changes), the row shows
**Reconnecting** with the reason, for example `reconnecting to dev@host: connection closed`. Micold
tries again after 1, 2, 4 and 8 seconds, then every 15 seconds, for as long as it takes; it does
not start a second daemon. The sessions keep running on the host, their worktrees show
`disconnected` meanwhile, and when the connection is back the same daemon serves them and their
output is complete.

Choose **Stop trying** to end the attempts: the row then shows `not connected to dev@host:
attempts stopped` and nothing is dialled. **Reconnect** dials again at once and starts the delays
over. A session whose daemon was stopped, or restarted without it, shows `lost to daemon <name>`:
when the connection returns and the host's daemon no longer has the session, its worktree says so
instead of `disconnected`, and the session stays listed until you remove it.

## Your local work is not affected

A remote daemon that is starting, reconnecting, unreachable, on a different version or failed never
changes your local daemon, its worktrees, sessions or terminals. Each daemon has its own
connection, so a remote that is down only changes its own row.

When Micold starts, your local projects open at once. A remote daemon set to **Connect when the
application starts** is dialled in the background and its row shows **Starting** until it answers
or shows why it did not; the window never waits for it.

## Several Micold windows on one host

Several computers or windows can connect to the same remote daemon. Each sees the same sessions,
what you type in one goes only to the session you typed it in, and closing one leaves the others
connected.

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
away past its expiry: enroll it again. The settings screen is in English and Polish.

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
A certificate that expired while the daemon was away cannot be renewed: enroll the daemon again.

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
