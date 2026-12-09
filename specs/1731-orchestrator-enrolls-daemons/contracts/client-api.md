# Contract: client API additions (#1731)

Owner only (`authz::may_manage_enrollment`). Types are generated into `apps/client` from `client_api::messages`.

## `provision_daemon`
Request: `{ daemon_id, placement: {kind: "host"|"ssh"|"container"|"pod", ssh_target?, runtime?, container?, context?, namespace?}, ttl_seconds? }`.
Reply `daemon_provisioned`: `{ daemon_id, token_id, expires_at, delivered: [paths] }`. Never the token.
Refusals (stable reasons): `enroll_not_configured`, `daemon_enrolled`, `invalid_placement`, `delivery_failed` (with `step`, `reason`, no secret); a role below Owner gets the existing authz refusal.
Effects: revokes an unused bound token, mints one, delivers, writes the audit entry `{actor, daemon_id, kind, outcome}`.

## `list_daemons` (changed)
`DaemonDetail.enrollment`: `{state: "pending"|"enrolled"|"expired"|"revoked"|"refused"|"delivery_failed", expires_at?, reason?, step?}`; pushed on the existing feed on every change. Existing fields unchanged.

## Daemon-side contract
`[orchestrator].enrollment_token_file` read once at start when no identity exists; removed after a successful enroll; see research R4.
