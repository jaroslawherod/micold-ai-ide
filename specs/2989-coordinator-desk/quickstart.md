# Quickstart: Coordinator Desk

## §A Run

```bash
pnpm install
pnpm --filter @micold/client start:mock
pnpm --filter @micold/client test
pnpm --filter @micold/client web:export:mock && pnpm --filter @micold/client e2e desk.spec.ts
```

Row L26 runs with `MICOLD_E2E_PART=a scripts/e2e/e2e-kind-local.sh` (needs Docker and kind).

## §B Visual pass

At 1440x900, 1024x800 and 390x844, light and dark, in English and Polish, and once right to left:

1. Open the app: the desk shows the last coordinator with its composer; no press needed (SC-001).
2. A waiting question is visible without scrolling; answer it in one press (SC-002).
3. Switch coordinator; reload; the choice stays.
4. Open each tab, the overflow menu and, on narrow widths, each view and its way back.
5. No coordinators; a failed one (Start again in place); a not started one; a viewer (read only).
6. "All sessions": open a session from the tree and from the Overview, then return to the desk.
7. At 320 px nothing scrolls sideways; with keyboard only, every control is reachable.
