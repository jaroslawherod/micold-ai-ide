# Quickstart: Bottom of the Main Screen

## §A Run

```bash
pnpm install
pnpm --filter @micold/client start:mock
pnpm --filter @micold/client test
pnpm --filter @micold/client web:export:mock && pnpm --filter @micold/client e2e desk-bottom.spec.ts composer.spec.ts desk.spec.ts phone.spec.ts rtl.spec.ts geometry.spec.ts
```

Open `/?mock-coordinators=alpha,beta`. Before signing in, set a plan usage in the console:
`__micoldMock.setPlanUsage("d1", { windows: [{ key: "five_hour", name: "5-hour", usedTenths: 850 }], headline: 0, warnPercent: 80, obtainedAt: 1 })`.
Row L26 runs with `MICOLD_E2E_PART=a scripts/e2e/e2e-kind-local.sh` (needs Docker and kind).

## §B Visual pass

At 1920x1080, 1440x900, 1024x800 and 390x844, light and dark, in English and Polish, once right to left:

1. The message box is the last thing on the screen; no strip in the chat, board, workers, needs you, queue or a worker's transcript.
2. Use each of the seven controls, by pointer and by keyboard; attach pictures and open the commands: the box stays put.
3. The status under "All sessions": connected, warning, not connected (`__micoldMock.dropConnection()`).
4. Collapse the list: the mark in its three states, its tip by hover, keyboard and press; the count on "All sessions".
5. Phone: a question for beta marks the menu button; the menu shows the badge and the status at its foot.
6. A session from All sessions has the same box, and that page keeps its strip.
7. 320 px wide, and 1024x420 with many daemons: nothing sideways, the coordinators and the connection stay in view.
8. The message box fills its pane on the desk, in a worker's transcript and in a session from All sessions; the text above stays centred.
9. 375x667 with a question waiting: a failed send (`__micoldMock.refuseNextPrompt()`), pictures and "/" are readable above the whole box.
10. New coordinator, and Edit from the desk's menu: the model and effort pickers (`SessionChoicePickers`) with the chips' new look, also at
    390x844 with a long model name.
