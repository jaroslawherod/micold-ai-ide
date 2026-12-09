# Contract: Claude provider keys

```toml
[[ai.cli]]
id = "claude_code"
provider = "vertex"                       # bedrock | vertex | foundry
provider_file = "/run/secrets/gcp-sa.json"
env = { CLOUD_ML_REGION = "global", ANTHROPIC_VERTEX_PROJECT_ID = "my-project" }
```

| Provider | Variables the daemon sets on the Claude launch | `provider_file` holds |
|---|---|---|
| bedrock | `CLAUDE_CODE_USE_BEDROCK=1`, `AWS_SHARED_CREDENTIALS_FILE=<provider_file path>` | AWS shared-credentials file |
| vertex | `CLAUDE_CODE_USE_VERTEX=1`, `GOOGLE_APPLICATION_CREDENTIALS=<path>` | service-account JSON (or ADC config) |
| foundry | `CLAUDE_CODE_USE_FOUNDRY=1`, `ANTHROPIC_FOUNDRY_API_KEY=<file content, trimmed>` | the API key |

Suggested non-secret `env`: bedrock `AWS_REGION`, `AWS_PROFILE`; vertex `CLOUD_ML_REGION`,
`ANTHROPIC_VERTEX_PROJECT_ID`; foundry `ANTHROPIC_FOUNDRY_RESOURCE`.

Reserved (refused in `env`/`session.env` when `provider` is set): `CLAUDE_CODE_USE_BEDROCK`,
`CLAUDE_CODE_USE_VERTEX`, `CLAUDE_CODE_USE_FOUNDRY`, `AWS_SHARED_CREDENTIALS_FILE`,
`GOOGLE_APPLICATION_CREDENTIALS`, `ANTHROPIC_FOUNDRY_API_KEY`, and the variables that would override the
route: `ANTHROPIC_FOUNDRY_AUTH_TOKEN`, `AWS_BEARER_TOKEN_BEDROCK`, `AWS_ACCESS_KEY_ID`,
`AWS_SECRET_ACCESS_KEY`, `AWS_SESSION_TOKEN`, `CLAUDE_CODE_USE_MANTLE`, `ANTHROPIC_API_KEY`,
`CLAUDE_CODE_OAUTH_TOKEN`.

Errors: `ai.cli[claude_code].provider_file: <path>: missing|unreadable|empty`;
`ai.cli[claude_code].provider: "<value>" is not one of bedrock, vertex, foundry`;
`ai.cli[claude_code].provider: excludes api_key_file, sign_in_file, token_file, use_machine_sign_in`.
