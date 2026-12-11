# Quickstart: validate #2351

Contracts: [contracts/commands-ws.md](contracts/commands-ws.md). Entities: [data-model.md](data-model.md).

## A. Automated

| Check | Command | Proves |
|---|---|---|
| Core | `mise run test-core` (`client_api::commands`, `structured_commands`, `client_api_schema`, `client_api_vectors`) | mapping, reasons, tracker = `from_history`, schema current |
| Orchestrator | `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_structured` | open carries the stand-in's list; a relaunch's new report pushes `transcript_commands`; two sessions isolated |
| Client unit | `pnpm --filter @micold/client test -- transcript` (or `mise run client-test`) | `stream.ts`, `commands.ts`, palette, composer |
| Mock e2e | `pnpm --filter @micold/client e2e -- composer` (Chromium, Firefox, WebKit) | US1–US3 on three engines (FR-013) |
| Stack e2e | `pnpm --filter @micold/client e2e:stack -- structured` | real orchestrator + daemon: `/gre` → `greet`, sent as typed (SC-004) |
| Gate | `mise run gate` | fmt, clippy, workspace tests |

## B. Manual (local stack)

1. `mise run local-stack`; open the web client; open a structured Claude Code session in this repo.
2. Type `/`: the menu lists this repo's skills (e.g. `speckit-autopilot`) with descriptions, a kind
   label per row, skills first; `model`, `effort`, `shortcuts` are absent.
3. Type `/spe`: only rows whose name or alias starts with `spe`. Pick `speckit-autopilot` with
   **Enter**: the draft is `/speckit-autopilot `.
4. Type `/doc` (`doctor` is CLI-marked terminal-only): the row is marked and shows the generic reason;
   **Enter** refuses with the reason. Switch the client to Polish: the reason is in Polish.
5. Open a second session in another worktree: its menu shows its own list.
6. Add a skill under the first session's `.claude/skills/`, then restart that session's Claude Code
   (stop it and send a prompt): within 2 s of its start the open menu lists the skill, no page reload.
   (`/reload-skills` alone does not change the list: research R4 *Limit*.)
7. Reload the page: `/` shows the session's list, not the fixed list.
8. A session that has not started yet: `/` shows today's fixed list.
