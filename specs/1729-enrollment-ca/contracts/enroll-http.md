# Contract: enrollment endpoint (FR-010, D2)

`POST https://<enroll-listen>/v1/enroll`, server TLS with a certificate issued by the orchestrator
CA; no client certificate. Body ≤ 16 KiB.

Request: `{ "token": "mce_…", "csr_pem": "-----BEGIN CERTIFICATE REQUEST-----…" }`

200: `{ "daemon_id": "…", "certificate_pem": "…", "ca_pem": "…", "ca_sha256": "…",
"not_before": 0, "not_after": 0 }`

4xx: `{ "error": "<EnrollRefusal>" }` — 400 for CSR errors, 403 for token states, 409 for
`id_mismatch`. One refusal per request, never echoing the token. Rate limit: 10 failed requests
per source IP per minute → 429.

Daemon side: `micold-daemon enroll --token-file P --ca-file P | --ca-sha256 H --enroll-url URL` (the create reply's `enroll_url`)
writes the `[orchestrator]` keys #1730 reads: `key_file` (0600, generated locally, FR-003), `cert_file`, and `ca_file` (when given only
the fingerprint, after checking the reply's `ca_pem` hashes to it).
