# Plan drift, M1

| Path | Reason |
|---|---|
| `Cargo.lock` | New dependencies of the token and cookie code (T002-T005) change the lockfile. |
| `Dockerfile.orchestrator` | The image copies the new `migrations/*/0010_local_links.sql` and needs the loopback fresh-install release (T048a). |
| `crates/micold-daemon/migrations/postgres/0010_local_links.sql`, `crates/micold-daemon/migrations/sqlite/0010_local_links.sql` | The `local_links` table of T006 (single-use link store); the plan names the store, not the file. |
| `crates/micold-daemon/tests/fixtures/orchestrator/postgres/v0010.sql`, `crates/micold-daemon/tests/fixtures/orchestrator/sqlite/v0010.sql` | Schema fixtures the store suite checks migrations against; required by every new migration. |
| `crates/micold-core/src/daemon_config/mod.rs` | New orchestrator config keys (signing key path, provider presence) read by T007. |
| `crates/micold-core/src/orchestrator/mod.rs` | Declares the new core modules `token`, `ratelimit`, `redact`. |
| `crates/micold-daemon/src/orchestrator/mod.rs` | Declares the `authn` module and wires the `Authenticator` into the orchestrator start-up. |
| `crates/micold-daemon/src/state.rs` | Carries the shared `Authenticator` and store handle that the API listener needs. |
| `crates/micold-daemon/tests/client_enroll_api.rs`, `crates/micold-daemon/tests/mcp_create_session.rs`, `crates/micold-daemon/tests/orchestrator/github_tokens_authz.rs`, `crates/micold-daemon/tests/orchestrator/ws_idle.rs`, `crates/micold-daemon/tests/orchestrator/ws_listener.rs`, `crates/micold-daemon/tests/orchestrator/ws_upstreams.rs` | Existing suites moved to the test `Authenticator` helper (T013 "existing tests get a test authenticator helper") because `ApiOptions.role` is gone. |
| `crates/micold-daemon/tests/orchestrator/main.rs`, `crates/micold-daemon/tests/orchestrator/ws_auth.rs`, `crates/micold-daemon/tests/orchestrator/ws_support.rs` | `ws_auth.rs` is the in-process socket suite of T010 (its path in the task is `authn.rs` tests; the listener cases need a real socket and live in the integration suite); `main.rs` wires it, `ws_support.rs` holds the shared authenticator helper. |
| `crates/micold-daemon/tests/orchestrator/store_scan.rs`, `crates/micold-daemon/tests/orchestrator/store_suite.rs` | Store tests for the local-link table (T009 local link once/expiry/owner creation), run against both backends. |
| `crates/micold-e2e/src/cluster.rs` | Cluster helper gains `auth local-link` minting through `kubectl exec` and port-forward redemption (T008, T048a). |
| `crates/micold-e2e/tests/auth/{fresh,refresh,sockets,support}.rs` | T008 names `auth/main.rs` only; the suite is split per concern (sockets, refresh, fresh-install release) with shared `support.rs`. |
| `crates/micold-e2e/tests/tokens/support.rs` | The existing `tokens` suite connects sockets, so it signs in through the new helper. |
| `deploy/helm/micold/ci/tokens.yaml` | The `tokens` release now binds loopback for the API so the local link works (T007). |
| `scripts/e2e-fresh-release.sh` | Installs and reinstalls the empty loopback release of T048a, called from `scripts/e2e-kind.sh`. |
| `apps/client/e2e/stack/*.spec.ts`, `apps/client/e2e/stack/fixtures.ts`, `apps/client/e2e/stack/stackProcess.ts`, `apps/client/tests/api/select.test.ts` | The stack Playwright suites and the API selection test open real orchestrator sockets, which now need a token; they redeem a local link first (T012). |
| `packages/protocol/src/real/RealOrchestratorApi.ts`, `packages/protocol/src/real/index.ts`, `packages/protocol/src/real/localAuth.ts`, `packages/protocol/tests/real/socketAuth.test.ts` | T012 and T011 name the client behaviour; these are the files that hold it (`localAuth.ts` is the `createLocalAuth` of T011). |
| `apps/client/src/auth/guard.ts`, `apps/client/tests/auth/guard.test.ts` | The route guard lets the `?link=` redeem page through before sign-in (T017). Recorded at close. |
| `scripts/local-stack-doctor.sh`, `local-stack-kind.sh`, `local-stack-link.sh`, `local-stack-probe.sh`, `local-stack-session-probe.sh`, `local-stack-signin.mjs`, `scripts/tests/local-stack-kind.test.sh`, `local-stack-probe.test.sh`, `local-stack-session-probe.test.sh` | The local-stack helper scripts mint a fresh single-use link per probe and per session so the existing stack keeps running with every socket needing a token (T017). Recorded at close. |
| `docs/SUMMARY.md` | Table-of-contents entry for the new `docs/development/auth.md`. Recorded at close. |

## MISSING entries

- `authz.rs` (T013): untouched on purpose. The role comes from the socket's `Principal`, set by
  `authn.rs` and `ws.rs`; `authz.rs` only checks a role it is handed, so it needed no change.
- `contracts/auth-http.md`, `contracts/ws-auth.md`: spec inputs read by the tasks, not edited.

## Verify steps not observed in cloud

`scripts/e2e-kind.sh` suite `auth` (T008, T048a) needs a kind cluster, and `mise run client-e2e` needs
Playwright browsers; neither runs in this cloud session. CI's kind and Playwright jobs run them.
`session_extras::tests::a_signed_commit_succeeds_with_the_delivered_key` fails here because
`ssh-keygen` is not installed; the branch does not touch `session_extras`, so it fails the same on
`origin/main` in this environment.

Full paths for the grouped rows (close check):

- `apps/client/e2e/stack/changes.spec.ts`
- `apps/client/e2e/stack/enrollment.spec.ts`
- `apps/client/e2e/stack/idle.spec.ts`
- `apps/client/e2e/stack/projects.spec.ts`
- `apps/client/e2e/stack/setup.spec.ts`
- `apps/client/e2e/stack/stack.spec.ts`
- `apps/client/e2e/stack/structured-default.spec.ts`
- `apps/client/e2e/stack/structured.spec.ts`
- `apps/client/e2e/stack/terminal.spec.ts`
- `crates/micold-e2e/tests/auth/fresh.rs`
- `crates/micold-e2e/tests/auth/refresh.rs`
- `crates/micold-e2e/tests/auth/sockets.rs`
- `crates/micold-e2e/tests/auth/support.rs`

## Refresh cookie `Secure` on loopback http (WebKit)

Contract change, recorded after the real-stack e2e went red in WebKit only (`terminal.spec.ts` SC-004 and Edge Concurrency, which open a second page and sign in through `POST /auth/refresh`). WebKit stores and sends no `Secure` cookie from `http://127.0.0.1`; Chromium exempts loopback. So a Safari user of the loopback stack lost sign-in on every reload and new tab. Fix (`auth_http.rs` `secure_cookie`, `http_min::set_cookie`): `Secure` is omitted only when the listener is loopback-bound and the request is plain http; everything else keeps it. `contracts/auth-http.md` updated; unit tests cover both variants. The e2e fixture is unchanged: the second page proves the refresh path.
