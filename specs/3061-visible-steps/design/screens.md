# The screens

Result of the `ui-design` skill for plan.md, design 5 and 6, as text. No mockup of `specs/2381-ui-design-rules/mockups/layout-1.html` covers a board
card, this dialog or this group. Screenshots of the built screens (1280 and 390 px, light and dark) go into the pull requests; no image is
committed (`scripts/ci/no-new-images.sh`). No deviation from `docs/development/ui-design-rules.md`.

## The card

```text
┌────────────────────────────────────┐
│ Add the export                  ⋮  │   menu: Plan · Steps · Worker · …
│ shop#12                            │
│ ◷ Step: review, review — under way │   a1  Mark, muted
│ ⚠ Not accepted: shop#5             │   b1  Mark, danger
│   for commit 1a2b3c4               │   b2  caption, commit in code
│   check · test: passed for 9f8e7d6 │   b3  caption, one line a step
│   review · review: never ran       │
│   The worker runs these steps and  │   b4  caption, muted
│   reports again.                   │
└────────────────────────────────────┘
```

| Case | Line `a` |
|---|---|
| a step is in hand | *Step: action, name — under way*, `progress-clock` |
| the flow stopped to ask the coordinator | *Stopped at action, name: the coordinator is asked*, danger, `pause-circle-outline`; the reason on a second `caption` line |
| no step in hand | *Steps: 5 of 11 passed*, `format-list-checks` |
| not known | *Steps not known*, `help-circle-outline` |
| never started, or the task is over | no line; an ended task keeps **Steps** in its menu |

One block `b` for each refused pull request, never folded. In columns past Implement `b4` says that the task goes on with its accepted pull requests.

## The dialog Steps

`AppDialog` small, `AppDialogScroll tabStop`, live.

```text
Steps of “Add the export”
Implement                                      column: bodyStrong, muted, a heading
 check                                        action: bodyStrong, a heading
   test                    [✓ passed]         name: body; AppPill
   commit 1a2b3c4 · 14:02 · 1 of 3 attempts used        caption, muted
   licences                [– did not apply]
   No changed file matches docs/**.
 review
   review                  [✓ passed] [! for an older commit]
   commit 9f8e7d6 · 13:40
Plan
 write-plan                [– left out]
   The task is on the fast path.
                                              [Close]
```

| State | Tone of the pill | Icon |
|---|---|---|
| passed | `success` | `check-circle-outline` |
| failed | `error` | `close-circle-outline` |
| stopped | `warning` | `pause-circle-outline` |
| under way | `neutral` | `progress-clock` |
| not reached | `neutral` | `circle-outline` |
| skipped, did not apply, left out | `neutral` | `minus-circle-outline`, the word tells them apart, the reason stands below |
| for an older commit, with uncommitted files | `warning` | `alert-outline`, a second pill |

- With several repositories each commit has its label before it. Rows stack and wrap; no table; a name without a space wraps.
- Actions in the order of the flow (the picture shortens). Gaps: `lg` between columns, `md` between actions, `sm` between steps, `xs` in a step.
- Loading: `AppLoading`. Failed: error `AppBanner` with **Try again**. Connection lost: the last known steps stay. Not known: `EmptyState`.
- An attempt is never called a failure.

## The settings group Flow

`SettingsCard` in `ProjectCard`, `weight` 2 after Kanban (whose `weight` is 4, so both fit one column), loads by itself.

```text
Flow                                                      [Read again]
What the next task of this project runs. Read from shop at 1a2b3c4.
This project has no flow files: Micold's light flow is in force.        only then
check · Implement
  1. test          command · project · when paths src/**
review · Implement     [– skipped]
  Reviews happen on GitHub.
```

| Case | Shown |
|---|---|
| no flow files | the line above and the light flow; no `EmptyState` |
| `worker.md` adds, or replaces | info `AppBanner` that names the file and which of the two; for a replacement only `hand-off` follows |
| mistakes | error `AppBanner` with the commit, then the list of `FlowMistakes.tsx`; no flow |
| not readable | error `AppBanner` with `FLOW_UNREAD_KEY` and the detail; no flow |
| loading | `ReadNote` in this group; during a second reading the old state stays and the button is busy |
| the request failed | `ReadNote` with its way to repeat |

**Read again** is there for every role, once: in the banner when there is one, else as a text button.
