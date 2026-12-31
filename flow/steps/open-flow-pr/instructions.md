# Open the pull request

1. The worktree is clean and every commit is pushed to the branch of the task. Never push to the default branch.
2. Open one pull request against the default branch. When the task already has one, bring it up to date instead.
3. Title: what the change does, in the imperative and in the form the repository's own pull requests use. It ends with
   `(#<issue>)`, so that a list of pull requests shows the issue of each.
4. Text: why; what changed; how it was proven, naming the test that failed before and passes now; how each acceptance line
   was tested; what is left. Put in what `micold-flow report` prints. Name the issue as `Refs #<issue>`, not with a word
   that closes it: it is closed after the acceptance lines were checked on the default branch.
5. Open it as a draft when something still has to happen before people should read it, else ready for review.
6. Do not merge it and do not turn on auto-merge.
7. When more pull requests of the task are to follow this one, report it with `more_follows`, so that its merge does not
   end the task.
8. For a milestone, fetch and run `micold-flow milestones <issue>` again first. When it now names another `closing` milestone than
   yours, one was added on the way: take back what closed the specification, and say in the text which one closes it.
