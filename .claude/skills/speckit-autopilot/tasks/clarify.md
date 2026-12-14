# Task: clarify the spec (clarify unit)

When: the spec is committed and reviewed.

Run `speckit-clarify` itself, never its steps by hand. A round is one run and the triage of the
questions it asked. Triage each:

- **The repo settles it** (constitution, earlier spec, contract, existing code): answer it and record
  `- Q: … → A: … _(agent-resolved: <path>#<section>)_`.
- **Otherwise the user decides.** Collect these for the round and return `ESCALATE` with them (up to
  4 questions, each with a `(Recommended)` option and its evidence). When continued with the
  answers, record them as `_(decided by user)_` and apply them to spec.md.

After a round's answers are in spec.md, run the next round yourself, in this unit: do not return
between rounds. Run another round only when the last round's answers changed or added a
requirement; answers that only record an existing rule, or a deferral to the plan, end the unit.
Otherwise stop when a run reports no open doubt. A fifth round is an escalation (category 5).

Hands on: commit (no PR; the rounds ship in the design PR) and return `DONE` with `CLEAN` as the
first summary line. Next unit: plan.
