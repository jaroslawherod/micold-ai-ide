# Contract: client API

`WaitCause`, variant `phase`, gets an optional `position` (integer, 1 first). It is present only for `phase: "implement"`.

```json
{ "cause": "phase", "phase": "implement", "position": 2 }
```

- Older client: ignores the field and shows today's text.
- Older orchestrator: sends no field; the client shows today's text.
- The generated types and the schema come from `mise run api-types`; the board vectors and the mock are changed by hand.
