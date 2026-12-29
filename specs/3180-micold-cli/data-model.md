# Data model

Nothing is stored. The feature reads and adds this in memory or on the session's launch:

| Name | Where | Life |
|---|---|---|
| Binding file | `<data>/mcp/<session>.json`, unchanged | written at each bound start, deleted when the session is removed or starts unbound |
| `MICOLD_TOOLS_BINDING` | environment of a bound session's process: the path of that file | the process |
| `Rules` of a coordinator's session | `HookReceiver::coordinator_rules`, unchanged | as today |
| Whether `micold` was put in place | one flag in `DaemonState`, set by each `with_gh_shim_path` | the daemon |
| `<data>/bin/micold`, `<data>/agent-instructions/.github/instructions/micold.instructions.md` | files, the same for all sessions | rewritten when their content changes |

Types in `micold-core` `platform/mcp/command.rs`:

- `Request`: `Usage`, `List`, `Describe(name)`, `Call { name, input }`; `input` is `None`, `Text(json)` or `Stdin`.
- `Outcome`: `Success(Value)`, `Failure(Value)` (the `{"error": …}` object), `Pending(Value)`; it decides stream and exit status.
