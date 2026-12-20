# Plan drift, M5 (area restore)

- **Restore in parts** (ledger followup, review A M4 F1): `CoordinatorAreaRestore` carries
  `size` and `offset` (default 0) beside `bundle`, and goes in parts of at most 256 KiB
  (`orchestrator_link::area_backup::PART`) on one conversation, each a request of its own; a part
  that leaves bytes missing is answered `OperationOk { Ack }`. The daemon joins them per connection
  with M4's `area_backups::Joining` (cap 4 MiB). contracts/link-protocol.md *Milestone 5* still
  shows one frame: to amend.
- **Error kind**: the contract's `OperationError {kind: Invalid}` is `ErrorKind::InvalidInput`
  (there is no `Invalid`); the message is `bundle_invalid` as written.
- **No answer** (plan Design 8): the briefing goes with the session start, so the start's
  `area_created` cannot pick it. Instead the start after an unanswered restore is sent with
  `require_existing_area: true` and the restored sentence; the daemon checks the area only once no
  creation or restore runs (`StateArea::exists_once_shaped`, under `SHAPING`), so a restore still
  running is waited for. `area_missing` means it was not restored: a second start with
  `require_existing_area: false` and the gone sentence. Same outcome as the plan's rule, decided
  before the prompt is sent.
- **Restore mechanics**: `git init` + `git bundle verify` + `git fetch <bundle>
  refs/heads/*:refs/heads/*` instead of `git clone` + branch creation + `remote remove`: no
  `origin` is ever made. An area whose worktree is lost but whose `state` branch is there counts as
  existing (its worktree is added again, as `ensure` does).
- **Where the types live**: `AreaRestore` is in `coordinator_hooks.rs` and `LinkDirectory` gained
  `restore_coordinator_area` (default: refused), so `coordinator_runtime.rs` stays unchanged.
- **LOST text**: the after-loss briefing no longer says the area is gone; the area sentence
  (`AreaFate`) is always appended by the start, so the M3 tests now expect it appended.
- **Test placement**: the in-process recovery tests (T045) are in
  `tests/orchestrator/coordinator_pods.rs` (its loss harness), not `coordinator_area_backup.rs`.
  Covered there: loss with a backup marked over-cap (US6.2, US6.3), an unverifiable backup
  (restore_failed), no backup (US6.4). Covered by unit tests in `coordinator_hooks.rs`: the no-answer
  rule, `restored: false` with the backup's head or another, a daemon without the capability
  (`daemon_too_old` → unusable), the first-start sentence. Covered in unit 2: a user start of a `failed` coordinator with a backup
  (`a_failed_coordinator_started_again_gets_its_backup_restored`) and a backup stored before an
  orchestrator restart restored after it
  (`a_backup_stored_before_an_orchestrator_restart_is_restored_after_it`).
- **Contract amended**: contracts/link-protocol.md *Milestone 5* now gives the parts, the
  `InvalidInput` kind, `git init` + `fetch`, and the no-answer rule (unit 2).
- **Kind C7**: the briefing check is the restored sentence's text (`restored from its last
  backup`); `state` at or after C4's backup head is checked with `git merge-base --is-ancestor`.
