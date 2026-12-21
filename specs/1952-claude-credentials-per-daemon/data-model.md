# Data model

## Claude provider entry (config, `[[ai.cli]]` with `id = "claude_code"`)

| Field | Type | Rule |
|---|---|---|
| `provider` | enum `bedrock`, `vertex`, `foundry` (new `ClaudeProvider`) | optional; unknown or empty refused naming the allowed values |
| `provider_file` | `SecretPath` | required with `provider`, refused without it; must exist, be readable and non-empty at load and at session start |

Refusals (all name the key, and the path where one applies, never content):
- `provider` on a CLI other than `claude_code`.
- `provider` with any of `api_key_file`, `sign_in_file`, `token_file`, `use_machine_sign_in = true`.
- `provider` without `provider_file` and the reverse.
- `env` setting any variable in `contracts/claude-provider.md` "Reserved".

Resolved view: `CliCredential::Provider { provider, file: SecretStatus }` (path and state, like the other credential rows).

## Claude state report (per daemon, in memory)

| Field | Type | Rule |
|---|---|---|
| `state` | `signed_in` / `signed_out` / `unknown` | |
| `method` | `own_sign_in` / `api_key` / `bedrock` / `vertex` / `foundry` / absent | absent when `signed_out` or unknown and not derivable |
| `reason` | string, fixed set | only when `unknown` |
| `checked_at` | unix seconds | time of the check |

No other field exists; the parser drops everything else (FR-006). Transitions: replaced wholesale
by each check; a daemon with no report yet is `unknown`, reason `not checked`.
