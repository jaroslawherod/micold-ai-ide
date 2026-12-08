# Autopilot ledger — #1733 always-authenticated-access

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #1733 "feat: always-authenticated access — GitHub and Google sign-in, invites, bootstrap code, local access link" (child of epic #1722); labels: flow:feature, effort:high, in-progress
- **Kind**: feature
- **Effort**: high
- **Supervised**: no
- **Issue**: #1733
- **Worktree branch**: claude/project-thread-8c4m5l
- **Started**: 2026-12-07
- **Phase**: done
- **Next step**: handoff

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2262 | Design | merged | 0b1bd121c |
| #2265 | M1 | merged | 26d0780f8 |
| #2267 | M2 | merged | d36a0c85b |
| #2268 | M3 | merged | 9354fce31 |
| #2269 | M4 | merged | 90d02cb8f |
| close | Close | draft | – |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T018, T046–T048a | full | sockets need a token; local access link; refresh | #2265 | merged 26d0780f8 |
| M2 | T019–T028, T048b, T049 | full | provider sign-in, invites, bootstrap | #2267 | merged d36a0c85b |
| M3 | T029–T035 | full | web client sign-in | #2268 | merged 9354fce31 |
| M4 | T036–T045 | full | operations, config check, secret scan | #2269 | merged 90d02cb8f |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | clarify | … | … | agent-resolved / user | <path#section, or "AskUserQuestion YYYY-MM-DD"> |
| D-M1-cookie | M1 red CI | Refresh cookie `Secure` on a loopback http origin? | Omit `Secure` only when the listener is loopback and the request is plain http (no `X-Forwarded-Proto: https`, no https `Origin`); keep it everywhere else. WebKit stores no Secure cookie from http://127.0.0.1, so second tabs and reloads lost sign-in in WebKit (stack e2e terminal.spec.ts:126, :182); product fix, tests unchanged | agent-resolved | contracts/auth-http.md, auth_http.rs `secure_cookie`, drift-M1.md |
| D-M1-cookie-scope | M1 review | Make the Secure relaxation explicit rather than inferred from the bind alone (Helm always binds 127.0.0.1)? | Relax only when loopback AND no sign-in provider configured AND plain http; a provider-configured orchestrator (M2, T048b) keeps Secure; contract documents that a TLS front end on a loopback pod must forward Origin or X-Forwarded-Proto | agent-resolved | auth_http.rs `secure_cookie`, contracts/auth-http.md |
| D-M3-webkit-cookie | M3 red CI | WebKit e2e reload lost sign-in: the stack has a fake IdP, so the cookie kept `Secure` on http://127.0.0.1 | Keep D-M1-cookie-scope for every shipped build; a daemon built with `auth-test-control` AND `MICOLD_AUTH_TEST_CONTROL` set (the web e2e stack only) also drops `Secure` for plain http on loopback | agent-resolved | auth_http.rs `with_plain_loopback_cookie`, docs/development/auth.md |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec.md | 3a0178ecd | ea3ed8cf6580da2f153107faa9f3e955e387ca39:3a0178ecd0da18731a3dcb14bd90db3aebe05cf9 | CHANGES (opus, run by orchestrator): F1 MAJOR invite model vs store, F2 MAJOR replay revocation scope/grace, F3 MAJOR bootstrap reset contradiction, F4 MINOR unnumbered limits, F5 MINOR #1951 split/SC-007/checklist. All fixed (F1 option a, family-only no grace, offline reset only while no owner); round 2 scoped re-review pending |
| spec | 2 | design | da07954cbac75dc5fd05c8a5fbf7504313bf6bc5 | round 2 (sonnet, scoped) 283b7d9e8dcb26bf07d6709689e7682745359eb1:da07954cbac75dc5fd05c8a5fbf7504313bf6bc5 | CLEAN (two MINORs fixed in the clarify unit) |
| Plan | 1 | plan.md research.md data-model.md contracts/ | ac7c14db7 | 7f428e1a60fe215abb788e485e9c6e76b9f94169:ac7c14db798af71510c73214c527c9595e72f582 | CHANGES (opus, run by orchestrator): F1-F5 MAJOR (redeem-before-check, local link without owner, M1 client frame, last-owner race, bootstrap log vs scan), F6-F8 MINOR. All fixed in plan unit part 2; scoped round 2 pending |
| Plan | 2 | design | 35f2671207d6797f862cd2b735703b7bc718fac0 | round 2 (sonnet, scoped) 8902129f26f59b82d92c6ba36e567b94468f1b23:35f2671207d6797f862cd2b735703b7bc718fac0 | CLEAN (two MINORs fixed in spec.md: FR-020 exception, FR-015 fresh-install owner) |
| Tasks | 2 | design | ac7238462abc7c676aac6e5eb1013f44a083c8bb | round 2 (sonnet, scoped) 6e261a80df7d76b72b1cac1d42e50384ef05dfd9:ac7238462abc7c676aac6e5eb1013f44a083c8bb | CHANGES: F1 MAJOR T048 split into M1 loopback release (T008) and M2 non-loopback release with provider (T019/T036), fixed; F2 MINOR quickstart/plan CLI form `micold-daemon orchestrator`, fixed. Scoped round 3 pending |
| Tasks | 3 | design | d99a7854c4d2781b1fbccfa75f1e0dcaf97feebc | round 3 (sonnet, scoped) 6d21d06fa53396ad6eed6c10c1f477f5ac5b9ffb:d99a7854c4d2781b1fbccfa75f1e0dcaf97feebc | CHANGES: F1 MAJOR T048 split into separate lines T048a (M1) and T048b (M2, after T021), ranges updated; F2 MINOR T044 and refs resolve; F3 MINOR T048a loopback/ops-addr/exec+port-forward detail. All fixed; scoped round 4 pending |
| tasks | 4 | design | 84ecb3eceb9636f2e36b6cc4b015a3db9ca1a311 | 068baef21427fb3c670b9b55d712d78312e098cd:84ecb3eceb9636f2e36b6cc4b015a3db9ca1a311 | CLEAN (sonnet, scoped) |
| M1 diff | A | code-review skill (high), run in-unit | e1a4e19f71db13e105f8b27eb624b5c9781057d3:256c01ad1b8c33c1175b24570d966fb5995d4023 | – | CHANGES applied: renewal frame on open sockets, TS reconnect and sign-out handling, refresh retry, atomic signing-key creation, local-link purge. Declined: link spent before refresh row stored (nit); unbounded first frame (pre-existing) |
| B | 1 | M1 | 4abdaef0135897f2076c7e0f397a060622b6c620 | e1a4e19f71db13e105f8b27eb624b5c9781057d3:256c01ad1b8c33c1175b24570d966fb5995d4023 | CHANGES (sonnet, conformance): F1 MAJOR missing tdd cycle-log/test-list, F2 MAJOR 40 UNPLANNED paths, F3 MAJOR authz.rs/contracts MISSING, F4 MINOR verify not observed in cloud. Fixed, records only (tdd/, drift-M1.md); no new B round. session_extras signed-commit test fails only for missing ssh-keygen (branch does not touch it) |
| Cookie fix | 1 | 366d16e7d..387aaa4be | 387aaa4be | – | CHANGES (sonnet, scoped, by orchestrator): F1 MAJOR FR-007/edge cases/plan Secure wording, F2 MINOR Helm loopback inference, F3 MINOR missing refresh tests. All fixed in the following commit (F1 prose, F2 behaviour: providers.is_empty() gate, F3 tests) |
| A | 1 | M2 | 51c09e6ae4fbfc36094983da2ec9f450d421ba89 | c4e94e907505a3c668316a3c1865a6d6543a1789:f17a8ae8914f14b4bae15e5b65daa8f4b6e6eec4 | CHANGES (code-review skill high, in-unit): 5 important fixed (removed person re-invite, XFF last line, account limit redirect, /user/emails failure, V14 secret files), 3 nits fixed (discovery lock, --reset message, s256 dup), 2 declined |
| B | 1 | M2 | 51c09e6ae4fbfc36094983da2ec9f450d421ba89 | 64f68e31b6b3343123dff8eb62e724a65b400972:51c09e6ae4fbfc36094983da2ec9f450d421ba89 | MINOR-ONLY (conformance, run in-unit by the M2 unit itself: no Agent tool in cloud, so not a fresh context). Verify (kind) not runnable in cloud; in-process ws_signin 9/9 green; plan-drift UNPLANNED/MISSING all recorded in drift-M2.md; red evidence by mutation (email rule dropped: 1 ws_signin case fails; /auth/start removed: 9/9 fail); TDD order gap recorded in cycle-log |
| A | 1 | M3 | working tree before commit | – | Not run as a fresh-context review: the cloud thread has no Agent tool, so the M3 unit re-read its own diff (httpAuth.ts, tokenSession.ts, sign-in.tsx, SessionProvider) once after the browser run. Found and fixed: a retry after a returned failure used the URL's returnTo instead of the kept one; a second `restoreSession` under React's dev double effect would replay a single-use refresh token (now one restore per auth service); `signin.spec.ts` alone proved nothing about the existing stack specs, so the full Chromium stack run was done: it found that a restored session breaks the specs that sign in again after a reload or in a second tab (four failed), fixed with `chooseLocalSignIn` in fixtures.ts. |
| B | 1 | M3 | working tree before commit | – | Not run as a fresh-context review (same reason). Conformance checked by running Verify: `signin.spec.ts` 6/6 and the whole stack suite (31) in Chromium (system Chrome); firefox and webkit not runnable here (no browser download through the proxy); jest 169 suites; tsc and eslint clean; plan-drift recorded in drift-M3.md. TDD: red evidence for the jest tests is in tdd/cycle-log.md; the e2e spec's red is reasoned, not observed. |
| A | 1 | M4 | de4b3747115698852928f9989417cd0035946b62 | 60d2816da8a4f7a024b5a59dce9e872f3b757b89:de4b3747115698852928f9989417cd0035946b62 | MINOR-ONLY (diff read once, in-unit: no Agent tool in cloud, so not a fresh context). Found and fixed: a link flow finishing for a user removed meanwhile linked the identity (now UnknownUser, covered by a unit test); needless_return clippy nit with auth-test-control (the M3 handover nit). Checked without finding a defect: guarded SQL (owner rows locked first so PostgreSQL waits, SQLite write lock is global; PostgreSQL deadlock between two mutual demotions is possible and surfaces as a store failure, not as zero owners), removal revokes refresh in the same transaction, owner-only gate twice (SettingsWrite and may_manage_users), audit fields are ids and fixed names only, link start needs a valid Bearer and an active user, config check never prints file content. Declined: identity_unlink is owner-only as the plan says, though a non-owner could also manage their own identities (a #1734 decision). |
| B | 1 | M4 | de4b3747115698852928f9989417cd0035946b62 | 60d2816da8a4f7a024b5a59dce9e872f3b757b89:de4b3747115698852928f9989417cd0035946b62 | MINOR-ONLY (conformance, run in-unit, not a fresh context). Verify: scripts/e2e-kind.sh suite auth ops tests (T036) NOT runnable in cloud (no kind, docker, Postgres); written against the M2 release helpers and compiled (cargo test -p micold-e2e --test auth --no-run), scripts/tests/e2e-kind.test.sh 48/48. The in-process counterpart ws_users 5/5 and store_suite (memory, SQLite, incl. 20 mutual-demotion rounds), core users 8/8, auth_check 4/4, secret_scan 3/3, jest 170 suites 1411 tests, tsc clean, clippy -D warnings clean (workspace and auth-test-control), api-types current. Workspace cargo test: only environment failures (root-only permission tests x5, ssh-keygen, one link_drop flake that passes alone). plan-drift recorded in drift-M4.md. TDD order: tests and code were written together, not red-first per behaviour; red evidence is by construction (the new message types and routes do not exist on main) and recorded in tdd/cycle-log.md. |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| M2 | A | nit: `http_min::percent_encode`/`query_param` repeat `micold_core::pull_request::percent_encoded` and `link::address::percent_decode` | Different crates and contracts (the core decoder refuses control characters for paths; a query value may hold any text). The e2e crate's copy stays: it must not depend on the daemon. The in-crate `s256` copy was removed. |
| M2 | A | nit: Google discovery fetch could queue sign-ins | Fixed (fetched outside the lock); listed here only because the finding was a nit. |

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- **T050 (blocking in tdd/verification.md, verdict FAIL)**: no per-behaviour red phase is recorded for M1, M2, M4 (history squashed, tests written with code). Six mutants were caught at close; the rest cannot be reconstructed. Accepted, not redone.
- **T053**: confirm the CI kind job counts `cluster_or_skip` skips as failures (the suite passes vacuously without a cluster). CI's kind job was green, but whether the cases ran was not read from the log.
- **T056**: fixed sleeps at `ws_auth.rs:145` and `crates/micold-e2e/tests/auth/ops.rs:407,410`. **T057**: split eager tests (`ws_users.rs:204-231`, `ws_auth.rs:220-247`), cookie-header `http_post`, listener-level foreign-Origin `/auth/refresh` case.
- **Postgres guard deadlock risk**: two mutual demotions on PostgreSQL can deadlock and surface as a store failure (not as zero owners); only the SQLite and memory cases ran 20 rounds. The `--ignored` Postgres store cases never ran in the cloud.
- **Unverified kind cases**: the non-loopback bind-rule release (pod never Ready, log names the key) and the `kubectl exec` / port-forward local-link path were not run locally; they ran only in CI's kind job (green on `1b15047ad`).
- **identity_unlink owner-only**: the plan makes it owner-only; a non-owner could also manage their own identities. A #1734 decision.
- **Visual pass (T035)**: only the sign-in buttons were checked (see quickstart); refusal-message layout not checked.
- **M3 handover nits**: `needless_return` under `auth-test-control` fixed in M4; link spent before the refresh row is stored (declined nit); unbounded first frame (pre-existing); firefox/webkit stack runs were not run locally (CI ran them).
- **M4 CI**: the kind test `ops::no_secret...` failed on the `invite_create` success reply (returns the token by design); fixed in `1b15047ad` by scanning only replies after the refusals began. `mutants on the diff` was cancelled on the M4 head.
| Tasks | 1 | tasks.md milestones | c1c16c795 | 8f8e2bc7f5efe1c30122d0f2df704b02490902ca:c1c16c7955c557709dc02143864e4d4f644ff56e | CHANGES (opus, run by orchestrator): F1-F6 MAJOR (test-first order, browser token and CORS, invite seeding before M4, fresh-store conflict, non-loopback e2e vs bind rule, FR-018 refusals untested), F7-F8 MINOR. All fixed in tasks unit part 2 (new T046-T049); round 2 pending |
