# Client UI contract: 2310

Hosted in the app (no wire contract).

- `WorktreeRowContent` adds `onNewSession?: (row: LocationRowModel) => void`; when present renders `IconAction` `testID="location-new-session"`, label `session.new.rowAction` with `{name}` = `locationTitle`.
- `NewSessionDialogProps` adds `onNewWorktree?: (project: Project) => void`; other props unchanged; `locationId` means "fixed, open on Details".
- `SegmentedChoice<T extends string>({ value, options: {value:T,label:string}[], onChange(v:T), disabled?, label:string, testID? })`.
- `SelectField<T extends string>({ value, options: {value:T,label:string,hint?:string}[], onChange(v:T), disabled?, label:string, testID? })`: shows the selected option's `hint` beneath.
- Catalog keys (en and pl): `session.new.rowAction`, `session.new.header`, `session.new.change`, `session.new.next`, `session.new.agent` (M1); `session.new.recent`, `session.new.newWorktree` (`+ New worktree… ({project})`), `session.new.pickerRow` (`{name}, project {project}, branch {branch}, …`), `session.new.unavailable` (pinned Picker row), `session.new.noUsable` (no usable worktree) (M2); the session count reuses the existing `session.count` ICU plural, no new `sessionCount` key; the Details step keeps `session.new.locationGone`. Removed when unused: `session.new.location`, `session.new.locationOption`.
- TestIDs: kept `new-session-dialog|start|cancel|first-prompt|mode|location-search`; new `new-session-next|change|agent|mode-select|new-worktree|picker|details`, `location-new-session`.
