# Research: Antigravity CLI

Source: https://antigravity.google/docs/cli/headless.md (fetched 2026-12-18). Not verified against a live binary; the M1 spike (T001) does that. Auth other than the documented flow (API key, ADC, `modelProvider`) comes from a third-party cheat sheet (blog.austinss.com) and agy's auth docs and is unverified until T001.

| Topic | Decision | Alternatives |
|---|---|---|
| Stream layer | Provider-neutral `StreamAdapter` trait; Claude logic moved behind it unchanged | Separate agy path: duplicates session state, permission, history code |
| Interrupt | SIGINT, 5 s timeout, then kill + relaunch `--conversation` | Always relaunch (loses in-flight output) |
| Model/effort | Relaunch with `--conversation` and new flags at turn boundary | None: no control channel |
| Permissions | Auto, Default (soft-denies everything), Bypass per the headless doc; Accept edits/Plan unverified (cheat sheet only); stderr soft-deny notices, correlated by tool name + most recent open tool step, standalone notice as fallback | Prompt UI: impossible, agy never asks |
| Pod auth | Google subscription sign-in via agy's own flow, cache persisted in a sign-in Secret (jaro, 2026-12-18) | API key (pay-as-you-go, not the subscription), ADC (service account) |
| Install | Row in the pinned provisioning table (`provision/ai_cli.rs`), new `Source` download variant with checksum if not on npm; also baked into `packaging/sandbox/Containerfile`. Latest version looked up at T004 (do not pin from this doc) | Image-only install: there is no basic-image AI CLI layer |
| MCP | New `ToolServerSupport::WorktreeConfigFile`; file `.agents/mcp_config.json` (third-party source, spike confirms) in the worktree, listed in `.git/info/exclude` | `~/.gemini/config/mcp_config.json`: shared across sessions, races |
| Conversation id | From `step_update.conversation_id`, stored in the session record | Parse agy's on-disk store |
| e2e | Fake `agy` (script replaying recorded NDJSON, logging argv/signals) for in-process and kind; one real smoke gated on a secret | Real only: flaky, costs, cannot run on forks. Fake only: hid a missing real CLI before |
| Version risk | Bug #76 (stdout gated on isatty) fixed in newer builds: pin at or above, probe `init` | none |

Unknowns for the spike (T001): exact SIGINT behaviour, `auto` mode semantics, whether `--conversation` replays history to stdout, usage field shapes, stderr notice format.
