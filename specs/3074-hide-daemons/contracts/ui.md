# Contract: the message for "no daemon is online"

"Online" here means a daemon that a person can work with (`onlineDaemons`), in every place below: a worker's (its
`provisioned` row has the `role` `worker`) never counts, and a coordinator's counts only while the snapshot has a
project on it, its state area (`coordinator` set) left out: a person starts sessions there as that coordinator's units. `useNoDaemon()` answers `null` while such a daemon is online, before the first snapshot, while the connection is lost (its own
banner says so) and while neither the rows nor `list_provisioners` settle the state. Else the first that holds, from the
snapshot's **user's rows**: `provisioned` rows without `role` and without `lost` (contracts/client-api.md). A row is
**stopped** when its state is `stopped`, or `failed` with the cause `cancelled` or `stop_failed`:

| State | When provisioning is offered and |
|---|---|
| `failed` | a user's row that is not stopped has a `failure` (also while its next try runs), and no other user's row is `starting`, `running` or `version_mismatch` |
| `waiting` | a user's row is `starting`, `running` or `version_mismatch`; or there is no user's row at all, stopped ones counted, and no listed self-run daemon: one is made within seconds |
| `none` | otherwise, and whenever provisioning is not offered |

The Jest table has, beside one case per state: a lost row that is `running` beside a replacement that `failed` (`failed`, with
the replacement's cause); a lost row that is `failed` with `volume_replaced` beside a replacement that is stopped (`none`); a
lost row alone (`waiting`).

| State | Element | Text (en; `pl` too) |
|---|---|---|
| `waiting` | `EmptyState`, small `ActivityIndicator` (a still icon with reduced motion) | "Waiting for Micold's workspace" · "This page becomes usable by itself when it is connected." |
| `failed` | `AppBanner tone="error"` | "Micold could not start its workspace: {reason}. It is tried again by itself." |
| `none` | `EmptyState` | "No daemon is connected" · "The person who runs this install connects one." |

`{reason}` is `failure.reason`, the recorded cause; it wraps and is not cut.

| Place | Shows |
|---|---|
| Desk, above its content | the element; nothing while the daemon that holds the shown coordinator's state area is online (#3133) |
| Overview (`/sessions`) | the element, in place of "No worktrees to show." |
| Sidebar, above the tree; the tree keeps offline daemons | the title of the state as plain muted text, no banner, so an error is announced once |
| Add project | the element instead of the form; Cancel stays |
| New session | the element. With an online daemon and no project: "Add a project first." |
| Settings > Integrations | the element, no card in the card; above what an online coordinator's daemon with no project has there |
| New session button (disabled reason), Alt+N toast | the title; for `failed`: "Micold could not start its workspace" |

No state has an action or names a place in the client. All change by themselves with the snapshot.
