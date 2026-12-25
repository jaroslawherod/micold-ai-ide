//! What the `auth` suite shares: the client API and the test-control hook through port-forwards,
//! and tokens that cannot be valid.

use std::net::SocketAddr;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use micold_e2e::fleet::cluster::{http_post, Cluster, PortForward, SignedIn};
use ring::rand::SystemRandom;
use ring::signature::Ed25519KeyPair;
use serde_json::{json, Value};

/// The orchestrator's client API, on the pod's loopback (`orchestrator.api.port`).
pub const API_TARGET: &str = "deployment/micold-orchestrator";
pub const API_PORT: u16 = 8730;
/// The hook's port on the pod's loopback (`deploy/environments/e2e/auth.yaml`, `MICOLD_AUTH_TEST_CONTROL`).
pub const CONTROL_PORT: u16 = 9199;
/// An origin `deploy/environments/e2e/auth.yaml` allows.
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
    pub fn refresh(
        &self,
        cookie: &str,
        origin: Option<&str>,
    ) -> micold_e2e::fleet::cluster::HttpReply {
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
    /// An invite with `role` and an optional `email` (T049): its token, shown once.
    pub fn invite(&self, role: &str, email: Option<&str>) -> String {
        let body = json!({"role": role, "email": email, "ttl_seconds": 3600}).to_string();
        let reply = http_post(self.addr, "/invites", &[], &body).expect("a reply");
        assert_eq!(reply.status, 200, "{}", reply.body);
        let value: Value = serde_json::from_str(&reply.body).expect("JSON");
        value["token"].as_str().expect("token").to_owned()
    }

    fn get(&self, path: &str) -> (u16, Value) {
        let (status, body) =
            micold_e2e::fleet::cluster::http_get(self.addr, path).expect("the hook answers");
        (status, serde_json::from_str(&body).unwrap_or(Value::Null))
    }

    /// The active users, as `(id, role)`.
    pub fn users(&self) -> Vec<(String, String)> {
        let (status, users) = self.get("/users");
        assert_eq!(status, 200);
        users
            .as_array()
            .expect("a list")
            .iter()
            .map(|u| {
                (
                    u["id"].as_str().unwrap().to_owned(),
                    u["role"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    }

    /// The user `provider`/`subject` signs in as, if it is linked.
    pub fn identity(&self, provider: &str, subject: &str) -> Option<String> {
        let (status, found) = self.get(&format!("/identities/{provider}/{subject}"));
        (status == 200).then(|| found["user"].as_str().unwrap().to_owned())
    }

    /// Every audit row, as JSON text (SC-007).
    pub fn audit_rows(&self) -> String {
        let (status, body) =
            micold_e2e::fleet::cluster::http_get(self.addr, "/audit").expect("the hook answers");
        assert_eq!(status, 200, "{body}");
        body
    }

    /// The printable text of the orchestrator's database file and write-ahead log (SC-007).
    pub fn db_dump(&self) -> String {
        let (status, body) =
            micold_e2e::fleet::cluster::http_get(self.addr, "/dump").expect("the hook answers");
        assert_eq!(status, 200, "{body}");
        body
    }

    /// How many audit entries have `action`.
    pub fn audit_count(&self, action: &str) -> u64 {
        let (status, found) = self.get(&format!("/audit/{action}"));
        assert_eq!(status, 200);
        found["count"].as_u64().expect("count")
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
