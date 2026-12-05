# Contract: a new worktree's first prompt over `/api/ws` (#2061 M6c3)

Additions to `specs/1732-client-ws-api/contracts/ws-protocol.md`. JSON, snake_case, `type`-tagged.
Each example round-trips in `client_api::messages` tests.

## Render request

```json
{"id":1,"type":"render_prompt_template","daemon":"d1","project":"p1","location":"p1#fix-42_crash","issue_title":"Crash"}
{"id":2,"type":"render_prompt_template","daemon":"d1","project":"p1","location":"p1#spike"}
```

A read request the orchestrator answers itself from one daemon `Welcome`: the daemon's
`default_prompt_template`, rendered with `PromptTemplate::render` (`render_text`) against the facts
of the worktree `location` names (`WorktreeFacts::for_worktree` over its directory name and branch:
`{issue}`, `{type}`, `{name}`, `{branch}`) and `issue_title` when given. `{issue_body}` is empty. The
project root (`p1#`) has no worktree facts. Unknown daemon, project or location: code `not_found`;
offline daemon: `daemon_unreachable`.

```json
{"id":1,"type":"rendered_prompt","text":"Fix #42 Crash"}
{"id":2,"type":"rendered_prompt"}
```

`text` is absent when the daemon has no template, the stored one does not parse, or it renders
blank after trimming (1161 FR-006, FR-013).

## First prompt on `create_session`

```json
{"id":3,"type":"create_session","daemon":"d1","project":"p1","location":"p1#spike","kind":{"provider":"claude_code"},"prompt":"Fix #42"}
```

`prompt` is optional. The orchestrator passes a non-blank one for an agent kind as the daemon's
`SessionCreate.first_prompt` (daemon wire, `PROTOCOL_VERSION` 101 → 102) and drops it for
`"terminal"`. A daemon older than 102 would drop it silently, so the orchestrator refuses (`refused`, reason `daemon_outdated`) a create with a prompt for it. The answer (`session_created`) does not wait for it: the daemon types it once the CLI
is ready, as it types a new worktree's session definition (`ops::type_first_prompt`), or sends it as
a structured session's first user message. A prompt that cannot be typed (trust question, not ready
within the bound) is logged by its reason; the session stays.
