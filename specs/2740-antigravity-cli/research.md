# Research: Antigravity CLI

**Reference implementation: Orca** (github.com/stablyai/orca; `src/main/antigravity/*`, `src/main/acp/acp-dialects/antigravity-dialect.ts`; read 2026-12-18). jaro, 2026-12-18: "Orca does it and we do same". Orca runs agy on the user's Google subscription over ACP; this design follows it. Facts from Orca and from the ACP spec (agentclientprotocol.com) are unverified against a live binary until spike T001.

| Topic | Decision | Alternatives |
|---|---|---|
| Protocol | `agy acp` over ACP (JSON-RPC on stdio), Micold as ACP client: real cancel, permission requests, usage, resume | stream-json headless (`--input-format stream-json`): documented first, but no control channel, no permission prompts, restart for every change. Kept only as a noted fallback if ACP proves unusable in T001 |
| Backend layer | Neutral backend seam; Claude moved behind it unchanged; ACP backend new (no ACP code exists in the repo, searched `crates`, `apps`) | Separate agy path: duplicates session state, permission, history code |
| Interrupt | `session/cancel` (stopReason `cancelled`) | SIGINT/relaunch: not needed |
| Model/mode | ACP setters if advertised (T001); Orca needs the model catalog fetched before the first prompt | Relaunch with flags |
| Permissions | `session/request_permission` mapped onto `PromptRegistry` (Allow/Always/Deny to allow_once/allow_always/reject_once); modes Auto/Default/Bypass; Bypass is client auto-allow | Soft-deny only: no longer needed |
| Mid-turn message | Concurrent `session/prompt` steers (Orca `promptSteers`) | Queue to next turn |
| Resume | `session/load`; `-32002 Session not found` (agy 1.5.25) starts a new session with a notice | Always new session |
| Sign-in | `agy login --no-browser`: link parsed from the first link line, code or redirect address written to stdin, exit 0 = signed in, 300 s deadline, second different link = fail; older agy `agy acp --login` | API key (not the subscription), keyring (none in pods) |
| Home / login file | `GEMINI_HOME=<dir>` (legacy `--gemini-dir`/`--app-data-dir`); login is a file Orca copies into its home; persisted here in the orchestrator-owned `allowedSecrets` sign-in Secret, mounted back, written after exit 0. Daemon pods may be lost; orchestrator state is not | Per-pod local file: lost with the pod |
| Dialect quirks to carry | needsModelList, promptSteers, gluesTextBlocks, escape leading `/`, compactionUsageIsStale, `-32000` on managed home = sign-in hint, no `logout` | none |
| Version | Pin agy >= 1.5.25, subject to the latest at implementation (T004); below 1.5.15 Orca marks it outdated | none |
| Install | Row in the pinned table (`provision/ai_cli.rs`), new `Source` download variant with checksum if not on npm; also baked into `packaging/sandbox/Containerfile`; latest looked up at T004 | Image-only install |
| MCP | ACP `mcpServers` in `session/new`/`load`; fallback worktree config file excluded via `.git/info/exclude` | Shared `~/.gemini` config: races |
| e2e | Fake `agy` that speaks ACP (and fakes `login --no-browser`) for in-process and kind; one real smoke gated on a secret | Real only: flaky, cannot run on forks. Fake only: hid a missing real CLI before |

Unknowns for the spike (T001): ACP method names and capabilities agy advertises (setters, modes, `session/load`), `needsModelList` call, permission option kinds, usage shape, login file name and location, that a copied login file works on a second container, `mcpServers` honoured, install artifact (npm or download + checksum), latest agy version.
