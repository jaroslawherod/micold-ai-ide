# Screens

Changes the pictures of [#3061](../../3061-visible-steps/design/screens.md). Parts and tokens stay; rules in [plan.md](../plan.md), design 4. A `light` task and settings look as before.

## Card

```text
(list icon)   Flow bug: 5 of 9 steps passed
(clock icon)  Flow bug: step review, review, under way
(pause icon)  Flow bug: stopped at step fix, build
              the worker's reason
```

Before the choice, or with unknown steps: today's lines without a flow. `caption`, muted; the stopped one in danger. It wraps.

## Dialog Steps

```text
Steps                                                  
Flow bug · 3 review rounds            <- caption, muted, above the list, inside the scroll area
To do
  ready ...
  choose-flow ...
```

- No step of another flow. An action that only other flows have is not there; one that is skipped or empty for all says so as today.
- No choice yet: `No flow is chosen yet. Its steps follow.` in the same place.
- No review yet: the part with the rounds is left out. One: `1 review round`.
- A step passed over for unchanged documents: *did not apply*, `It passed before, and the documents are the same.`

## Settings, Flow

```text
Read from app at 1a2b3c4
Flows of the preset: bug, bugfix, design, milestone, chore, plan     <- caption, muted
build                                   Implement
  specify    prompt · preset
             when the flow is design
  fix        prompt · preset
             when the flow is bug, bugfix or chore
```

The line of flows is there only for a preset that has them. At 390 px each line wraps; nothing is cut.
