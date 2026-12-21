# Quickstart: verify the board

## A. Automated, per milestone

| Milestone | Fast loop | Gate |
|---|---|---|
| M1 | `mise run test-core`; `mise run check`; the store tests `board` and `store_migrations` of `micold-daemon`; client jest | `scripts/e2e-kind-board.sh` (K1); `mise run client-e2e-stack` (`coordinator-board.spec.ts`) |
| M2 | `mise run test-core` (generated boards); the tests `board_sessions`, `pr_monitors` | `scripts/e2e-kind-board.sh` (K2); `coordinator-ci-loop.spec.ts` |
| M3 | the test `merge_gate`; client jest | `scripts/e2e-kind-board.sh` (K3); `coordinator-approval.spec.ts` |

The kind run is in CI on a pull request with the label `run-e2e`. The whole-workspace test run is CI's.

## B. Visual pass (a person, a real browser)

Use `MICOLD_LOCAL_FAKES=1 scripts/local-stack.sh` (kind mode, with the fake GitHub).

1. Open a coordinator with two projects: two boards, each with TODO, PLAN, IMPLEMENT, CI, REVIEW/SHIP and a collapsed
   DONE. With no items, the empty state says so.
2. From M1: queue four items and start them. The fourth is refused with "PLAN 3/3" in the transcript, and the column shows
   `3/3` with a "full" mark. Lower PLAN to 2 in the project settings: the column shows `3/2` and nothing moves.
3. Record a plan: the item moves, its card opens the plan, and the fake GitHub holds one comment.
4. From M2: report a PR, then set its checks to failed on the fake (`POST /__pr`). The card returns with "1/3" and the
   worker's transcript starts with the failing check. After the third failure the question is under "Needs you".
5. From M3: approve one item and see it in DONE; request changes on another; reject a third to TODO and see the note.
6. Repeat 2 at phone width, with the keyboard only, in dark mode, in Polish, and in the right-to-left pseudo-locale.
7. Sign in as a viewer: the board is readable and has no action.
8. Search the page for `daemon`, `pod` and a daemon's name: none.

## C. Docs

`coordinators.md`, `agent-tools.md`, `web-client.md`, `projects.md` and `daemon-configuration.md` under `docs/user-guide/`
change in the same PR as the milestone that changes the behaviour.
