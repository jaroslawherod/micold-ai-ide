//! A test client playing the browser through a provider sign-in (#1733 M2, T019): `/auth/start`
//! with a PKCE challenge, the fake identity provider's authorize redirect, the orchestrator's
//! `/auth/callback` and `/auth/token`. The kind suite and the daemon's in-process suite both drive
//! it, so the same steps run against a cluster and against a listener in the test process.
//!
//! Each step is its own method, so a test can tamper with one (the state, the code, the verifier)
//! and see the next refuse.

use std::net::SocketAddr;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use ring::rand::SecureRandom as _;
use serde_json::json;

use crate::access::fake_idp::{percent_encode, query_param, s256};
use crate::fleet::cluster::{http_get_with, http_post, signed_in_of, HttpReply, SignedIn};

/// Where the browser is and who it says it is.
#[derive(Debug, Clone)]
pub struct Browser {
    /// The orchestrator's client API.
    pub api: SocketAddr,
    /// The fake identity provider, as the test reaches it.
    pub idp: SocketAddr,
    /// The page origin (on the orchestrator's allow-list).
    pub origin: String,
    /// The client URL the `auth_code` comes back to (on `auth.redirect_uris`).
    pub redirect_uri: String,
    /// An `X-Forwarded-For` to send, so concurrent clients have their own rate-limit key behind
    /// a trusted proxy; none sends none.
    pub forwarded_for: Option<String>,
}

/// An opened sign-in: the provider URL to visit and the PKCE verifier kept for `/auth/token`.
#[derive(Debug, Clone)]
pub struct Started {
    /// The provider's authorize path and query (the host is the fake's).
    pub authorize: String,
    /// The client's PKCE verifier.
    pub verifier: String,
}

/// Where a sign-in ended.
#[derive(Debug, Clone)]
pub enum Landed {
    /// Signed in: the access token and the refresh cookie.
    Signed(SignedIn),
    /// The orchestrator sent the browser back with `error=<this>`.
    Error(String),
    /// A link flow ended with `linked=1`: the identity now belongs to the signed-in user.
    Linked,
    /// A step answered with this status instead (400, 401, 429, ...).
    Status(u16, HttpReply),
}

/// The path and query of `url` (`http://host/path?q` -> `/path?q`).
pub fn path_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.find('/')
        .map_or_else(|| "/".to_owned(), |i| rest[i..].to_owned())
}

fn random() -> String {
    let mut bytes = [0u8; 32];
    ring::rand::SystemRandom::new()
        .fill(&mut bytes)
        .expect("random bytes");
    URL_SAFE_NO_PAD.encode(bytes)
}

impl Browser {
    fn headers(&self) -> Vec<(&str, &str)> {
        let mut headers = vec![("Origin", self.origin.as_str())];
        if let Some(xff) = &self.forwarded_for {
            headers.push(("X-Forwarded-For", xff.as_str()));
        }
        headers
    }

    /// `POST /auth/start` with `body` as is.
    pub fn start_raw(&self, body: &serde_json::Value) -> std::io::Result<HttpReply> {
        http_post(self.api, "/auth/start", &self.headers(), &body.to_string())
    }

    /// `POST /auth/start` for `provider` with a fresh PKCE pair, presenting `invite` (an invite
    /// token or the bootstrap code); the reply when it is not 200.
    pub fn start(&self, provider: &str, invite: Option<&str>) -> Result<Started, HttpReply> {
        let verifier = random();
        let mut body = json!({
            "provider": provider,
            "redirect_uri": self.redirect_uri,
            "code_challenge": s256(&verifier),
        });
        if let Some(invite) = invite {
            body["invite"] = json!(invite);
        }
        let reply = self
            .start_raw(&body)
            .expect("an HTTP reply from /auth/start");
        if reply.status != 200 {
            return Err(reply);
        }
        let parsed: serde_json::Value = serde_json::from_str(&reply.body).expect("JSON");
        let url = parsed["authorize_url"].as_str().expect("authorize_url");
        Ok(Started {
            authorize: path_of(url),
            verifier,
        })
    }

    /// Visit the provider as `who` (fields `id`, `login`, `sub`, `email`, `email_verified`): the
    /// path and query of the orchestrator callback it redirects to.
    pub fn at_provider(&self, started: &Started, who: &[(&str, &str)]) -> String {
        let mut path = started.authorize.clone();
        for (key, value) in who {
            path.push_str(&format!("&fake_{key}={}", percent_encode(value)));
        }
        let reply = http_get_with(self.idp, &path, &[]).expect("the fake provider answers");
        assert_eq!(
            reply.status, 302,
            "the fake provider redirects: {}",
            reply.body
        );
        path_of(reply.header("location").expect("a Location"))
    }

    /// `GET /auth/callback?...` at the orchestrator.
    pub fn callback(&self, path: &str) -> HttpReply {
        http_get_with(self.api, path, &self.headers()).expect("an HTTP reply from the callback")
    }

    /// `POST /auth/token`.
    pub fn token(&self, auth_code: &str, verifier: &str) -> HttpReply {
        let body = json!({"auth_code": auth_code, "code_verifier": verifier}).to_string();
        http_post(self.api, "/auth/token", &self.headers(), &body).expect("an HTTP reply")
    }

    /// The `auth_code` or the error a callback reply sent the browser back with.
    pub fn outcome_of(&self, reply: &HttpReply) -> Result<String, Landed> {
        if reply.status != 302 {
            return Err(Landed::Status(reply.status, reply.clone()));
        }
        let location = reply.header("location").unwrap_or_default();
        assert!(
            location.starts_with(&self.redirect_uri),
            "the callback only redirects to the checked redirect URI: {location}"
        );
        let query = location.split_once('?').map_or("", |(_, q)| q);
        if let Some(code) = query_param(query, "auth_code") {
            return Ok(code);
        }
        Err(Landed::Error(
            query_param(query, "error").unwrap_or_default(),
        ))
    }

    /// `POST /auth/link/start` for `provider` as the signed-in user holding `access_token`
    /// (`Authorization: Bearer`); the reply when it is not 200.
    pub fn link_start(&self, provider: &str, access_token: &str) -> Result<Started, HttpReply> {
        let verifier = random();
        let body = json!({
            "provider": provider,
            "redirect_uri": self.redirect_uri,
            "code_challenge": s256(&verifier),
        });
        let bearer = format!("Bearer {access_token}");
        let mut headers = self.headers();
        headers.push(("Authorization", bearer.as_str()));
        let reply = http_post(self.api, "/auth/link/start", &headers, &body.to_string())
            .expect("an HTTP reply from /auth/link/start");
        if reply.status != 200 {
            return Err(reply);
        }
        let parsed: serde_json::Value = serde_json::from_str(&reply.body).expect("JSON");
        let url = parsed["authorize_url"].as_str().expect("authorize_url");
        Ok(Started {
            authorize: path_of(url),
            verifier,
        })
    }

    /// The whole link flow as `who`, for the user `access_token` signs in: [`Landed::Linked`], or
    /// the error the browser was sent back with.
    pub fn link(&self, provider: &str, access_token: &str, who: &[(&str, &str)]) -> Landed {
        let started = match self.link_start(provider, access_token) {
            Ok(started) => started,
            Err(reply) => return Landed::Status(reply.status, reply),
        };
        let reply = self.callback(&self.at_provider(&started, who));
        match self.outcome_of(&reply) {
            Ok(_) => Landed::Error("an auth_code came back from a link flow".to_owned()),
            Err(Landed::Error(error)) if error.is_empty() => {
                let location = reply.header("location").unwrap_or_default();
                let query = location.split_once('?').map_or("", |(_, q)| q);
                if query_param(query, "linked").as_deref() == Some("1") {
                    Landed::Linked
                } else {
                    Landed::Error(error)
                }
            }
            Err(other) => other,
        }
    }

    /// The whole sign-in as `who`.
    pub fn sign_in(&self, provider: &str, invite: Option<&str>, who: &[(&str, &str)]) -> Landed {
        let started = match self.start(provider, invite) {
            Ok(started) => started,
            Err(reply) => return Landed::Status(reply.status, reply),
        };
        let callback = self.at_provider(&started, who);
        let code = match self.outcome_of(&self.callback(&callback)) {
            Ok(code) => code,
            Err(landed) => return landed,
        };
        let reply = self.token(&code, &started.verifier);
        match signed_in_of(&reply) {
            Ok(signed) => Landed::Signed(signed),
            Err(_) => Landed::Status(reply.status, reply),
        }
    }
}
