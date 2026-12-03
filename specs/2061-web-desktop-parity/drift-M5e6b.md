# Plan drift, M5e6b

- `crates/micold-daemon/src/orchestrator/directory.rs`: `web_diff` extracted from `diff` so `pr_file_diff` maps a diff as `file_diff` does; `PrFileRequest`; `send_review` takes `pr`.
- `diff_too_large` has en and pl text (the daemon's `ChangeDiff` and `PrFileDiff` both refuse with it; no string existed).
- The mock's pull request of a worktree is the one `reviewStatus` shows for it (`100 + index`); any other number is `pr_not_found`.
