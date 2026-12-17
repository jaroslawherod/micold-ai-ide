# TDD cycle log, #1952

M1 and M2 ran without the tdd skills (ledger, *Declined review findings*). M3 has no
`tdd/test-list.md`; its two behaviors follow the tasks.md order, test first, with the red recorded.

## M3 cycle 1: the sign-in notice links the setup docs (T018a, T018; FR-008)

- Test: `apps/client/tests/transcript/TranscriptView.test.tsx` › "links the sign-in notice to the Claude Code setup docs"
  (in the existing transcript test file, which holds the scripted-transcript harness, not a new
  `signInNeeded.test.tsx`).
- Red: `cd apps/client && pnpm test tests/transcript/TranscriptView.test.tsx -t "setup docs"`:
  `Unable to find an element with role: link, name: How to set up Claude Code on a daemon`
  (only `CLAUDE_SETUP_DOCS_URL` existed, so the import resolved).
- Green: `DocsLink` component, `claude.setupDocs` string (en, pl), the link under the notice in
  `TranscriptView.tsx`. Transcript and i18n suites: 191 passed.
- Refactor: none needed.

## M3 cycle 2: the daemon row shows the Claude state (T016, T017; FR-007, FR-011)

- Test: `apps/client/tests/settings/claudeState.test.tsx`, six cases: signed in with method and no
  refresh while fresh; signed out with the docs link; unknown with reason; over five minutes old
  shows the check time and a refresh; refresh runs the check and shows its answer; absent reads as
  unknown and offers a check.
- Red: `cd apps/client && pnpm test tests/settings/claudeState.test.tsx`: `Tests: 6 failed, 6 total`,
  each `Unable to find an element with testID: daemon-claude-d1` (or the refresh button). Only the
  mock's `setClaudeState` control and the protocol types existed.
- Green: `DaemonDetail.claudeState` and `refreshClaudeState` in `@micold/protocol` (real client and
  mock), `ClaudeStateLine` in the daemon row, strings in en and pl. Settings, transcript and i18n
  suites: 379 of 380 passed; the one failure (`daemons.test.tsx` reconnect, a timing wait) passes
  alone twice and touches no changed code.
- Refactor: none needed.
