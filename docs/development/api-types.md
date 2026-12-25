# The client API types and drift check

The orchestrator's browser API (`/api/ws`, issue #1732) is defined once, by the Rust wire types in
`crates/micold-core/src/platform/client_api/messages.rs`. Three checked-in files are generated from them:

| File | Made by |
|---|---|
| `packages/protocol/schema/client-api.schema.json` | the `micold-api-schema` binary (draft-07 JSON Schema, via `schemars`) |
| `packages/protocol/src/generated/client-api.ts` | `json-schema-to-typescript` over that schema |
| `packages/protocol/tests/vectors/sidebar-order.json` | `crates/micold-core/tests/client_api_vectors.rs` (FR-012 order vectors) |

## Regenerate

After changing a wire type, run (needs `pnpm install` once):

```sh
scripts/dev/api-types.sh        # or: mise run api-types
```

and commit the three files. Never edit them by hand. `packages/protocol/src/wire.ts` maps the
generated (snake_case) types onto the client's own types.

## The drift check

`scripts/dev/api-types.sh --check` regenerates into a temporary directory and fails when the schema or
the TypeScript differs from the checked-in copy, naming the file and the command above. It runs:

- in the local gate (`scripts/dev/gate.sh`), when `pnpm install` has been run;
- in CI's web client job as `--check --ts-only` (TypeScript against the checked-in schema, no cargo),
  with its self-test `scripts/tests/api-types.test.sh`;
- on the Rust side as tests in every `cargo test` run: `client_api_schema` fails when the schema is
  stale, `client_api_vectors` when the vectors are.

The vectors are replayed by `packages/protocol/tests/order-vectors.test.ts`
(`pnpm --filter @micold/protocol test`): the client's reducer must reach the orchestrator's order.

## The board's contract scenarios

The schema keeps names and shapes equal in the orchestrator and in the client's fake backend
(`packages/protocol/src/mock`). `packages/protocol/tests/vectors/board-scenarios.json` keeps their
behaviour equal (#2814 FR-062): which refusal a request gets, and which rows change. It is written by
hand and read by three tests:

| Reader | What it checks |
|---|---|
| `crates/micold-core/tests/client_api_vectors.rs` | every frame parses as its Rust type and prints back the same JSON |
| `crates/micold-orchestrator/tests/orchestrator/ws_board_contract.rs` | the orchestrator with its store answers every request as written and pushes exactly the listed changes |
| `packages/protocol/tests/mockBoardContract.test.ts` | the fake backend gives the app what the real client decodes from the written answer, and its changes lead to the same rows in the same order |

The file is a list of `{ name, seed, steps }`. `seed.tasks` holds the rows a backend starts with. A
step is one of:

- `{ role, send, answer, changes }`: the caller's role, the request, its answer or refusal, and the
  changes of the feed. The connection's `id` and `seq` are left out; the readers add them.
- `{ push }`: changes the runtime makes without a request. Only the fake backend takes them.

A string `"$name"` stands for a value a backend makes up: its first use binds it and later uses must
match. `"$project"` and `"$coordinator"` are bound by the reader. `"$message"` is the text of an error
for people and matches any text.

When a request of the board changes, change the scenario first. A new kind of request also needs its
line in `call()` of `mockBoardContract.test.ts`.
