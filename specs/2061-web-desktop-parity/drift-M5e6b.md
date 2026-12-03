# Plan drift, M5e6b

- `crates/micold-daemon/src/orchestrator/directory.rs`: `web_diff` extracted from `diff` so `pr_file_diff` maps a diff as `file_diff` does; `PrFileRequest`; `send_review` takes `pr`.
- `diff_too_large` has en and pl text (the daemon's `ChangeDiff` and `PrFileDiff` both refuse with it; no string existed).
- The mock's pull request of a worktree is the one `reviewStatus` shows for it (`100 + index`); any other number is `pr_not_found`.

## Unplanned paths (plan-drift.sh)

- `crates/micold-core/src/client_api/messages.rs`: the `pr_file_diff` request and answer, `pr` on `add` and `send_review` (T131's types).
- `crates/micold-core/src/client_api/classify.rs`: `pr_file_diff` classified as a read.
- `crates/micold-daemon/src/orchestrator/review_relay.rs`: maps the wire `pr` anchor to `PrAnchor`, refused `invalid_input` when malformed.
- `crates/micold-daemon/src/orchestrator/ws.rs`: routes `pr_file_diff` to `directory.rs`.
- `packages/protocol/schema/client-api.schema.json`: regenerated schema for the new messages.
- `packages/protocol/src/generated/client-api.ts`: regenerated TS types for the new messages.
- `packages/protocol/src/api.ts`: `prFileDiff`, `editReview` anchor and `sendReview` `pr` on the API interface.
- `packages/protocol/src/mock/index.ts`: mock `prFileDiff` and anchored comments.
- `packages/protocol/src/real/RealOrchestratorApi.ts`: real `prFileDiff`, `editReview` anchor, `sendReview` with `pr`.
- `packages/protocol/tests/api.test.ts`: the stub gains `prFileDiff` so it satisfies the interface.
- `packages/protocol/tests/mockProjects.test.ts`: mock `prFileDiff` tests.
- `packages/protocol/tests/real/review.test.ts`: real client tests for T133.
- `apps/client/src/features/session/errors.ts`: maps the new refusal reasons to i18n keys.
- `apps/client/src/i18n/en.json`, `apps/client/src/i18n/pl.json`: refusal text for `pr_moved`, `diff_too_large` and related.
- `apps/client/tests/i18n/refusal-reasons.test.ts`: covers the new refusal reasons in en and pl.

`MISSING contracts/review-ws.md` is a path-prefix artifact: the plan names the path relative to the feature directory, and the diff does touch `specs/2061-web-desktop-parity/contracts/review-ws.md`.
