# Review comments over `/api/ws` (#2061 M5e2)

Two requests relay a location's review comments. The orchestrator opens one conversation with the
owning daemon, applies the edit with `ReviewEdit` (when there is one) and reads the entry with
`ReviewRead` (protocol 94), so every answer is what the daemon holds after the edit.

| Request | Access | Answer |
|---|---|---|
| `get_review {daemon, project, location}` | read | `review {comments, sending, marks}` |
| `edit_review {daemon, project, location, edit}` | write | `review {comments, sending, marks}` |
| `set_reviewed {daemon, project, location, path, reviewed, pr?}` | write | `review {comments, sending, marks}` |
| `send_review {daemon, project, location}` | write | `review {comments, sending, marks}` |
| `list_pr_changes {daemon, project, pr}` | read | `pr_change_list {files, total, omitted}` |

`location` is `project#dir` (an empty dir is the project root). A foreign daemon is `not_permitted`
(as every daemon-scoped request); an unknown project or location is `not_found`.

## `edit`

Tagged by `kind`; ids are the comment's UUID string.

| `kind` | Fields | Notes |
|---|---|---|
| `add` | `path`, `side` (`new`/`old`), `start`, `end`, `quote[]`, `text` | A working-tree draft. A pull request's comments need its diff (M5e4). |
| `set_text` | `id`, `text` | Drafts only. |
| `delete` | `id` | Drafts only. |
| `clear_sent` | `pr?` | Sent comments of the working tree, or of pull request `pr`. |
| `discard_pending` | `pr?` | Drafts of that scope not inside an open send. |
| `mark` | `id`, `outcome` (`applied`/`answered`), `note` | A sent comment, by hand; `answered` needs a note. |

A refused edit changes nothing and is answered `error {code: "refused", reason}`, the reason the
daemon's refusal kind in snake_case (`invalid_input`, `not_found`, `busy`, ...); an `id` that is not
a UUID is `invalid_input`.

## `review`

`comments[]`: `{id, path, side, start, end, quote[], text, status, reply?, pr?}`. `status` is
`draft`, `sent`, `applied` or `answered`; `reply` is the latest report's reply; `pr` is the pull
request number of a comment written on a pull request's diff. `sending` is true while the daemon
types the drafts into the location's session.

`marks[]` (M5e3): `{path, pr?, current?}`. A working-tree mark's `current` is true while the mark
is on the file's change now, false once the file changed since (or is no longer changed); the
orchestrator reads the daemon's `ChangeIds` (protocol 95) for it. A pull request's mark has no
`current` until M5e4 reads its diff.

## `set_reviewed` and `send_review` (M5e3)

`set_reviewed` marks a working-tree file reviewed on the change id the daemon reads now
(`ChangeIds`, then `ReviewEdit SetReviewed`), or unmarks it with `reviewed: false`. A file with
no change to mark is `refused` `not_changed`; a path that is not relative is `invalid_input`.

`send_review` types the location's working-tree drafts into its session (`ReviewSend`, no
outdated list) and answers once typed. The daemon's refusals (no session, nothing to send, a send
in progress) are `refused` with its reason. A pull request's send comes with M5e6.

## Pull requests (M5e5)

`list_pr_changes` lists a project's pull request's files through the daemon's own `gh`
(`PrChanges`, protocol 96): rows as `change_list` has them, sorted by path, at most the daemon's
cap (`total`, `omitted`). `pr` 0 is `invalid_input`; the daemon's refusals come back as `refused`
with its code: `github_disabled` (pull request status off), `pr_too_large` (GitHub refuses the
diff), `gh_missing`, `no_github_remote`, `not_signed_in`, `rate_limited`, `github_unavailable`,
`github_failed`.

`set_reviewed` with `pr` marks the file on the change id `PrChanges` reads now; a file the pull
request does not change is `not_changed`, one past the daemon's listed files (`omitted` above 0)
is `not_listed`, and the project root has no pull requests to mark (`invalid_input`, refused
before any read). In `review`, a pull request's mark is `current` while it is on the file's id
now; the orchestrator reads `PrChanges` once per pull request with a mark, at most 10 s in all; a refused
read leaves only that pull request's marks without `current`, and any other failure, or the 10 s
bound, stops the remaining reads (their marks and a file past the listed ones are also without
`current`). A pull request's per-file diff, its comment
anchors and its send come with M5e6.
