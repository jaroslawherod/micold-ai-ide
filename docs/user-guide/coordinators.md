# Coordinators and their state area

A coordinator is an agent session that plans and supervises work across the projects you select for
it. You create one with a name and a project selection (`create_coordinator`) and change the
selection later (`set_coordinator_projects`); both are owner or operator requests on the
orchestrator's client API (`/api/ws`). No agent session can call them.

This page covers where a coordinator's session runs and what it keeps. Where the orchestrator
provisions daemons through the `crd` backend ([Daemon templates](daemon-templates.md)), a created
coordinator gets a daemon pod of its own (below); otherwise you choose the daemon.

## A daemon of its own

On a release whose provisioner uses the `crd` backend, `create_coordinator` also starts a daemon for
the coordinator, in the background: one `DaemonInstance` of role `coordinator`, made from the
template `provisioner.crd.template` with that template's `coordinator` CPU and memory. The
orchestrator adds the coordinator's selected projects on that daemon by their repository URL, with
its own credentials, then starts the coordinator's session in its state area there. The daemon
shows in the provisioned daemons list as the coordinator's ([Provisioned
daemons](provisioned-daemons.md#a-coordinators-daemon)); sessions you start on it are that
coordinator's units.

`get_coordinator_runtime` gives the placement `dedicated` and the state:

| state | meaning |
|---|---|
| `starting` | its daemon is being made, is enrolling, or its session is starting |
| `running` | its daemon is linked and its session runs |
| `failed` | three attempts failed; `cause` says why, `cause_detail` gives the last error |

The coordinator is `running` only once its daemon has linked and the session has started. A start
that fails (the daemon does not enrol within the bound, its pod cannot be scheduled, the quota
refuses it, the daemon refuses the session) deletes that daemon and counts one attempt; after the
third the coordinator is `failed` and no further daemon is made. `attempts` counts them.

| cause | why |
|---|---|
| `coordinator.pod.not_enrolled` | the daemon was not online within the enrol bound (`provisioner.crd.enrolSeconds`, 120 s) |
| `coordinator.pod.quota_exceeded` | the namespace quota refused the pod |
| `coordinator.pod.unschedulable` | no node can take the pod |
| `coordinator.pod.no_template` | the template is missing or cannot make pods; no daemon is made, the attempt counts |
| `coordinator.pod.retention_keep` | the template keeps volume claims (`storage.retention: keep`); no attempt is made |
| `coordinator.pod.failed` | any other failure, named in `cause_detail` |

A start while the daemon listener is not running waits for it and uses up no attempt.

`start_coordinator {coordinator}` (owner or operator) starts a new series of three attempts for a
`failed` coordinator, for instance after the template is fixed. It is refused `no_dedicated_pod` for
a coordinator without a daemon of its own, `not_failed` while it is starting or running,
`pods_unavailable` when the orchestrator cannot make daemons now (no coordinator template, or no
cluster connection when it started; the coordinator stays `failed`), and `removed` for a removed one. `start_coordinator_session` is refused `dedicated_pod` for a coordinator
with a daemon of its own.

## Starting a coordinator's session

`start_coordinator_session {coordinator, daemon}` starts the coordinator's session on a daemon you
can reach. The answer, and `get_coordinator_runtime {coordinator}` afterwards, give the
coordinator's runtime: its state (`not_started`, `running`, `removed`), its session and the
briefing it started with. Neither names the daemon.

The session is briefed from the orchestrator's records: the coordinator's name and its selected
projects. A coordinator with no selected project is allowed; its briefing says it has no projects.
Emptying the selection of a running coordinator does not stop it.

The start is refused when:

| case | answer |
|---|---|
| the coordinator is the built-in `implicit` one | `implicit_coordinator` |
| the coordinator was removed, or is being removed | `removed` |
| the coordinator runs on another daemon | `running_elsewhere` |
| the daemon is offline | `daemon_offline` |
| the daemon is too old to hold a state area | `daemon_too_old` |
| the coordinator has a daemon of its own | `dedicated_pod` |
| a session already runs in the coordinator's state area there | `occupied` |
| you are a viewer | `forbidden` |

## The state area

The session runs in the coordinator's **state area**: a folder on that daemon that belongs to the
coordinator, not to any project. The daemon creates it on the first start, as a worktree of a small
git repository under its data directory (`coordinator-areas/<coordinator id>/`), with:

| file | what it holds |
|---|---|
| `memory.md` | what the coordinator learned |
| `decisions.md` | the decisions it made |
| `notes/` | anything else |
| `coordinator.toml` | the coordinator's id and name |
| `ledger.md` | its units, written by the orchestrator; the session must not edit it |

Every change the session makes there is committed for it, about two seconds after the last write.
The area is not a project: it is not listed among your projects and you cannot add, rename or
remove it as one, nor create, delete, rename, include or exclude its worktrees. Only the
orchestrator asks a daemon to create, write or remove an area.

### What survives

| event | the state area |
|---|---|
| the daemon restarts (same data directory) | kept, with its history |
| the session's context is reset (`/clear`) or resumed | kept; the session stays bound to it |
| the daemon's data directory is lost (a pod's volume deleted) | gone; the coordinator starts over |

The orchestrator's records (the coordinator, its selection, its units) are never kept on the daemon,
so losing a daemon loses only the area's notes.

## Removing a coordinator

`remove_coordinator {coordinator}` stops its session and removes its state area from every daemon
that holds one. An offline daemon removes it when it next links. The coordinator then reads as
`removed`, and every later request on it is refused.
