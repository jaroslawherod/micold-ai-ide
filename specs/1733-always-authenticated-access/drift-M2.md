# Plan drift, M2

| Path | Reason |
|---|---|
| `crates/micold-core/src/daemon_config/mod.rs` | The `[auth]` table gains `providers`, `callback_url`, `bootstrap_code_file`, `trusted_proxies`, `flow_ttl` (D-Config; read by T025-T027). `callback_url` is new: the provider must be told the orchestrator's public `/auth/callback`, which the plan's key list left out. |
| `crates/micold-daemon/src/orchestrator/config.rs` | `ProviderSettings` with the real providers' URLs as defaults (FR-024 overrides), the new keys checked by key name. |
| `crates/micold-daemon/src/orchestrator/http_min.rs` | Shared `percent_encode`, `form`, `query_param` for `idp.rs` and the callback. |
| `crates/micold-daemon/src/orchestrator/mod.rs` | Builds the provider clients, arms the bootstrap code at start-up (T027), passes the audit store to the test hook. |
| `crates/micold-daemon/src/orchestrator/auth_cli.rs` | T027 `bootstrap-code`; T049 `POST /invites` on the hook; M2 adds read-only hook routes (`/users`, `/identities/..`, `/audit/..`) so the kind suite checks "no row" in the store (SC-003). |
| `crates/micold-e2e/src/signin.rs`, `crates/micold-e2e/src/cluster.rs` | The browser-playing client shared by the kind suite and the in-process suite; `http_get_with` for redirects. |
| `crates/micold-e2e/src/fake_github.rs` | Its request parser is reused by the fake IdP (`pub(crate)`), not copied. |
| `crates/micold-daemon/tests/orchestrator/ws_signin.rs`, `main.rs` | T019's cases also run in process against the fake IdP, so `cargo test` (and CI without kind) covers sign-in end to end. |
| `crates/micold-daemon/tests/orchestrator/store_suite.rs` | T023's claim methods on every backend. |
| `deploy/helm/micold/ci/signin.yaml` (not `ci/auth.yaml`, which plan-drift reports MISSING) | T048b says "wired in `ci/auth.yaml`"; `auth.yaml` stays the loopback, provider-less values of the shared and fresh releases, so the provider release layers its own file on top of it. |
| `Dockerfile.orchestrator` | T021's "Dockerfile target": the `fake-idp` stage lives in the one Dockerfile that already holds the `fake-github` target. |
| `crates/micold-core/src/orchestrator/mod.rs`, `crates/micold-e2e/src/lib.rs`, `crates/micold-e2e/Cargo.toml` | Declare the new modules (`flow`, `fake_idp`, `signin`), export `ClaimError`, and add the `micold-fake-idp` binary target. |
| `crates/micold-daemon/tests/orchestrator/main.rs`, `crates/micold-e2e/tests/auth/main.rs` | Wire the new test modules (`ws_signin`, `signin`). |
| `crates/micold-core/src/daemon_config/files.rs`, `crates/micold-core/src/daemon_config/tests.rs` | Review A: the new secret files (`client_secret_file`, `bootstrap_code_file`) join the V14 mode check and the secret watch list, with a test. |
| `deploy/helm/micold/templates/_helpers.tpl`, `templates/deployment.yaml`, `templates/orchestrator-config.yaml`, `values.yaml`, `values.schema.json` | The chart had no way to give the orchestrator an `[auth]` table, a Secret of client secrets, or a non-loopback API bind: `orchestrator.auth.{config,secret,bootstrapCodeFile}` and `orchestrator.api.bindAll`. |
| `scripts/e2e-signin-release.sh`, `scripts/e2e-kind.sh` | Install and reinstall the T048b release (with the fake IdP pod and a random Secret per run); build and load the fake IdP image. |
| `crates/micold-e2e/tests/auth/support.rs`, `main.rs` | Hook helpers (`invite`, `users`, `identity`, `audit_count`) and the module. |

## Decisions made in the unit

- Rate limiting counts `/auth/start`, `/auth/callback`, `/auth/token` per route and client address
  (one sign-in is one attempt on each window) and the account (`provider:subject`) at the callback.
  `/auth/refresh`, `/auth/logout`, `/auth/local` and `/auth/providers` are not counted: their
  credentials are 256-bit random values and the M1 suites redeem many local links a minute.
- The presented credential (`invite` of `/auth/start`) is tried as the bootstrap code first (only
  while no owner exists), then as an invite token: one field, as the plan's `decide` order reads.
- The bootstrap code is armed at start-up only when a provider is configured: a loopback install
  without one gets its owner from the local access link (D-Local link), and nobody could use a code.
- A refusal of the claim methods is the typed `ClaimError::AlreadyRedeemed`; the store's other
  errors are `ClaimError::Store`.
- `callback` answers a provider error redirect with `error=cancelled`, a provider or store failure
  with `error=failed`, a `decide` refusal with `error=refused`, and an account over its limit with 429.

## Verify steps not observed in cloud

- `scripts/e2e-kind.sh` suite `auth` (`signin.rs`): no kind, kubectl or helm in the cloud session
  (helm's download host is refused by the proxy), so neither the chart change nor the kind cases were
  rendered or run here. CI's `kube-chart` and kind jobs do.
