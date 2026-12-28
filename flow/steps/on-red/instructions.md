# A check of the pull request failed

Find the cause before you change anything. Read the log of the check that failed, with `gh`, and decide which it is:

- **The code**: the failure follows from the change. Fix it, and add a test where none caught it here.
- **A flaky test**: it fails without a link to the change, and passes for the same commit when it runs again. Run it again
  once, and say so in the pull request. Do not switch the test off and do not raise its limits to hide it.
- **CI itself**: a runner, a network or a service failed. Run it again once. When it fails again, ask; do not work around it.

When you cannot tell, treat it as the code. Commit and push what you fixed.
