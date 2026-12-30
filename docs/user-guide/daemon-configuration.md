# The daemon configuration file

Each session service (daemon) is described by one TOML file, `daemon.toml`. The orchestrator
writes it for a daemon it makes; you write it for a [daemon you run
yourself](kubernetes-install.md#daemons-you-run-yourself). The file never contains a secret: every secret is a separate file that the configuration names.

Check a file before you use it:

```sh
micold-daemon config check daemon.toml
micold-daemon config check daemon.toml --kind kubernetes   # also require this kind
micold-daemon config check daemon.toml --files            # also require the named files
```

Exit status 0 prints the configuration with every default filled in. A secret is shown as its path
and state, `path (readable, 0600)` or `path (missing)`, never its content. Exit status 2 prints
`file:line:column: message` for the errors found; a file that cannot be parsed or has an unknown key
reports the first such error. Without `--files` the files the configuration names need not exist
yet; with it, a missing script, settings file, client-token file or `[orchestrator]` file (`ca_file`,
`cert_file`, `key_file`, `enrollment_token_file`), or one that is not a regular file, is an error,
and a secret file (including `orchestrator.key_file` and `orchestrator.enrollment_token_file`)
readable by others is an error.

## Rules for every key

- Every table refuses keys it does not know: `daemon.toml:14: unknown key "listne" in [daemon]`.
- `schema` is required. A file with a larger schema than the daemon reads is refused, naming both.
- Paths are absolute, in the daemon's own filesystem (inside the pod). `~` is
  not expanded. On Windows write paths as TOML literal strings: `'C:\Users\me\src'`.
- A key ending in `_file` that is a secret names a file holding exactly that secret. Keep it
  owner-only (`0600`, its directory `0700`). The daemon and the orchestrator refuse to start while
  other users can read it, naming the key and the file; a Secret mounted `0440` is accepted.
- The daemon and its sessions only read these files.

Kubernetes is the only runtime: `daemon.kind` is `"kubernetes"`, a pod. A file with another `kind`, or
none, is refused; see [When the daemon refuses to start](#when-the-daemon-refuses-to-start).

## Keys

### Top level and `[daemon]`

| Key | Default | Meaning |
|---|---|---|
| `schema` | required | Schema version; `1`. |
| `daemon.name` | required | Display name, as the web client shows it. |
| `daemon.id` | `"local"` | The id this daemon puts on every session, worktree and project row it sends, so an orchestrator driving several daemons can tell their rows apart. 1 to 63 characters of `a-z`, `0-9`, `.`, `_` and `-`, starting with a letter or digit. Read at start; a change needs a restart. |
| `daemon.kind` | required | `"kubernetes"`, the only runtime. |
| `daemon.data_dir` | `/var/lib/micold-ai-ide` | State directory. |
| `daemon.home` | the user's home | `HOME` for the daemon and its sessions. |
| `daemon.time_zone` | the system's | IANA name, exported as `TZ`. |
| `daemon.image` | none | Ignored, with a warning: a pod runs in its own image. |
| `daemon.idle_stop` | `"off"` | `"default"`, `"off"` or a number of seconds. |
| `daemon.log` | `"info"` | A `tracing` filter string. |

### `[listen]`, `[auth]`, `[ssh]`, `[storage]`, `[[projects]]`

A daemon listens on its own local socket inside the pod and needs no `[listen]` table: clients reach it
through the orchestrator, which it dials. `tcp` (`"127.0.0.1:7000"`) is accepted with
`auth.client_token_file`, and not served; `socket` is refused.

| Key | Default | Meaning |
|---|---|---|
| `listen.tcp` | none | A loopback address. Needs `auth.client_token_file`. |
| `auth.client_token_file` | none | Secret. The token every client must present. |
| `ssh.dir` | `/run/micold/ssh` | Accepted, and used for nothing: a daemon runs no SSH server. |
| `storage.clone_root` | `/data/repos` | Where repositories are cloned to. |
| `projects[].path` | required | A project root the daemon serves at start. Unique. |
| `projects[].remote` | none | Cloned to `path` when absent; needs `clone_root`, and `path` must be under it. |

#### Projects and the clone root

At start the daemon serves the `[[projects]]` the file lists, besides the projects you opened yourself, in the background, so a slow
clone never delays connecting. Each project appears in the application as soon as it is ready:

- A `path` that exists is served as it is.
- A `path` that is absent and has a `remote` is cloned there, under `[storage] clone_root`. A clone
  is made whole or not at all. Without a `clone_root`, or with a `path` outside it, nothing is
  cloned and the project is not served; the daemon's log says why.
- A `path` that is absent and has no `remote` is not served.

A project already known to the daemon keeps its place: a restart does not change which project is
active. A project you add in the application while the daemon runs works at once.

#### Adding a project by GitHub URL

A client can add a project by its GitHub URL (`https://github.com/<owner>/<repo>` or
`git@github.com:<owner>/<repo>.git`) instead of a folder. The daemon clones it to
`<clone_root>/<owner>/<repo>`, so it needs `[storage] clone_root`; without one the request is
refused. The project appears at once as *cloning* and is ready when the clone ends; until then no
worktree or session can be started in it.

- **Private repositories through an orchestrator** use the GitHub token you stored there (see
  [Tokens a daemon is handed](#tokens-a-daemon-is-handed)): the orchestrator picks the token that
  names the repository's owner (or the one you mapped to the project) and hands it to the daemon for
  that one clone. A daemon too old to take it is asked the old way, below.
- **Private repositories on a daemon on its own** need the daemon's own `gh` login: run `gh auth login` as the user the
  daemon runs as. The daemon passes `gh` to git for that one clone only and never changes your git
  configuration. Without `gh` it clones anonymously, which works for public repositories.
- **A failed clone** shows why (not found or no access, GitHub unreachable, disk full, interrupted,
  other); git's own message is in the daemon's log, with any credential removed. Adding the URL
  again retries; removing the project deletes what was cloned.
- **A daemon stopped mid-clone** deletes the half-made clone when it next starts and shows the
  project as interrupted.

### `[git]`

| Key | Default | Meaning |
|---|---|---|
| `isolate_host_helpers` | `true` | `true` clears every inherited credential helper; `false` keeps the session's own as the fallback. |
| `ssh_to_https` | `true` | Rewrites `git@host:` and `ssh://git@host/` to HTTPS for each token's `host`. |
| `config_file` | none | The user's git configuration with helpers, tokens and includes removed. |
| `ssh_key_file` | none | Secret. A private key for non-GitHub SSH remotes. Requires `known_hosts_file`. |
| `known_hosts_file` | none | `UserKnownHostsFile` for that key. |
| `signing_key_file` | none | Secret. The commit-signing key. Without it, `commit.gpgsign` and `tag.gpgsign` are removed. |

### `[coordinator]`

| Key | Default | Meaning |
|---|---|---|
| `allow` | built in | Claude Code permission rules a coordinator's session runs without asking. |
| `ask` | built in | Rules that always ask, even where `allow` covers them. |

A list set here **replaces** that list of the defaults; leave a key out to keep its default.
`ask = []` removes every always-ask rule. The rules are in Claude Code's own syntax
(`Bash(git status:*)`, `mcp__micold__list_sessions`). See
[Permissions of a coordinator's session](coordinators.md#permissions-of-a-coordinators-session).
The [`micold` command](agent-tools.md#what-the-command-may-do) refuses a tool that an `ask` rule covers, unless Micold
shows its own dialog for it; the assistant then uses the MCP tool, which asks.

### Git author of a session

A session commits as the first identity that resolves:

1. The project's git identity, carried in every work order (set in the project's settings through
   the client API), as `GIT_AUTHOR_*` and `GIT_COMMITTER_*` variables. A session started with no
   order (MCP `create_session`, the sidebar) gets the author of the last order the daemon received
   for its project, so a project's first session must come from an order. The daemon keeps that
   remembered author in memory only: after a daemon restart it is lost until the next order for
   the project reaches the daemon.
2. The `[git] config_file` shared copy.

A worker that a [coordinator](coordinators.md#what-a-worker-needs) starts needs an author. When its
project has none, it is placed only on a daemon whose `config_file` has both a
`user.name` and a `user.email`. The daemon reports only whether it has them, not the values, and
reports a change of the file at once. A daemon too old to report it counts as having none. When no
daemon that could take the work has an author, the start is refused `access_missing`; when those
that have one are full, it is refused `no_capacity`.

Every session also gets
`user.useConfigOnly=true`, so git never invents an author from the user and host. When none
resolves, the session environment holds `MICOLD_GIT_IDENTITY_MISSING` with a message naming where
to set one, and `git commit` fails with git's own message. When a work order starts the session,
its task's git environment replaces the daemon's session block, which also drops the sandbox
session extras (`extras.git`); that is a known limit, not part of this behaviour.

### Telling daemons which clones are the same project (`micold.projectId`)

Every project row the daemon sends carries a project identity, so an orchestrator driving several
daemons can tell that two clones are one project. The daemon derives it from the repository's own
git configuration, never from the network:

1. If the clone's local git config sets `micold.projectId`, that value is the identity.
2. Otherwise the `origin` remote (the first remote in the config when there is no `origin`) names
   it, so `git@host:o/r.git` and `https://host/o/r` are the same project.
3. A repository with no remote, or only a local-path remote, is its own project on each daemon: two
   daemons never merge it.

Set the override once in each clone that should join the same project, with the same value on every
daemon:

```sh
git -C /path/to/clone config --local micold.projectId my-team/my-app
```

The value is 1 to 128 characters with no whitespace or control characters; any other value is
ignored and the remote is used. Only the clone's own `.git/config` counts, not your global git
configuration. The daemon rereads it within 30 seconds, so no restart is needed. Remove it with
`git config --local --unset micold.projectId`.

### `[[github.tokens]]`

| Key | Default | Meaning |
|---|---|---|
| `name` | required | Unique label. |
| `token_file` | required | Secret. The token, optionally followed by an `expires_at=<unix>` line. |
| `repos` | every repository the token reaches | `"owner/repo"` or `"owner/*"`, case-insensitive. |
| `host` | `"github.com"` | A host name or an `https://` / `http://` base URL. |

For a repository the most specific token wins: exact, then `owner/*`, then unfiltered. Two equally
specific tokens are not an error; the first in the file wins.

### Tokens a daemon is handed

With an orchestrator, GitHub tokens belong to the orchestrator, not to the daemon. For each piece of
work (a clone by URL, a new worktree, or a session started from a work order) the orchestrator chooses the token of
that project and hands it to the daemon, and to no daemon that has no work for the project.

- **What the daemon holds.** The token lives in the daemon's memory only, for that work, and nothing
  is written to disk. It is served over a socket private to that work (a `tasks` directory under
  `$XDG_RUNTIME_DIR` or the temporary directory, mode 0700, one socket per work) to the git
  credential helper of that work, and to the `gh` shim, which sets `GH_TOKEN` on the one `gh`
  process it starts. Git configuration, process arguments and the daemon's environment never hold a
  value.
- **Who gets it.** Only processes that the work's own session started are answered on its socket.
  What the daemon keeps of a session has the token masked, with limits: see
  [What keeps a token with its work](coordinators.md#what-keeps-a-token-with-its-work). For that it
  keeps the values it was handed, replaced ones included, in memory while a session of that
  directory is listed.
- **When it goes.** The daemon drops the token and removes the socket when the work ends, and removes
  any socket left by a previous run when it starts. A token the orchestrator cannot renew within 60
  seconds (the link is down) is no longer served; git then fails naming the token.
- **Changing a token.** Replace a token in the orchestrator's settings and the next git command of
  work in progress uses the new value. Remove it and that git command fails with a message naming the
  token, never its value.
- **New worktrees.** Creating a worktree (from an issue or a branch) hands the project's token to the
  daemon for that create, so the git steps that reach GitHub use it, including `git submodule
  update --init --recursive` for private submodules of the same account or organization. A
  submodule named by an SSH URL (`git@github.com:owner/repo` or `ssh://git@github.com/owner/repo`) is
  fetched over HTTPS with the token for that create; nothing is rewritten when the project has no
  token. The token is dropped when the create ends, or when the session started in the worktree ends.
- **A project with no token** is handed none: git on a private repository fails and the message names
  the project that has no token.
- **Older daemons** that do not announce `task-token/1` are driven the old way and are handed no
  token; they keep using their own `[[github.tokens]]`, `gh` login or stored token until you update
  them.
- **Your own stored token moves to the orchestrator.** On its first link to an orchestrator of this
  version, the daemon uploads its projects and its stored *GitHub token* (the file in its GitHub
  tokens directory), and the orchestrator keeps the token as `daemon-<daemon id>` (see
  [orchestrator mode](orchestrator-mode.md#github-tokens-of-the-orchestrator)). Beside the token file
  the daemon keeps `migration.pending` while the move is under way (a retry reuses its id) and writes
  `migration-1.confirmed` once the orchestrator confirmed; only then is the token file deleted. On a
  failure both files stay and the move is retried at the next link. `projects.json` is kept until
  the second step (below) is confirmed too.
- **Per-daemon token settings** are refused for a daemon that takes work orders; its settings list the
  tokens it holds for work in progress (name, project, task) instead.

### A stateless daemon and what a restart does

Once the orchestrator has confirmed both migration steps (projects with the GitHub token, then the
Jira and review settings, each recorded in a `migration-N.confirmed` file), a daemon linked to an
orchestrator keeps nothing of its own: it deletes `projects.json`, the per-project files under
`projects/` and `settings.json`, and takes its projects and settings from the orchestrator's work
orders. A daemon with no orchestrator link (local mode) is not stateless and keeps its files. The
daemon announces a new `boot_id` every time its process starts, which is how the orchestrator knows it
restarted.

When a stateless daemon restarts (a crash, an upgrade, a killed pod), what it held is gone:

- **Projects** the orchestrator's registry places on the daemon (its placements, a daemon and a path
  each) are given to it again as soon as it is back with an empty list, so you do
  not add them again. A project added after migration has no placement and is added again by hand.
- **Work that was only being set up** (a worktree create or a clone whose order was sent and not
  answered) is sent again by the orchestrator, once, with a fresh token, when the daemon is back
  within a minute. You see nothing.
- **Work that was running** (a location with sessions) is not started again by itself: an agent
  re-run would repeat prompts and cost money. It appears under the daemon in Settings, Tokens, as
  *Interrupted work* with a **Restart** button. Restart sends the order again with a fresh token;
  the sessions themselves are not resumed (the daemon keeps no record of them), so start them again.

The orchestrator keeps this list in memory: if the orchestrator restarts too, the list is empty and
the daemon holds no tokens until you start a session again.

### `[ai]` and `[[ai.cli]]`

`ai.default` is the CLI id a fresh daemon starts with (`claude_code`, `copilot`, `pi`, `codex`,
`opencode`). A CLI with no `[[ai.cli]]` entry is not offered.

| Key | Default | Meaning |
|---|---|---|
| `id` | required | The CLI id. Unique. |
| `enabled` | `true` | Offered for new sessions. |
| `version` | the build's pinned version | `MAJOR.MINOR.PATCH` with an optional suffix. Never a package or a source. |
| `args` | `[]` | Appended after the CLI's own launch arguments. `--session-id`, `--resume`, `--settings`, `--mcp-config` and the structured-mode arguments are refused. |
| `model` | none | Default model. Only `claude_code`. |
| `api_base_url` | none | The CLI's endpoint. Only `claude_code` and `codex`. |
| `env` | `{}` | Added to the CLI's environment. No secrets, no reserved names. |
| `sign_in_file` | none | Secret. A delivered sign-in. Not for `copilot` or `pi`. |
| `token_file` | none | Secret. A long-lived token. Only `claude_code` and `copilot`. |
| `api_key_file` | none | Secret. An API key, read when used. |
| `settings_file` | none | The CLI's user settings. Checked, and not applied in a pod yet. |
| `place` | `[]` | `{ file, as }` entries placed under the CLI's config dir. `as` stays inside the dir. A placed MCP config that defines a server named `micold` is refused. Checked, and not applied in a pod yet. |
| `provider` | none | Claude Code only: `bedrock`, `vertex` or `foundry`. Needs `provider_file`. See [Claude Code routes](#claude-code-routes). |
| `provider_file` | none | Secret. The provider's credential file. Needs `provider`. |
| `use_machine_sign_in` | `false` | Refused when `true`: a pod has no machine sign-in. |

At most one of `sign_in_file`, `token_file` and `api_key_file` per CLI; `provider` excludes all of them and `use_machine_sign_in`.

### Claude Code routes

A daemon reaches Claude in one of these ways, set on the `claude_code` entry. Pick one.

| Route | Keys | The daemon gives the Claude Code process |
|---|---|---|
| Delivered sign-in | `sign_in_file` | the sign-in (a Claude account) |
| Long-lived token | `token_file` | `CLAUDE_CODE_OAUTH_TOKEN` |
| API key | `api_key_file` | the key, through `apiKeyHelper` |
| Amazon Bedrock | `provider = "bedrock"`, `provider_file` | `CLAUDE_CODE_USE_BEDROCK=1`, `AWS_SHARED_CREDENTIALS_FILE=<provider_file>` |
| Google Vertex AI | `provider = "vertex"`, `provider_file` | `CLAUDE_CODE_USE_VERTEX=1`, `GOOGLE_APPLICATION_CREDENTIALS=<provider_file>` |
| Microsoft Foundry | `provider = "foundry"`, `provider_file` | `CLAUDE_CODE_USE_FOUNDRY=1`, `ANTHROPIC_FOUNDRY_API_KEY=<the key in provider_file>` |

`provider_file` is a secret file like every `*_file` key: an absolute path, readable only by the
daemon's user. It holds the AWS shared-credentials file (Bedrock), the service-account JSON or
application-default-credentials file (Vertex), or the API key (Foundry). The daemon reads the
Foundry key when a session starts and puts it in that one Claude Code process; it is never logged,
reported by `config check`, or sent to the orchestrator. For Bedrock and Vertex only the path is
passed. A missing, unreadable or empty file refuses the session start, and the message names the key
and the path only. The variables the daemon sets, and those that would override the route
(`AWS_ACCESS_KEY_ID`, `ANTHROPIC_API_KEY`, `CLAUDE_CODE_OAUTH_TOKEN` and others), cannot be set in
`env` or `session.env` when `provider` is set.

Put the non-secret settings in `env`:

```toml
[[ai.cli]]
id = "claude_code"
provider = "bedrock"
provider_file = "/run/secrets/aws-credentials"
env = { AWS_REGION = "us-east-1" }

[[ai.cli]]
id = "claude_code"
provider = "vertex"
provider_file = "/run/secrets/gcp-sa.json"
env = { CLOUD_ML_REGION = "global", ANTHROPIC_VERTEX_PROJECT_ID = "my-project" }

[[ai.cli]]
id = "claude_code"
provider = "foundry"
provider_file = "/run/secrets/foundry-key"
env = { ANTHROPIC_FOUNDRY_RESOURCE = "my-resource" }
```

(One `claude_code` entry per daemon: these are three alternatives, not one file.)

On Kubernetes, put the credential in a Secret and mount it as a file (the pod's default Secret mode
`0440` is accepted), then point `provider_file` at the mounted path, for example
`/run/secrets/gcp-sa.json`.

#### Seeing whether Claude Code is signed in

A session on a daemon where Claude Code is not signed in says so in its transcript. Before you start one, the request
`list_daemon_details` of the client API ([how to send it](enrolling-daemons.md#requests-to-the-client-api)) answers with a
`claude_state` for each daemon: whether Claude Code is signed in on it and by which route: *signed in* with the method
(own sign-in, API key, Amazon Bedrock, Google Vertex AI or Microsoft Foundry), *not signed in*, or *unknown* with the
reason (not installed, the check timed out, an unrecognised answer, not checked yet, or a provider route that cannot be
verified). A daemon that never reported its state, such as one running an older build, counts as *unknown*, never as
*signed in*. For a provider route, *signed in* means the route is selected: Claude Code does not prove the cloud
credential works until a session uses it.

The daemon checks with `claude auth status` when it starts, when a session start fails because
Claude Code is not signed in, and when you ask. The request `refresh_claude_state` runs the check on the
daemon now (the daemon must be online). The *not signed in* notice in a session's transcript links to this guide.

#### Anthropic's terms

Using Claude through a daemon is subject to Anthropic's terms, and you carry that duty. These
passages were fetched on 2026-12-09; read the pages for the current text.

- Claude Code legal and compliance, <https://code.claude.com/docs/en/legal-and-compliance>:
  "Whether you're using the Claude API directly (1P) or accessing it through Amazon Bedrock or Google Cloud's Agent Platform (3P), your existing commercial agreement will apply to Claude Code usage, unless we've mutually agreed otherwise."
  Also: "Each end user must authenticate with their own Anthropic API key, Claude subscription plan credentials, or 3P inference provider credential (Amazon Bedrock, Google Cloud's Agent Platform, Microsoft Foundry)."
  And: "Anthropic does not permit third-party developers to offer Claude.ai login into their own applications, or to route requests through Free, Pro, Max, or Ultra plan credentials on behalf of their users."
- Consumer Terms, <https://www.anthropic.com/legal/consumer-terms>: "You may not share your Account login information, Anthropic API key, or Account credentials with anyone else" or "make your Account available to anyone else."
- Commercial Terms, <https://www.anthropic.com/legal/commercial-terms>: "Customer is responsible for all activity under its account."
- Usage Policy, <https://www.anthropic.com/legal/aup>: do not "Resell, proxy, or otherwise provide access to Claude through unauthorized means".

Micold does not give legal advice. For a case these passages do not settle (several users on one
daemon, a shared account, a hosted service), ask Anthropic: <https://www.anthropic.com/contact-sales>.

### `[orchestrator]`

Absent means the daemon does not connect to an orchestrator. Present, it names the orchestrator and
how this daemon proves who it is. With `cert_file` and `key_file`, the daemon dials `url` as a TLS
WebSocket (#1730): it trusts only `ca_file` for the orchestrator's certificate, checks that the
certificate names the URL's host, and presents its own certificate. The files are read again at every
dial, so a renewed certificate on disk is used at the next one without a restart. With only
`enrollment_token_file` (no certificate yet) it dials nothing and logs "awaiting enrollment". Every `*_file` key is an absolute path to a file; the file holds
the secret, never the configuration. `micold-daemon config check` shows each as a path and whether it
is readable, with its mode, never its content.

No secret content appears anywhere the configuration is printed: not in the output of
`config check`, not in logs, and not in the error messages. With `--files`, a missing or non-regular
file is an error (V15), and a `key_file` or `enrollment_token_file` readable by others is an error
(V14). A live reload with an invalid
`[orchestrator]` table keeps the last valid configuration and reports the error.

| Key | Default | Meaning |
|---|---|---|
| `orchestrator.url` | required | The orchestrator's `https://host[:port]` address. |
| `orchestrator.ca_file` | none | The CA bundle that signs the orchestrator's certificate. |
| `orchestrator.cert_file` | none | This daemon's client certificate. Given with `key_file`. |
| `orchestrator.key_file` | none | Secret. The certificate's private key. Given with `cert_file`. |
| `orchestrator.enrollment_token_file` | none | Secret. A one-time token that enrolls the daemon. |
| `orchestrator.ca_sha256` | none | The SHA-256 of the orchestrator's CA certificate, 64 lower-case hex characters. Pins the CA when there is no `ca_file` yet. |
| `orchestrator.enroll_url` | none | The `https://` address `micold-daemon enroll` enrolls at, the `enroll_url` the orchestrator showed with the token. A provisioned daemon whose certificate expired gets a new one there. |

Rules, each reported as `file:line:column: message` with exit status 2:

- **O1**: `url` is required. Reported at the `[orchestrator]` header.
- **O2**: `url` must be a valid `https` URL with a host. A `url` with a user name or password
  (`https://user:pass@host`) or a `#fragment` is refused as an invalid URL, so the file never holds a
  password. Reported at the `url` value.
- **O3**: `cert_file` and `key_file` come together; one without the other is refused at the key that
  is present.
- **O4**: give `enrollment_token_file` or the `cert_file`/`key_file` pair, not both: the token
  enrolls, the certificate is the result. Reported at the `enrollment_token_file` key.
- **O5**: give one of them. Reported at the `[orchestrator]` header.
- **O6**: `ca_sha256` is 64 lower-case hexadecimal characters. Reported at the `ca_sha256` value.
- **V4**: every path is absolute, so a relative or empty one is refused at its value.
- An unknown key, or a value of the wrong type, is refused as in every other table.

`micold-daemon enroll` (see [Enrolling a daemon with a token](enrolling-daemons.md#enrolling-a-daemon-with-a-token))
generates the key, writes `key_file` (mode `0600`), `cert_file` and, when it was given only a
fingerprint, `ca_file`, and prints the `[orchestrator]` table to put in `daemon.toml`. The key never
leaves the machine, and no file holds the token after the daemon has enrolled, so delete the token
file.

```text
daemon.toml:12:1: `[orchestrator]` needs `enrollment_token_file`, or `cert_file` and `key_file`: add one
daemon.toml:14:7: `orchestrator.url` "http://orch.example" must use the https scheme
```

### `[database]`

Where the orchestrator keeps its state (#1948). Absent, an orchestrator that listens on loopback only
uses a SQLite file, `orchestrator/orchestrator.db` in its data directory (owner-only), and needs no
database server. Present, it uses the PostgreSQL server the table names. Absent with a bind beyond
loopback, the orchestrator refuses to start and `config check` fails naming `database.url_file`
(the key that sets a bind lands with #1732).

```toml
[database]
url_file  = "/run/secrets/orchestrator-db-url"
ca_file   = "/run/secrets/db-ca.pem"   # optional
pool_size = 5                           # optional, 1 to 64
```

| Key | Default | Meaning |
|---|---|---|
| `database.url_file` | required | Secret. Absolute path to a file holding the PostgreSQL URL, password included. The URL is trimmed; its scheme must be `postgres` or `postgresql`. |
| `database.ca_file` | none | Absolute path to the CA that signs the server's certificate, for TLS. |
| `database.pool_size` | `5` | Connections the orchestrator keeps open, 1 to 64. |

`config check` shows `database.url_file = <path> (readable, 0600)` (or `missing`, `empty`),
`database.ca_file` and `database.pool_size`, never the URL, host or password. With `--files` a
missing, unreadable or blank `url_file`, a `url_file` with another scheme (the message names only the
scheme) and a missing `ca_file` are errors naming the key and the path; a `url_file` readable by
others is an error.

### `[kanban]`

The defaults of the boards that show a coordinator's work ([Board](coordinators.md#board)), read by
the orchestrator (`orchestrator.kanban` in the Helm chart). A project may have its own values in its
[settings](projects.md#the-limits-of-a-projects-board), except for `global_cap`.

```toml
[kanban]
global_cap = 8

[kanban.limits]
plan = 3
implement = 2
ci = 6
review_ship = 10

[kanban.rules]
fast_path_label = "fast-path"
no_checks_green = false
auto_start = false
max_waiting_in_plan = 1
```

| Key | Default | Meaning |
|---|---|---|
| `kanban.global_cap` | `8` | The most tasks in PLAN and IMPLEMENT over all projects, for new starts only. 1 to 1000. |
| `kanban.limits.plan`, `implement`, `ci`, `review_ship` | `3`, `2`, `6`, `10` | The most tasks in each phase of one project, of all its coordinators. 1 to 100. |
| `kanban.rules.fast_path_label` | `fast-path` | The label of a GitHub issue whose task skips PLAN. 1 to 50 characters. |
| `kanban.rules.no_checks_green` | `false` | Whether a pull request without any check counts as green. |
| `kanban.rules.auto_start` | `false` | Whether the orchestrator starts the next queued task of a running coordinator by itself when the board has room. See below. |
| `kanban.rules.max_waiting_in_plan` | `1` | The most tasks of one project that wait in PLAN for a place in IMPLEMENT before auto-start stops. 1 to 100. |
| `kanban.rules.return_overflow` | `1` | Tasks that may come back to IMPLEMENT over its limit. 0 to 10. Not used yet. |
| `kanban.rules.max_ci_bounces` | `3` | Failed checks before a user is asked. 1 to 20. Not used yet. |
| `kanban.rules.review_reminder_hours` | `24` | Hours in REVIEW/SHIP before a reminder. 1 to 720. |

A value outside its range stops the start and names its key.

**Auto-start.** With `auto_start = true`, each time the board has room the orchestrator starts the
first startable queued task of the project in queue order (position, then enqueue time), as
`start_task` would: it respects the phase limits, `global_cap`, `after` dependencies, blocked tasks
and the project's access to GitHub, and it never starts more than `max_waiting_in_plan` tasks that
wait in PLAN. Only the queues of running coordinators count. The coordinator gets one
`auto_started` notice for each task started this way. A start that fails is told once as
`auto_start_failed` and is not tried again until the coordinator starts or moves the task. Off by
default; `capacity_free` is sent as before. `list_queue` shows both rules.

Where each worker gets a pod of its own, auto-start also waits for a free place, and for the end of
the pause after a start that found no room in the cluster. A pod that could not be made is told as
`worker_start_failed`, and the task then waits for its coordinator in the same way. `capacity_free`
does not name a task that auto-start is about to start. With or without such pods it leaves out a task that waits
for its coordinator because its last start failed or a worker found it not ready.

### `[orchestrator_link]`

Makes this daemon dial the orchestrator over a local socket (#1725), so the orchestrator lists it
`online`. A daemon has one link carrier: `[orchestrator]` beside `[orchestrator_link] enabled = true`
is refused (rule L2 below).

```toml
[orchestrator_link]
enabled = true                                       # default false
socket  = "/run/user/1000/micold/orchestrator.sock"  # optional
```

- `enabled`: the daemon dials only when this is `true`. The default is `false`, and with the table
  absent the daemon behaves exactly as before: no task, no connection, no extra log line.
- `socket`: the orchestrator's local socket. Absent, the daemon dials
  `/tmp/micold-<uid>/orchestrator.sock`. Set it when the orchestrator runs with `XDG_RUNTIME_DIR` set:
  it then listens on `$XDG_RUNTIME_DIR/micold/orchestrator.sock`.

The daemon never opens a new port for the link: it only connects out. The dial runs in the background,
so a slow or absent orchestrator never delays a client. A lost link is dialled again by itself.

Stopping or restarting the orchestrator does not touch the daemon's sessions or clients: sessions keep
running and producing output, clients stay connected, and the daemon logs `orchestrator link lost`
once. When the orchestrator is back, the daemon is listed `online` again within 16 seconds, with no
restart.

A daemon the orchestrator refuses keeps trying, politely: it waits 15 seconds (plus up to 20 %) before
each new attempt, whatever the reason, and never touches another daemon's link. The reasons are:

| Reason | What it means | What to do |
|---|---|---|
| `refused-version-mismatch` | the daemon and the orchestrator speak different protocol versions; the orchestrator lists the daemon `needs-update` | upgrade the older side; the daemon links on its next attempt |
| `refused-already-linked` | another link for the same daemon id is open | give each daemon its own `[daemon] id`; the first link is not disturbed |
| `refused-hello` | the orchestrator accepted the announcement and then refused the handshake | the detail names why (for example, different builds) |

A link that was up and is lost is dialled again after one second, then 2, 4, 8 and 15 seconds.

To see where the link stands, read `status.json` beside the daemon's socket. It
has a `link` object (absent when `[orchestrator_link]` is not enabled):

```json
"link": {"state": "refused-version-mismatch", "since": 1763200000, "detail": "daemon hostbox speaks protocol version 49; this orchestrator speaks 50"}
```

Over the TLS carrier the object also says `"carrier": "tls-websocket"` (`"unix"` for the local
socket), and a certificate failure is `"state": "tls-failed"` with a `reason`: `expired`,
`unknown-ca`, `hostname-mismatch`, `revoked` (the orchestrator refused a revoked certificate),
`bad-credentials` (a file is missing or unreadable; `detail` names it) or `other`. An orchestrator that
does not answer at all stays `not-linked`: that is not a certificate problem. A TLS failure is dialled
again on the refusal delay, 15 seconds. The orchestrator may also refuse with
`refused-identity-mismatch` (the daemon id in `[daemon]` is not the one in the certificate; `detail`
names both), `refused-tenant-mismatch` or `refused-certificate-identity`.

`state` is `not-linked`, `linking`, `linked` or one of the refusal reasons above; `since` is when the
link entered it (Unix seconds); `detail` is the orchestrator's sentence for a refusal. The same line in
words goes to stderr, for example `orchestrator link: refused-already-linked: a link for daemon hostbox is
already open`. The daemon's log has one line each time the state changes, never one per retry.

Rule:

- **L1**: `orchestrator_link.socket` is not empty. Reported at the value.
- **L2**: `[orchestrator]` and `[orchestrator_link] enabled = true` are not both set: a daemon has
  one link carrier. Reported at `enabled`.
- **L3** (an orchestrator's file): `[link_listener]` names `cert_file`, `key_file` and
  `client_ca_file`, and `listen`, when given, is an address. See
  [Orchestrator mode](orchestrator-mode.md#accept-daemon-links-over-tls-link_listener).

```text
daemon.toml:7:10: `orchestrator_link.socket` is empty: give a path, or remove the key to use the default
```

### `[session]` and `[network]`

| Key | Default | Meaning |
|---|---|---|
| `session.env` | `{}` | Added to every session's environment. |
| `session.secret_env` | `{}` | Variable name to secret file; set to the file's content (trailing newline stripped) at session start. |
| `session.env_allowlist` | `[]` | Names of the daemon's own variables that every session and worktree setup script also gets, besides the basics (see below). Names only; a reserved name is refused (V16). A project's allowlist, set in the orchestrator, is added to this one. |
| `session.worker_auto_compact` | CLI default | `[session.worker_auto_compact]` with `mode` (`default`, `on`, `off`) and `threshold_pct` (1 to 95, `on` only): whether the CLI of a coordinator's worker session compacts its own context when it fills (#2891). Absent or `default`: the CLI's own behaviour, which for Claude Code is on. Applied to every session in the folder of a coordinator's task except a coordinator's own, as environment variables; a variable of the same name that you set in `[[ai.cli]].env` wins, one in `[session.env]` does not. A bad value is refused (V21). See [Auto-compact of worker sessions](#auto-compact-of-worker-sessions). |
| `session.coordinator_auto_compact` | on, `180000` | `[session.coordinator_auto_compact]`: whether, and at what size of its context, the CLI of a coordinator session compacts its own context (#3229): `mode` (`on`, `default`, `off`) and `window_tokens` (at least 100000, `on` only). A bad value is refused (V21). See [Auto-compact of coordinator sessions](#auto-compact-of-coordinator-sessions). |
| `session.files` | `[]` | `{ file, as, mode }`: copied into the session home, `mode` default `"0600"`. `as` is relative, stays inside the home and outside every CLI config dir. |
| `session.max_depth` | `3` | How deep agents may nest worktrees below the project root: a whole number from 1 to 4, anything else is refused (V20). It is live: an edit is in force within 5 seconds without a restart, and an invalid edit keeps the last good value and shows in `last_error`. Lowering it removes nothing: worktrees and sessions deeper than the new value stay, only new creation is limited. `create_worktree` and `create_session` refuse deeper with `depth_limit`; see [agent tools](agent-tools.md#how-deep-a-tree-of-worktrees-can-grow). |
| `session.role_rules.<code>` | `warn` | Each role rule's mode, `warn` or `block`; the codes are in [agent tools](agent-tools.md#role-rules). `warn` lets the call through and logs it; `block` refuses it with `refused_by_policy`. |
| `session.start_gate.mode` | `warn` | `create_session`, and `create_worktree` with a session, check the daemon's own memory, load and live sessions first. `warn` (the current default; a later release switches it to `block`) only logs a start that would be refused and lets it through; `block` refuses it with `no_capacity` and the reason. A coordinator weighs half of a worker. The scripts no longer have a cap or a gate of their own: a coordinator reads the verdict with the `start_capacity` tool ([agent tools](agent-tools.md)). |
| `session.start_gate.reserve_mib`, `per_unit_mib` | `1536`, `4096` | `per_unit_mib` is the memory one worker gets, 4 GiB by default; a coordinator gets half of it, 2 GiB by default, so both follow this one setting. The workers the daemon holds are `max(1, (memory limit - reserve) / per_unit)`: a 13.5 GiB daemon holds 3 workers and the coordinator, a 6 GiB daemon 1 (it held 3 when `per_unit_mib` was 1536). Set `per_unit_mib = 1536` to get the old sizes back. |
| `session.start_gate.min_available_mib`, `max_load` | `max(1536, 15% of the limit)`, the core count | A start is refused below that available memory or above that one-minute load. Memory or load that cannot be read skips its check. |
| `network.ca_file` | none | An extra CA bundle exported to sessions. |

These names are reserved and refused in `session.env`, `session.secret_env` and `ai.cli.env`: `PATH`,
`HOME`, `TERM`, `COLORTERM`, `GIT_CONFIG_*`, `GIT_SSH_COMMAND`, `GH_TOKEN`, `GH_HOST`,
`GITHUB_TOKEN`, `CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `COPILOT_HOME`, `PI_CODING_AGENT_DIR`,
`XDG_DATA_HOME`, `MICOLD_*`, and the key variable of a CLI that has an `api_key_file` or `token_file`
(`ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, `CLAUDE_CODE_OAUTH_TOKEN`, `COPILOT_GITHUB_TOKEN`).

#### Auto-compact of worker sessions

A worker whose context fills compacts and goes on instead of stalling. The setting is the daemon's
default for every worker session: a session in the folder of a coordinator's task, also one that you open
there yourself. A session that the daemon starts again after a crash of its CLI does not get it until its
next start or resume. A coordinator session has [a setting of its own](#auto-compact-of-coordinator-sessions).
Sessions elsewhere get neither.

```toml
[session.worker_auto_compact]
mode = "on"          # "default" (the CLI's own), "on" or "off"
threshold_pct = 70   # percent of the context window, with "on"; 1 to 95
```

What each CLI supports (checked against Claude Code 2.1.337):

| CLI | `off` | `on` + `threshold_pct` | Mechanism |
|---|---|---|---|
| Claude Code | yes | yes | `DISABLE_AUTO_COMPACT=1`; `CLAUDE_AUTOCOMPACT_PCT_OVERRIDE=<pct>`. `DISABLE_COMPACT` is not used: it also turns off a manual `/compact`. `on` without a threshold leaves the CLI's own |
| Codex, Copilot, Pi, OpenCode | no | no | No control known: the session starts as before, nothing is added, no error |

When the CLI compacts a worker's context, the coordinator gets a `compacted` event in its inbox
(`read_inbox`) naming the worker, and a `context_full` event can be raised again if the context
fills again. Settings per project and per task are planned in #2940.

#### Auto-compact of coordinator sessions

A coordinator runs for days and wakes for every message of its workers, and each wake-up reads its whole
context again. So a coordinator on Claude Code compacts early, also when nothing is configured: it is told
to work with a window of 180,000 tokens. Claude Code keeps about 33,000 tokens of a window free, so it
compacts near 147,000. After a compaction the coordinator still has its role instructions, and they tell
it to read its notes again.

```toml
[session.coordinator_auto_compact]
mode = "on"              # "on" (the default), "default" (the CLI's own) or "off"
window_tokens = 180000   # with "on" only; at least 100000; this is the default
```

- `on` compacts about 33,000 tokens before `window_tokens` is full. So for a compaction near 200,000 tokens
  write `233000`. A number above the model's own window counts as that window.
- `default` tells the CLI nothing. This is the way back to what a coordinator did before this setting.
- `off` never compacts by itself; a manual `/compact` still works.

A `window_tokens` below 100,000, one together with `default` or `off`, and an unknown mode are refused (V21).
Unlike the workers' table, no `mode` means `on`, and `on` without a number means 180,000. Neither table
changes what the other does.

A change is in force within 5 seconds, but a running coordinator goes on as it was started: it gets the new
value the next time it starts or resumes.

| CLI | `on` | `off` | `default` |
|---|---|---|---|
| Claude Code | `CLAUDE_CODE_AUTO_COMPACT_WINDOW=<window_tokens>` | `DISABLE_AUTO_COMPACT=1` | nothing |
| Codex, Copilot, Pi, OpenCode | nothing | nothing | nothing |

**What wins over it.** When the coordinator already gets one of `CLAUDE_CODE_AUTO_COMPACT_WINDOW`,
`CLAUDE_AUTOCOMPACT_PCT_OVERRIDE`, `DISABLE_AUTO_COMPACT` or `DISABLE_COMPACT` from you, whatever its value,
this setting adds nothing. That is a variable in `[[ai.cli]].env`, one of the daemon's that
`session.env_allowlist` or a project's own allowlist names, one that the environment-include script exports,
or a [variable of the project's workers](coordinators.md#a-start-up-script-and-variables) that you confirmed.
A variable in `[session.env]` or `[session.secret_env]` does not reach a session today, so it does not count.

**Claude Code's own settings.** Micold does not read them. A window size set there with Claude Code's own
option (`autoCompactWindow`) loses to this setting while it is `on`, and applies again with
`mode = "default"`. A compaction variable set there is combined with this setting by Claude Code, so the
coordinator can compact earlier or later than you wrote, or not at all; `mode = "default"` is the way out.
When automatic compaction is switched off there (`autoCompactEnabled`), a coordinator does not compact by
itself with `on` or `default` either: switch it on again in Claude Code.

#### What a session and a setup script inherit

A session (terminal or structured, every provider) and a worktree setup script start with an
explicit environment, never the daemon's whole one: the basics, the variables the daemon sets for
that session itself (the task socket, the hook URL and token, the terminal settings, the `gh` and git
credential wiring, `session.env`, the environment-include script's output), and the names on the
allowlist, with the daemon's value. The basics are `PATH`, `HOME`, `LANG`, `LC_*`,
`USER`, `LOGNAME`, `SHELL`, `TERM`, `COLORTERM`, `TMPDIR` and `TZ`, plus the variables that place a
provider's own configuration (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `COPILOT_HOME`,
`PI_CODING_AGENT_DIR`), which the daemon reads itself, and `CLAUDE_CODE_PLUGIN_SEED_DIR`, where the image keeps the
Claude Code plugins it brings. Variables your start script exported are not passed on
unless named in `session.env_allowlist` or in the project's allowlist. A name the daemon does not have
stays unset. The session view lists the names it received, never the values.

`GH_TOKEN` and `GITHUB_TOKEN` (and every other reserved name above), `GIT_ASKPASS` and
`GIT_TERMINAL_PROMPT` can never be allowlisted: use the token store.

After an upgrade the daemon tells you once which of the variables it had are no longer passed on,
by name: `env_notice` in the answer to `list_daemon_details`. It
writes `env-notice` in its data directory once a client has taken the notice; until then it keeps
`env-notice.pending` and repeats the notice on every connect. An orchestrator keeps the names in its
database until you send `dismiss_env_notice`, so restarting it before you read the notice
loses nothing. The daemon-wide list is `session.env_allowlist` in the daemon's configuration file; the
request `get_daemon_env_allowlist` reads it.

#### SSH remotes, signing and registry files

Mount the files these keys name into the pod, from a Secret. The orchestrator writes none of these keys for a
daemon it makes.

- **SSH remotes.** With `ssh_key_file` and `known_hosts_file`, a session's git
  runs `ssh -i <key> -o UserKnownHostsFile=<hosts> -o IdentitiesOnly=yes`. GitHub still uses a
  token; this is for other SSH remotes.
- **Signing.** With `signing_key_file`, `user.signingkey` points at the delivered key; `gpg.format`
  stays as in your git configuration (use `ssh` for an SSH key). Without it, signing is switched
  off (`commit.gpgsign` and `tag.gpgsign` are `false`), so a commit does not fail for a key the
  pod lacks.
- **Corporate CA and proxy.** `network.ca_file` is exported to sessions as `SSL_CERT_FILE`,
  `NODE_EXTRA_CA_CERTS`, `GIT_SSL_CAINFO` and `REQUESTS_CA_BUNDLE`, and the daemon trusts it for
  its own HTTPS (the token reach check). The daemon also uses `HTTPS_PROXY` and `NO_PROXY` from
  `session.env` or `session.secret_env` for that check.
- **Registry files.** Each `[[session.files]]` entry (`.npmrc`, `.pypirc`) is copied from its
  read-only `file` to `as` under the session home with `mode` each time a session starts. A target
  outside the home or inside a CLI's config directory is refused when the file is checked.

### `[startup]`

Absent means no start script.

| Key | Default | Meaning |
|---|---|---|
| `script_file` | required | The script. |
| `shell` | unix `/bin/sh`; Windows `powershell.exe` | Sources the script. |
| `timeout_secs` | `300` | 1 to 3600. |
| `on_failure` | `"refuse"` | `"refuse"` or `"warn"`. |
| `run` | `"every_start"` | Or `"once_per_container"`. |
| `env_file` | none | Secret. `KEY=VALUE` lines visible to the script only. |
| `export_env` | `true` | Variables the script exports reach the daemon and its sessions. |

#### What the start script does

The daemon runs the script once per start, before it listens, as its own user, in its data
directory. Nothing connects while it runs.

- **Installs go to your home, not root.** The script runs as you, so `npm install -g`, `pip
  install --user` or a download lands under your home directory; point `PATH` there with
  `export PATH="$HOME/.local/bin:$PATH"`. It cannot use `sudo` or write system directories unless
  your account may.
- **Only what it exports reaches sessions.** A plain `FOO=1` stays in the script; `export FOO` puts
  it in the daemon and every session. A value in `env_file` is readable as `$TOKEN` in the script
  and reaches no session unless the script runs `export TOKEN`.
- **Relation to environment-include.** The script's exports are the daemon's own environment.
  Environment-include (which sources your shell profile for each folder) runs on top and wins for
  a variable both set; then `[[ai.cli]]` `env`, `[session.env]` and `[session.secret_env]`, and
  last the variables the daemon sets for each session (`MICOLD_*`, `TERM`, `COLORTERM`), which a
  script cannot change.
- **`run`.** `"every_start"` runs it each start. `"once_per_container"` skips it while the shell,
  the script and the `env_file` are unchanged since a run that succeeded; a failed run is never
  recorded, so it runs again.
- **Failure.** Exit status non-zero, a signal, a timeout, a shell that does not start, or a missing
  `script_file` or `env_file` is a failure. With `"refuse"` the daemon does not start and prints the
  status and the last 200 lines of the output; with `"warn"` it starts, discards the script's
  exports, and reports a warning with the same text. A timeout stops the script and its children.
- **A change does not re-run it.** Editing the script, its `env_file` or the `[startup]` table in a
  running daemon never runs it again; the daemon reports that a restart is needed.
- **Secrets in output.** The output goes to the daemon log and to `startup-result.json`. A script
  that prints a secret leaves it in both.
- **Windows.** The default shell is PowerShell. Capturing exports works for PowerShell only.

#### How it reaches the daemon

Mount the script and its `env_file` into the pod and name their paths in the table. The request `get_startup` of
the client API answers with the script and how its last run went. See [the pod's start
script](kubernetes-daemons.md#a-start-script-for-a-pod).

#### When it fails

A start the script refused shows the daemon in an error state with the exit status and the last 200 lines of the script's
output. With `on_failure = "warn"` the daemon serves, and `get_startup` answers with the failure and the same lines. The
output is also in the daemon log under the `startup` target.
The output can echo what the script read: do not print secrets.

## Removing the settings keys of the retired runtimes

Kubernetes is the only runtime a daemon runs in. The container sandbox's settings keys
(`sandbox`, `container_name` and the image it ran) in `settings.json` are retired, and
a daemon whose data directory holds a `settings.json` with one of them does not start.
`micold-daemon config --migrate` removes them, at the top of the file and inside its `daemon` block;
it never runs by itself:

```sh
micold-daemon config --migrate --dry-run   # list what would go, change nothing
micold-daemon config --migrate             # remove them
micold-daemon config --migrate ~/.local/share/micold/settings.json   # a file you name
```

Without a file it takes `settings.json` in the application's data directory. Before it writes, it
copies the original to `settings.json.bak` (only if that copy does not exist yet), and it prints each
key it removed. Daemon entries you saved for a removed runtime stay in the file and are never started. Exit 0:
migrated, or nothing to migrate (a second run changes nothing); exit 1: the file cannot be read or
written; exit 2: wrong arguments.

## When the daemon refuses to start

Both refusals exit with status 2 before the daemon opens a socket or a port, print the reason on
standard error and write it to the daemon's log as `fatal:`.

| Message | What to do |
|---|---|
| `unsupported runtime "<kind>": Kubernetes is the only runtime (see docs/user-guide/kubernetes-daemons.md)` | The file's `daemon.kind` is `<kind>`, or there is none (`<missing>`, also when no file is found). Run the daemon [in a pod](kubernetes-daemons.md), with `kind = "kubernetes"`. |
| `unsupported config: key "<key>" in <path> was removed; run micold-daemon config --migrate <path>` | The `settings.json` at `<path>` still holds a [retired key](#removing-the-settings-keys-of-the-retired-runtimes). Remove it as below. |

Migrate **after** the upgrade: the previous release writes the retired keys again each time it saves.
Where the daemon runs as a process you can reach, run the command
the message gives and start it again.
A pod that restarts in a loop cannot be entered with `kubectl exec`, so run the command in a pod of
its own on the same volume:

1. Stop the daemon (`stop_provisioned_daemon`, or scale its workload to 0), so the volume is free.
2. Start a pod with the same image, user and group, the daemon's volume claim mounted where its
   `daemon.data_dir` is, and the command
   `micold-daemon config --migrate <data_dir>/settings.json`. Its log lists the keys it removed.
3. Delete that pod and start the daemon again.

## Loading and live reload

`micold-daemon [--config <path>] [--kind kubernetes]` reads the file at start.

- **Where the file is.** `--config <path>` wins. Without it, the daemon reads
  `/run/micold/config/daemon.toml`, where a pod mounts it, else `<data dir>/daemon.toml`.
- **No file.** The daemon does not start: no file means no runtime
  ([exit status 2](#when-the-daemon-refuses-to-start)). A `--config` naming a file that is missing, or
  a file that is invalid for another reason, exits with status 1.
- **The file wins over the old variables.** Every value the file sets (`daemon.data_dir`,
  `daemon.home`, `daemon.idle_stop`, `daemon.log`, `daemon.time_zone`,
  `listen.tcp`, `auth.client_token_file`, `storage.clone_root`) beats the matching `MICOLD_*`
  variable (`TZ` for the time zone). A value the file leaves out still comes from the variable until
  the variables are retired.
- **A daemon started from inside a session.** A session's environment carries
  `MICOLD_DAEMON_CONFIG`. A daemon started there refuses the default location and exits naming
  `--config`: start it with `--config <path>`.
- **Live reload.** The daemon watches the directory of the file and of every secret file it names,
  and re-reads them every 2 seconds as a fallback (bind mounts from a VM and network filesystems
  send no events). A change is in use within 5 seconds, with no restart. A Kubernetes ConfigMap or
  Secret update is seen too. The daemon never writes the file or a secret.
- **Which keys need a restart.** `[github.tokens]`, `[git]`, `[[ai.cli]]`, `[ai]` and `[session]`
  are live. `[daemon]`, `[listen]`, `[auth]`, `[ssh]`, `[storage]` and `[startup]`
  are read once: after an edit the daemon keeps running on the old values and reports
  `restart_needed`, naming the keys. `[[projects]]` is read at start only too, but an edit to it is
  not reported: restart the daemon to serve a project added to the file.
- **An invalid edit keeps the last good configuration.** A file with a syntax error, a failing rule
  or a secret file it cannot read is ignored whole: no key of it is applied, the daemon logs why and
  reports it as `last_error`. A removed file keeps the last configuration. A secret file that is not
  there yet is waited for and reported only if it is still missing after 120 seconds.
- **The `config` diagnostic section.** The daemon reports the file path, its schema and kind, the
  hash of what is in force (`applied_hash`), every resolved value as `micold-daemon config check`
  prints it, `restart_needed` with the keys, and `last_error`. A secret is shown as a path and
  whether it is readable, never its content. On Windows the mode check does not apply and a secret
  is shown as `readable, ACL not checked`.

## Examples

A complete file is in the repository, `crates/micold-core/tests/fixtures/daemon_config/kubernetes.toml`;
it passes `micold-daemon config check`. A minimal file:

```toml
schema = 1

[daemon]
name = "k8s-dev"
kind = "kubernetes"

[[github.tokens]]
name = "acme-org"
token_file = "/run/micold/secrets/github/acme-org/token"
repos = ["acme/*"]

[[ai.cli]]
id = "claude_code"
token_file = "/run/micold/secrets/ai/claude_code/token"
```
