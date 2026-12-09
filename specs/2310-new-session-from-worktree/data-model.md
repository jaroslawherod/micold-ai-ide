# Data model: 2310

No persisted or protocol entities. Client types in `apps/client/src/features/session/worktreeChoices.ts`.

- `WorktreeChoice` = `{ location: Location; project: Project; daemonId: DaemonId; live: boolean; usable: boolean; sessions: number }`.
  `live` = daemon online and not `isStale`; `usable` = `location.status` not `missing` or `prunable` (`locked` is usable).
- `PickerRow` (union): `{ kind: "choice"; choice: WorktreeChoice; selectable: boolean; pinned: false }` | `{ kind: "pinned"; locationId; project?; location? }` (unavailable, selected, not selectable).
- `PickerModel` = `{ recent?: PickerRow; groups: { project: Project; daemonName: string; rows: PickerRow[] }[]; selected?: LocationId; empty: "none" | "no-match" | undefined }`.
- `Step` = `{ step: "picker" } | { step: "details" }` held with `picked: LocationId | undefined`; the dialog's `Step` never holds a worktree that is not in `picked`.
- State carried over from today's dialog and unchanged: `providers`, `pickedKind`, `defaultKind`, `kindKnown`, `mode`, `prompt`/`edited`.

Rules: preselection = selected (`preferredLocationId`) -> open session's -> first live usable; unusable
ones are skipped for preselection, stay listed (Recent if they were the selected one).
