//! Where the listener gets a daemon's single-use enrolment token: the orchestrator's
//! `POST /listener/v1/enrollment` (contracts/listener-enrollment.md, FR-006). The token is held in
//! memory and written only into the `-enroll` Secret; never logged or put in a status (FR-012).

use futures_util::future::BoxFuture;

/// The orchestrator's answer for one daemon.
#[derive(Clone, PartialEq, Eq)]
pub enum TokenAnswer {
    /// A fresh token (`200`).
    Grant {
        /// The URL the daemon enrols at.
        enroll_url: String,
        /// The orchestrator CA's SHA-256.
        ca_sha256: String,
        /// The single-use token.
        token: String,
    },
    /// The daemon holds a certificate (`409 already_enrolled`): build the pod without enrolment.
    AlreadyEnrolled,
}

impl std::fmt::Debug for TokenAnswer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TokenAnswer::Grant { enroll_url, .. } => {
                write!(f, "Grant {{ enroll_url: {enroll_url:?}, .. }}")
            }
            TokenAnswer::AlreadyEnrolled => f.write_str("AlreadyEnrolled"),
        }
    }
}

/// The orchestrator could not give a token (unreachable, `404`, `401`, `429`); retried.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unavailable;

/// A source of enrolment tokens.
pub trait TokenSource: Send + Sync {
    /// The token for `daemon_id`.
    fn enrollment<'a>(
        &'a self,
        daemon_id: &'a str,
    ) -> BoxFuture<'a, Result<TokenAnswer, Unavailable>>;

    /// The token for `daemon_id` whose volume the listener makes new now: `AlreadyEnrolled` then
    /// means the daemon lost its certificate with the old volume. Told to the orchestrator, which
    /// replaces the daemon.
    fn enrollment_on_new_volume<'a>(
        &'a self,
        daemon_id: &'a str,
    ) -> BoxFuture<'a, Result<TokenAnswer, Unavailable>> {
        self.enrollment(daemon_id)
    }
}

/// `POST <base>/listener/v1/enrollment` with the bearer credential, trusting only the
/// orchestrator CA.
pub struct HttpTokens {
    base: String,
    credential_file: std::path::PathBuf,
    agent: ureq::Agent,
}

impl HttpTokens {
    /// A client for `base`, reading the credential from `credential_file` at each call.
    pub fn new(base: &str, credential_file: std::path::PathBuf, ca_pem: Option<&[u8]>) -> Self {
        let mut config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(std::time::Duration::from_secs(10)));
        if let Some(pem) = ca_pem {
            let certs: Vec<_> = ureq::tls::parse_pem(pem)
                .filter_map(|item| match item {
                    Ok(ureq::tls::PemItem::Certificate(cert)) => Some(cert),
                    _ => None,
                })
                .collect();
            config = config.tls_config(
                ureq::tls::TlsConfig::builder()
                    .root_certs(ureq::tls::RootCerts::Specific(std::sync::Arc::new(certs)))
                    .build(),
            );
        }
        Self {
            base: base.trim_end_matches('/').to_owned(),
            credential_file,
            agent: config.build().new_agent(),
        }
    }

    fn call(&self, daemon_id: &str, new_volume: bool) -> Result<TokenAnswer, Unavailable> {
        let credential = std::fs::read_to_string(&self.credential_file).map_err(|_| Unavailable)?;
        let mut response = self
            .agent
            .post(format!("{}/listener/v1/enrollment", self.base))
            .header("Authorization", format!("Bearer {}", credential.trim()))
            .header("Content-Type", "application/json")
            .send(serde_json::json!({ "daemonId": daemon_id, "newVolume": new_volume }).to_string())
            .map_err(|_| Unavailable)?;
        match response.status().as_u16() {
            200 => {
                let text = response
                    .body_mut()
                    .read_to_string()
                    .map_err(|_| Unavailable)?;
                let body: serde_json::Value =
                    serde_json::from_str(&text).map_err(|_| Unavailable)?;
                let field = |k: &str| body[k].as_str().map(str::to_owned).ok_or(Unavailable);
                Ok(TokenAnswer::Grant {
                    enroll_url: field("enrollUrl")?,
                    ca_sha256: field("caSha256")?,
                    token: field("token")?,
                })
            }
            409 => Ok(TokenAnswer::AlreadyEnrolled),
            _ => Err(Unavailable),
        }
    }
}

impl HttpTokens {
    fn ask<'a>(
        &'a self,
        daemon_id: &'a str,
        new_volume: bool,
    ) -> BoxFuture<'a, Result<TokenAnswer, Unavailable>> {
        Box::pin(async move {
            let id = daemon_id.to_owned();
            let this = HttpTokens {
                base: self.base.clone(),
                credential_file: self.credential_file.clone(),
                agent: self.agent.clone(),
            };
            tokio::task::spawn_blocking(move || this.call(&id, new_volume))
                .await
                .unwrap_or(Err(Unavailable))
        })
    }
}

impl TokenSource for HttpTokens {
    fn enrollment<'a>(
        &'a self,
        daemon_id: &'a str,
    ) -> BoxFuture<'a, Result<TokenAnswer, Unavailable>> {
        self.ask(daemon_id, false)
    }

    fn enrollment_on_new_volume<'a>(
        &'a self,
        daemon_id: &'a str,
    ) -> BoxFuture<'a, Result<TokenAnswer, Unavailable>> {
        self.ask(daemon_id, true)
    }
}
