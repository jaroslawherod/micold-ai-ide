# Contract: visual regression (M4)

**Files**: `apps/client/playwright.visual.config.ts` (Chromium project only; `snapshotPathTemplate` under the git-ignored
`e2e/visual-baseline/`), `apps/client/e2e/visual/screens.ts` (screen list ported from `audit/capture.mjs`),
`apps/client/e2e/visual/visual.spec.ts`, `apps/client/e2e/geometry.spec.ts` (default config, 3 engines; the visual spec is in
`testIgnore` of the default config). Mise task `client-visual` runs it locally; `mise run client-e2e` is unchanged.

**Gate**: `client-visual` is added to `ci complete`'s `needs:` (the `ci_gate_covers_every_job` test checks it).

**Variants**: light, dark x 1280x800, 390x800; `reducedMotion: "reduce"`; `animations: "disabled"`; fixed `page.clock`.

**Job `client-visual`** (in `ci.yml`, needs `classify`, runs on the same condition as `client-e2e`, plus main pushes):

1. Install Chromium only; export the mock web build of HEAD.
2. `base=$(git merge-base origin/main HEAD)`; restore cache `visual-baseline-$base-<playwright version>`.
3. Miss: `git worktree add` the base, export its mock build, run the spec with `--update-snapshots` into the baseline dir.
4. Run `playwright test -c playwright.visual.config.ts`.
5. Failure against a cached baseline: re-capture the base in this job and re-run once; fail only if it still differs.
6. Failure: upload `visual-diff` (7 days) and summarize screens in the job summary. If the PR has label `visual-update`, exit 0.
7. Main push only: capture twice, save the cache under the push SHA when both runs agree.

**Geometry spec** assertions per screen and variant, on chromium, firefox, webkit: named regions exist; sidebar width within
its token range; conversation column at most the readable width and centered; composer controls on one row at 1280; drawer on
the right; no horizontal page overflow; tree names truncate without wrapping. Case with the UI font blocked: layout intact.

**Update path**: label `visual-update`, PR body screenshots, `ui-review` clean. **No images in the repo**:
`scripts/tests/no-new-images.test.sh` fails a diff that adds an image file under `apps/`, `specs/`, `docs/`, `crates/`.

**Acceptance (SC-003)**: an unchanged commit passes 10 of 10 reruns; seeded changes to padding, radius, and a color each fail.
