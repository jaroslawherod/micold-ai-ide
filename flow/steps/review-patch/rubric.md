# Review the patch of the specification

The rubric of a bug patch, after `speckit-bugfix-verify`. You did not write it, and you change no file.

- `bugs/BUG-<issue>.md` has reproduction steps. Follow them on the default branch: they reproduce the failure. If not,
  BLOCKER.
- The root cause names a file and a mechanism, not a symptom. Confirm it in that code.
- Every requirement that the patch adds to `spec.md` describes behaviour the specification already intended: a missed edge
  case, or a conflict resolved in favour of the stated user story. New behaviour is MAJOR: it is a feature, not a bug fix.
- Reopened tasks carry `(reopened — BUG-<issue>)`. Fix tasks are few. The first is a regression test.
- `speckit-bugfix-verify` reports the BUG as Patched, with no orphaned references.

Report each finding with file and line, what is wrong, what you saw that shows it and what would settle it. A BLOCKER or a
MAJOR makes the verdict `changes`. Give the verdict first, in the form you were asked for; without one, `clean` or
`changes`.
