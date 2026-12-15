# Orchestrator process: gap list (#2599)

Review of the merged `orchestrator-bot` skill (bot and supervisor mode), the message schemas, the
`scripts/autopilot/` scripts and the design docs. Verdict: complete for the happy path; the gaps
below concern restarts, waking and cleanup. "Fixed here" means done in the #2599 PR.

| # | Gap | Evidence | Proposed fix | Severity | Status |
|---|---|---|---|---|---|
| 1 | Worktree `parent` lost after a daemon restart; ownership check refuses every send, cleanup blocked | bot-2341 log; `runs-of-parent.sh --check`; #2478 closed | find why the parent is not persisted; owner-ordered re-adopt | high | #2600 |
| 2 | `wait-merge.sh` dies with the daemon; the unit idles | background task, no persistence | resume re-checks `gh pr view` first; bot nudges a unit whose PR merged | high | #2601 (related #2598) |
| 3 | No event-driven wakeup: only the user, a child message or the 30 min heartbeat wake the bot; a dead or idle child goes unnoticed | skill *Heartbeat* calls itself a stopgap | daemon events (stopped, idle, asks, PR state) | high | epic #2286 |
| 4 | Bot Bash shell `cd`'d into a child worktree; a hook blocks later calls | bot-2341 log | rule: never `cd`, use `git -C` | medium | fixed here (SKILL.md) |
| 5 | Hand-written messages go unvalidated when `schema.sh` is missing; wrong unit id (`u-merge-skills`, issue 0) | bot-2341 log | file the issue first, use `u<issue>`, validate on receipt | medium | fixed here (messages.md) |
| 6 | `DONE` lists open items while `criteria: met`; no field says "issue stays open" | #2552 item 4 | optional `open_items` field on `done` | medium | fixed here (`done.yml`) |
| 7 | Cap sources disagree (ledger cap, `supervisor.sh cap`, cgroup 8 GiB); `awaiting_input` units keep a slot | skill *Queue* 3 and 4, *Cap* | one source, waiting units free the slot | medium | #2602 (related #2598) |
| 8 | Unit over 80k asks for `/clear` at any time; the bot clears only at `awaiting_input` and nothing wakes it then | skill *Context over the cap* | covered by the events of gap 3 | medium | epic #2286 |
| 9 | Done unit whose worktree has no parent is never deleted | *Cleanup* step 4 | report it; owner-ordered re-adopt after gap 1 | medium | #2600 |
| 10 | Two skills duplicated ownership, relay, gate and cap | `autopilot-supervisor`, `orchestrator-bot` | merged: one skill, `supervisor.md` holds the supervisor mode | low | fixed here |
| 11 | Specs of the old skills (`specs/1813` to `1816`, `2286*`) still name `autopilot-supervisor` | grep | left as history | low | not changed |
