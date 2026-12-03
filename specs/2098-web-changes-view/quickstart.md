# Quickstart: validating 2098

## A. Backend (M1)
1. `scripts/build-lock.sh cargo test -p micold-core review::` then `-p micold-daemon --test orchestrator ws_changes`.
2. Fixture repo (committed edit, uncommitted edit, untracked, renamed, deleted, binary): the
   `list_changes` rows match `git status --porcelain=v1` and `git diff --numstat <base>` (SC-003);
   tree and `.git` hashes are equal before and after both reads (SC-005).
3. Refusals: stopped daemon, bad location, non-repo directory, absolute/`..` path each give their
   reason ([contracts/changes-ws.md](contracts/changes-ws.md)).
4. `mise run api-types` regenerates and `scripts/api-types.sh --check` is clean; `mise run gate` passes (cloud: `scripts/gate.sh`).

## B. Visual pass (M2)
1. Start the stack as `e2e/stack` does; sign in; open a worktree's Changes from its row.
2. Header shows branch, base, ahead/behind, PR/CI badge; list rows show status, +/- counts, untracked mark.
3. Select a text, binary, untracked, renamed and too-large file; Refresh after editing; stop the daemon
   (offline message, stale list). Switch locale to pl; narrow the window below 600 px; use keyboard only.
4. `pnpm --filter client test` and the stack e2e in Chromium, Firefox, WebKit.
