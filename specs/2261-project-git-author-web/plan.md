# Implementation Plan: Set a project's git author from the web client

**Branch**: `claude/project-thread-ue8aem` | **Date**: 2026-12-07 | **Spec**: [spec.md](./spec.md)

**Input**: Feature specification from `specs/2261-project-git-author-web/spec.md` (issue #2261, follow-up of #2248)

## Summary

The orchestrator already stores a project's git author and hands it to every session through the work
order (#2248: `ProjectPatch.git_identity`, `GitIdentity::new`, `micold-daemon/src/git_identity.rs`). The
protocol package already carries it end to end (`RegistryProjectEntry.gitIdentity`,
`RegistryPatch.gitIdentity`, `RealOrchestratorApi` maps it, the mock applies it). Only the Settings
form and the proofs are missing. The change is therefore:

1. A `GitAuthorEditor` component (name + email fields, Save, Clear) in each project row of
   `OrchestratorProjects`, with a pure `validateGitAuthor` beside it (D1, D2).
2. Catalog strings in `en.json` and `pl.json` (D3); refusals reuse `errorKeyOf` and its catalog keys.
3. A jest test for the form and the mock's behaviour (FR-009, FR-010).
4. One kind e2e test in the existing `tokens` suite: set the author through `update_project`, start a
   terminal session, commit, read author and committer; clear, start another, assert the commit is
   refused and `MICOLD_GIT_IDENTITY_MISSING` is set (D4, D5, D6).
5. A user-guide paragraph (Principle VII).

No Rust production code, no schema, no wire change, no new dependency, no chart or script change.

## Technical Context

**Language/Version**: TypeScript (React Native web client, `apps/client`); Rust only for the e2e test
crate `crates/micold-e2e`.

**Primary Dependencies**: existing only: `react-native-paper` (`TextInput`, `Button`, `Text`), the
`@micold/protocol` package, `useRequest`, `errorKeyOf`, the i18n catalog; for the e2e `serde_json`,
`base64`, `micold_e2e::{cluster, env}` (all already used by `tests/tokens/b_flow.rs`).

**Storage**: N/A here. The orchestrator stores the author (#2248); the client keeps only local field drafts.

**Testing**: jest + `@testing-library/react-native` (`apps/client/tests/settings/`); `cargo test -p
micold-e2e --test tokens` on kind via `scripts/e2e-kind.sh` (CI job `kube-e2e`).

**Target Platform**: web client in Chromium, Firefox and Safari; kind cluster for the e2e (Linux amd64).

**Project Type**: web client + Rust orchestrator/daemon workspace.

**Performance Goals**: none beyond SC-001 (set an author in under 30 s of operator time).

**Constraints**: no hard-coded visible string (eslint `i18next` rule); no server text shown
(`ws-protocol.md` *Errors*); the update sends the author only (FR-004).

**Scale/Scope**: one component, one helper, 12 catalog keys x 2 locales, one jest file, one e2e test
file, one docs paragraph.

## Constitution Check

| Principle | Verdict | Note |
|---|---|---|
| I. Test-First | PASS | Every production unit has a test written first: `validateGitAuthor` (unit), `GitAuthorEditor` and its wiring (jest), the e2e is the outer acceptance test. The jest file and the e2e test are written red before the component. |
| II. Multi-Session | PASS | Drafts are per project row (keyed by identity). Last save wins on the orchestrator (spec edge case); the list is replaced by the reply, so no stale value survives. The e2e uses separate sessions and ends them. |
| III. Worktree | PASS | No VCS operation is added. The e2e session runs in the project's default location (the sanctioned "Default" one). |
| IV. Local-First | PASS | Nothing leaves the device; the author goes only to the user's own orchestrator. No remote service assumed; the form works in local and kind setups alike. |
| V. TS+RN client, Rust core | PASS | Client talks only through `@micold/protocol` (`orchestrator.updateProject`); no wire type changes, so no regenerated types. Invalid states: `validateGitAuthor` returns a discriminated result, the editor sends `GitIdentity | null` only. |
| VI. Linux daemons, browser reach | PASS | Plain text inputs, `autoCapitalize="none"`, no browser validation API. The kind e2e runs on Linux; CI's jest runs the same on all browsers' shared code path. |
| VII. Documentation | PASS | `docs/user-guide/orchestrator-mode.md` *Projects* gains a *Git author* bullet; `docs/development/kube-e2e.md` names the new test. |
| VIII. Reusable UI | PASS | Uses the same Paper primitives as `EnvAllowlistEditor`. The editor is its own file with typed props (`GitAuthorEditorProps`), not inlined in `OrchestratorProjects`. No new shared primitive is needed: there is no second consumer. |

Complexity Tracking: none.

## FR to plan map

| Requirement | Where |
|---|---|
| FR-001 show author or none | `OrchestratorProjects` row line from `p.gitIdentity` (`settings.orchestratorProjects.git.current` / `.none`) |
| FR-002 set, change, clear, survives reload | `GitAuthorEditor` Save and Clear -> `update(p.identity, { gitIdentity })`; reload reads `listProjectRegistry` (already returns it) |
| FR-003 client validation | `validateGitAuthor` ([contracts/git-author-form.md](./contracts/git-author-form.md)) |
| FR-004 trim, author only | editor trims; the patch is exactly `{ gitIdentity }` |
| FR-005 translated failure, keep input | existing `failure` alert via `useRequest` + `errorKeyOf` (server `refused` -> `error.refused`); drafts live in the editor and are reset only by `after` |
| FR-006 i18n | 12 keys in `en.json` and `pl.json`; `catalog.test.ts` checks parity |
| FR-007 labels | `accessibilityLabel` = label text, both naming `{project}` |
| FR-008 kind e2e | `crates/micold-e2e/tests/tokens/git_author.rs` ([contracts/e2e-git-author.md](./contracts/e2e-git-author.md)) |
| FR-009 jest | `apps/client/tests/settings/gitAuthor.test.tsx` |
| FR-010 mock parity | `packages/protocol/src/mock/index.ts:934` already sets, clears (`null`) and keeps (absent); proven by a jest case, changed only if that case fails |

## Design

- **Component** `apps/client/src/features/settings/GitAuthorEditor.tsx`, props `{ project: string;
  author: { name: string; email: string } | null; busy: boolean; onSave: (author: { name: string; email: string } | null, after: () => void) => void }`
  (same shape as `EnvAllowlistEditor.onSave`). State: `name`, `email` drafts initialised from `author`,
  `error: {field, message} | null`. Buttons: *Save* (`validateGitAuthor`; on a field error set it and do
  not call `onSave`), *Clear* (disabled when `author === null`; calls `onSave(null, reset)`). Both empty
  on Save is the clear path (spec edge case). After a successful save `after` re-seeds the drafts from
  the reply by an effect on `author?.name` and `author?.email` (not a React `key` remount), so a save
  that fails leaves the typed text.
- **Row wiring** in `OrchestratorProjects.tsx`: the status line shows the author; the editor sits
  after `EnvAllowlistEditor`; `busy` is the shared `useRequest` flag, so all controls disable during a
  save (spec edge case).
- **Validation** is a convenience mirror of `GitIdentity::new` (`crates/micold-core/src/project_registry.rs:87`);
  the orchestrator stays authoritative. The two lists are in the contract so a drift is reviewable.
- **Failure text**: a server refusal arrives as `ApiError` code `refused`; `errorKeyOf` maps it to
  `error.refused` ("The orchestrator refused the request."). Network failure maps to its own keys.
  No new error code is added.

## Kind e2e design (answers the plan questions)

1. **Do kind sessions have a machine git identity? No.** The daemon image
   (`Dockerfile.orchestrator --target daemon`, node bookworm-slim + `apt install git`) ships no
   `/etc/gitconfig`; the chart sets `HOME=<daemonDir>/home` on the data volume
   (`deployment.yaml:180`) and no `[git] config_file`; `ci/tokens.yaml` sets no `GIT_CONFIG_*`
   (only `local-fakes.yaml` does, and it is not used by the suite); `seed-catalog.sh:21` commits with
   `git -c user.name=...` and writes no config. So `git_identity::probe` finds neither key and
   `missing_for` is true: US3 scenario 2 holds. The test still asserts the precondition
   (`git -C <the default location's path> config --get user.name` and `user.email` print nothing in `daemon-0`;
   this is what `missing_for` probes) so an image
   change that adds an identity fails loudly instead of silently voiding the assertion.
2. **Setting the author**: `ws.ask({"type":"update_project","project":support::IDENTITY (`support.rs:227`),"patch":{"git_identity":{"name","email"}}})`
   on `/api/ws`, the call the form makes (pattern: `relay.rs:498`, `update_project` with a patch). Clear
   is `"git_identity": null`.
3. **Running the session and committing**: `create_session` with `"kind":"terminal"` in the project's
   default location (`b_flow.rs:106-113` pattern; no Claude, so no `claude_sessions_lock`), then
   `open_terminal` and `terminal_input` (base64) typing one `sh` line (`b_flow.rs:130-141`). The
   `mcp_structured.rs` pattern (MCP tools, structured Claude session) is not used: it cannot commit
   without a model call, and Claude Code is not signed in in CI.
4. **Reading the commit**: the typed line writes its findings to a temp file and `mv`s it into
   `/tmp/git-author-<n>`, and the test reads it with `in_daemon` (`relay.rs:34`, `kubectl exec daemon-0`),
   polling with `api.until`. Before typing, the test `rm -f`s both files with `in_daemon`, so a rerun on a
   reused cluster cannot pass on old content. Set case: `git commit --allow-empty -qm <tag>; git log -1 --format='%an|%ae|%cn|%ce'`.
   Clear case: `git commit ... ; echo rc=$?` and `[ -n "$MICOLD_GIT_IDENTITY_MISSING" ] && echo missing`,
   then `git log -1 --format=%an` unchanged (no new commit). The daemon sets `MICOLD_GIT_IDENTITY_MISSING`
   in the session's environment (`state.rs:3080`).
5. **Where it lives**: new `tests/tokens/git_author.rs` registered in `main.rs`; it needs the tokens
   release (daemon image with git, fake GitHub clone), which `ci/tokens.yaml` already installs. No
   change to `scripts/e2e-kind.sh` (it runs every `--test tokens` test), to the chart or to CI.
   `MICOLD_E2E_REQUIRED` already makes `cluster_or_skip` fail rather than skip.
6. **Hygiene**: the test ends its sessions and a drop guard shaped like `mcp_structured.rs:87-103` (`Ending`: its own `api.connect()`,
   `update_project` with `git_identity: null`, then `end_session`, replies expected only when
   `!std::thread::panicking()`) clears the author, since `tokens` tests share
   daemon-0 and the project `remote:github.com/octo/repo` (`cloned_project`).

## Test strategy

| Layer | Covers |
|---|---|
| jest unit (`gitAuthor.test.tsx`, first describe) | `validateGitAuthor`: every refusal of FR-003, trimming, both-empty = clear |
| jest component (same file, `openSettings` + mock) | FR-001, 002, 004, 005, 006 (en + pl), 007, 009, 010; zero `updateProject` calls on each refusal (SC-003) |
| i18n catalog test (`tests/i18n/catalog.test.ts`, existing) | SC-004 parity of en and pl |
| kind e2e (`tokens::git_author`) | FR-008, SC-002 |
| geometry gates / quickstart §B | not needed: a form row in an existing list; one visual pass in [quickstart.md](./quickstart.md) |
| diff coverage | SC-005: the component, helper and wiring are all exercised by the jest file |

## Project Structure

```text
specs/2261-project-git-author-web/
├── plan.md  research.md  data-model.md  quickstart.md
├── contracts/git-author-form.md  contracts/e2e-git-author.md
└── tasks.md                     # /speckit-tasks

apps/client/src/features/settings/
├── GitAuthorEditor.tsx          # new
├── gitAuthor.ts                 # new: validateGitAuthor, formatGitAuthor
└── OrchestratorProjects.tsx     # wires the editor and the status line
apps/client/src/i18n/{en,pl}.json            # 12 keys each
apps/client/tests/settings/gitAuthor.test.tsx  # new
crates/micold-e2e/tests/tokens/{git_author.rs,main.rs}
docs/user-guide/orchestrator-mode.md, docs/development/kube-e2e.md
```

**Structure Decision**: extend the existing Settings feature folder and the existing `tokens` e2e
suite; nothing new at the workspace level.
