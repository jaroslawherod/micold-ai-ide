//! The sign-in providers' server side (#1733, FR-004, research R2): GitHub OAuth 2.0 and Google
//! OpenID Connect, both with the orchestrator's own PKCE toward the provider. The orchestrator
//! holds the client secret (read from its file) and exchanges the code; the browser never sees
//! either. A Google ID token is checked for `iss`, `aud`, `exp`, `nonce` and its RS256 signature
//! against the provider's JWKS (ring). Every call is blocking `ureq`: callers run it in
//! `spawn_blocking`. The endpoint URLs come from the configuration, which is how the e2e points
//! them at the fake identity provider (FR-024).

use std::sync::Mutex;
use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use micold_core::access::auth::Provider;
use micold_core::access::redact::Secret;
use micold_core::access::signin::ProviderIdentity;
use serde_json::Value;

use crate::platform::config::ProviderSettings;
use crate::platform::http_min::form;

/// How long one provider call may take.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(5);
/// Clock skew allowed on an ID token's `exp`.
const LEEWAY_SECS: u64 = 30;

/// Why a provider sign-in did not yield an identity. The variants are for the log; the client
/// sees `failed` whatever it is, and nothing is stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdpError {
    /// The provider did not answer in time, or could not be reached.
    Unreachable(String),
    /// The provider answered with an error status.
    Status(u16),
    /// The answer was not the JSON expected.
    Malformed(&'static str),
    /// The ID token failed a check.
    InvalidToken(&'static str),
}

impl std::fmt::Display for IdpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unreachable(why) => write!(f, "provider unreachable: {why}"),
            Self::Status(status) => write!(f, "provider answered {status}"),
            Self::Malformed(what) => write!(f, "provider answer malformed: {what}"),
            Self::InvalidToken(what) => write!(f, "ID token refused: {what}"),
        }
    }
}

/// Google's discovery document, the fields used.
#[derive(Debug, Clone)]
struct Discovery {
    issuer: String,
    authorization_endpoint: String,
    token_endpoint: String,
    jwks_uri: String,
}

/// One configured provider's client.
pub struct IdpClient {
    settings: ProviderSettings,
    secret: Secret<String>,
    callback_url: String,
    discovery: Mutex<Option<Discovery>>,
}

impl std::fmt::Debug for IdpClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IdpClient")
            .field("provider", &self.settings.provider)
            .finish_non_exhaustive()
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(CALL_TIMEOUT))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .new_agent()
}

fn json_of(sent: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<Value, IdpError> {
    let mut response = sent.map_err(|e| match e {
        ureq::Error::Timeout(_) => IdpError::Unreachable("timeout".to_owned()),
        other => IdpError::Unreachable(other.to_string()),
    })?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(IdpError::Status(status));
    }
    let body = response
        .body_mut()
        .read_to_vec()
        .map_err(|e| IdpError::Unreachable(e.to_string()))?;
    serde_json::from_slice(&body).map_err(|_| IdpError::Malformed("not JSON"))
}

fn text<'a>(value: &'a Value, key: &'static str) -> Result<&'a str, IdpError> {
    value[key].as_str().ok_or(IdpError::Malformed(key))
}

impl IdpClient {
    /// A client for `settings`, reading its secret from its file now.
    pub fn new(settings: ProviderSettings, callback_url: String) -> std::io::Result<Self> {
        let secret =
            micold_core::platform::daemon_config::SecretPath::new(&settings.client_secret_file)
                .read()
                .map_err(|e| {
                    std::io::Error::new(
                        e.kind(),
                        format!(
                            "auth.providers.{}.client_secret_file {}: {e}",
                            settings.provider.as_str(),
                            settings.client_secret_file.display()
                        ),
                    )
                })?;
        Ok(Self {
            secret: Secret::new(secret.expose().to_owned()),
            settings,
            callback_url,
            discovery: Mutex::new(None),
        })
    }

    /// Which provider.
    pub fn provider(&self) -> Provider {
        self.settings.provider
    }

    fn discovery(&self) -> Result<Discovery, IdpError> {
        let cached = self
            .discovery
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(found) = cached {
            return Ok(found);
        }
        // Fetched without the lock: a slow provider holds up no other sign-in.
        let doc = json_of(agent().get(&self.settings.discovery_url).call())?;
        let found = Discovery {
            issuer: text(&doc, "issuer")?.to_owned(),
            authorization_endpoint: text(&doc, "authorization_endpoint")?.to_owned(),
            token_endpoint: text(&doc, "token_endpoint")?.to_owned(),
            jwks_uri: text(&doc, "jwks_uri")?.to_owned(),
        };
        *self.discovery.lock().unwrap_or_else(|e| e.into_inner()) = Some(found.clone());
        Ok(found)
    }

    /// The provider URL to send the browser to (blocking for Google's discovery).
    pub fn authorize_url(
        &self,
        state: &str,
        nonce: &str,
        verifier: &str,
    ) -> Result<String, IdpError> {
        let challenge = micold_core::access::flow::pkce_challenge(verifier);
        let common = [
            ("client_id", self.settings.client_id.as_str()),
            ("redirect_uri", self.callback_url.as_str()),
            ("state", state),
            ("code_challenge", challenge.as_str()),
            ("code_challenge_method", "S256"),
        ];
        Ok(match self.settings.provider {
            Provider::GitHub => {
                let mut pairs = common.to_vec();
                pairs.push(("scope", "read:user user:email"));
                format!("{}?{}", self.settings.authorize_url, form(&pairs))
            }
            Provider::Google => {
                let endpoint = self.discovery()?.authorization_endpoint;
                let mut pairs = common.to_vec();
                pairs.extend([
                    ("response_type", "code"),
                    ("scope", "openid email profile"),
                    ("nonce", nonce),
                ]);
                format!("{endpoint}?{}", form(&pairs))
            }
        })
    }

    /// Exchange `code` (with the orchestrator's PKCE `verifier`) and read who signed in.
    pub fn identity(
        &self,
        code: &str,
        verifier: &str,
        nonce: &str,
        now: u64,
    ) -> Result<ProviderIdentity, IdpError> {
        match self.settings.provider {
            Provider::GitHub => self.github(code, verifier),
            Provider::Google => self.google(code, verifier, nonce, now),
        }
    }

    fn exchange(&self, url: &str, code: &str, verifier: &str) -> Result<Value, IdpError> {
        let body = form(&[
            ("grant_type", "authorization_code"),
            ("client_id", &self.settings.client_id),
            ("client_secret", self.secret.expose()),
            ("code", code),
            ("redirect_uri", &self.callback_url),
            ("code_verifier", verifier),
        ]);
        json_of(
            agent()
                .post(url)
                .header("Accept", "application/json")
                .header("Content-Type", "application/x-www-form-urlencoded")
                .header("User-Agent", "micold-orchestrator")
                .send(body),
        )
    }

    fn github(&self, code: &str, verifier: &str) -> Result<ProviderIdentity, IdpError> {
        let tokens = self.exchange(&self.settings.token_url, code, verifier)?;
        let bearer = format!("Bearer {}", text(&tokens, "access_token")?);
        let get = |path: &str| {
            json_of(
                agent()
                    .get(&format!(
                        "{}{path}",
                        self.settings.api_url.trim_end_matches('/')
                    ))
                    .header("Authorization", &bearer)
                    .header("Accept", "application/vnd.github+json")
                    .header("User-Agent", "micold-orchestrator")
                    .call(),
            )
        };
        let user = get("/user")?;
        let id = user["id"].as_u64().ok_or(IdpError::Malformed("id"))?;
        let login = user["login"].as_str().unwrap_or_default().to_owned();
        // The primary address and whether GitHub verified it. A failed call fails the sign-in
        // (an invite's email rule must not read an outage as a mismatch); a list without a
        // primary address is no email.
        let emails = get("/user/emails")?;
        let primary = emails.as_array().and_then(|emails| {
            emails.iter().find_map(|entry| {
                (entry["primary"] == Value::Bool(true)).then(|| {
                    (
                        entry["email"].as_str().map(str::to_owned),
                        entry["verified"] == Value::Bool(true),
                    )
                })
            })
        });
        let (email, email_verified) = primary.unwrap_or((None, false));
        Ok(ProviderIdentity {
            provider: Provider::GitHub,
            subject: id.to_string(),
            email,
            email_verified,
            display_name: if login.is_empty() {
                id.to_string()
            } else {
                login
            },
        })
    }

    fn google(
        &self,
        code: &str,
        verifier: &str,
        nonce: &str,
        now: u64,
    ) -> Result<ProviderIdentity, IdpError> {
        let discovery = self.discovery()?;
        let tokens = self.exchange(&discovery.token_endpoint, code, verifier)?;
        let id_token = text(&tokens, "id_token")?;
        let jwks = json_of(agent().get(&discovery.jwks_uri).call())?;
        let claims = verify_id_token(id_token, &jwks)?;
        check_claims(
            &claims,
            &discovery.issuer,
            &self.settings.client_id,
            nonce,
            now,
        )?;
        let verified = match &claims["email_verified"] {
            Value::Bool(b) => *b,
            Value::String(s) => s == "true",
            _ => false,
        };
        Ok(ProviderIdentity {
            provider: Provider::Google,
            subject: text(&claims, "sub")?.to_owned(),
            email: claims["email"].as_str().map(str::to_owned),
            email_verified: verified,
            display_name: claims["name"]
                .as_str()
                .or(claims["email"].as_str())
                .unwrap_or("google user")
                .to_owned(),
        })
    }
}

/// The claims of an RS256 compact JWS whose signature verifies with the JWKS key of its `kid`.
pub fn verify_id_token(token: &str, jwks: &Value) -> Result<Value, IdpError> {
    let mut parts = token.split('.');
    let (Some(header), Some(body), Some(signature), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(IdpError::InvalidToken("not a JWS"));
    };
    let decode = |part: &str| {
        URL_SAFE_NO_PAD
            .decode(part)
            .map_err(|_| IdpError::InvalidToken("not base64url"))
    };
    let header: Value =
        serde_json::from_slice(&decode(header)?).map_err(|_| IdpError::InvalidToken("header"))?;
    if header["alg"] != "RS256" {
        return Err(IdpError::InvalidToken("alg"));
    }
    let kid = header["kid"].as_str().unwrap_or_default();
    let key = jwks["keys"]
        .as_array()
        .and_then(|keys| {
            keys.iter()
                .find(|k| k["kid"].as_str().unwrap_or_default() == kid)
        })
        .ok_or(IdpError::InvalidToken("unknown kid"))?;
    let n = decode(key["n"].as_str().unwrap_or_default())?;
    let e = decode(key["e"].as_str().unwrap_or_default())?;
    let public = ring::signature::RsaPublicKeyComponents { n: &n, e: &e };
    let signed = &token[..token.len() - signature.len() - 1];
    public
        .verify(
            &ring::signature::RSA_PKCS1_2048_8192_SHA256,
            signed.as_bytes(),
            &decode(signature)?,
        )
        .map_err(|_| IdpError::InvalidToken("signature"))?;
    serde_json::from_slice(&decode(body)?).map_err(|_| IdpError::InvalidToken("claims"))
}

/// The OIDC Core 3.1.3.7 checks the orchestrator makes on verified claims.
pub fn check_claims(
    claims: &Value,
    issuer: &str,
    client_id: &str,
    nonce: &str,
    now: u64,
) -> Result<(), IdpError> {
    if claims["iss"] != issuer {
        return Err(IdpError::InvalidToken("iss"));
    }
    let audience_ok = match &claims["aud"] {
        Value::String(aud) => aud == client_id,
        Value::Array(auds) => auds.iter().any(|aud| aud == client_id),
        _ => false,
    };
    if !audience_ok {
        return Err(IdpError::InvalidToken("aud"));
    }
    let exp = claims["exp"]
        .as_u64()
        .ok_or(IdpError::InvalidToken("exp"))?;
    if exp + LEEWAY_SECS <= now {
        return Err(IdpError::InvalidToken("exp"));
    }
    if claims["nonce"] != nonce {
        return Err(IdpError::InvalidToken("nonce"));
    }
    if claims["sub"].as_str().is_none_or(str::is_empty) {
        return Err(IdpError::InvalidToken("sub"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn claims() -> Value {
        json!({"iss": "https://idp", "aud": "cid", "exp": 1_000, "nonce": "n", "sub": "s"})
    }

    #[test]
    fn the_claims_checks_refuse_each_wrong_field() {
        assert_eq!(
            check_claims(&claims(), "https://idp", "cid", "n", 900),
            Ok(())
        );
        // Within the leeway.
        assert_eq!(
            check_claims(&claims(), "https://idp", "cid", "n", 1_029),
            Ok(())
        );
        let cases = [
            ("iss", json!("https://evil")),
            ("aud", json!("other")),
            ("exp", json!(10)),
            ("nonce", json!("m")),
            ("sub", json!("")),
        ];
        for (key, value) in cases {
            let mut bad = claims();
            bad[key] = value;
            assert_eq!(
                check_claims(&bad, "https://idp", "cid", "n", 900),
                Err(IdpError::InvalidToken(key)),
                "{key}"
            );
        }
        let mut list = claims();
        list["aud"] = json!(["x", "cid"]);
        assert_eq!(check_claims(&list, "https://idp", "cid", "n", 900), Ok(()));
    }

    #[test]
    fn a_token_that_is_no_rs256_jws_is_refused() {
        let jwks = json!({"keys": []});
        assert!(verify_id_token("a.b", &jwks).is_err());
        let header = URL_SAFE_NO_PAD.encode(r#"{"alg":"none"}"#);
        assert_eq!(
            verify_id_token(&format!("{header}.e30.x"), &jwks),
            Err(IdpError::InvalidToken("alg"))
        );
        let header = URL_SAFE_NO_PAD.encode(r#"{"alg":"RS256","kid":"k"}"#);
        assert_eq!(
            verify_id_token(&format!("{header}.e30.x"), &jwks),
            Err(IdpError::InvalidToken("unknown kid"))
        );
    }
}
