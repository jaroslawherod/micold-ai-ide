# Contract: client API changes (#2630)

## `restart_session` (new request)

```json
{"id": 7, "type": "restart_session", "daemon": "d1", "session": "<session id>"}
```

- Answered `{"type": "ok"}` once the daemon has read the restart (Ping/Pong).
- Refused `not_permitted` for an unknown daemon (the access check runs first, as for `end_session`,
  ledger D8) and `not_found` for an unknown session; `upstream_unsupported` as a create is, for a
  daemon without `mcp-relay/1` and a project with upstreams mapped.
- Role: the same as `end_session` (a member who may change sessions); classified with it in
  `client_api/classify.rs`.
- Effect: the location's task gets its order again with the upstreams mapped now (`Hold::Change`
  when booked, else `Hold::Begin`); a live session is stopped; the session is started with
  `SessionRestart` (fresh binding, environment include re-sourced, conversation resumed).

## Session row: `binding_notice` (new field)

```json
"bindingNotice": {"kind": "relay_unavailable", "upstreams": ["github", "jira"]}
```

Absent or `null`: the last start was fully bound, or the session has not started. Kinds and fields:
[data-model.md](../data-model.md). Never a token or a credential value (FR-011).
The daemon wire form differs (externally tagged, postcard) but the client JSON is as shown: data-model.md D11.

## `map_project_upstreams` (changed effect)

Unchanged request and reply. When the set of mapped names changes, every booked location task of
the project is re-ordered (as `update_project` does for a token, #2614): a new upstream is held for
the next start or restart with refresh, an unmapped one is refused on its next call.

## Daemon wire

`SessionSummary.binding_notice` (`#[serde(default)]`); `PROTOCOL_VERSION` 114 → 115 (main took 114 for #1952) with a note in
`protocol/version.rs`. No new `ClientMsg`: the orchestrator uses `SessionStop` and
`SessionRestart`.
