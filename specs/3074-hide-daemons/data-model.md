# Data model: 3074

## Stored

`provisioned_daemons` gets one column (`0042_user_daemon.sql`, both dialects):

| Column | Type | Meaning |
|---|---|---|
| `held_until` | `BIGINT NOT NULL DEFAULT 0` | Unix seconds until which the orchestrator does not start the daemon by itself |

The migration sets it to `updated_at + 3600` for rows in the state `stopped`, so a stop shortly before the upgrade
holds its hour too.

| Written by | Value |
|---|---|
| a person's add, edit, confirmed stop | now + 3600 |
| a person's start; a row the orchestrator makes | 0 |

A row made by the orchestrator: `made_for` owner (no `role`), `created_by` `orchestrator`, name `daemon-<4 hex>`. A
person's edit sets `created_by` to that person.

New failure cause: `identity_missing` (`FailureCause::IdentityMissing`), beside the stored `volume_replaced`. `Restart`
writes `version_mismatch` or `away`.

`daemons.last_seen`: also set by a dial refused for its version, and at the first start after the upgrade where it is 0.

Nothing is stored about tries: after a restart the first try is made at once.

## Observation (`upkeep::Seen`)

| Field | From |
|---|---|
| `now` | the orchestrator's clock |
| `offered` | the kind's availability, and that the install's settings were given |
| `listed` | registry records without edges: id, last seen, linked, self-run or `prov-`, revoked, kind supported |
| `rows` | rows made for the owner: id, state, `held_until`, created, certificate's end, enrolled, revoked, target |
| `in_use` | daemons in use by coordinators and workers; asked only when a record is stale; not known = forget none |

## Terms the step computes

| Term | Rule |
|---|---|
| stale | not linked, `now >= last_seen + 30 days`, and the loop has run for an hour. A time in the future is not stale. For a row recorded `running` or `version_mismatch`: also when it is not listed (it was forgotten) |
| barred | research R6 |
| exists | a row that is not barred; or a self-run record that is not barred and not stale |
| online | linked; or `running`, or self-run, and less than 5 minutes since `max(last seen, start of the loop)` |
| starting | the row's state is `starting` or `stopping` |
| held | `now < held_until` |
| away | `running`, not linked, and stale; or its pod is gone (target `Absent`) after the 5 minutes |

## Rules, in this order

1. **Version** (FR-013): each row in `version_mismatch` → `Restart(version_mismatch)`; each row `failed` at the step
   `version_check`, or with the cause `version_mismatch`, → `Start`. Not when held, barred or in its pause. Another online daemon does not matter.
2. **Start** (FR-009, FR-012): when no user's daemon is online or starting: of the rows that are `stopped`, `failed` or
   away, not held and not barred, take the one last seen most recently (a forgotten one has no such time: the end of
   its certificate decides among those), then the one created last. In its pause: nothing. Else `Start`, or
   `Restart(away)` when it is away.
3. **Make** (FR-007): when offered and no user's daemon exists → `Make`.
4. **Forget** (FR-016 to FR-019): each listed daemon that is stale, not in use → `Forget`.

Rules 1 and 2 need `offered`. At most one effect of 2 and 3 per look.

## Pauses

Per daemon: 15 s after the first failed try, doubled, at most 15 minutes. A try that ended without a link, or was
refused, is a failed one. The count goes when the daemon links, when it is held and when its row goes.

## States of a row (existing table; new are the arrows by the orchestrator)

```text
stopped --(rule 2)--> starting --> running
failed  --(rules 1, 2)--> starting --> failed (volume kept if enrolled) --> pause --> starting ...
running --(away)--> failed{away} --> starting
version_mismatch --(rule 1)--> failed{version_mismatch} --> starting
starting --(person's stop)--> failed{cancelled}, held for an hour --> starting
failed --(person's stop, new)--> stopping --> stopped, held for an hour --> starting
failed{identity_missing | volume_replaced} : barred, rule 3 makes another
```
