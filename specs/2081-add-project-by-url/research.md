# Research: Add a project by GitHub URL

## R1. Where clone state lives

Decision: the daemon, as a sidecar `clones.json` (identity -> `{dest, state}`) beside
`projects.json`; the project itself is registered in the catalog at `dest` at submit time, so the
feed, forget and worktree code see one row. Ready = ledger entry removed after the rename.
Rejected: (a) a field on the persisted `Project` in `projects.json` - changes the on-disk format
shared with the desktop path and needs a migration for a transient state; (b) orchestrator-side
state - violates Principle II/IV (daemon owns projects; local mode has no orchestrator DB) and is
lost for a direct daemon; (c) derive from disk (`.partial-*` exists) - cannot represent failed.
Restart: a `cloning` entry becomes `failed(interrupted)` at startup, after the `.partial-*` sweep.

## R2. Wire shape

Decision: extend `add_project` with an alternative `url` (exactly one of `path`, `url`); new daemon
message `ClientMsg::ProjectAddUrl {req, url}` answered like `ProjectAdd`; state as an optional
`clone` object on the project in the feed (`{"state":"cloning"}`, `{"state":"failed","reason":"..."}`;
absent = ready). Retry = re-add (FR-009); Remove = `forget_project`. `PROTOCOL_VERSION` 88.
Rejected: separate `clone_project`/`retry_clone` requests (more surface for no gain); a new feed
event stream for progress (the snapshot already fans out to every socket).

## R3. Credentials

Decision: per-command `-c credential.helper=` (clears inherited helpers) then
`-c credential.helper=!<abs gh> auth git-credential`, `gh` found by `micold_core::github::locate_gh_on_host`.
No `gh`: omit the helper, clone anonymously. Never writes git config. The https clone URL is always
canonical, so `git@` input needs no SSH key. M4c on main: none (checked 2026-12-02; `github.rs`
only reads issues through `gh`; `git_credential.rs` serves sandboxed sessions from daemon config).
Rejected: `gh repo clone` (a second path, its own prompts); reading `gh auth token` into a URL or
env (token in process args or env, SC-005); the sandbox `git_credential.rs` helper (needs session
config, wrong lifecycle).

## R4. Cancellation and cleanup

Decision: the clone runs `git clone` as a spawned child polled by the job; Remove sets a cancel
flag, kills the child, waits, deletes `.partial-*` of the identity and `dest`. Startup deletes every
`.partial-*` under the root. Rejected: letting the clone finish then removing (minutes of waste,
FR-013 says cancel).

## R5. Failure text

Decision: `CloneReasonWire` is a closed enum without a message; `AuthRequired` maps to
`not_found_or_no_access`; the raw `Other(text)` goes only to the daemon log after URL/credential
scrubbing. Rejected: forwarding a scrubbed string (a scrubber miss would leak, FR-014/SC-005).

## R6. Directory and identity

Decision: `<clone_root>/<owner>/<repo>`, both lower-cased (GitHub is case-insensitive); distinct
owners give distinct dirs. Dedupe compares the normalised identity with every catalog project's
origin (`project_identity` remote form) and the ledger. Rejected: flat `<repo>` (collisions).
