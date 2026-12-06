# Plan drift, M2

Files M2 changes that no M2 task line names, and why (the M1 files that `plan-drift.sh` lists against `origin/main` belong to M1, whose PR is stacked below this one):

- `apps/client/src/features/session/BypassConfirmDialog.tsx` (new): the Bypass confirmation shared by the dialog (T021) and the chip (T022), as the plan's "Bypass confirmation reused" asks; one component, not two copies.
- `apps/client/src/features/session/SessionContent.tsx`: passes the session row's `permissionMode` and `autoUnavailable` to `TranscriptView` (T022's "+ TranscriptView.tsx props" needs the row at its source).
- `apps/client/src/features/session/errors.ts` and `apps/client/tests/i18n/refusal-reasons.test.ts`: the `daemon_needs_upgrade` refusal reason (an explicit Auto on a daemon that predates it, FR-011) gets a translated text, FR-014's "refusal text".
- `crates/micold-daemon/tests/orchestrator/ws_structured.rs`: T023's `default_mode` tests live beside the M1 permission-mode ws tests; the M1 test that asserted an absent mode is Default now names `default` explicitly.
- `apps/client/src/i18n/en.json` and `pl.json` are named by T020 as `apps/client/src/i18n/{en,pl}.json`.
