# Drift in M5a (work orders)

What M5a built differs from plan.md and contracts/work-order.md here; later milestones read this.

- **Reply.** No `DaemonMsg::WorkOrderAck`: the daemon runs `ClientMsg::WorkOrder { req, project,
  order }` as the `ClientMsg::WorktreeCreate` of `WorkOrder::worktree_create` and answers it as
  that (`OperationResult::WorktreeCreated` with the session, or `OperationError`). One code path,
  so an order is checked, progressed and refused exactly as a worktree create. M5b can add the ack
  when the token holding needs one.
- **Project.** The message carries the project's path on that daemon (from its catalog) beside the
  order's `project_identity`; the daemon resolves nothing by identity yet.
- **Kinds.** `WorkOrderKind` is `worktree` or `session` (worktree plus its session). The `clone`
  kind (add by URL, `project_clone.rs`/`repo_clone.rs`) is not built in M5a; add-by-URL stays the
  old request. It comes with the token hand-over (M5b), the only reason a clone needs an order.
  `base_branch` is not a field: the order carries `mode` (`CreateMode`), as `WorktreeCreate` does.
- **Token.** The order has no token field at all (the contract's `token: Option<HandedToken>` is
  M5b). `build_work_order` returns the chosen `TokenId` beside the order (`BuiltOrder.token`) and
  refuses `Ambiguous` with `github_token_ambiguous`; `None` builds an order with no token.
- **Session start.** The web client's `create_worktree` has no session field, so T041 drives
  worktree orders for two projects over a real link; an order that starts a session is covered at
  the daemon's wire by T037. Session create in an existing location stays `SessionCreate`.
- **Capabilities.** Daemon announces `work-order/1` and a per-process `boot_id`; the verdict
  carries `migration/1` (nothing uses it before M6). `SCHEMA_HASH` covers `messages.rs` only, so a
  later change to `WorkOrder`'s fields in `work_order.rs` must bump `PROTOCOL_VERSION` by hand.
- **Client notice.** The "per-project tokens need a newer daemon" notice (FR-025) is not in M5a's
  tasks; it belongs with the hand-over (M5b/M6).
- **Order checks (review fixes).** The daemon refuses an order whose `dir_name` is not
  `dir_name_from_branch(branch)` (no traversal) or whose `kind` disagrees with its `session`
  (`WorkOrder::worktree_create` returns the refusal).
- **Issue carried, not acted on.** The orchestrator fills no `issue` yet (`create_worktree` has
  none to give) and the daemon ignores it; the worktree is named from the branch alone. Acting on
  the issue (worktree from an issue) is T058/T074.
- **Project identity not checked — must be done before T042.** The daemon trusts the message's
  `project` path and does not compare `order.project_identity` with the identity it derives for
  that path (`project_mismatch`). T042's per-project token holding depends on that check.
- **Old daemons.** A daemon without `work-order/1` gets the old `WorktreeCreate` and no order is
  built for it, so its create skips the `github_token_ambiguous` refusal (it hands over no token
  either) until M5b.
