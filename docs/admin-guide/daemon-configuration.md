# Daemon configuration (reference)

You need this page only if you run a daemon yourself. A daemon that the orchestrator makes gets its
configuration by itself.

The daemon reads one file, `daemon.toml`: `--config <path>`, else `/run/micold/config/daemon.toml`, else
`<data dir>/daemon.toml`. Check a file with `micold-daemon config check`. A file that is invalid is ignored
whole; a running daemon keeps its last good configuration. Edits to `[git]`, `[[github.tokens]]`, `[ai]`,
`[[ai.cli]]` and `[session]` apply live; the other tables need a restart.

A minimal file:

```toml
schema = 1

[daemon]
name = "k8s-dev"
kind = "kubernetes"

[[github.tokens]]
name = "acme-org"
token_file = "/run/micold/secrets/github/acme-org/token"
repos = ["acme/*"]
```

Unknown keys are refused. A key ending in `_file` that holds a secret names a file only the daemon's user
can read (`0600`, or a Secret mounted `0440`).

## Keys

| Key | Default | Meaning |
|---|---|---|
| `schema` | required | `1` |
| `daemon.name` | required | Name shown in the web client |
| `daemon.kind` | required | `"kubernetes"`, the only runtime |
| `daemon.id` | `"local"` | Id of this daemon's rows; `a-z 0-9 . _ -` |
| `daemon.data_dir`, `daemon.home` | `/var/lib/micold-ai-ide`, user's home | State directory and `HOME` |
| `daemon.time_zone`, `daemon.log`, `daemon.idle_stop` | system, `info`, `off` | Time zone, log filter, idle stop |
| `storage.clone_root` | `/data/repos` | Where repositories are cloned |
| `projects[].path`, `.remote` | none | Projects served at start; cloned from `remote` if absent |
| `github.tokens[]` `name`, `token_file`, `repos`, `host` | host `github.com` | GitHub tokens; the most specific `repos` match wins |
| `git.config_file`, `ssh_key_file`, `known_hosts_file`, `signing_key_file` | none | Git settings, SSH key for other remotes, commit signing |
| `ai.default`, `ai.cli[]` | | AI CLIs offered: `claude_code`, `copilot`, `pi`, `codex`, `opencode` |
| `ai.cli[].id`, `enabled`, `version`, `args`, `model`, `env` | | Per CLI settings (no secrets in `env`) |
| `ai.cli[].token_file`, `api_key_file`, `sign_in_file` | none | One sign-in per CLI |
| `ai.cli[].provider`, `provider_file` | none | Claude Code through a cloud provider |
| `coordinator.allow`, `coordinator.ask` | built in | Claude Code permission rules for a coordinator session; a list replaces the default |
| `orchestrator.url`, `ca_file`, `cert_file`, `key_file`, `enrollment_token_file` | none | Link to an orchestrator over TLS |
| `orchestrator_link.enabled`, `socket` | false | Link over a local socket |
| `session.env`, `session.secret_env`, `session.env_allowlist` | empty | [Variables for sessions](#variables-for-sessions) |
| `session.files[]` `file`, `as`, `mode` | empty | Files copied into the session home (`.npmrc`, `.pypirc`) |
| `session.max_depth` | `3` | How deep assistants may nest worktrees (1 to 4) |
| `session.start_gate.mode` | `warn` | `block` refuses a start when the daemon lacks room |
| `session.worker_auto_compact`, `session.coordinator_auto_compact` | CLI default, on | When the CLI compacts its context |
| `network.ca_file` | none | Corporate CA, exported to sessions |
| `startup.script_file`, `shell`, `timeout_secs`, `on_failure`, `run`, `env_file` | none | A script run before the daemon serves |

## Auto-compact of workers

```toml
[session.worker_auto_compact]
mode = "on"           # "default", "on" or "off"
threshold_pct = 70    # 1 to 95, with "on"
```

For a Claude Code worker, `threshold_pct` is a percentage of the model's context window, counted up
to 400,000 tokens. On a model with a 1M window, 70 compacts at about 270K tokens; with no setting,
Claude Code 2.1.358 compacts near 370K. A threshold never makes it compact later than that.

On a model with a 200K window, 70 compacts at about 130K tokens. This includes models that have no
larger window (such as Haiku 4.5), where earlier releases had no effect.

The daemon sets `CLAUDE_AUTOCOMPACT_PCT_OVERRIDE` and `CLAUDE_CODE_AUTO_COMPACT_WINDOW`. The window
replaces an `autoCompactWindow` in Claude Code's settings. If your own variables set the percentage,
the daemon adds neither; if they set only the window, yours is kept.

## Publishing by workers

A Claude Code worker in a worktree is allowed to run `git push -u origin HEAD`,
`git push origin HEAD` and `gh pr create` without asking. Other commands, force pushes and merges
included, are judged as before. If auto mode refuses another form of a publish command, switch the
session's permission mode to Default in the app: the command then asks you, and you can approve it.
A `deny` or `ask` rule of the project still applies.

## Variables for sessions

Every session and worktree setup script gets `[session.env]`, and `[session.secret_env]`, which names
a file for each variable. The file is read at each start, without its trailing newline; one that
cannot be read leaves the variable unset, with a warning in the log.

When several sources set one name, the later wins: the daemon's own environment (the start script's
exports, `session.env_allowlist`), the environment-include script, `ai.cli[].env`,
`session.secret_env`, `session.env`, and last what the daemon sets for the session.

A compaction variable here (such as `DISABLE_AUTO_COMPACT`) counts as your own: a coordinator then
gets nothing from `session.coordinator_auto_compact`.

## Claude Code routes

Pick one way for the daemon to reach Claude, on the `claude_code` entry:

| Route | Keys |
|---|---|
| Delivered sign-in | `sign_in_file` |
| Long-lived token (`claude setup-token`) | `token_file` |
| API key | `api_key_file` |
| Amazon Bedrock, Google Vertex AI, Microsoft Foundry | `provider = "bedrock"`, `"vertex"` or `"foundry"`, plus `provider_file` |

```toml
[[ai.cli]]
id = "claude_code"
provider = "vertex"
provider_file = "/run/secrets/gcp-sa.json"
env = { CLOUD_ML_REGION = "global", ANTHROPIC_VERTEX_PROJECT_ID = "my-project" }
```

Using Claude through a daemon is subject to
[Anthropic's terms](https://code.claude.com/docs/en/legal-and-compliance).

## Git author of a session

A session commits as the first identity that resolves:

1. The git identity set in the project's settings.
2. The `[git] config_file` of the daemon.

Without either, `git commit` fails and the session environment holds `MICOLD_GIT_IDENTITY_MISSING`.
A coordinator's worker needs an author, or the start is refused `access_missing`.

## When the daemon refuses to start

It exits with status 2 and prints the reason.

| Message | What to do |
|---|---|
| `unsupported runtime "<kind>": Kubernetes is the only runtime` | Set `daemon.kind = "kubernetes"` |
| `unsupported config: key "<key>" in <path> was removed` | Run `micold-daemon config --migrate <path>` |
