---
name: "ui-design"
description: "Plan a visual change to the micold client against the UI design rules: returns the rule anchors to cite, the primitives and tokens to use, the states to define and the narrow behaviour. Read-only."
argument-hint: "Paths of the spec/plan and a one-line description of the visual change"
user-invocable: true
disable-model-invocation: false
context: fork
model: sonnet
allowed-tools: Read, Bash(git diff:*), Bash(grep:*), Bash(scripts/autopilot/visual-change.sh:*)
---

# ui-design

Design or change a screen of the client (`apps/client`) so it follows the approved look: layout L1
Focus, theme A. You only read; you never edit or write a file. You run at plan time, before code.

## Steps

1. Run `scripts/autopilot/visual-change.sh`. When it exits 1 and the arguments name no visual change,
   return exactly `SKIP: no visual change`.
2. Read `docs/development/ui-design-rules.md` and the sections of
   `specs/2381-ui-design-rules/mockups/layout-1.html` for the screens in the arguments. Read the spec
   or plan paths you were given. Use `grep -n` then `Read` with `offset`/`limit`, not whole files.
3. Return, and nothing else:
   - **Rules to cite**: rule ids with their section anchors (for example `R-SPACE-2`, `R-CARD-1`),
     one line on how each applies. The plan or tasks file must quote them.
   - **Primitives**: the components from `apps/client/src/components/ui/` to use, or the missing one
     to add (never raw Paper `Button`, `TextInput`, `Dialog`, `Text` once the kit exists).
   - **Tokens**: the exact spacing, type role, radius and colour role per element (names, not numbers).
   - **States**: empty, loading and error, per R-STATE-1..3.
   - **Narrow behaviour**: what changes below the narrow breakpoint (drawer, stacking, truncation).
   - **Mockup**: when the change is visual and no mockup section covers it, say a mockup or annotated
     screenshot is needed before code.
   - **Deviations**: anything the change needs that the rules or the approved mockups do not allow.
     It needs the user's approval; do not invent a rule.
