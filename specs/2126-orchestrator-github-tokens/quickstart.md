# Quickstart: validating the feature

Prerequisites: `scripts/gate.sh` for unit and integration; docker or podman, kind, kubectl, helm
(`scripts/install-kube-tools.sh kind kubectl helm`) for the kind runs; `MICOLD_LOCAL_FAKES=1` for the
fake GitHub (`micold-fake-github`, REST and git smart-HTTP, Pod `fake-github`; the orchestrator reaches it
through chart value `orchestrator.env`, daemons clone through it; `deploy/helm/micold/ci/`).

## A. Tokens and reads (M1 to M3)

1. Start the local stack with fakes: `MICOLD_LOCAL_FAKES=1 scripts/local-stack-kind.sh`.
2. Through the client API add tokens "a" (owner `acme`) and "b"; map project P1 to "a" (contracts/client-api.md).
3. List issues of P1 and open a pull request's changes: both return data; the fake GitHub's request log shows
   the `Authorization` of "a" only (REST and, in B, every clone and fetch); the daemon log has no `gh` error (SC-008).
4. Search replies, logs and process arguments for the token values: 0 hits (SC-003).
5. `scripts/image-smoke.sh`: every binary of `scripts/image-binaries.list` runs in its image; remove
   `gh` and it fails naming `gh` and the image (SC-009).

## B. Work orders and migration (M4 to M7)

1. Start sessions for P1 ("a") and P2 ("b") on one daemon; `get_held_tokens` shows each with its project and
   task and no value; the helper in P1's session never returns "b" (SC-002); the fake's log shows P1's clone and fetch with "a" and P2's with "b"; a `/proc/*/environ` scan finds no value outside a live `gh` call (SC-003).
2. End the work: `get_held_tokens` is empty; no `tasks/` directory remains (SC-004).
3. Connect a daemon of the previous release with a saved token and projects: after the first
   connection the registry holds them, the token is mapped, the daemon's files are gone, the
   client showed one notice (SC-005, SC-010). Cut the link mid-migration and reconnect: no duplicates.
4. Version pairs both ways start a session (SC-012).

Steps 1 and 2 are `tests/tokens/b_flow.rs`, step 3 `migration.rs`, step 4 `pairs.rs` (new daemon with an
older orchestrator: in-process `ws_*` tests, see drift-M7.md); all run by `scripts/e2e-kind.sh tokens`.

## C. Stateless daemon (M8 to M10)

1. Edit a project's default branch and git identity in the client; the next work order carries them.
2. Inspect an orchestrated daemon's data dir: no `projects.json`, no per-project settings (SC-011);
   a local-mode daemon keeps its files.
3. Kill a daemon mid-session: the task shows `interrupted` with Restart; a restart sends a fresh
   order and no token is on disk.
4. `scripts/local-stack-kind-live.sh` checks the issue list (its session probe's `list_issues` step);
   the full kind e2e (`tests/tokens/`, run by `scripts/e2e-kind.sh tokens`: `flow.rs` the reads,
   `b_flow.rs` a token per project, the issue list and a worktree from an issue with acme's token
   only) and the smoke test on the release images pass (done).

## D. Remote daemons with resource limits (M11 to M14)

1. `scripts/e2e-kind.sh remote`: starts kind with the orchestrator, plus a container `remote-daemon`
   (plain Debian with systemd, run with `--cgroupns=private`, a read-write `/sys/fs/cgroup` and a
   tmpfs `/run`, outside the cluster network, reaching only the orchestrator's public URL).
2. Create a pairing link through the client API; run its command in `remote-daemon`; the daemon is
   online within 2 minutes (SC-013); run it again: `pairing_used`.
3. Add `remote-daemon` as a placement of P1; start a session on it with memory 256 MiB and pids 64;
   the clone uses P1's token from the fake GitHub; `head -c 512M /dev/zero | tail` is killed and the
   session shows a memory hit; a fork loop stops at 64 (SC-014, SC-015).
4. Start a session with a memory limit on a daemon whose cgroupfs is read-only: refused naming the
   limit and daemon, no process started (SC-016).
5. Scan `remote-daemon`'s disk and every process environment for the token values and the
   orchestrator password with SC-003's scan helper: 0 hits.


## E. Credential relay and environment allowlist (M15 to M17)

1. `scripts/e2e-kind.sh` with the fake upstream MCP server (served by the fake GitHub's listener under `/mcp/<name>`, no extra pod) that returns
   `401` without its header, and the daemon deployed with `SECRET_PROBE=probe-value` in its environment.
2. Store an upstream credential through the client API and map it to P1; start a session of P1: its MCP
   binding lists `127.0.0.1` and a relay token, and the agent's call succeeds (SC-018).
3. Scan the session's environment, binding file, command lines, logs and transcript for the upstream value
   and for `probe-value`: 0 hits; a session and a setup script that print their environment omit
   `SECRET_PROBE` (SC-020). Allowlist `SECRET_PROBE` on P1: both show it; allowlist `GH_TOKEN`: refused
   `env_reserved`.
4. Present session 1's relay token for session 2's upstream, and after session 1 ended: `403`, the fake
   upstream counts 0 requests (SC-019).
5. Replace the credential: the next call uses the new value; remove it: the next call fails naming it.
6. Restart the daemon: the old relay token gets `403`; the one-time upgrade notice lists names only; with the
   link cut at that first start, the notice arrives after the link returns, once.
7. Stateful upstream: `initialize` through the relay, then a second call with the returned `Mcp-Session-Id`
   succeeds; an event-stream `GET` stays open past 60 s while events flow.
8. Visual pass (as quickstart §B's client checks, three browsers, `en` and `pl`, and the pseudo-locale):
   open the upstream credentials section, the project's allowlist control, the session's received-names
   view and the upgrade-notice item; check no clipped text, the value field is password-type and empty
   after save, geometry gates green.

`scripts/e2e-kind.sh` runs steps 1 to 5 (the `tokens` suite's `relay` test, with a real Claude Code
session and no model call: see drift-M17.md); steps 6 to 8 stay manual or in their own tests (restart and
upgrade notice: `ws_env_notice`, `mcp_relay`; visual pass: the client e2e).
