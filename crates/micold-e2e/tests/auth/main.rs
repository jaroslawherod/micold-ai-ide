//! The `auth` suite (#1733 M1, FR-001..003, 007, 008, 014..016, SC-001, SC-005, SC-006): every
//! socket needs an access token, the one-time local access link signs the owner in, the refresh
//! cookie rotates, and a role change or a removal reaches an open socket.
//!
//! It fails before M1, because `/api/ws` then serves every socket as the owner: the first test
//! sends no token and must be refused.
//!
//! Releases: the shared one (`deploy/environments/e2e/micold.yaml` + `deploy/environments/e2e/auth.yaml`: the client API on the pod's loopback,
//! the `AUTH_TEST_CONTROL` hook on 127.0.0.1:9199, an image built with the `auth-test-control`
//! feature), and a loopback fresh-install release in its own namespace, reinstalled empty per case
//! by `scripts/e2e/e2e-fresh-release.sh` (T048a), and (M2, T048b) a provider sign-in release in its own
//! namespace (`scripts/e2e/e2e-signin-release.sh`: every pod address, GitHub and Google against the
//! fake identity provider). M4 (`ops.rs`) reuses that release and adds the bind-rule release
//! (`scripts/e2e/e2e-bindrule-release.sh`: every pod address, no provider: never Ready). Skips unless run by scripts/e2e/e2e-kind.sh.

mod fresh;
mod support;

mod ops;
mod refresh;
mod signin;
mod sockets;
