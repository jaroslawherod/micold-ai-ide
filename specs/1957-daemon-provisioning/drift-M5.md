# M5 plan drift

- `plan-drift.sh` reads only `.md` task paths; the task lines name the `.ts`/`.tsx` files (api.ts, mock, real, StepProgress, ProvisionedDaemons, AddDaemonDialog, the e2e spec) and all of them are touched.
- `apps/client/src/features/settings/SettingsPage.tsx`: mounts the provisioned-daemons card under Settings > Daemons (T045).
- `apps/client/e2e/helpers.ts`: `provisionMock` and `setRole` fixtures the spec needs (T044).
- `apps/client/src/features/session/errors.ts`, `apps/client/tests/i18n/refusal-reasons.test.ts`: the refusal reasons the provisioning requests return (`already_starting`, `kind_unavailable`, `not_mismatched`, `has_sessions`).
- `apps/client/src/i18n/{en,pl}.json`: the strings of the new screens and of StepProgress.
- `apps/client/tests/components/StepProgress.test.tsx`: the T043 unit test.
- `packages/protocol/tests/api.test.ts`, `packages/protocol/tests/real/provisioning.test.ts`: stubs for the new methods and the T042 contract test of mock against real (placed beside the real-client tests, not in mockContract.test.ts).
- The edit action (FR-005, US1 s3) is part of the screens although no task line names it; added after review B.
