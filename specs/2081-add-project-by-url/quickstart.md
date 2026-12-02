# Quickstart: Add a project by GitHub URL

A. Daemon with `storage.clone_root` set and `gh auth login` done. In the web client choose Add
project, paste `https://github.com/<owner>/<public-repo>`, submit: the dialog closes at once, the
sidebar shows the project "cloning", then a normal project; create a worktree in it.
B. Visual pass (Chromium, Firefox, Safari): cloning row; paste a nonexistent repo and see the
failed row with Retry and Remove; Remove leaves no directory under the clone root; the same URL
twice yields one project; restart the daemon mid-clone and see "interrupted" with Retry.
C. Daemon without a clone root: the dialog shows the no-clone-root message.
