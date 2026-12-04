# Contract: client API (FR-019..FR-022), Owner only, else `forbidden`

| Method | Request | Reply |
|---|---|---|
| `createEnrollmentToken` | `{ ttl_seconds?: 300..86400 (default 3600), label?, bound_daemon_id? }` | `{ token_id, token, expires_at, url, enroll_url, ca_sha256, command, config_line }` — the only reply with `token` |
| `listEnrollmentTokens` | `{}` | `[{ token_id, state, created_by, created_at, expires_at, label?, used_by_daemon? }]` |
| `revokeEnrollmentToken` | `{ token_id }` | `{}`; refused `not_pending` |
| `revokeDaemon` | `{ daemon_id, reason }` | `{}` |
| `listDaemonDetails` (extended) | | each detail gains `cert: { state: valid|expired|revoked, expires_at? }` |

`command` is `micold-daemon enroll --enroll-url <enroll_url> --ca-sha256 <h> --token-file <path>`;
`config_line` is the TOML for the same keys (`enroll_url`, not `url`). `url` is used only for #2142's `/pair` link. `url` is the base `--public-url` (#2126 D15 `<public-url>`); `enroll_url` is the full
`https://<enroll host>/v1/enroll`. #2142 renders `{url, ca_sha256, token}`
into its pairing link from this same reply. Types live in `packages/protocol/src/api.ts`.
