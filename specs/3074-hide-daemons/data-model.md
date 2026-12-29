# Data model: 3074

## Stored

No column and no migration. What is written differently:

| Where | What |
|---|---|
| `provisioned_daemons`, a row the orchestrator makes | made for the owner (no `role`), `created_by` `orchestrator`, name `daemon-<4 hex of its id>`, the install's settings |
| `provisioned_daemons.desired` | stays `running` after a failed start by the orchestrator, unless a person cancelled it, so that a daemon whose certificate expired is let back in (`runtime.rs::returning`) |
| `provisioned_daemons.failure` | kept while the orchestrator's next try runs |
| `daemons.last_seen` | also set by a dial refused for its version, and at the first start after the upgrade where it is 0 |

`failed` with the cause `volume_replaced`, which the listener's endpoint writes, stays when a start that was under way ends.

The cause `stop_failed` is new: `run_op` records it for a stop that failed, whoever asked for it; the reason stays that of the
step. A start that ends in a failure after a person cancelled it records `cancelled`, whatever it failed of.

## In memory

`ProvisioningService` holds the ids of the lost user's daemons. The loop sets them in each look that read everything, before
it carries out an effect; `rows()` puts them on the snapshot's rows as `lost`. A restart fills them again in its first look.

## Observation (`upkeep::Seen`)

| Field | From |
|---|---|
| `now` | the orchestrator's clock |
| `offered` | the kind is available and the install's settings were given |
| `listed` | registry records without edges: id, last seen, linked, self-run or `prov-`, revoked, kind supported |
| `rows` | rows made for the owner: id, state, cause, `attempt`, `created_by`, created, updated, revoked, emptied |
| `owned` | the current daemons of the coordinators in `coordinator_runtime.live()`, and rows made for a worker of one of them; read only when a record is stale; not known = forget none |

`emptied` is `Supervisor::target` = `Emptied`, asked only for a row that is `running`, `version_mismatch` or `failed` and not linked. An emptied row is made `failed` with `volume_replaced` and its pod is stopped; the volume stays (#3156).
`attempt` of a row the orchestrator made never goes back to 0, also when the listener was down and the start used none up.

## Terms the step computes

| Term | Rule |
|---|---|
| lost (the spec's *barred*) | a row that is revoked, `failed` with `volume_replaced`, or emptied |
| stale | not linked, `now >= last_seen + 30 days`, and the loop has run for an hour. A time in the future is not stale |
| exists | a row that is not lost, in any state; or a self-run record that is not stale, not revoked and of a supported kind |
| to be started | not lost, and `failed` with a cause other than `cancelled` and `stop_failed` (a person stopped it); or made by the orchestrator, `stopped` and never tried (`attempt` 0: a restart came between the two) |
| up | linked, any user's daemon; or a row that is not lost and `running`, `version_mismatch`, `starting` or `stopping` |

## Rules, in this order

1. **Make** (FR-007): offered and none exists. The effect inserts the row and starts it (`start_by_itself`) in the same look,
   so a daemon just made is never left `stopped` for a later look and the client never counts it as stopped.
2. **Start** (FR-012): offered, none is up, and one is to be started. The one last seen most recently, then the one
   created last. In its pause, or in the loop's first minute when it was tried before: nothing.
3. **Forget** (FR-016 to FR-019): each listed daemon that is stale and not owned.

At most one effect of rules 1 and 2 per look. A linked daemon is never acted on.

## Pauses

Per daemon, from the row's `updated_at`: 15 s after the first failed try, doubled, at most 15 minutes. Kept in memory: after a
restart the first try comes after the first minute. The count goes when the daemon runs and when its row goes.

## States of a user's row (existing table; new are the marked arrows)

```text
(none)  --rule 1, same look--> stopped, attempt 0 --> starting --> running
stopped, attempt 0 (a restart came between the two) --rule 2--> starting
starting --> failed --rule 2, after the pause--> starting ...
failed  --the daemon links (new)--> running                 not when the cause is `cancelled`; also for a link that
                                                            came while the failed start was being closed. Not when
                                                            its instance or pod is gone or going down: that is the
                                                            last dial of a start that was undone
running --person's stop that fails--> failed{stop_failed}   stays until a person starts it or it links
starting --person's stop--> failed{cancelled}               stays until a person starts it. `desired` = `stopped` is
                                                            stored before the answer: a restart before the start ended
                                                            makes it `failed{cancelled}`, then `stopped`
failed{volume_replaced}, emptied, revoked: lost             rule 1 makes another
```
