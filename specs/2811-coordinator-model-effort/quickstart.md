# Quickstart: validate coordinator and worker model and effort

## Automated

- `mise run test-core` — choice parsing, worker resolution, protocol round-trips.
- `scripts/build-lock.sh cargo test -p micold-daemon coordinator` — store, audit, start paths.
- `pnpm test -- coordinators` — dialog, header, rows.
- `pnpm --dir apps/client e2e:stack coordinators.spec.ts` — the stack run on three engines.

## B. Visual pass

On Chromium, Firefox and Safari, at desktop width and at 390 px: the coordinator page header shows
"Coordinator" and "Workers" model · effort under the title, wrapping and not clipped; each child row
shows its model · effort on its second line; the "New coordinator" dialog (create and edit) shows
both picker pairs, reachable without horizontal scroll; a viewer's header has no edit action.

## Manual (kind stack, web client signed in as an owner)

Contract details: [contracts/client-api.md](contracts/client-api.md),
[contracts/mcp-tools.md](contracts/mcp-tools.md).

1. **US1** New coordinator: pick Coordinator = Opus / High, Workers = Sonnet / Low, create, start.
   Expected: the coordinator's chat shows its Model chip on Opus and Effort on High; the header shows
   the coordinator's model (as the CLI reports it) and High, and Workers Sonnet / Low.
2. **US1.2** Create another with all four on Default. Expected: starts as before; header shows
   Default (or the model the CLI reports).
3. **US2** Ask the first coordinator to start a worker without a model. Expected: the child row
   shows Sonnet (reported) and Low. Ask for one with `model: opus`: Opus and Low.
4. **US3** With that worker running, change Workers to Haiku from the page. Expected: the running
   worker's row still shows Sonnet; the next worker shows Haiku. Change the coordinator's own model:
   its running chat keeps its model; "Start again" after stopping it starts on the new one.
5. **US4.3** Change a worker's model from its own composer. Expected: its row updates without a
   reload.
6. **Viewer**: sign in as a viewer. Expected: values shown, no edit action.
7. **Phone width** (DevTools, 390 px): header values and row values visible; dialog pickers
   reachable without horizontal scroll.
8. **Audit**: the audit list has one `coordinator.choices_set` entry per real change.
