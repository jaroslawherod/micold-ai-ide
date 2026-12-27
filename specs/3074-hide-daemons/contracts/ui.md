# Contract: the message for "no daemon is online"

`useNoDaemon()` answers `null` while a daemon is online, before the first snapshot, while the connection is lost (its own
banner says so) and while neither the rows nor `list_provisioners` settle the state. Else, from the snapshot's
`provisioned` rows without `role`:

| State | When |
|---|---|
| `failed` | provisioning is offered and a row has a `failure`, and no other row is starting or running without one |
| `preparing` | provisioning is offered, and there is a row, or no listed daemon is self-run (one without a row): the first one is made within seconds |
| `none` | otherwise: provisioning is not offered, or the only daemon is a self-run one that is away |

| State | Element | Text (en; `pl` too) |
|---|---|---|
| `preparing` | `EmptyState`, small `ActivityIndicator` (a still icon with reduced motion) | "Micold is getting ready" · "This page becomes usable by itself." |
| `failed` | `AppBanner tone="error"` | "Micold could not start its workspace: {reason}. It is tried again by itself." |
| `none` | `EmptyState` | "No daemon is connected" · "The person who runs this install connects one." |

`{reason}` is `failure.reason`, the recorded cause; it wraps and is not cut.

| Place | Shows |
|---|---|
| Desk, above its content | the element |
| Overview (`/sessions`) | the element, in place of "No worktrees to show." |
| Sidebar, above the tree; the tree keeps offline daemons | the element; on a wide window next to the Overview without `role=alert`, so it is read once |
| Add project | the element instead of the form; Cancel stays |
| New session | the element. With an online daemon and no project: "Add a project first." |
| Settings > Integrations | the element, no card in the card |
| New session button (disabled reason), Alt+N toast | the title of the state; for `failed`: "Micold could not start its workspace" |

No state has an action or names a place in the client. All change by themselves with the snapshot.
