# Implementation Plan: Refusal-code table (M23 of #2286)

**Spec**: [spec.md](spec.md)

## Design

- Core `mcp/errors.rs`: `Refusal`, `REFUSALS`, `refusal(code)`, `ErrorCategory::refusal`; `OpError.code: Option<&'static str>`, `with_code`, `OpError::refusal`; `refused_by_role` sets the code; `tool_failure` adds `code` and `next`.
- Additive on the wire: no field removed, the message is unchanged, no protocol bump. Daemon code unchanged: every failure goes through `tool_failure`.
- Not touched: pod creation (#2460).

## Tests

Core `mcp::errors` unit tests; `tests/mcp_policy.rs` role rows in the table; daemon `mcp_role_rules`, `mcp_depth_limit`; e2e `tokens::mcp_depth`.
