# Coordinators and their state area

A coordinator is an agent session that plans and supervises work across the projects you select for
it. You create one with a name and a project selection (`create_coordinator`) and change the
selection later (`set_coordinator_projects`); both are owner or operator requests on the
orchestrator's client API (`/api/ws`). No agent session can call them.

This page covers where a coordinator's session runs and what it keeps. Coordinators that get a
daemon pod of their own come in a later release; until then you choose the daemon.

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
