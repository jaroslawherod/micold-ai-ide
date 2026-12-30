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

## Results of B (T018, 2026-12-30, Claude Code 2.1.358)

Run in a pod where the Claude Code of a shell is not signed in, and without the user's app or daemon. So no real model answered. Where a
growing context was needed, the real CLI ran in print mode against a stand-in for the model API on the same machine, which asked for one small
file after another and reported a token count that grew by a fixed step. That shows when the CLI compacts and what it sends, not what a model does.

| Step | Result |
|---|---|
| 1 | **Observed**, in print mode: `/context` with `CLAUDE_CODE_AUTO_COMPACT_WINDOW=180000` says `/ 180k` and an autocompact buffer of 33k (Haiku 5.5, Sonnet 5.6). Without it, `/ 1m` when the CLI has no credential, as in this shell, and `/ 400k` with a (dummy) API key or with `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1`, both of which the runs of step 3 had (Sonnet 5.6) |
| 2 | **Not run**: no coordinator was started by a daemon. That a coordinator gets the variable, in the structured view and in a terminal, rests on the automated tests of A |
| 3 | **In part**, against the stand-in, with the window of 180,000 and the coordinator's prompt appended: automatic compaction at the first count past 147K, `pre_tokens` 150,023 to 150,045 at steps of 5,000 (Haiku 5.5, Sonnet 5.6, Opus 5.6). Without the variable, at 380,023 at steps of 20,000 (Sonnet 5.6, Opus 5.6), which fits the `/ 400k` that the CLI says in that setup less its buffer of 33k. The issue measured 367K on a signed-in coordinator, which fits the same; a signed-in CLI was not checked here. The first request after the compaction still has the coordinator's instructions. **Not observed**: a coordinator that then reads `memory.md`, `decisions.md` and `notes/`; that needs a model |
| 4 | **Not run** with a daemon. Without the variable `/context` says the CLI's own default, which is not always the model's whole window (step 1); the change at the next launch rests on the tests |
| 5 | **Observed**, with `DISABLE_AUTO_COMPACT=1` set by hand: `/context` shows no autocompact buffer, no automatic compaction up to a reported 980K (Sonnet 5.6), and `/compact` succeeds (`trigger: manual`). Not run through a coordinator's resume |
| 6 | **Observed**: `micold-daemon config check` says "`session.coordinator_auto_compact`: `window_tokens` must be a whole number of at least 100000, not 50000"; 250000 is accepted |
| 7 | **Observed** for the CLI alone: with 500,000 on Haiku 4.5 `/context` says `/ 200k`, without an error |

What this says about the criteria: SC-001 holds for the CLI with the value that a coordinator gets, not measured on a real coordinator. SC-002
follows from it and was not measured on a real wake-up. SC-004 holds as far as the tests of A and steps 1 and 4 reach.
