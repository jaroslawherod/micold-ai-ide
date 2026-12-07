# Research: project git author in the web client (#2261)

| # | Decision | Rejected alternatives |
|---|---|---|
| D1 | Inline per-row `GitAuthorEditor` in the existing project list, beside `EnvAllowlistEditor`. | A dialog or a new page: more state and navigation for two fields; the neighbouring controls are inline and the spec fixes `OrchestratorProjects` as the home. |
| D2 | Client validation mirrors `GitIdentity::new` in a pure helper, the server stays authoritative. | No client validation (FR-003 and US2 require field-level errors with zero requests); the HTML email input type (browser-specific, Principle VI). |
| D3 | Reuse `errorKeyOf` for refusals: the wire code for a bad author is `refused` (`tests/orchestrator/project_registry.rs:108`), shown as `error.refused`. No new error code. | A new `invalid_git_author` code: changes orchestrator wire and generated types, out of scope (#2248 is not reopened). |
| D4 | The e2e sets the author with `update_project` over `/api/ws` (the call the form makes), not by driving the web UI. | A browser-driven e2e: the `ui` suite is a placeholder (#1954); the form is covered by jest. |
| D5 | The e2e starts a **terminal** session and types a `git commit` line, then reads the result from a file in the daemon container. | A Claude Code session (needs a model call; CI is not signed in); an MCP tool (no commit tool); `kubectl exec` committing directly (would not exercise the session's environment, the thing #2248 delivers). |
| D6 | The "no machine identity in kind" claim is proven by reading the chart and image (see plan) and re-checked at run time by a precondition assertion. | Assuming it; adding a chart value that removes any identity (nothing to remove). |
| D7 | The test joins the `tokens` suite (needs the git-capable daemon image, the fake GitHub and the cloned project). | A new suite: needs a `KNOWN_SUITES` entry, its own helm upgrade and CI time, for one test. |
| D8 | FR-010: keep the mock as is; a jest case proves set, clear and keep-when-absent. | Rewriting the mock: it already applies `patch.gitIdentity` when not `undefined`. |
