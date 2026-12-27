# Contract: daemon protocol 133

Control frames are JSON, one object tagged by the message name. Minimum supported version: 97, unchanged.

## P1. Removed, towards the daemon (35)

`Attach` `Detach` `SetViewedSession` `SetViewedTerminals` `SetPaneLayout` `ScrollbackRequest` `TerminalColorScheme`
`AttentionClaim` `SessionReveal` `ProjectActivate` `SshHostAliases` · `LogLocationRequest` `RecentErrorsRequest` `SetLogLevel`
`SetupOutputUnwatch` `TerminalLogClose` · `RepoClone` · `SessionSetMain` `SessionInterrupt` `SessionAttachProcess`
`SessionCloseShell` `SessionRestartShell` `SessionSwitchKind` `ProjectRename` `BranchPreflight` `RemoteList` `MergedBranchCheck`
`AttachDiscover` `AttachApply` `WorktreeInclude` `WorktreeExclude` `WorktreeRefresh` `RunGroupCreate` `RunGroupPick`
`RunGroupDismiss`

## P2. Removed, from the daemon

- Answers: `Attached` `Displaced` `ScrollbackResponse` `AttachReport` `LogLocation` `RecentErrors` `RepoCloned` `RepoCloneFailed`
- Notices: `AttentionGranted` `RevealSession` `SessionErrorNotice` `RunGroupsChanged`
- Never sent: `SessionTitleChanged` `SessionBell` `SessionExited` `PeerHidden`
- `OperationResult`: `BranchPreflight` `RemoteList` `MergedBranchCheck` `AttachApplied` `WorktreeIncluded` `WorktreeExcluded`
  `RunGroupCreated` `RunPicked`
- `RefusalReason::ProjectBusy`, and grid frames (`Frame::Grid`; header kind 1 stays reserved)

Types used only by these go with them. Whatever else the sender check names after P1 goes too.

## P3. Changed

- `SettingsSet`: without `scrollback_lines`, `default_ai_cli`, `pi_activity_component`, `tool_server_enabled`,
  `cross_session_access`, `desktop_notifications`, `notification_kinds`, `long_task_threshold_secs`, `diff_layout`,
  `plan_usage_enabled`, `plan_usage_warn_percent`.
- `DaemonSettings`: without `scrollback_lines`, `pi_activity_component`, `tool_server_enabled`, `cross_session_access`,
  `desktop_notifications`, `notification_kinds`, `long_task_threshold_secs`, `diff_layout`.
- `ProjectSnapshot`: without `pane_layout`.
- Kept for older daemons: `WindowView.focused`, `VIEW_RELAY_BUILD`, `ConfirmOperation::SendInput`.

## P4. Behaviour

- **P4.1** A daemon that receives a removed message treats it as an unknown one: that conversation ends, the link and other
  conversations go on.
- **P4.2** An orchestrator skips a message of an older daemon that it does not know.
- **P4.3** An orchestrator reads an older daemon's `DaemonSettings`, extra fields ignored, and uses its reported default agent,
  plan usage switch and warning percentage.
- **P4.4** A `SettingsSet` of this version is accepted by a daemon of 97 to 132: it carries `req` and only fields they know.

## P5. Allow list

| Message | Reason |
|---|---|
| `TurnInterrupt` `QueueEdit` `QueueRemove` `QueueTake` `QueueRelease` `PermissionInput` | the web client gets their screens in #3001 |
| `OrchList` | list request of the orchestrator's route for direct clients |
| `Goodbye` | a direct client ends its session with it |
