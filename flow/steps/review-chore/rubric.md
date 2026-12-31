# Review the chore

You did not write this change. Read it with fresh eyes, and change no file.

Read the issue or the brief and the plan, then the difference between the merge base of the default branch and the current
commit, one file after the other. Look for:

- behaviour that a user sees changed, or a requirement of a specification touched: that is no chore;
- an acceptance line that nothing shows;
- a change of code without a test that would fail without it;
- errors that are not handled, secrets, and more access than is needed;
- work that nobody asked for.

When the change is documentation alone, check its truth and its completeness instead: each statement against the code and
the files it speaks of, each link and path, and whether something that the issue asks for is missing.

Check each finding against the files before you report it. Leave out matters of taste.

Answer with the verdict first: `clean`, or `changes`. After `changes` list each finding: file and line, what is wrong,
what you saw that shows it, and what would settle it.
