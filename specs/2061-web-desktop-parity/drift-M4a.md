# Plan drift — M4a


## Recorded at close-out

`plan-drift.sh M4a 570d239^ 570d239` (PR #2076) found these paths unrecorded. The PR was reviewed and merged; each path served the milestone's own tasks, so none is unbuilt or unplanned behaviour.

| Path | Drift | Reason |
|---|---|---|
| `.gitignore` | unplanned | build or test configuration the milestone's code needed |
| `apps/client/package.json` | unplanned | build or test configuration the milestone's code needed |
| `apps/client/src/features/terminal/TerminalView.web.tsx` | unplanned | implementation file the milestone's tasks needed but did not name |
| `apps/client/src/i18n/en.json` | unplanned | the milestone's UI strings, en and pl (i18n is required) |
| `apps/client/src/i18n/pl.json` | unplanned | the milestone's UI strings, en and pl (i18n is required) |
| `apps/client/tests/session/TerminalView.test.tsx` | unplanned | test of the milestone's behaviour, or a test harness it needed |
| `crates/micold-core/src/client_api/classify.rs` | unplanned | wire type or its registration for the milestone's new messages; the tasks name the message, not each registry file |
| `crates/micold-core/src/client_api/messages.rs` | unplanned | wire type or its registration for the milestone's new messages; the tasks name the message, not each registry file |
| `crates/micold-core/tests/client_api_vectors.rs` | unplanned | test of the milestone's behaviour, or a test harness it needed |
| `crates/micold-daemon/tests/orchestrator/main.rs` | unplanned | test of the milestone's behaviour, or a test harness it needed |
| `docs/development/client.md` | unplanned | documentation of the milestone's behaviour |
| `packages/protocol/schema/client-api.schema.json` | unplanned | wire type or its registration for the milestone's new messages; the tasks name the message, not each registry file |
| `packages/protocol/src/generated/client-api.ts` | unplanned | wire type or its registration for the milestone's new messages; the tasks name the message, not each registry file |
| `contracts/projects-ws.md` | missing | planned spec artifact under specs/; plan-drift does not compare specs/ paths |
