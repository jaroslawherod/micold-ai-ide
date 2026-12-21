# Data model: Agents M1

## Edge (CR, `micold.dev/v1`, namespaced, status subresource)

| Field | Type | Rules |
|---|---|---|
| `metadata.name` | `EdgeName` | DNS-1123 label, <= 40 chars, no `--` (relay-name join, research R4); the id the enrolled certificate carries; unique per namespace (FR-012) |
| `spec.customer` | string | 1..=80 chars, shown in UI |
| `spec.servers` | list of `ServerName` | subset of `grafana`, `kubernetes`; default both; becomes `edge/<name>/<server>` |
| `spec.certificateRef` | optional `{secretName}` | reserved, M1 refuses a value (no operator-supplied certificate, FR-012) |
| `status.phase` | `Online` \| `Offline` | written only by the controller |
| `status.lastSeen` | RFC 3339 time | updated at most every 15 s |
| `status.reason` | `NeverConnected` \| `LinkClosed` \| `CertificateExpired` \| `CertificateNotEnrolled` \| `DuplicateName` | set when `Offline` |
| `status.observedGeneration` | int | |

States: `Offline(NeverConnected)` on create -> `Online` on first valid link -> `Offline(LinkClosed | CertificateExpired)` -> `Online` on re-dial. `DuplicateName` and `CertificateNotEnrolled` are refusals recorded on the Edge that exists (a second enrollment does not change the first edge's `Online`; the refusal is logged and counted, reason is set only if the Edge has no live link).

## In memory (orchestrator, `edge_registry`)

- `EdgeLink { edge: EdgeName, conn: LinkToken, since, last_seen }`, one per Edge; a second live claim for the same name is refused.
- `PendingCall { call_id: u64, session: SessionId, edge, server }` until its response, cancel or link loss; link loss fails all pending calls of that edge with `EdgeOffline`.

## Types (core)

- `EdgeName`, `ServerName`: validated newtypes; `ExposedName::parse("edge/<n>/<s>")` and `Display` round-trip.
- `McpFrame { call_id, edge_server, kind: Request{json} | Response{json} | Error{code, message} | Cancel }`, length-limited (default 4 MiB), serde + postcard like the link's other frames.
- `SigninGuide { provider, state: NeedsSignin | SignedIn }` client message (web), per daemon.

## Credential volume

Memory `emptyDir`, 16Mi; holds the CLI credential store; not modelled in Micold state; never read by Micold.
