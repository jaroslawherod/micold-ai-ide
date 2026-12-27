//! A fake identity provider for the `auth` e2e and the local stack (#1733, FR-024; tests only,
//! never in a release image): GitHub-shaped OAuth (`/login/oauth/authorize`,
//! `/login/oauth/access_token`, `/user`, `/user/emails`) and Google-shaped OpenID Connect
//! (`/.well-known/openid-configuration`, `/authorize`, `/token`, `/jwks`, RS256 ID tokens signed
//! with a fixture key). Pointing the orchestrator's provider URLs here exercises sign-in end to end
//! with no real provider and no real secret.
//!
//!   micold-fake-idp [--listen 0.0.0.0:8080] [--issuer http://fake-idp:8080]
//!
//! Who signs in: the identity set by `POST /_control/identity` (`{"id": 42, "login": "ann",
//! "sub": "g-1", "email": "a@x", "email_verified": true}`), or, for concurrent tests, the same
//! fields given on the authorize request as `fake_id`, `fake_login`, `fake_sub`, `fake_email`,
//! `fake_email_verified` (the browser played by the test appends them). `POST /_control/next-error`
//! with `{"error": "timeout"|"malformed"|"status"|"denied"}` makes the next token request hang for
//! 8 s, answer broken JSON or a 500, or the next authorize redirect back with
//! `error=access_denied`. `GET /_control/requests` is the request log, each token request with the
//! `client_secret` it carried, so a test can say which secret the orchestrator sent. Codes are
//! single use and checked against the PKCE challenge of their authorize request.

use std::collections::HashMap;
use std::io::Write as _;
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine as _;
use ring::signature::{RsaKeyPair, RSA_PKCS1_SHA256};
use serde_json::{json, Value};

use crate::trackers::fake_github::{read_request, Request};

/// The key id of the fixture key in `/jwks`.
pub const KEY_ID: &str = "fake-idp-1";

const FIXTURE_RSA_DER_B64: &str = concat!(
    "MIIEpAIBAAKCAQEAhcTduuuI7q1mAxOQGe0RGYai+P2pMXVNiKKPEeVFdgxolf6K+fT7Fq52XmUeUz1TaSLSkElu9X0cnAcX",
    "RYcsWUoGW/grgRKW2IZqn+CXgdGDFLPgEldlTm7whqVaPe5lFoc8+XVzsEqLGWDJk9QTk1fU8JmGos/lZxyns9JgEGxnaNuZ",
    "jXMZeJ0/wQWrxjDvIqReZhBKS+aRCLQ1OmrmmDun+KLCgQVqC4+VVZrzEIUim227CO4NX92uANJh0efXCp3LfxltTP/M5Lbz",
    "1CK7FKr9T/SkJPLgaJXSBIGmtI9KG+WW9kF62eeQ7xr3SWfGYhhxPmCPnGt+mTGRi5/CHwIDAQABAoIBAADymheIDVpKX53H",
    "rWnz5Ef6THyzFjN6o9Ww02oTnOBc7rZ15Aootv/ObAeumEeL0/YEtyLhZt76We0/55xNDtnx8Sopoewf4U2yPzn8cZ95iDbF",
    "DAbC872iyv6SWCvkJeTmrYMMn/aeVSVeTwYh7+vZ37pRMvofKKLjzDjr58LjuoUiRO528N7IhDBkFPmvLDryMVjcsExMO+dw",
    "cVAmHWHA67Lsc61ElAv6aBb3BNMylWYDMAPFmibDB5JJ3CPUB1p3Lkwj7ify+uyLRFifM3HJJ59O4qTXZ7XPsViyLHFNYgtR",
    "T/NCoIuAb0KcanALbpGAklVvWELwaXbIK52rtOECgYEAuotti/cwPCaLMME8coSDvad/bSDyK7AZzP8gd46l7kaitlmyheUl",
    "ILHFED/OrKrF2HzYc89D7cYtBh+p7iTwsxfCuBY0jAburCiI95CgI4K+tJSpurThrOO8NczyIKpNqkwRu2oj3q0ezq2UN1o7",
    "8kTk67Av5sfnnf+8LQ38+LcCgYEAt5Mb8IKjpRLrtpepRxdf45ds7vSYhHb1JFDojez9oKR0EQ6M0GCAQDjF6fDz7tghlHbL",
    "7dgzsmIO1moOscKc2Xm6rMD9cziFspAfAENx2z13jzYM3j7jXlQvTYxsZRaj+TjyCTucOIojFLPDS+O+KKt1xz7Pd9YxGtxM",
    "hzyhidkCgYEApdh5nxs3ZfK6grD5ZbKMUVuNvV6yDsc0WP1lRwWqXcmstUPPpJyRQpzpX0XrH7V/ybVM1sEpWkZ7FtulvxRW",
    "blKsie8r7mXnYWV0R+zrgkal93PH5jcUABpD5Oz9Qq9F9yZECYQWuczd+890WzW83+oCP8vW+m01bVHEYaXzBscCgYEArNXV",
    "fVkSR84LnUsnNma8giREjKo/mqABZ+LBQTa7CG8tVA3V6C6jMVQCiqKwl9RnsUcz80gWTEHkZF1QXm6zjFH+vr2pIr05q4fj",
    "mDTn0poJog0qimi9W0d5jdLDD14EnhXOU4ELMXRlWQ1yt1XB6Lqd1iy92r8QVpDJgJ5GHOkCgYBzmxnTjw88FINGrvMqOS7A",
    "/vk85HojPQL/3SUpKuZAwiwb8ZCkx8gjpCgplC7GLm2DgQjFxDtMjrroWoqBNBo95ABB4rBfc349T695otoQ5kEu66VFUCiW",
    "vUuOGreL6DQlq8wYpsmKtHdNkgoE3JjkfYe9jQMYWeGp4HJnDLrCQw==",
);
const FIXTURE_N: &str = "hcTduuuI7q1mAxOQGe0RGYai-P2pMXVNiKKPEeVFdgxolf6K-fT7Fq52XmUeUz1TaSLSkElu9X0cnAcXRYcsWUoGW_grgRKW2IZqn-CXgdGDFLPgEldlTm7whqVaPe5lFoc8-XVzsEqLGWDJk9QTk1fU8JmGos_lZxyns9JgEGxnaNuZjXMZeJ0_wQWrxjDvIqReZhBKS-aRCLQ1OmrmmDun-KLCgQVqC4-VVZrzEIUim227CO4NX92uANJh0efXCp3LfxltTP_M5Lbz1CK7FKr9T_SkJPLgaJXSBIGmtI9KG-WW9kF62eeQ7xr3SWfGYhhxPmCPnGt-mTGRi5_CHw";
const FIXTURE_E: &str = "AQAB";

/// Who signs in at the fake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeIdentity {
    /// GitHub's numeric id.
    pub id: u64,
    /// GitHub's login.
    pub login: String,
    /// Google's `sub`.
    pub sub: String,
    /// The email.
    pub email: String,
    /// Whether it is verified.
    pub email_verified: bool,
}

impl Default for FakeIdentity {
    fn default() -> Self {
        Self {
            id: 1,
            login: "fake-user".to_owned(),
            sub: "fake-sub-1".to_owned(),
            email: "fake@example.test".to_owned(),
            email_verified: true,
        }
    }
}

impl FakeIdentity {
    /// The identity `value` describes (the control body or the authorize query), defaults for
    /// any field left out.
    fn merged(&self, field: impl Fn(&str) -> Option<String>) -> Self {
        Self {
            id: field("id").and_then(|v| v.parse().ok()).unwrap_or(self.id),
            login: field("login").unwrap_or_else(|| self.login.clone()),
            sub: field("sub").unwrap_or_else(|| self.sub.clone()),
            email: field("email").unwrap_or_else(|| self.email.clone()),
            email_verified: field("email_verified").map_or(self.email_verified, |v| v == "true"),
        }
    }
}

/// An authorize request waiting for its code to be exchanged.
#[derive(Debug, Clone)]
struct Grant {
    identity: FakeIdentity,
    client_id: String,
    challenge: String,
    nonce: String,
}

#[derive(Default)]
struct State {
    identity: FakeIdentity,
    next_error: Option<String>,
    grants: HashMap<String, Grant>,
    tokens: HashMap<String, FakeIdentity>,
    log: Vec<Value>,
    counter: u64,
}

/// The fake: its issuer URL and state, shared by the connection threads.
#[derive(Clone)]
pub struct FakeIdp {
    issuer: String,
    state: Arc<Mutex<State>>,
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// `text` with every byte outside the unreserved set percent-encoded.
pub fn percent_encode(text: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// The decoded value of `name` in a query or form `text`.
pub fn query_param(text: &str, name: &str) -> Option<String> {
    let raw = text
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| *key == name)?
        .1
        .replace('+', " ");
    let mut out = Vec::new();
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            out.push(u8::from_str_radix(raw.get(i + 1..i + 3)?, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The S256 PKCE challenge of `verifier`.
pub(crate) fn s256(verifier: &str) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest.as_ref())
}

/// An RS256 compact JWS of `claims`, signed by the fixture key.
pub fn sign_rs256(claims: &Value) -> String {
    let der = STANDARD
        .decode(FIXTURE_RSA_DER_B64)
        .expect("the fixture key is base64");
    let key = RsaKeyPair::from_der(&der).expect("the fixture key is an RSA key");
    let header =
        URL_SAFE_NO_PAD.encode(json!({"alg": "RS256", "typ": "JWT", "kid": KEY_ID}).to_string());
    let body = URL_SAFE_NO_PAD.encode(claims.to_string());
    let signed = format!("{header}.{body}");
    let mut signature = vec![0u8; key.public().modulus_len()];
    key.sign(
        &RSA_PKCS1_SHA256,
        &ring::rand::SystemRandom::new(),
        signed.as_bytes(),
        &mut signature,
    )
    .expect("RS256 signs");
    format!("{signed}.{}", URL_SAFE_NO_PAD.encode(signature))
}

/// The JWKS that verifies [`sign_rs256`].
pub fn jwks() -> Value {
    json!({"keys": [{"kty": "RSA", "kid": KEY_ID, "alg": "RS256", "use": "sig",
                     "n": FIXTURE_N, "e": FIXTURE_E}]})
}

struct Answer {
    status: u16,
    headers: Vec<(String, String)>,
    body: String,
}

fn answer(status: u16, body: &Value) -> Answer {
    Answer {
        status,
        headers: vec![("Content-Type".into(), "application/json".into())],
        body: body.to_string(),
    }
}

fn redirect(to: String) -> Answer {
    Answer {
        status: 302,
        headers: vec![("Location".into(), to)],
        body: String::new(),
    }
}

impl FakeIdp {
    /// A fake whose discovery document names `issuer` (its URL as the orchestrator reaches it).
    pub fn new(issuer: &str) -> Self {
        Self {
            issuer: issuer.trim_end_matches('/').to_owned(),
            state: Arc::default(),
        }
    }

    /// Serve on a free loopback port in background threads; the fake and its base URL. Its
    /// issuer is that URL.
    pub fn start() -> (Self, String) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind a loopback port");
        let base = format!("http://{}", listener.local_addr().expect("a local address"));
        let fake = Self::new(&base);
        let served = fake.clone();
        std::thread::spawn(move || served.accept_loop(&listener));
        (fake, base)
    }

    /// Accept connections on `listener` forever, one thread each.
    pub fn accept_loop(&self, listener: &TcpListener) {
        for stream in listener.incoming().flatten() {
            let fake = self.clone();
            std::thread::spawn(move || fake.serve(stream));
        }
    }

    /// Set who signs in by default.
    pub fn set_identity(&self, identity: FakeIdentity) {
        lock(&self.state).identity = identity;
    }

    /// Fail the next token request (`timeout`, `malformed`, `status`) or authorize (`denied`).
    pub fn next_error(&self, error: &str) {
        lock(&self.state).next_error = Some(error.to_owned());
    }

    /// The request log, oldest first.
    pub fn requests(&self) -> Vec<Value> {
        lock(&self.state).log.clone()
    }

    fn serve(&self, mut stream: TcpStream) {
        let Some(request) = read_request(&mut stream) else {
            return;
        };
        let reply = self.route(&request);
        let mut head = format!(
            "HTTP/1.1 {} X\r\nContent-Length: {}\r\nConnection: close\r\n",
            reply.status,
            reply.body.len()
        );
        for (name, value) in &reply.headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str("\r\n");
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(reply.body.as_bytes());
    }

    fn route(&self, request: &Request) -> Answer {
        let body = String::from_utf8_lossy(&request.body).into_owned();
        let form = |name: &str| query_param(&body, name);
        let mut entry = json!({"method": request.method, "path": request.path()});
        if let Some(secret) = form("client_secret") {
            entry["client_secret"] = Value::String(secret);
        }
        lock(&self.state).log.push(entry);
        match (request.method.as_str(), request.path()) {
            ("POST", "/_control/identity") => {
                let value: Value = serde_json::from_slice(&request.body).unwrap_or_default();
                let field = |k: &str| match &value[k] {
                    Value::String(s) => Some(s.clone()),
                    Value::Null => None,
                    other => Some(other.to_string()),
                };
                let mut state = lock(&self.state);
                state.identity = FakeIdentity::default().merged(field);
                answer(200, &json!({}))
            }
            ("POST", "/_control/next-error") => {
                let value: Value = serde_json::from_slice(&request.body).unwrap_or_default();
                lock(&self.state).next_error = value["error"].as_str().map(str::to_owned);
                answer(200, &json!({}))
            }
            ("GET", "/_control/requests") => answer(200, &Value::Array(self.requests())),
            ("GET", "/.well-known/openid-configuration") => answer(
                200,
                &json!({
                    "issuer": self.issuer,
                    "authorization_endpoint": format!("{}/authorize", self.issuer),
                    "token_endpoint": format!("{}/token", self.issuer),
                    "jwks_uri": format!("{}/jwks", self.issuer),
                }),
            ),
            ("GET", "/jwks") => answer(200, &jwks()),
            ("GET", "/login/oauth/authorize" | "/authorize") => self.authorize(request.query()),
            ("POST", "/login/oauth/access_token" | "/token") => {
                self.token(request.path() == "/token", &form)
            }
            ("GET", "/user") => match self.bearer(request) {
                Some(who) => answer(200, &json!({"id": who.id, "login": who.login})),
                None => answer(401, &json!({"message": "Bad credentials"})),
            },
            ("GET", "/user/emails") => match self.bearer(request) {
                Some(who) => answer(
                    200,
                    &json!([{"email": who.email, "primary": true, "verified": who.email_verified}]),
                ),
                None => answer(401, &json!({"message": "Bad credentials"})),
            },
            _ => answer(404, &json!({"error": "not_found"})),
        }
    }

    fn bearer(&self, request: &Request) -> Option<FakeIdentity> {
        let token = request.header("authorization")?.strip_prefix("Bearer ")?;
        lock(&self.state).tokens.get(token).cloned()
    }

    fn authorize(&self, query: &str) -> Answer {
        let param = |name: &str| query_param(query, name);
        let (Some(redirect_uri), Some(state)) = (param("redirect_uri"), param("state")) else {
            return answer(400, &json!({"error": "invalid_request"}));
        };
        let join = if redirect_uri.contains('?') { '&' } else { '?' };
        let mut shared = lock(&self.state);
        if shared.next_error.as_deref() == Some("denied") {
            shared.next_error = None;
            return redirect(format!(
                "{redirect_uri}{join}error=access_denied&state={}",
                percent_encode(&state)
            ));
        }
        shared.counter += 1;
        let code = format!("fake-code-{}-{}", shared.counter, now());
        let identity = shared.identity.merged(|k| param(&format!("fake_{k}")));
        shared.grants.insert(
            code.clone(),
            Grant {
                identity,
                client_id: param("client_id").unwrap_or_default(),
                challenge: param("code_challenge").unwrap_or_default(),
                nonce: param("nonce").unwrap_or_default(),
            },
        );
        redirect(format!(
            "{redirect_uri}{join}code={code}&state={}",
            percent_encode(&state)
        ))
    }

    fn token(&self, google: bool, form: &dyn Fn(&str) -> Option<String>) -> Answer {
        let error = lock(&self.state).next_error.take();
        match error.as_deref() {
            Some("timeout") => {
                std::thread::sleep(Duration::from_secs(8));
                return answer(504, &json!({"error": "timeout"}));
            }
            Some("malformed") => {
                return Answer {
                    status: 200,
                    headers: vec![("Content-Type".into(), "application/json".into())],
                    body: "{\"access_token\": ".to_owned(),
                }
            }
            Some("status") => return answer(500, &json!({"error": "server_error"})),
            _ => {}
        }
        let mut shared = lock(&self.state);
        let Some(grant) = form("code").and_then(|code| shared.grants.remove(&code)) else {
            return answer(400, &json!({"error": "invalid_grant"}));
        };
        let verifier_ok = form("code_verifier").is_some_and(|v| s256(&v) == grant.challenge);
        let client_ok = form("client_id").as_deref() == Some(grant.client_id.as_str());
        if !verifier_ok || !client_ok || form("client_secret").is_none_or(|s| s.is_empty()) {
            return answer(400, &json!({"error": "invalid_grant"}));
        }
        shared.counter += 1;
        let access = format!("fake-access-{}", shared.counter);
        shared.tokens.insert(access.clone(), grant.identity.clone());
        if !google {
            return answer(
                200,
                &json!({"access_token": access, "token_type": "bearer"}),
            );
        }
        let who = &grant.identity;
        let id_token = sign_rs256(&json!({
            "iss": self.issuer, "aud": grant.client_id, "sub": who.sub,
            "email": who.email, "email_verified": who.email_verified, "name": who.login,
            "nonce": grant.nonce, "iat": now(), "exp": now() + 600,
        }));
        answer(
            200,
            &json!({"access_token": access, "token_type": "Bearer", "id_token": id_token}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fixture_key_signs_what_its_jwks_verifies() {
        let token = sign_rs256(&json!({"sub": "x"}));
        let parts: Vec<&str> = token.split('.').collect();
        let n = URL_SAFE_NO_PAD.decode(FIXTURE_N).unwrap();
        let e = URL_SAFE_NO_PAD.decode(FIXTURE_E).unwrap();
        let public = ring::signature::RsaPublicKeyComponents { n: &n, e: &e };
        public
            .verify(
                &ring::signature::RSA_PKCS1_2048_8192_SHA256,
                format!("{}.{}", parts[0], parts[1]).as_bytes(),
                &URL_SAFE_NO_PAD.decode(parts[2]).unwrap(),
            )
            .expect("the JWKS key verifies the fixture signature");
    }

    #[test]
    fn a_code_is_exchanged_once_and_only_with_its_verifier() {
        let fake = FakeIdp::new("http://idp");
        let verifier = "v".repeat(43);
        let query = format!(
            "client_id=c&redirect_uri=http%3A%2F%2Fo%2Fcb&state=s&code_challenge={}&fake_id=7",
            s256(&verifier)
        );
        let reply = fake.authorize(&query);
        assert_eq!(reply.status, 302);
        let location = &reply.headers[0].1;
        let code = query_param(location.split_once('?').unwrap().1, "code").unwrap();
        let form = |verifier: String, code: String| {
            move |name: &str| match name {
                "code" => Some(code.clone()),
                "code_verifier" => Some(verifier.clone()),
                "client_id" => Some("c".to_owned()),
                "client_secret" => Some("sec".to_owned()),
                _ => None,
            }
        };
        assert_eq!(
            fake.token(false, &form("wrong".into(), code.clone()))
                .status,
            400
        );
        let reply = fake.authorize(&query);
        let code = query_param(reply.headers[0].1.split_once('?').unwrap().1, "code").unwrap();
        assert_eq!(
            fake.token(false, &form(verifier.clone(), code.clone()))
                .status,
            200
        );
        assert_eq!(fake.token(false, &form(verifier, code)).status, 400);
    }
}
