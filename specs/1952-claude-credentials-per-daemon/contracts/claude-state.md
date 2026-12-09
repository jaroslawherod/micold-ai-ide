# Contract: Claude state report

Wire (generated, `packages/protocol`): `DaemonDetail.claude_state?: ClaudeStateReport`.

```json
{ "state": "signed_in|signed_out|unknown", "method": "own_sign_in|api_key|bedrock|vertex|foundry|null",
  "reason": "not installed|timed out|unrecognised output|not checked|provider route not verifiable|null",
  "checked_at": 1796700000 }
```

Client operation `refresh_claude_state { daemon_id }` (operator and owner roles): runs the check
now (joining one in flight; the orchestrator forwards it as `ClientMsg::ClaudeStateRefresh`, the daemon answers with `DaemonMsg::ClaudeState`) and returns the new report. Same answer through the orchestrator and
direct. Absent field (older daemon) renders as unknown, never signed in.

The daemon's check: `claude auth status`, 10 s timeout, output parsed for the signed-in flag and
method only. The exact output shape is confirmed by the first task's probe and recorded here.

## Probe result (T001, `claude auth status`, recorded 2026-12-09)

Output is one JSON object on stdout; exit code 0 when signed in, 1 when signed out. Fields read:
`loggedIn` (bool), `authMethod` (`claude.ai` | `none` | `third_party`), `apiProvider`
(`firstParty` | `bedrock` | `vertex` | `foundry`). The object also carries identity fields (email,
organisation, subscription); the daemon must not read, keep or relay them.

| Case | `loggedIn` | `authMethod` | `apiProvider` | exit |
|---|---|---|---|---|
| Signed in with an own sign-in | true | `claude.ai` | `firstParty` | 0 |
| Signed out (empty config dir) | false | `none` | `firstParty` | 1 |
| `CLAUDE_CODE_USE_BEDROCK=1` | true | `third_party` | `bedrock` | 0 |
| `CLAUDE_CODE_USE_VERTEX=1` | true | `third_party` | `vertex` | 0 |
| `CLAUDE_CODE_USE_FOUNDRY=1` + key | true | `third_party` | `foundry` | 0 |
| Binary missing | n/a | n/a | n/a | shell 127 (spawn error) |

Method mapping: `third_party` + `apiProvider` gives the `bedrock|vertex|foundry` method. A provider
route reports `loggedIn: true` from the environment alone, without validating the credential, so
the report cannot prove a provider credential works: for those routes the state is `signed_in` with
the provider as method only as far as selection goes (research D4 risk confirmed). An API-key route
was not probed.
