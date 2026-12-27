# Drift of M4 (#2778)

Paths the diff touches that no task line of M4 names, with the reason each is needed (from `scripts/autopilot/plan-drift.sh`).

## UNPLANNED

- `apps/client/e2e/{helpers.ts,pseudo.spec.ts,rtl.spec.ts,screenshots.spec.ts}`: T053 names pseudo, rtl and screenshots without the `e2e/` path the script matches. `helpers.ts` gains `seedChildren`, shared by the three specs to seed children and a question.

- `crates/micold-daemon/src/orchestrator/messages.rs`: T049 "served in ws.rs/feed.rs": the child rows (`child_row`, `child_rows`, `child_page`, `mark_prompting`) are built beside the question rows, from the same message store; `ws.rs` and the feed only call them.
- `crates/micold-daemon/src/orchestrator/directory.rs`: T049 the feed serves `children` through the directory snapshot (as M3's questions), and marks a child whose session shows a permission prompt `waiting_on_user` from the snapshot's sessions (FR-025). `feed.rs` is touched only to box the larger snapshot (clippy `large_enum_variant`).
- `crates/micold-core/src/client_api/diff.rs`, `classify.rs`: T049 `Entity::Child` takes part in the snapshot diff and the request classification of `list_children`, `answer_question`, `dismiss_question`.
- `packages/protocol/**` (`schema/client-api.schema.json`, `src/generated/client-api.ts`, `src/api.ts`, `src/mock/index.ts`, `src/real/RealOrchestratorApi.ts`, `src/order.ts`, `src/types.ts`, `src/wire.ts`, `tests/*`, `tests/vectors/sidebar-order.json`): T049 "regenerate protocol types" and T050 api methods, mock and per-entity keys.
- `apps/client/src/features/coordinators/{ChildrenPane.tsx,InboxPane.tsx,child.ts,CoordinatorPage.tsx}`: T051 names the folder; these are the files it means. `CoordinatorsSection.tsx` (T052 sidebar badge) lives in `coordinators/`, not `sidebar/`. `useQuestionNotifications.ts` is T052's one notification per question; `coordinatorCauseKey.ts` and `NewCoordinatorDialog.tsx` map the new refusal codes.
- `apps/client/src/features/navigation/StatusBar.tsx`: T052 status bar; the status bar lives under `navigation/`, not `shell/`.
- `apps/client/src/features/overview/Overview.tsx`: T052 Overview group (task names `overview/`).
- `apps/client/src/features/session/errors.ts`: refusal texts for `already_answered`, `asker_gone`, `dismissed`.
- `apps/client/e2e/stack/coordinator-children.spec.ts`: T045, T046 (task names it; the script lists it as the folder differs only by `stack/`).
- `apps/client/tests/**`, `crates/micold-daemon/tests/orchestrator/messages.rs`, `apps/client/tests/i18n/refusal-reasons.test.ts`: T047 and the ws/service tests of T049; the refusal-reason test pins the new codes' texts.

## Deferred

- `ChildRow.ready_to_close` is always false in M4: the rule (a done child with every PR merged) needs PR state, which M6 brings. The row renders no close hint until then.
- `last_activity` is the newest message time of the unit, 0 before any message (shown as "No activity yet").
