# Research: Antigravity CLI

Source: https://antigravity.google/docs/cli/headless.md (fetched 2026-12-18). Not verified against a live binary; the M3 spike (T020) and M1 recording task (T002) do that.

| Topic | Decision | Alternatives |
|---|---|---|
| Stream layer | Provider-neutral `StreamAdapter` trait; Claude logic moved behind it unchanged | Separate agy path: duplicates session state, permission, history code |
| Interrupt | SIGINT, 5 s timeout, then kill + relaunch `--conversation` | Always relaunch (loses in-flight output) |
| Model/effort | Relaunch with `--conversation` and new flags at turn boundary | None: no control channel |
| Permissions | Modes Auto/Accept edits/Plan/Bypass; stderr soft-deny notices | Prompt UI: impossible, agy never asks |
| Pod auth | Gemini API key Secret (recommended), ADC fallback | Keyring sign-in: no keyring, interactive |
| Image | Install script pinned by version/checksum into the daemon image; version recorded in `ci/` image args. Latest version to be looked up at M3 time (do not pin from this doc) | Install at pod start: slow, network-dependent |
| MCP | Write `.agents/mcp_config.json` in the worktree, listed in `.git/info/exclude` | `~/.gemini/config/mcp_config.json`: shared across sessions, races |
| Conversation id | From `step_update.conversation_id`, stored in the session record | Parse agy's on-disk store |
| e2e | Fake `agy` (script replaying recorded NDJSON, logging argv/signals) for in-process and kind; one real smoke gated on a secret | Real only: flaky, costs, cannot run on forks. Fake only: hid a missing real CLI before |
| Version risk | Bug #76 (stdout gated on isatty) fixed in newer builds: pin at or above, probe `init` | none |

Unknowns for the spike: exact SIGINT behaviour, `auto` mode semantics, whether `--conversation` replays history to stdout, usage field shapes, stderr notice format.
