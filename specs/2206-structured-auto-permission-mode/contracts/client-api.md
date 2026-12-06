# Contract: client API `/api/ws` (#2206)

```json
{"id":1,"type":"create_session","daemon":"d1","project":"p1","location":"l1",
 "kind":{"provider":"claude_code"},"structured":true}
{"id":2,"type":"create_session","daemon":"d1","project":"p1","location":"l1",
 "kind":{"provider":"claude_code"},"structured":true,"permission_mode":"plan"}
{"id":3,"type":"set_permission_mode","daemon":"d1","session":"s9","mode":"auto"}
```

- 1: no mode, structured Claude: created in Auto **from M2** (in M1 Default, as today), and only on a
  daemon announcing `permission-auto/1`; on one without it, Default. `kind: terminal` or `structured`
  absent with no mode: Default, as today.
- 2: explicit mode kept; `permission_mode` on a terminal or non-structured create:
  `refused` with the sentence of `ModeRefusal::NotStructured`.
- 3: answered `ok`, or `refused` with the daemon's/CLI's reason; an explicit `auto` (create or
  switch) to a daemon without `permission-auto/1`: `refused` with reason `daemon_needs_upgrade`.
- Session rows: `"permission_mode":"auto"` for a structured session, `"auto_unavailable":true` only
  after a fallback. Types in `packages/protocol/src/generated/client-api.ts` are regenerated, never
  edited.
