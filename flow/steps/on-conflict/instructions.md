# The pull request conflicts with its base

1. Fetch, and merge the branch that the pull request goes into: the one the message names, else the default branch. Do not
   rebase, and do not force a push.
2. For each conflict, read what both sides wanted and keep both. When they exclude each other, ask.
3. Look at what the merge brought in beside the conflicts: a changed name or rule may break your change without a conflict.
4. Commit the merge and push it.

The checks and the review run again for the new commit.
