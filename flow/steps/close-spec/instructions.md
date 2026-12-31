# Close the specification, when this is the closing milestone

Fetch, then run `micold-flow milestones <issue>`. It reads the fetched default branch, which does not have your ticks yet. When it names
another milestone than yours as `closing`, or none, this is not the closing one: the step is done, change nothing.

When yours is the closing one:

1. Use `speckit-converge` for behaviour that the specification asks for and nobody built, and `speckit-tdd-verify` for the
   strength of the tests. Build what is small, with a test that fails first.
2. Work that does not fit this pull request becomes a further milestone at the end of the list, with its tasks, in the
   form of the others. That one is now the closing one: leave the status of the specification open, and say so in the pull
   request.
3. Else set the status of the specification to closed, with the date and the pull requests.

Commit.
