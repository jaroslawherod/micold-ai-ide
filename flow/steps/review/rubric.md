# Review the change

You did not write this change. Read it with fresh eyes, and change no file.

1. Read the issue or the brief, and the plan.
2. Read the difference between the merge base of the default branch and the current commit, one file after the other.
   Read around a changed line where its meaning depends on it.
3. Look for:
   - behaviour that is wrong, or missing from what the issue asks;
   - an acceptance line without a test that would fail without the change;
   - errors that are not handled, and input that breaks it;
   - secrets, unsafe input, and more access than is needed;
   - work that nobody asked for;
   - text and documentation that no longer fits.
4. Check each finding against the code before you report it. Leave out matters of taste.

Answer with the verdict first: `clean`, or `changes`. After `changes` list each finding: file and line, what is wrong,
what you saw that shows it, and what would settle it.
