# Data model: #1740

No Rust types and no database table change. The entities of the spec map to chart objects and
files; this lists their fields and relations so the schema and templates agree.

## Release images

| Field | Value |
|---|---|
| Reference | `ghcr.io/<owner>/micold-orchestrator:<version>`, `.../micold-web:<version>`: multi-arch index of `<version>-amd64`, `<version>-arm64` |
| Signature | keyless cosign over the index digest; identity = `release.yml` of this repository |
| Version | `.release-please-manifest.json` `.`; equals `Chart.yaml` `appVersion` |
| Invariant | the release is published only after both indexes exist and are signed |

## Exposure

| Object | Selects | Backed by | Created when |
|---|---|---|---|
| API Service | orchestrator pod, port `orchestrator.api.port` | FR-016 gate | API on, `bindAll`, auth config |
| Link Service | orchestrator pod, port 8443 | `[link_listener]` | `link.enabled` |
| Enroll Service | orchestrator pod, port 8444 | `--enroll-listen` | `orchestrator.enroll.enabled` |
| HTTPRoute / Ingress | API Service (`/api/`, `/auth/`), web Service (`/`) | host | `gateway.enabled` / `ingress.enabled`, FR-016 gate |
| TLSRoute | link Service | passthrough | `link.tlsRoute.enabled` |
| Certificate (gateway) | Secret `<fullname>-tls` | issuerRef | `certManager.gateway.enabled` |
| Issuer (link CA) | Secret `certManager.link.caSecret` | CA kind | `certManager.link.enabled` |
| Certificate (link) | Secret `<fullname>-link-tls` -> `/etc/micold/link-tls` | chart CA `Issuer` over `certManager.link.caSecret` (orchestrator CA) | `certManager.link.enabled` |

State machine of the FR-016 gate: `api.enabled` AND `api.bindAll` AND `auth.config != ""` -> API
Service and API route paths render; any route enabled while the gate is false -> `helm template`
fails ("`gateway.enabled` needs `orchestrator.api.enabled`, `orchestrator.api.bindAll` and
`orchestrator.auth.config`"), and the schema's `if/then` rejects it earlier for values files.

## Secret files

| Secret (referenced by name) | Keys | Consumer |
|---|---|---|
| `orchestrator.auth.secret` | `github-secret`, `google-secret`, optional `bootstrap-code` | `[auth]` `client_secret_file`, `bootstrap_code_file` |
| `orchestrator.signingKey.secret` | `signing-key.pem` | `[auth]` `signing_key_file` |
| `orchestrator.ca.secret` | `ca.key`, `ca.crt` | `ca-seed` init container -> `<data_dir>/ca/` |
| `link.tls.secret` / cert-manager | `tls.crt`, `tls.key` | `[link_listener]` `cert_file`, `key_file` |
| `database.existingSecret` / CNPG `<cluster>-app` | `url` / `uri` | `[database]` `url_file` |
| enrollment token Secret (daemon example) | `token` | `micold-daemon enroll --token-file` |

Never in values: every key above is a Secret reference or a name, never a value. The schema rejects a
plain string where a `*.secret` reference exists (US3-4): `link.tls`, `signingKey`, `ca` accept only
`secret: <name>`; no `password`/`key` string field exists for them (`postgres.password` is the one
legacy exception, CI and demo only, FR-009).

## Network policy

| Policy | Selects | Egress | Ingress |
|---|---|---|---|
| orchestrator | `component=orchestrator` | DNS 53; database 5432 (chart Postgres, CNPG pods, or `networkPolicy.database`); TCP 443 to `0.0.0.0/0` except `clusterCIDRs` | API port from `gateway` namespace; 8443, 8444 from anywhere; 9090 from `monitoring` namespace |
| web | `component=web` | none | 8080 from `gateway` namespace |

## Lifecycle

The orchestrator pod: one replica, `Recreate`; delete -> SIGTERM -> drain within
`terminationGracePeriodSeconds` (needs #1742) -> new pod -> readiness -> peers reconnect. The CA seed
runs on every pod start before the orchestrator.
