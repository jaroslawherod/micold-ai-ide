# Fix it, test first

Follow the plan. For a `bugfix`, follow the tasks that the patch added, and tick each one when it is done.

1. **Reproduce** on the default branch, without this change. When you cannot, do not guess a fix: ask with
   `ask_coordinator` for what is missing.
2. **A failing test first.** For broken behaviour, and for a change of code in a chore, write the test before the code and
   see it fail for the reason of the change. A test that fails only now and then: make it fail on demand, in a loop or with
   less time or fewer threads, and note how often. A change of documentation or configuration alone needs no test.
3. **The least change** that fixes the cause. The test that failed passes; one that failed now and then passes as many
   runs.
4. Search for something that already does it before you write a new function. Follow the rules and the style of the
   repository. Commit in small steps, and leave no debug output and no code that nothing uses.

**Check that the flow still fits**, now and after each step:

- the specification describes the behaviour wrongly, or misses it: the flow is `bugfix`;
- the fix adds behaviour that nobody specified: it is a feature, `design`;
- nothing a user sees is broken, or a chore changes what a user sees: the flow is another one.

Then report the plan as invalid, as your instructions say, call `micold-flow at plan` and `micold-flow choose`.

**Limits of size**, for `bug` and `chore`: about 5 files and 200 changed lines. A `chore` whose issue has `effort:high`
may be larger while it stays one pull request and changes no behaviour; say so in the pull request. Past the limit, when
no other flow fits, ask with `ask_coordinator`, with what is done and what is left.

When the answer to a question has come, call `micold-flow answered`, then `micold-flow next`, and go on with this step.
The step is done when everything in the plan is there and committed.
