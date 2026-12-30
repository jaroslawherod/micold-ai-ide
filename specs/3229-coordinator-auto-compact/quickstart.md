# Quickstart: auto-compact of coordinator sessions (#3229)

Keys and messages: [contracts/daemon-toml.md](contracts/daemon-toml.md). Which session gets what: [data-model.md](data-model.md).

## A. Automated

```bash
scripts/dev/build-lock.sh cargo test -p micold-core auto_compact
scripts/dev/build-lock.sh cargo test -p micold-core --test main role_prompt_contract::
scripts/dev/build-lock.sh cargo test -p micold-daemon --test mcp_binding_spawn
scripts/dev/build-lock.sh cargo test -p micold-daemon --test respawn_backoff_ladder
scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator -- ws_coordinator_runtime
scripts/checks/check-platform-imports.py
```

All pass. The first one covers both the setting and its validation (`v21_…auto_compact…`).

## B. With the real Claude Code

1. The number is understood. In an empty folder:
   `CLAUDE_CODE_AUTO_COMPACT_WINDOW=180000 claude -p "/context"` says `… / 180k` and an autocompact buffer of about 33K.
2. A daemon without the table. Start a coordinator, in the structured view and then in a terminal, and send it `/context`: a window of 180K.
3. Let its context grow, for example by reading large files in small steps. It compacts between 135K and 165K, and then reads `memory.md`,
   `decisions.md` and `notes/` before it goes on.
4. Set `mode = "default"`. The running coordinator still says 180K; after a stop and a resume it says the model's own window.
5. Set `mode = "off"` and resume: no autocompact buffer, and `/compact` still works.
6. Set `window_tokens = 50000`: `micold-daemon config check` refuses it and names `session.coordinator_auto_compact`.
7. Set `window_tokens = 500000` on a model with a 200K window: the coordinator starts without an error, and `/context` says 200K.
