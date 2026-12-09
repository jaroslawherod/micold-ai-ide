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
