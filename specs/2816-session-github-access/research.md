# Research: GitHub access and git identity for workers and coordinators (#2816)

Read at the branch's merge of `origin/main` on 2026-12-22. "Verified" means read in the code; what was not run or not read is under *Unverified*.

## R1. Where the start decision is made

**Decision**: One pure decision in a new `crates/micold-core/src/orchestrator/access.rs`, fed by a new `crates/micold-daemon/src/orchestrator/project_access.rs`. Three callers: `start_task`, a coordinator's `create_worktree`, and `start_capacity` with a project. It runs after the selection and queue rules and before `start_flow::start_unit`; for `start_task` also before `queue::claim`, so a slow GitHub check holds no board place. `claim` checks its own rules again.

**Rationale**: `coordinator_calls::start_worktree` is the one path of both starts (verified: `serve_queue` calls it). A project outside the selection still gets `project_not_assigned` first.

**Rejected**: a check in `Directory::hold_location` (runs after the worktree exists, and also serves user-started sessions, which must still start); a check on the daemon (it does not know the project's tokens).

## R2. What "usable token" means

**Decision**: Per repository on github.com (`GithubRepo::from_remote_url`): choose with `TokenService::resolve_for_repository`, then `GET /repos/{owner}/{name}` through the existing `GhRest` trait. `ChosenToken::None`, `Unsaved` and `Ambiguous` are missing. 401 is rejected. 200 with `permissions.push` false, 404, 410, or 403 without a rate-limit message is "cannot push". No answer in 30 s (`github_writes::TIMEOUT`), 429, a rate-limited 403 and 5xx are *not verified* and do not refuse. Repositories are asked in parallel under one 30 s limit. No cache.

**Rejected**: `GET /user` (says nothing about the repository); a trial push (writes); caching a verdict (a saved fix must count at once, SC-003).

**Limit**: for a fine-grained token `permissions` can describe the user's role and not the token's scope, so a read-only one may pass. The push then fails in the session. The guide says so.

## R3. How the orchestrator learns that a daemon has an author

**Decision**: `DaemonFacts` (`crates/micold-core/src/orchestrator/facts.rs`) gains `git_author: bool`, `#[serde(default)]`, also in `StructuralKey` so a change is sent at once. The daemon computes it from `[git] config_file` alone (`git config --file`, both keys, non-empty). Only the boolean is sent. The orchestrator uses the last value of the current link, stale or not; a link that has not reported leaves the author *not verified*, and the start finds no room until the report (changed in M1, review A F2).

**Rationale**: the configuration can change while a daemon runs (`config_watch.rs`), so a value fixed at connect would go out of date. `git_identity::missing_for` cannot be reused as it is: it also accepts the machine user's configuration.

**Rejected**: a link capability (fixed at connect); asking each daemon at start (a round trip per candidate).

**Settles two assumptions**: `missing_for` honours `config_file` for `Kind::Container` and `Kind::Kubernetes` only (verified). Pods are the only runtime (constitution IV), so the report is false for any other kind. No coordinator call can name a daemon: `create_worktree` reads `project` and `branch` (verified), so FR-022's named-daemon rule has no caller and gets no code. A contract test pins that the coordinator's call takes no daemon.

## R4. Placement by author

**Decision**: `placement::Candidate` gains `git_author`. A new pure `placement::author(candidates, repositories)` answers `Present`, `Missing` or `NoneEligible` over candidates that pass every check but room. When the project has no author, `start_unit` gets only the candidates with one, so its existing order, room and next-candidate loop stay unchanged and `no_capacity` keeps its meaning.

**Rejected**: preferring daemons with an author in the sort (a full one would fall through to one without).

## R5. Which project a repository's order belongs to

**Finding (verified)**: `TokenService::location_order` looks up the registry row by the *daemon project's* identity, which is the repository's. For a project with several repositories that row may not exist or be another one, so its mapped token and author are not found; only an owner match works.

**Decision**: Orders for a coordinator's start name the *access project*, the registry project the unit belongs to. During the start it is passed explicitly; afterwards it is derived from the stored unit (`UnitRecord`'s project, `UnitWorkspace.sources`, the unit's daemon and session). `rehold_locations` and `rehold_project` use the same derivation.

**Rejected**: a column in the task book (a second record of a fact the units table already keeps).

## R6. Several repositories in one session

**Decision**: The workspace session gets one task holding one grant per repository. `WorkspaceProvision` carries a `WorkspaceAccess`; a new `WorkspaceHold` message hands it again after a restart, before the session resumes. The task socket's request gains an optional repository: `get <host>/<owner>/<name>`. The credential helper sends git's `path` (`credential.<base>.useHttpPath=true`, already used by `task_git_child`); the `gh` shim sends the origin of `$PWD`. A task with several grants refuses a bare `get` and says to run in a repository's directory. The author variables are the project's.

**Rejected**: one task per worktree (the session has one environment and so one socket); the first repository's token for all (breaks FR-002).

**Also found (verified)**: `DaemonState::workspace_sessions` and the hooks' workspace deny rules are memory only. `WorkspaceHold` carries the worktrees, so the daemon rebuilds the directory arguments and the deny plan before the session resumes.

## R7. Can one session reach another's hand-over socket?

**Finding (verified)**: yes. All sessions of a daemon run as one user; sockets are in `micold-tasks-<uid>/…/t<n>/sock`, mode 0700 for that user, and the server checks no peer.

**Decision**: check the peer. `SO_PEERCRED` gives the pid; the daemon walks `/proc/<pid>/stat` parents to a registered session root and answers only when that session is bound to the task. The daemon's own git children are registered by pid. Anything else is denied, naming no token.

A process that detaches (a double fork) would be re-parented outside its session and be denied its own token, so each session root becomes a child subreaper (`PR_SET_CHILD_SUBREAPER`). No spawn site can do this today (verified): a terminal session starts through `portable_pty::CommandBuilder` in `supervisor.rs` (`PtySession::spawn_answering`), which offers no hook, and a structured one through `Command` in `structured.rs` (`StructuredSession::spawn`). The `pre_exec` of `micold_core::spawn` starts only the detached daemon. **New**: a subcommand `micold-daemon session-exec -- <command> <args>`, dispatched in `main.rs` like `git-credential`, that sets the attribute and then execs the command. Both spawn sites start the session through it. The attribute survives `execve`, and the pid is unchanged, so `ProcessTree::adopt`, the process group and the exit status work as today. The daemon resolves the command in the session's `PATH` before the spawn, so a missing CLI still gives today's error. The wrapper's path is a setting of the state, as `relay_exe` is for the hooks, because `current_exe` in a test is the test binary.

**Built (2026-12-23)**: Claude Code does not collect the children it adopts, so for an AI CLI the wrapper stays as the parent (`session-exec --stay`) and collects; the CLI shares its process group, dies with it, and its exit status or signal is the wrapper's. A shell collects what it adopts and keeps the exec form.

**Rejected**: secret socket names (`/proc/<pid>/environ` shows them to the same user); trusting `MICOLD_TASK_ID` (the caller sets it); a `pre_exec` hook (possible for the structured site only); making the daemon the subreaper (it then no longer knows which session a detached process came from).

**Remaining risk, for the owner**: a process of the same user can still read another's memory or environment, and the `gh` shim puts `GH_TOKEN` in `gh`'s environment while it runs. FR-003 therefore holds for every request to the system, not against a hostile agent on the same daemon. Closing that needs a user or pod per session, which this plan does not include. The guide states it.

## R8. A coordinator's own commits

**Decision**: The daemon sets `GIT_AUTHOR_*` and `GIT_COMMITTER_*` from `state_area::AUTHOR` on every spawn of a session in a state area. No order is involved, so a restart changes nothing and no project's author can reach it.

**Rejected**: `user.name` in the area's git config (the environment wins over it).

## R9. Reading and filing issues

**Decision**: Four coordinator tools, `list_issues`, `get_issue`, `create_issue` and `comment_on_issue` ([contract](contracts/mcp-tools.md)); the first and the last were added on 2026-12-23 at the owner's request (ledger D27), on the same path, and GitHub's own MCP server was not chosen. The orchestrator authorizes, resolves the repository and calls GitHub. For `create_issue` the daemon asks the orchestrator to check the draft, opens the existing confirmation (`mcp/confirm.rs`, new `ConfirmTarget::Issue`), and on an allow sends the confirmed draft. `CallKey` already binds the arguments, so a changed draft asks again. The owner chose one confirmation per coordinator session and repository (ledger D29), so the orchestrator answers the check with "confirm" or with the filed issue, and keeps the approval in its store beside the coordinator's session; the daemon keeps none, because its state may be lost.

**Rationale**: the prompts, the 60 s and 10 min rules and the viewer rule exist in the daemon's registry and its client relay. Losing the daemon loses the pending prompt, and nothing is filed.

**Rejected**: a second confirmation registry in the orchestrator. The orchestrator therefore trusts the daemon's statement that the user allowed the filing, as it already trusts it for the caller's session.

## R10. Masking a token an agent prints

**Finding (verified)**: the orchestrator keeps no transcript; it relays the daemon's structured events, which the daemon also saves to its volume (`HistoryStore::save_events`). It saves terminal history only for the terminal an AI CLI runs in, never for a shell (`state.rs`, `covered`). The CLI writes its own transcript on the same volume: Claude Code's is `<conversation>.jsonl` (`provider.rs`), and each subagent has a separate file, named by `agent_transcript_path` in the `SubagentStop` hook, which `hooks.rs` already reads.

**Decision**: a `SecretMask` in new `crates/micold-core/src/secret_mask.rs`, at every place the system stores or relays text:
1. the daemon's structured events, before they enter the session's stream, and so before they are saved;
2. the saved terminal history snapshot, before it is written;
3. every file Claude Code stores for the session: the transcript of each conversation the session ran (`/clear` starts a new one), everything under the directory `<conversation>/` beside it, and each reported `agent_transcript_path`. Matches are overwritten in place with the same number of `*`, so offsets and JSON stay valid while the CLI appends. It runs on `SubagentStop` for that agent's file, and for all files after each turn, at session end and before a resume. A reported path is used only when it resolves to a regular file inside the CLI's configuration directory;
4. in the orchestrator, the arguments of every `CoordinatorCall` (messages, plans, task briefs, issue drafts) and every audit detail, against all stored token values.

The daemon keeps each value handed to a session, replaced ones included, in memory while the session is listed.

**Gap against FR-017's wording**: for item 3 the plain value is on the daemon's volume from the CLI's write until the turn (or the subagent) ends. It stays longer, or for good, when:
- the daemon stops in the middle of a turn: until the session resumes, and for good if it never does;
- the daemon stops in the middle of a turn and the token is replaced or removed before the resume: the old value is then unknown, so it stays;
- the session runs another AI CLI: the stores of Codex, Copilot, Pi and OpenCode are not scrubbed (items 1, 2 and 4 still apply);
- the value is in a file Claude Code shares between sessions, such as its prompt history. That holds what a user typed, not what an agent printed.

The guide lists these cases.

**Trial of the `PostToolUse` hook (T037, Claude Code 2.1.357)**: the CLI ran against a scripted stand-in of the API and an HTTP hook, as the daemon's is, that answered `hookSpecificOutput.updatedToolOutput` with the tool's own response, the token masked. For Bash, Read and Grep the CLI put it in the place of the output everywhere: in the request to the model, in the transcript (`tool_result` and `toolUseResult`) and in its stream. The plain value was in no file. The answer has to keep the shape of the tool's response, which masking in place does. **Decision**: the daemon answers it. It closes the gap for the output of a tool that succeeded. Not covered, and left to the scrub: a tool that failed (another hook reports it), an answer too long for one hook call (4 MiB), and text the model wrote itself.

**Pieces**: what a model writes reaches the event stream in pieces, so a value in several of them is masked from its first 8 characters on (`EventMask`); up to 7 characters of it can stay.

**Rejected**: rewriting the file through a rename (the CLI may hold it open); masking the live terminal (out of the requirement).

## R11. The kind stack

- `git push` over HTTPS to the fake GitHub with a token works and is recorded (`fake_github.rs`, `pushes()`), verified.
- `GET /repos/{owner}/{name}` answers 404 today, verified. It must answer `permissions`, per token, or every start on kind would be refused.
- The fake accepts any `fake-good*` token for every repository. Isolation tests need tokens bound to repositories.
- `gh` is in the daemon image, but it calls `https://api.github.com` for a github.com origin and nothing redirects it to the fake. **Decision**: a TLS listener on the fake with a test CA, `api.github.com` pointed at it in the daemon pods, and the CA trusted there. **Fallback**: `gh`'s `http_unix_socket` setting with a forwarder. The first task of M1 proves one.
- Commands run in the worker's own session through a shell of that session, which has the same task environment (`git_author.rs` does this for terminal sessions). CI has no Claude sign-in, so no test can rely on the model running a command.
- One daemon can be given an author with `edit_config` in `tests/coordinator/harness.rs`.
- **Decision**: a new suite `crates/micold-e2e/tests/access/` on its own CI shard. The `tokens` shard, which runs `coordinator`, is near its time limit (project memory, #2473).

## R12. Is the hand-over itself sound?

No (ledger D19). The start flow of a coordinator used a directory with no token store, so `hold_location` sent no order: a worker over one repository got no token and no author, whatever the project's settings. M1 fixes this as well as building the refusal, because the refusal alone would let such a worker start without access. The daemon test `access_start` and the kind test `access::worker` cover it. Which gap the observed worker hit first was not checked in its deployment; a configured project would have hit this one.

## Unverified

- Settled in M2: a session at a workspace root did not resume by itself after a daemon restart, because nothing listed its root again. `WorkspaceHold` lists it and starts the resume sweep (T040).
- Settled in M1: `gh auth status` succeeds with only `GH_TOKEN` against the fake (kind test `access::worker`).
- Which files Claude Code puts under `<conversation>/`: all of them are masked, so the list does not matter.
- Settled in M2: Claude Code (2.1.357) does not collect the detached children it adopts as a subreaper (R7); one stayed a zombie until the CLI ended. The wrapper therefore stays as the parent and collects them. Other AI CLIs were not checked and do not need to be.
