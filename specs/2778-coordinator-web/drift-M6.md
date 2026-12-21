# M6 drift from plan and tasks

- **Events before the record (T073).** A read's events are stored first, keyed by the record's next
  `version`, then the record is saved from the version it was read at (`pr_watch::apply_read`). Not one
  SQL transaction across the two stores: a crash between them replays the same keys, so nothing is
  stored twice (FR-077), which is what the single transaction was for.
- **Rate limit wait (R15).** A `rate_limited` read records `ci: unknown (rate_limited)` and one
  notice; the poller does not yet hold that token's PRs until `rateLimit.resetAt`, it reads again on
  the next 20 s cycle.
- **Refusal rows.** The PR tools' role refusals are the rows `worker_pr` (a worker calling
  `watch_pr`, `list_prs`, `get_pr`) and `coordinator_report_pr`, as D21/D25 did for messages and
  the queue; `invalid_pr`, `not_in_unit`, `pr_watched_elsewhere`, `unknown_pr`,
  `unknown_repository` are new rows in `mcp/errors.rs`.
- **`report_done` PR links.** The done's result gains `prs: [{repository, number, pr_link}]` only
  when it carries PRs; a PR of a project other than the unit's is `not_linked` (the done is stored).
- **Poll interval.** `MICOLD_PR_POLL_SECS` overrides the 20 s cycle (tests).
- **`PrRow` (T075).** The row carries `key` (`<project>/<repository>#<number>`, the feed key, as
  `EntityRef::Pr`) and `ended` beyond data-model.md; `head` is the first 7 characters. The schema
  names the review enum `PrReview` (the client API already has a `ReviewDecision` with
  `review_required`). A child's `prs` come from its linked monitors (the latest per repository)
  when it has any, else from its `done`.
- **Read-only view (T075).** The PR list sits under the children on the coordinator page (no new
  tab); a chip opens the PR's GitHub page only when the record has a `url` (FR-079).
- **Answer rows (T069).** A worker's `read_inbox` answer and a coordinator's notice carry the
  question's `request_id` (the one the asker gave); the stored answer's own key stays
  `reply:<question id>` (D21) and is not shown.
