# Contract: Changes reads on `/api/ws`

Same envelope as [2061 projects-ws](../../2061-web-desktop-parity/contracts/projects-ws.md): request
`{"id":n,"type":...}`, answer with the same `id`, refusals as `{"type":"error","code":"refused",
"reason":"<reason>","message":...}`. Both kinds are `Access::Read` in `classify.rs` (same access as
`review_status`; no extra check).

## `list_changes`
Request: `{"type":"list_changes","daemon","project","location"}`.
Answer: `{"type":"change_list","branch"?,"base":{...},"ahead"?,"behind"?,"files":[...],"total","omitted"}`
(shape: [data-model.md](../data-model.md) ChangeList). Header fields and file rows come from one
daemon call. Root location: `base:{"kind":"head"}`, no ahead/behind. No commits: `base head`, files
untracked/added. Base not found: `base unknown`, list against `HEAD`.

The answer is `change_list`, not `changes`: `changes` is the feed's unsolicited batch.

## `file_diff`
Request: `{"type":"file_diff","daemon","project","location","path","from"?,"force_large"?}`.
Answer: `{"type":"file_diff","diff":{"kind":...}}`. `too_large` is returned unless `force_large:true`.
Renamed file: `from` is the old path; diff is against it. A path not in the current change set
answers `text` with no hunks (file unchanged since the list).

## Refusal reasons
Typed error codes, as the other relays (`directory.rs`): `daemon_unreachable` (daemon offline),
`not_found` (unknown daemon, project or location), `timeout` (deadline). `refused` with a `reason`
only for what the daemon decides: `not_a_repository`, `git_failed`, `invalid_path`,
`worktree_dir_gone` (catalog entry whose directory was removed). Each code and reason has a client
catalog key (en, pl); the client's offline/stale state keys on code `daemon_unreachable`, as
`features/session/errors.ts` does.

## Daemon protocol (postcard), version 92
`ClientMsg::ChangeList{req,project,worktree}`, `ClientMsg::ChangeDiff{req,project,worktree,path,from,
force_large}`; `OperationResult::ChangeList{..}`, `OperationResult::ChangeDiff{diff}`; refusal as an
`OperationError` of kind `Refused` whose `detail` is the reason code (as `TicketList`). Variants are
appended after the last existing one.
