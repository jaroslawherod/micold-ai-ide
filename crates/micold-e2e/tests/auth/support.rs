//! What the `auth` suite shares: the client API and the test-control hook through port-forwards,
//! and tokens that cannot be valid.

use std::net::SocketAddr;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use micold_e2e::cluster::{http_post, Cluster, PortForward, SignedIn};
use ring::rand::SystemRandom;
use ring::signature::Ed25519KeyPair;
use serde_json::{json, Value};

/// The orchestrator's client API, on the pod's loopback (`orchestrator.api.port`).
pub const API_TARGET: &str = "deployment/micold-orchestrator";
pub const API_PORT: u16 = 8730;
/// The hook's port on the pod's loopback (`ci/auth.yaml`, `MICOLD_AUTH_TEST_CONTROL`).
pub const CONTROL_PORT: u16 = 9199;
/// An origin `ci/auth.yaml` allows.
pub const ORIGIN: &str = "http://127.0.0.1:8081";

/// The client API of `cluster`'s release through a port-forward.
pub struct Api {
    pub cluster: Cluster,
    _forward: PortForward,
    pub addr: SocketAddr,
}

impl Api {
    pub fn open(cluster: &Cluster) -> Self {
        let forward = cluster
            .port_forward(API_TARGET, API_PORT)
            .expect("kubectl port-forward to the client API");
        Self {
            cluster: cluster.clone(),
            addr: forward.addr,
            _forward: forward,
        }
    }

    /// Signs the owner in with a fresh link (links are single use).
    pub fn sign_in(&self) -> SignedIn {
        self.cluster
            .sign_in(self.addr, ORIGIN, false)
            .expect("a local access link signs the owner in")
    }

    /// `POST /auth/refresh` with `cookie` from `origin`.
    pub fn refresh(&self, cookie: &str, origin: Option<&str>) -> micold_e2e::cluster::HttpReply {
        let cookie = format!("micold_refresh={cookie}");
        let mut headers = vec![("Cookie", cookie.as_str())];
        if let Some(origin) = origin {
            headers.push(("Origin", origin));
        }
        http_post(self.addr, "/auth/refresh", &headers, "").expect("an HTTP reply")
    }
}

/// The test-control hook of the orchestrator pod, through a port-forward to the pod itself.
pub struct Control {
    _forward: PortForward,
    addr: SocketAddr,
}

impl Control {
    pub fn open(cluster: &Cluster) -> Self {
        let pod = cluster.orchestrator_pod().expect("an orchestrator pod");
        let forward = cluster
            .port_forward(&format!("pod/{pod}"), CONTROL_PORT)
            .expect("kubectl port-forward to the auth test-control hook");
        Self {
            addr: forward.addr,
            _forward: forward,
        }
    }

    /// Change `user`'s role: the store is written and open sockets are told, like the owner
    /// operations of M4 will.
    pub fn set_role(&self, user: &str, role: &str) {
        let reply =
            http_post(self.addr, &format!("/users/{user}/role"), &[], role).expect("a reply");
        assert_eq!(reply.status, 200, "{}", reply.body);
    }

    /// Remove `user`.
    pub fn remove(&self, user: &str) {
        let reply =
            http_post(self.addr, &format!("/users/{user}/remove"), &[], "").expect("a reply");
        assert_eq!(reply.status, 200, "{}", reply.body);
    }
}

/// An access token in the orchestrator's shape, signed by a key it has never seen, expiring at
/// `exp` (Unix seconds).
pub fn foreign_token(exp: u64) -> String {
    let pkcs8 = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).expect("a key");
    let pair = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).expect("a key pair");
    let header = URL_SAFE_NO_PAD
        .encode(json!({"alg": "EdDSA", "typ": "JWT", "kid": "ffffffffffff"}).to_string());
    let claims: Value =
        json!({"iss": "micold-orchestrator", "sub": "u", "iat": 1, "exp": exp, "jti": "j"});
    let body = URL_SAFE_NO_PAD.encode(claims.to_string());
    let signature = pair.sign(format!("{header}.{body}").as_bytes());
    format!(
        "{header}.{body}.{}",
        URL_SAFE_NO_PAD.encode(signature.as_ref())
    )
}

/// The user id inside an access token (its `sub`); the suite reads it, the server never trusts it.
pub fn sub_of(token: &str) -> String {
    let body = token.split('.').nth(1).expect("a JWS");
    let claims: Value =
        serde_json::from_slice(&URL_SAFE_NO_PAD.decode(body).expect("base64url")).expect("claims");
    claims["sub"].as_str().expect("sub").to_owned()
}
