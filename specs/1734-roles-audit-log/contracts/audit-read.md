# Contract: audit read on `/api/ws`

Owner only (class `SettingsWrite`). Others get `error {code: "forbidden"}` and no entry content, and the refusal writes one audit entry.

```json
{"id":7,"type":"list_audit_log","limit":50,"before":1200,"actor":"u_42"}
{"id":7,"type":"audit_page","entries":[{"seq":1199,"at":1765180000,"actor":"u_42","action":"send_prompt","target":"s1","detail":"allowed"}],"next":1199}
```

- `limit`, `before`, `actor` are optional. `limit` defaults to 50 and is capped at 200.
- Newest first; `before` returns only entries with a smaller `seq`; `next` is the smallest `seq` returned when more may follow, else `null`.
- Empty log: `{"entries":[],"next":null}`.
- No audit store on the listener: `refused {reason: "unsupported"}`.
- Generated: `RequestBody::ListAuditLog`, `ServerBody::AuditPage` and `AuditRow` reach the JSON Schema and `packages/protocol` through the schema task (never by hand).

# Contract: refusals

- `Write` refused for role: `refused {reason: "not_permitted"}`; for visibility: as today.
- `SettingsWrite` refused for role: `error {code: "forbidden"}`.
- Audit store failure on an allowed `Gate` kind: `error {code: "internal"}`; the action does not run.
