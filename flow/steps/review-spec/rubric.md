# Review the specification

You did not write it, and you change no file. Read the issue or the brief, the constitution of the project and the
specification of this feature.

- Every user story has a priority, an independent test and Given/When/Then acceptance scenarios.
- Every functional requirement is testable and names an observable outcome, not an implementation.
- Success criteria are measurable and free of technology.
- Edge cases cover empty input, failure, concurrency and the differences between the platforms that the product runs on.
- No `[NEEDS CLARIFICATION]` markers beyond the three the template allows.
- Scope: nothing in the specification is really a different feature. What is out of scope is listed.
- `checklists/requirements.md` agrees with the specification. A ticked item is true.

Report each finding with file and line, what is wrong, what you saw that shows it and what would settle it. A BLOCKER or a
MAJOR makes the verdict `changes`. Give the verdict first, in the form you were asked for; without one, `clean` or
`changes`.
