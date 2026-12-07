# Contract: client API changes (#2232)

Both are additive and backward compatible; `packages/protocol/src/generated/client-api.ts` is regenerated from the Rust types.

1. `ContentEntry.is_error?: boolean`: present (true) only for a tool-result entry whose result the CLI marked an error. Absent means false. Old clients ignore it; a new client with an old daemon sees it absent and keeps today's behaviour.
2. Idle exit: no schema change. A `Status` entry with `turn_end: true` and `cli_exited: true` may now appear with no turn in progress. A client that ignores it is as before (the run stays shown running, today's defect).

Mock server (`packages/protocol/src/mock/index.ts`) cases, keyed by prompt like the existing "CLI crash": "CLI idle exit" (background subagent launched, turn ends with its launch result, then the idle exit entry) and "Refused background" (background call whose only result has `is_error`).
