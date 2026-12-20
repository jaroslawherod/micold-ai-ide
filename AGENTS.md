# AGENTS.md

Shared repository guidance for coding agents (Claude Code, Google Antigravity, Codex, etc.).
Host-specific addenda live in `CLAUDE.md`.

## Response style: be concise

Skip greetings, preambles, and recaps. Do not open with phrases like "I'd be happy to help",
"Great question", or "Sure, I can do that". Do not close with a restatement of what you just did
unless the user asks for a summary. Answer directly: for a question, give the answer; for a task,
make the change and report only what changed and any follow-up the user needs to take. Output code
without wrapping explanation unless the user asks how or why. Prefer one line over a paragraph, and
a paragraph over a bulleted essay, when either communicates the same information.

## Follow-ups go to the project chat

Do not reply in a finished cloud thread to ask a follow-up: after more than an hour idle, one reply
re-writes the whole cache. Ask in the project chat, or start a fresh thread.

## "Start work on issue": worktree and autopilot session

When the user says to start work on an issue (`#<issue>`), do not work on it in the current
session. When `create_worktree` / `create_session` are available, create a worktree for the issue
with `create_worktree` (`github_issue: <issue>`), then `create_session` in that worktree with the
prompt `/speckit-autopilot #<issue>`. Report the worktree and session id. (When those MCP tools are
unavailable, create a git worktree under `.claude/worktrees/` on a dedicated branch.)

## Keep the context small: read line ranges, wait without polling

Every tool call re-reads the whole conversation, so call count and output size are what cost.

- **Read files with the dedicated file-read tool, not `sed -n`, `cat`, `head`, or `tail`.** Find
  lines with `grep -n` in the shell, then read only the needed range.
- **Never poll with `sleep` loops or repeated `gh pr checks`.** Run waits asynchronously or in a
  single blocking wait script that exits on the terminal state, and act on completion.
- **Batch probes into one call.** Combine independent `git status`, `ls`, `grep -n`, and `gh pr
  view` calls into one shell command, and issue independent file reads in parallel.
- **One session per unit of work.** Start a fresh session (or subagent) per feature phase or
  milestone, and hand state over in a file — a ledger, `tasks.md`, a commit — not in conversation.

## Put cheap work on a cheaper model, in a fresh context

Move work down a model only where it starts a **fresh context**: switching the model
mid-conversation re-writes the whole cached context for the new model, which costs more than it
saves.

- Use lightweight subagents for locating code, tracing call paths, mechanical git/copy tasks,
  re-review rounds, and static checks.
- Stay on the session model for writing specs and plans, debugging, architecture, and non-trivial
  Rust.

## Use `mise` tasks, not raw `cargo` commands

Prefer `mise run <task>` over invoking `cargo` directly — the tasks in `mise.toml` are the
canonical way to build, test, and run this project, so use them instead of rediscovering the
right `cargo` invocation each time. `mise tasks` lists every task with its description; the ones
whose use is not obvious from that:

- `mise run gate` — CI's merge gate locally, in CI's order: `cargo fmt --check`, clippy (core, then
  workspace, `-D warnings`), `cargo test --workspace`, then `scripts/tests/*.test.sh`. **Optional**:
  GitHub Actions on the PR is the gate, and nothing blocks a push on a local run. Autopilot units
  never run it; before pushing they run only cheap checks (`mise run check`, `cargo fmt --check`, a
  targeted test, the touched crate's tests, the changed scripts' suites).
- `mise run check` — `cargo check --workspace`: no linking, so it is the fast loop while editing.
  `mise run test`/`mise run gate` link the test executables of every crate; a
  whole-workspace test run is heavy on disk and I/O. Iterate with `mise run check` or a single targeted test (`scripts/build-lock.sh cargo test
  -p <crate> <test_name>`, or `mise run test-core` for the core crate); leave the `--workspace`
  test run to CI. See `docs/development/shared-build.md`.
- `mise run test-core` — test only the render-free core (`cargo test -p micold-core
  --all-targets`); no GUI, so it is much faster for logic-only changes.
- `mise run image` — build the `:dev` sandbox image from the working tree; `mise run test-sandbox`
  then runs the real-runtime sandbox suite against it (both crates, release, one at a time). Those
  tests are off by default, so `mise run test` does not need a container runtime installed.
- `mise run duplication` — fail when code duplication passes its budget (jscpd, similarity-rs); not
  in the gate. See `docs/development/duplication.md`.

The first `mise run <task>` in a fresh worktree/clone requires trusting the repo's `mise.toml`
once via `mise trust` (mise refuses untrusted configs by default).

If `cargo` is "not found" (the autopilot preflight says `missing tools: cargo`), it is installed
through mise but not on the session's `PATH`. Do not install anything: run
`export PATH="$HOME/.cargo/bin:$HOME/.local/share/mise/shims:$PATH"` in the shell, or prefix the
command with `mise exec --` (e.g. `mise exec -- cargo --version`). `mise install` is only needed
when `mise exec -- cargo --version` itself fails. Never unset or replace `PATH`.

## Search for an existing helper before writing a new one

Before adding a function, type or test fixture, `grep -n` the crates for what it does (a verb, a
distinctive literal) and reuse or extend a match. Copying a block and editing it is the failure
`mise run duplication` budgets; extract the shared part instead.

## One target directory, one build at a time

`mise run` builds share `target-shared/` beside the main checkout (`scripts/build-lock.sh
--print-target-dir`); a bare `cargo` in a worktree builds into a private `target-shared/` beside the
worktree instead. Expect to wait behind another worktree's build (`Blocking waiting for file lock`)
and leave it that way — never point `CARGO_TARGET_DIR` somewhere private. `MICOLD_NO_BUILD_LOCK=1`
skips the git-dir lock for a one-off run. When disk is short, use the `reclaim-disk` skill. Why:
`docs/development/shared-build.md`.

## Merging and shared shells

- Run `scripts/premerge-check.sh <ledger> <pr>` before arming `wait-merge.sh`; act on its `reason=`.
- `gh` unauthenticated: `gh auth status`, retry once. Confirm a merge in `git log origin/main`.
- Red CI: triage it as code, flaky or infra first; infra goes to the parent as `blocked`.
- A new `docs/` page needs its `docs/SUMMARY.md` entry; i18n keys are dotted (`signin.title`).
- Kill by pid, never a broad `pkill`.

## Host mapping (Claude Code ↔ Antigravity)

Skills live in `.claude/skills/` (single source of truth for Spec Kit and shell tests).
Antigravity discovers them via `.agents/skills.json`.

| Concept | Claude Code | Antigravity |
|---|---|---|
| Rules | `CLAUDE.md` (imports `@AGENTS.md`) | `AGENTS.md` |
| Hooks | `.claude/settings.json` | `.agents/hooks.json` → `scripts/hooks/agy-adapter.py` |
| Read / shell | `Read` (`offset`/`limit`) / `Bash` | `read_file` (`StartLine`/`EndLine`) / `run_command` |
| Subagents | `Agent` (`.claude/agents/*.md`) | `invoke_subagent` (`Explore` → `research`; others: `define_subagent` using `.claude/agents/*.md` or `self`) |
| Ask user | `AskUserQuestion` | `ask_question` |
| Background wait | `Bash` `run_in_background` / `Monitor` | `run_command` (`WaitMsBeforeAsync` + `NotificationTimeoutSeconds`) |

Claude-only: `LSP` (`rust-analyzer-lsp`), `caveman` plugin, `context: fork`/`model:` skill
frontmatter, `context-hook.py` token/batching advisories, `scripts/autopilot-tokens.py`.

- Copilot and OpenCode natively discover `AGENTS.md` and `.claude/skills/`; do not duplicate skill files.
- `.agents/hooks.json` runs with `cwd=.agents/`, must fail open with `{}` on exit `0` (missing `python3` or malformed nested JSON), and denies via `{"decision":"deny","reason":"..."}` on exit `0`.
- When changing `.claude/*`, `.agents/*`, or `AGENTS.md`, check `scripts/tests/{agy-hooks,settings-hooks,documentation-set,premerge-check,ci-plan,classify-change}.test.sh`.
