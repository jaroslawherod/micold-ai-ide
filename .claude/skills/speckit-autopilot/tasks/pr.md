# Task: commit, push and open the PR

When: the local checks for this diff are green ([gate.md](gate.md)) and its reviews are done. Use **this
worktree's own branch** for every PR. Never create other branches.

1. **Commit.** Conventional commits: `feat(NNN): …` (behaviour), `fix(NNN): … (BUG-<issue>)`,
   `test(NNN): …`, `docs(NNN): …` (spec artifacts); a bug or chore flow scopes by area
   (`fix(terminal): …`). End each message with the session attribution line from the system
   reminder. Update the ledger in the same commit that finishes the step.
2. **Push:** `git push -u origin HEAD`, a fast-forward. Never force-push (the hook refuses it): a
   branch behind `main` takes it with `git merge origin/main`. No local gate record is needed: CI
   on the PR is the gate.
3. **Open it:** `gh pr create --base main --title "<title>" --body-file "$SCRATCHPAD/pr-body.md"`.
   The body ends with `Refs #<issue>`, never `Closes`: the first merge would close the issue. Build it from the `pr` template ([formats](../schemas/formats.md)): `schema.sh new pr` (`why`, `proof`, `classify`, `local_checks`, `followups`), `validate pr <file>`, `render pr <file>` (it adds the `Refs` line). The milestone and bugfix layout below stays free text.
4. Record the PR number in the ledger at once.

| PR | Title |
|---|---|
| Design | `docs(NNN): specify and plan <feature> (#<issue>)` |
| Milestone | `feat(NNN): <deliverable, imperative> (#<issue>)` |
| Bugfix | `fix(NNN): <what now works> (#<issue>)`; its commits keep `(BUG-<issue>)` |
| Bug | `fix(<area>): <what now works> (#<issue>)` |
| Chore | `ci\|build\|test\|chore\|refactor\|docs(<area>): … (#<issue>)` |
| Close | `docs(NNN): close the spec (#<issue>)` |

**Every PR title ends with `(#<issue>)`**, so the PR list shows which issue each PR belongs to.
Check after creating: `gh pr view <n> --json title,body -q '.title, .body' | grep -c '#<issue>\b'`
prints at least 2; else `gh pr edit`. No **Issue** in the ledger: return `FAILED`; the
orchestrator opens one first.

**Chore: flow against CI.** Before opening, run `scripts/classify-change.sh origin/main HEAD | grep
'^docs_only='` (git only, seconds). A docs-only chore expects `docs_only=true`; any other chore
expects `false`. Put one line in the body: `Flow: chore (docs-only), CI classify docs_only=true`. A
mismatch is reported there too (`MISMATCH: …`) and read by the orchestrator: the diff or
`.gitattributes` is wrong, so find which before the PR opens.

Keep the prefix exact: release-please builds the changelog from it, and CI's user-guide gate fires
on `feat`. `NNN` is the spec directory's number.

Milestone and bugfix body (bug and chore: *Why* and how it was proven, then the last two sections):

```markdown
## Milestone M<K> of <total> — <feature> (specs/<NNN>-<slug>)

**Deliverable**: <from tasks.md>
**Verify**: <from tasks.md — the command/test/quickstart section>
**Tasks**: T0xx–T0yy · **Satisfies**: <scenarios, FRs>

## Agent review
- Review A (code-review, <level>): <n findings, n fixed, n declined — one line each>
- Review B (conformance, sonnet): <verdict; Verify output excerpt, or "not run in this flow">

## Local checks
<the cheap checks run, e.g. `scoped-gate.sh` green at <sha>; macOS cross-check if run>. Full gate: CI.

Refs #<issue>
<session attribution URL>
```

Hands on: return `DONE` with the PR number. The orchestrator waits on CI and merges.
