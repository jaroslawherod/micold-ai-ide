//! `micold-daemon enroll` (#1729, FR-003, FR-010, FR-017): enroll this daemon with a one-time
//! token. The daemon generates its key here, sends only a CSR and the token, checks the server
//! against the pinned CA (a file, or the SHA-256 of the CA certificate on first contact) and
//! writes the key (0600), the certificate and, when it was given only a fingerprint, the CA
//! certificate. Nothing but the CSR and the token leaves the machine; the private key never does.
//!
//! The command prints the `[orchestrator]` table for `daemon.toml`, with a comment naming the `[daemon] id` to set, on stdout and every message on
//! stderr; neither carries the token or the key.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use micold_core::platform::owner_only;
use rcgen::{CertificateParams, DistinguishedName, KeyPair, PKCS_ECDSA_P256_SHA256};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::WebPkiServerVerifier;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, RootCertStore, SignatureScheme};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio_rustls::TlsConnector;
use x509_parser::prelude::{FromDer, X509Certificate};

use crate::fleet::carrier::tls_files::ring_provider;
use crate::fleet::carrier::url_host;
use crate::fleet::orchestrator_link::renew::LinkCert;

/// The enrollment path appended to a URL that has none.
const ENROLL_PATH: &str = "/v1/enroll";
/// The path a daemon whose certificate expired comes back through (#3064), on the same listener.
pub const REENROLL_PATH: &str = "/v1/re-enroll";
/// The longest reply read.
const MAX_REPLY: usize = 64 * 1024;
/// The whole exchange, handshake included.
const TIMEOUT: Duration = Duration::from_secs(30);

/// What `micold-daemon enroll` was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnrollArgs {
    /// The file holding the token.
    pub token_file: PathBuf,
    /// The CA certificate to pin.
    pub ca_file: Option<PathBuf>,
    /// The SHA-256 of the CA certificate to pin, lower-case hex.
    pub ca_sha256: Option<String>,
    /// The enrollment endpoint.
    pub enroll_url: String,
    /// The key file to write.
    pub key_file: PathBuf,
    /// The certificate file to write.
    pub cert_file: PathBuf,
    /// Where the CA certificate is written when only a fingerprint was given.
    pub ca_out: PathBuf,
}

/// Why enrolling failed. The text names no token and no key.
#[derive(Debug)]
pub struct EnrollFailure(pub String);

impl std::fmt::Display for EnrollFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for EnrollFailure {}

fn fail<T>(message: impl Into<String>) -> Result<T, EnrollFailure> {
    Err(EnrollFailure(message.into()))
}

const USAGE: &str = "usage: micold-daemon enroll --token-file FILE (--ca-file FILE | --ca-sha256 HEX) \\
--enroll-url https://HOST[:PORT][/v1/enroll] [--out-dir DIR] [--key-file FILE] [--cert-file FILE] [--ca-out FILE]";

impl EnrollArgs {
    /// Parse the arguments after `enroll`; `default_dir` is where the files go without `--out-dir`.
    pub fn parse(args: &[OsString], default_dir: &Path) -> Result<Self, String> {
        let (mut token, mut ca_file, mut pin, mut url) = (None, None, None, None);
        let (mut out_dir, mut key, mut cert, mut ca_out) = (None, None, None, None);
        let mut rest = args.iter();
        while let Some(arg) = rest.next() {
            let name = arg.to_string_lossy().into_owned();
            let mut value = || {
                rest.next()
                    .map(|value| value.to_string_lossy().into_owned())
                    .filter(|value| !value.is_empty())
                    .ok_or_else(|| format!("{name} needs a value\n{USAGE}"))
            };
            match name.as_str() {
                "--token-file" => token = Some(PathBuf::from(value()?)),
                "--ca-file" => ca_file = Some(PathBuf::from(value()?)),
                "--ca-sha256" => pin = Some(value()?.to_ascii_lowercase()),
                "--enroll-url" => url = Some(value()?),
                "--out-dir" => out_dir = Some(PathBuf::from(value()?)),
                "--key-file" => key = Some(PathBuf::from(value()?)),
                "--cert-file" => cert = Some(PathBuf::from(value()?)),
                "--ca-out" => ca_out = Some(PathBuf::from(value()?)),
                other => return Err(format!("unknown argument {other:?}\n{USAGE}")),
            }
        }
        let token_file = token.ok_or_else(|| format!("--token-file is required\n{USAGE}"))?;
        let enroll_url = url.ok_or_else(|| format!("--enroll-url is required\n{USAGE}"))?;
        if ca_file.is_none() && pin.is_none() {
            return Err(format!(
                "give the CA to trust: --ca-file or --ca-sha256, so the server is verified\n{USAGE}"
            ));
        }
        if let Some(pin) = &pin {
            let valid = pin.len() == 64 && pin.bytes().all(|b| b.is_ascii_hexdigit());
            if !valid {
                return Err("--ca-sha256 is 64 hexadecimal characters".to_owned());
            }
        }
        if url_host(&enroll_url).is_none() {
            return Err("--enroll-url must be an https:// URL with a host".to_owned());
        }
        let dir = out_dir.unwrap_or_else(|| default_dir.to_path_buf());
        Ok(Self {
            token_file,
            ca_file,
            ca_sha256: pin,
            enroll_url,
            key_file: key.unwrap_or_else(|| dir.join("daemon.key")),
            cert_file: cert.unwrap_or_else(|| dir.join("daemon.crt")),
            ca_out: ca_out.unwrap_or_else(|| dir.join("ca.crt")),
        })
    }
}

/// What a successful enrollment wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Enrolled {
    /// The id the orchestrator gave this daemon.
    pub daemon_id: String,
    /// The CA certificate file the `[orchestrator]` table points at.
    pub ca_file: PathBuf,
    /// Unix seconds the certificate expires.
    pub not_after: u64,
}

#[derive(Deserialize)]
struct Reply {
    daemon_id: String,
    certificate_pem: String,
    ca_pem: String,
    ca_sha256: String,
    #[allow(dead_code)]
    not_before: u64,
    not_after: u64,
}

#[derive(Deserialize)]
struct ErrorReply {
    error: String,
}

/// The request body: the token and the CSR, nothing else.
pub fn request_body(token: &str, csr_pem: &str) -> String {
    serde_json::json!({ "token": token, "csr_pem": csr_pem }).to_string()
}

fn der_of(pem: &str) -> Option<Vec<u8>> {
    x509_parser::pem::parse_x509_pem(pem.as_bytes())
        .ok()
        .map(|(_, pem)| pem.contents)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Trusts a server whose chain ends at the pinned CA: the CA certificate of a file, or the last
/// certificate the server sends when its SHA-256 is the pinned fingerprint.
#[derive(Debug)]
struct PinnedVerifier {
    roots: Option<Arc<RootCertStore>>,
    pin: Option<String>,
    provider: Arc<rustls::crypto::CryptoProvider>,
}

impl PinnedVerifier {
    fn webpki(
        &self,
        roots: Arc<RootCertStore>,
    ) -> Result<Arc<WebPkiServerVerifier>, rustls::Error> {
        WebPkiServerVerifier::builder_with_provider(roots, Arc::clone(&self.provider))
            .build()
            .map_err(|e| rustls::Error::General(e.to_string()))
    }
}

impl ServerCertVerifier for PinnedVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        if let Some(roots) = &self.roots {
            return self.webpki(Arc::clone(roots))?.verify_server_cert(
                end_entity,
                intermediates,
                server_name,
                ocsp_response,
                now,
            );
        }
        let (Some(pin), Some((root, middle))) = (&self.pin, intermediates.split_last()) else {
            return Err(rustls::Error::General(
                "the server sent no CA certificate to check against the pinned fingerprint"
                    .to_owned(),
            ));
        };
        if hex(&Sha256::digest(root.as_ref())) != *pin {
            return Err(rustls::Error::General(
                "the server's CA is not the pinned one (SHA-256 differs)".to_owned(),
            ));
        }
        let mut roots = RootCertStore::empty();
        roots
            .add(root.clone())
            .map_err(|e| rustls::Error::General(e.to_string()))?;
        self.webpki(Arc::new(roots))?.verify_server_cert(
            end_entity,
            middle,
            server_name,
            ocsp_response,
            now,
        )
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

fn connector(ca_file: Option<&Path>, pin: Option<&str>) -> Result<TlsConnector, EnrollFailure> {
    let provider = ring_provider();
    let roots = match ca_file {
        Some(path) => {
            let text = std::fs::read_to_string(path).map_err(|e| {
                EnrollFailure(format!("cannot read the CA file {}: {e}", path.display()))
            })?;
            let der = der_of(&text).ok_or_else(|| {
                EnrollFailure(format!("{} holds no PEM certificate", path.display()))
            })?;
            if let Some(pin) = pin {
                if hex(&Sha256::digest(&der)) != pin {
                    return fail("the CA file does not match --ca-sha256");
                }
            }
            let mut store = RootCertStore::empty();
            store
                .add(CertificateDer::from(der))
                .map_err(|e| EnrollFailure(format!("the CA file is not a certificate: {e}")))?;
            Some(Arc::new(store))
        }
        None => None,
    };
    let verifier = PinnedVerifier {
        roots,
        pin: pin.map(str::to_owned),
        provider: Arc::clone(&provider),
    };
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| EnrollFailure(e.to_string()))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_no_client_auth();
    Ok(TlsConnector::from(Arc::new(config)))
}

/// `https://host[:port][/path]` as (host, port, path).
fn split_url(url: &str) -> Result<(String, u16, String), EnrollFailure> {
    let host = url_host(url).ok_or_else(|| EnrollFailure("--enroll-url has no host".to_owned()))?;
    let rest = &url["https://".len()..];
    let (authority, path) = match rest.find(['/', '?', '#']) {
        Some(at) => (&rest[..at], rest[at..].to_owned()),
        None => (rest, ENROLL_PATH.to_owned()),
    };
    let port = match authority.rsplit_once(':') {
        Some((_, port)) if !port.ends_with(']') => port
            .parse()
            .map_err(|_| EnrollFailure("--enroll-url has a bad port".to_owned()))?,
        _ => 443,
    };
    let path = if path == "/" {
        ENROLL_PATH.to_owned()
    } else {
        path
    };
    Ok((host, port, path))
}

async fn post(
    connector: TlsConnector,
    (host, port, path): (String, u16, String),
    body: &str,
) -> Result<(u16, String), EnrollFailure> {
    let name = ServerName::try_from(host.clone())
        .map_err(|_| EnrollFailure(format!("{host:?} is not a valid server name")))?;
    let tcp = tokio::net::TcpStream::connect((host.as_str(), port))
        .await
        .map_err(|e| EnrollFailure(format!("cannot reach {host}:{port}: {e}")))?;
    let mut tls = connector.connect(name, tcp).await.map_err(|e| {
        EnrollFailure(format!(
            "the server was not verified against the pinned CA: {e}"
        ))
    })?;
    let head = format!(
        "POST {path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let io_error = |e: io::Error| EnrollFailure(format!("the enrollment exchange failed: {e}"));
    tls.write_all(head.as_bytes()).await.map_err(io_error)?;
    tls.write_all(body.as_bytes()).await.map_err(io_error)?;
    let mut reply = Vec::new();
    (&mut tls)
        .take(MAX_REPLY as u64)
        .read_to_end(&mut reply)
        .await
        .map_err(io_error)?;
    let text = String::from_utf8_lossy(&reply).into_owned();
    let status = text
        .split(' ')
        .nth(1)
        .and_then(|status| status.parse().ok())
        .ok_or_else(|| EnrollFailure("the server's reply is not HTTP".to_owned()))?;
    let body = text
        .split_once("\r\n\r\n")
        .map(|(_, body)| body.to_owned())
        .unwrap_or_default();
    Ok((status, body))
}

/// `body` sent to `to` within [`TIMEOUT`], and the reply when it is a certificate.
async fn exchange(
    connector: TlsConnector,
    to: (String, u16, String),
    body: &str,
) -> Result<Reply, EnrollFailure> {
    let (status, body) = tokio::time::timeout(TIMEOUT, post(connector, to, body))
        .await
        .map_err(|_| EnrollFailure("the enrollment timed out".to_owned()))??;
    if status != 200 {
        let why = serde_json::from_str::<ErrorReply>(&body)
            .map_or_else(|_| format!("HTTP {status}"), |reply| reply.error);
        return fail(format!("the orchestrator refused the enrollment: {why}"));
    }
    serde_json::from_str(&body)
        .map_err(|_| EnrollFailure("the orchestrator's reply is not understood".to_owned()))
}

/// Come back after `cert` expired while this daemon was off (#3064): prove the expired key, get a
/// certificate for a fresh one at `enroll_url`'s listener, and replace the files. The orchestrator
/// grants it only to a daemon it provisioned and did not revoke.
pub async fn re_enroll(
    enroll_url: &str,
    ca_file: &Path,
    cert: &LinkCert,
) -> Result<(), EnrollFailure> {
    let failed = |e: io::Error| EnrollFailure(e.to_string());
    let (host, port, _) = split_url(enroll_url)?;
    let (key, csr) = LinkCert::new_request().map_err(failed)?;
    let signed_at = crate::fleet::orchestrator_link::unix_now();
    let body = serde_json::json!({
        "certificate_pem": cert.certificate_pem(),
        "csr_pem": csr,
        "signed_at": signed_at,
        "signature": cert.sign_return(&csr, signed_at).map_err(failed)?,
    });
    let to = (host, port, REENROLL_PATH.to_owned());
    let reply = exchange(connector(Some(ca_file), None)?, to, &body.to_string()).await?;
    cert.accept(&key, &reply.certificate_pem).map_err(failed)
}

/// Enroll: generate the key, send the CSR and token, check what comes back, write the files.
pub async fn enroll(args: &EnrollArgs) -> Result<Enrolled, EnrollFailure> {
    let token = std::fs::read_to_string(&args.token_file).map_err(|e| {
        EnrollFailure(format!(
            "cannot read the token file {}: {e}",
            args.token_file.display()
        ))
    })?;
    let token = token.trim();
    if token.is_empty() {
        return fail(format!(
            "the token file {} is empty",
            args.token_file.display()
        ));
    }
    // The key is made here and stays here (FR-003): only the CSR it signed is sent.
    let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256)
        .map_err(|e| EnrollFailure(format!("cannot generate a key: {e}")))?;
    let mut params =
        CertificateParams::new(Vec::<String>::new()).map_err(|e| EnrollFailure(e.to_string()))?;
    params.distinguished_name = DistinguishedName::new();
    let csr = params
        .serialize_request(&key)
        .and_then(|csr| csr.pem())
        .map_err(|e| EnrollFailure(format!("cannot build a CSR: {e}")))?;
    let connector = connector(args.ca_file.as_deref(), args.ca_sha256.as_deref())?;
    let to = split_url(&args.enroll_url)?;
    let reply = exchange(connector, to, &request_body(token, &csr)).await?;
    check_reply(args, &key, &reply)?;
    let write = |path: &Path, bytes: &[u8]| -> Result<(), EnrollFailure> {
        let dir = path
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let file = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| EnrollFailure(format!("{} is not a file path", path.display())))?;
        owner_only::write(dir, file, bytes)
            .map(drop)
            .map_err(|e| EnrollFailure(format!("cannot write {}: {e}", path.display())))
    };
    write(&args.key_file, key.serialize_pem().as_bytes())?;
    write(&args.cert_file, reply.certificate_pem.as_bytes())?;
    let ca_file = match &args.ca_file {
        Some(path) => path.clone(),
        None => {
            write(&args.ca_out, reply.ca_pem.as_bytes())?;
            args.ca_out.clone()
        }
    };
    Ok(Enrolled {
        daemon_id: reply.daemon_id,
        ca_file,
        not_after: reply.not_after,
    })
}

/// What the reply must satisfy before anything is written: the CA is the pinned one and the
/// certificate chains to it and is for our key.
fn check_reply(args: &EnrollArgs, key: &KeyPair, reply: &Reply) -> Result<(), EnrollFailure> {
    let ca_der = der_of(&reply.ca_pem)
        .ok_or_else(|| EnrollFailure("the reply's CA is not a certificate".to_owned()))?;
    let fingerprint = hex(&Sha256::digest(&ca_der));
    if fingerprint != reply.ca_sha256 {
        return fail("the reply's CA does not hash to its own fingerprint");
    }
    if args
        .ca_sha256
        .as_ref()
        .is_some_and(|pin| *pin != fingerprint)
    {
        return fail("the reply's CA is not the pinned one");
    }
    if let Some(path) = &args.ca_file {
        let pinned = std::fs::read_to_string(path)
            .ok()
            .and_then(|text| der_of(&text));
        if pinned.as_deref() != Some(ca_der.as_slice()) {
            return fail("the reply's CA is not the one in the CA file");
        }
    }
    let cert_der = der_of(&reply.certificate_pem)
        .ok_or_else(|| EnrollFailure("the reply's certificate is not a certificate".to_owned()))?;
    let (_, cert) = X509Certificate::from_der(&cert_der)
        .map_err(|_| EnrollFailure("the reply's certificate does not parse".to_owned()))?;
    let (_, ca) = X509Certificate::from_der(&ca_der)
        .map_err(|_| EnrollFailure("the reply's CA does not parse".to_owned()))?;
    cert.verify_signature(Some(ca.public_key())).map_err(|_| {
        EnrollFailure("the reply's certificate does not chain to its CA".to_owned())
    })?;
    if cert.public_key().subject_public_key.data.as_ref() != key.public_key_raw() {
        return fail("the reply's certificate is not for this daemon's key");
    }
    Ok(())
}

/// The `[orchestrator]` table the enrolled daemon runs with, and a comment naming the
/// `[daemon] id` to set.
pub fn config_snippet(args: &EnrollArgs, enrolled: &Enrolled) -> String {
    let origin = {
        let rest = &args.enroll_url["https://".len()..];
        let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
        format!("https://{authority}")
    };
    format!(
        "# Enrolled as daemon id {id}; the certificate expires at Unix time {expires}.\n\
         # Also set `id = \"{id}\"` in your existing [daemon] table: the orchestrator refuses a\n\
         # daemon that announces another id.\n\
         [orchestrator]\nurl = \"{origin}\"\nca_file = \"{ca}\"\ncert_file = \"{cert}\"\nkey_file = \"{key}\"\n",
        id = enrolled.daemon_id,
        expires = enrolled.not_after,
        ca = enrolled.ca_file.display(),
        cert = args.cert_file.display(),
        key = args.key_file.display(),
    )
}

/// The subcommand's entry point: its exit status.
pub fn main(args: &[OsString]) -> i32 {
    let default_dir = micold_core::platform::paths::data_dir()
        .map_or_else(|| PathBuf::from("."), |dir| dir.join("enrollment"));
    let args = match EnrollArgs::parse(args, &default_dir) {
        Ok(args) => args,
        Err(message) => {
            eprintln!("micold-daemon: enroll: {message}");
            return 2;
        }
    };
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(e) => {
            eprintln!("micold-daemon: enroll: {e}");
            return 1;
        }
    };
    match runtime.block_on(enroll(&args)) {
        Ok(enrolled) => {
            print!("{}", config_snippet(&args, &enrolled));
            0
        }
        Err(e) => {
            eprintln!("micold-daemon: enroll: {e}");
            1
        }
    }
}
