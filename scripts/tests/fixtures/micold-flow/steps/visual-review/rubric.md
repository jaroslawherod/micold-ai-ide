# Review of a visual change

The change alters how the client looks. Judge it by `docs/development/ui-design-rules.md` and name the rule id with each
finding.

- Tokens only: no raw colour, size, radius or spacing off the scale. `pnpm --filter @micold/client lint` passes.
- A repeated element uses a primitive of `apps/client/src/ui/`, not a copy of it.
- Each state is defined: empty, loading, error, long text and, where one acts, disabled.
- The narrow layout works as the rules say.
- Look at the screens: take them with `scripts/autopilot/ui-capture.sh <a folder outside the checkout>`, before and after,
  wide and narrow. A change of the look that is meant says so in the pull request and gets the label `visual-update`.

Changes are needed for any broken rule that a user can see. Taste is no finding.
