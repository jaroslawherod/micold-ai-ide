//! `micold-daemon edge`: the customer-side tunnel client (#2051, FR-002, FR-012). It enrolls like a
//! daemon with the one-time token the chart mounts, then dials the control site over mutual TLS
//! with the daemon link ([`crate::orchestrator_link`]), announcing `edge-mcp` under the edge's name.
//! It listens on nothing (SC-001).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use micold_core::edge::EdgeName;
use micold_core::orchestrator::announce::EDGE_MCP;

use crate::enroll::{enroll, EnrollArgs};
use crate::orchestrator_link::{announcement, edge_frame, spawn_edge, EdgeLink};
use micold_core::edge::frame::McpFrame;
use std::collections::HashMap;
use std::sync::Mutex;
use upstream::Upstreams;

pub mod upstream;

const USAGE: &str = "usage: micold-daemon edge --token-file FILE [--state-dir DIR]\n\
environment: MICOLD_EDGE_NAME, MICOLD_EDGE_LINK_URL, MICOLD_EDGE_ENROLL_URL, MICOLD_EDGE_CA_SHA256";

/// What `micold-daemon edge` was asked, from its arguments and environment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EdgeArgs {
    /// The edge's name, which is also its link id.
    pub name: EdgeName,
    /// The enrollment token file.
    pub token_file: PathBuf,
    /// Where the key, certificate and CA are kept.
    pub state_dir: PathBuf,
    /// The control site's link URL.
    pub link_url: String,
    /// The control site's enrollment URL.
    pub enroll_url: String,
    /// The CA's SHA-256, lower-case hex.
    pub ca_sha256: String,
    /// The pod's MCP servers, `name=url` comma-separated (`MICOLD_EDGE_UPSTREAMS`).
    pub upstreams: String,
    /// The limit of one call to an MCP server (`MICOLD_EDGE_CALL_TIMEOUT_SECONDS`).
    pub call_timeout: Duration,
}

impl EdgeArgs {
    /// Parse `args` (after `edge`), reading the rest from `env`.
    pub fn parse(args: &[OsString], env: &dyn Fn(&str) -> Option<String>) -> Result<Self, String> {
        let (mut token, mut state) = (None, None);
        let mut rest = args.iter();
        while let Some(arg) = rest.next() {
            let text = arg.to_string_lossy().into_owned();
            let (name, inline) = match text.split_once('=') {
                Some((name, value)) => (name.to_owned(), Some(value.to_owned())),
                None => (text, None),
            };
            let value = match inline {
                Some(value) => value,
                None => rest
                    .next()
                    .map(|v| v.to_string_lossy().into_owned())
                    .ok_or_else(|| format!("{name} needs a value\n{USAGE}"))?,
            };
            match name.as_str() {
                "--token-file" => token = Some(PathBuf::from(value)),
                "--state-dir" => state = Some(PathBuf::from(value)),
                other => return Err(format!("unknown argument {other:?}\n{USAGE}")),
            }
        }
        let need = |key: &str| {
            env(key)
                .filter(|v| !v.is_empty())
                .ok_or_else(|| format!("{key} is not set\n{USAGE}"))
        };
        Ok(Self {
            name: need("MICOLD_EDGE_NAME")?
                .parse()
                .map_err(|e| format!("MICOLD_EDGE_NAME: {e}"))?,
            token_file: token.ok_or_else(|| format!("--token-file is required\n{USAGE}"))?,
            state_dir: state.unwrap_or_else(|| PathBuf::from("/var/lib/micold/edge")),
            link_url: need("MICOLD_EDGE_LINK_URL")?,
            enroll_url: need("MICOLD_EDGE_ENROLL_URL")?,
            ca_sha256: need("MICOLD_EDGE_CA_SHA256")?.to_ascii_lowercase(),
            upstreams: env("MICOLD_EDGE_UPSTREAMS").unwrap_or_default(),
            call_timeout: env("MICOLD_EDGE_CALL_TIMEOUT_SECONDS")
                .and_then(|v| v.parse().ok())
                .filter(|secs| *secs > 0)
                .map_or(upstream::DEFAULT_CALL_TIMEOUT, Duration::from_secs),
        })
    }

    fn enroll_args(&self) -> EnrollArgs {
        EnrollArgs {
            token_file: self.token_file.clone(),
            ca_file: None,
            ca_sha256: Some(self.ca_sha256.clone()),
            enroll_url: self.enroll_url.clone(),
            key_file: self.state_dir.join("edge.key"),
            cert_file: self.state_dir.join("edge.crt"),
            ca_out: self.state_dir.join("ca.crt"),
        }
    }

    /// The `daemon.toml` the link of this edge runs from.
    pub fn config_text(&self) -> String {
        let enroll = self.enroll_args();
        format!(
            "schema = 1\n[daemon]\nname = {name:?}\nid = {name:?}\nkind = \"host\"\n\
             [orchestrator]\nurl = {url:?}\nca_file = {ca:?}\ncert_file = {cert:?}\nkey_file = {key:?}\n",
            name = self.name.as_str(),
            url = self.link_url,
            ca = enroll.ca_out.display().to_string(),
            cert = enroll.cert_file.display().to_string(),
            key = enroll.key_file.display().to_string(),
        )
    }
}

/// Enroll unless the key and certificate are already here (a restart of the container keeps them;
/// the token works once).
pub async fn ensure_enrolled(args: &EdgeArgs) -> Result<(), String> {
    let enroll_args = args.enroll_args();
    if Path::new(&enroll_args.key_file).exists() && Path::new(&enroll_args.cert_file).exists() {
        return Ok(());
    }
    std::fs::create_dir_all(&args.state_dir)
        .map_err(|e| format!("cannot create {}: {e}", args.state_dir.display()))?;
    let enrolled = enroll(&enroll_args).await.map_err(|e| e.to_string())?;
    if enrolled.daemon_id != args.name.as_str() {
        return Err(format!(
            "the token enrolled {:?}, not this edge {:?}: it was minted for another name",
            enrolled.daemon_id,
            args.name.as_str()
        ));
    }
    Ok(())
}

/// Enroll if needed, then keep the link to the control site up until it ends.
pub async fn run(args: EdgeArgs) -> Result<(), String> {
    ensure_enrolled(&args).await?;
    let config = micold_core::daemon_config::parse(&args.config_text(), "edge")
        .map_err(|errors| format!("edge configuration: {errors:?}"))?;
    let config = Arc::new(config);
    let mut announced = announcement(&config);
    announced.capabilities.insert(EDGE_MCP.to_owned());
    let servers = upstream::parse_servers(&args.upstreams)?;
    let hook = frame_handler(Upstreams::new(servers, args.call_timeout));
    let link = spawn_edge(&config, announced, hook)
        .ok_or_else(|| "the edge has no link to dial".to_owned())?;
    while !link.is_finished() {
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    Err("the link task ended".to_owned())
}

/// The link's frame hook: each `Request` runs against its MCP server on a task of its own and its
/// answer goes back as a `Response` or `Error`; a `Cancel` stops the call.
pub fn frame_handler(upstreams: Arc<Upstreams>) -> EdgeLink {
    let running: Arc<Mutex<HashMap<u64, tokio::task::AbortHandle>>> = Arc::default();
    Arc::new(move |frame, out| match frame {
        McpFrame::Request {
            call_id,
            server,
            json,
        } => {
            let (upstreams, table) = (Arc::clone(&upstreams), Arc::clone(&running));
            let mut calls = running.lock().expect("calls lock");
            let task = tokio::spawn(async move {
                let reply = match upstreams.call(server, json).await {
                    Ok(json) => McpFrame::Response { call_id, json },
                    Err((code, message)) => McpFrame::Error {
                        call_id,
                        code,
                        message,
                    },
                };
                table.lock().expect("calls lock").remove(&call_id);
                let _ = out.send(edge_frame(reply.bounded())).await;
            });
            calls.insert(call_id, task.abort_handle());
        }
        McpFrame::Cancel { call_id } => {
            if let Some(task) = running.lock().expect("calls lock").remove(&call_id) {
                task.abort();
            }
        }
        McpFrame::Response { .. } | McpFrame::Error { .. } => {}
    })
}

/// The subcommand's entry point: its exit status.
pub fn main(args: &[OsString]) -> i32 {
    main_with(args, &|key| std::env::var(key).ok())
}

/// [`main`] with the environment given, so a test can drive it.
pub fn main_with(args: &[OsString], env: &dyn Fn(&str) -> Option<String>) -> i32 {
    let args = match EdgeArgs::parse(args, env) {
        Ok(args) => args,
        Err(message) => {
            eprintln!("micold-daemon: edge: {message}");
            return 2;
        }
    };
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_writer(std::io::stderr)
        .try_init();
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(e) => {
            eprintln!("micold-daemon: edge: {e}");
            return 1;
        }
    };
    match runtime.block_on(run(args)) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("micold-daemon: edge: {e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(key: &str) -> Option<String> {
        Some(
            match key {
                "MICOLD_EDGE_NAME" => "acme",
                "MICOLD_EDGE_LINK_URL" => "https://orch:8443",
                "MICOLD_EDGE_ENROLL_URL" => "https://orch:8444/v1/enroll",
                "MICOLD_EDGE_CA_SHA256" => "AB",
                _ => return None,
            }
            .to_owned(),
        )
    }

    #[test]
    fn the_arguments_and_environment_make_the_config_of_a_link() {
        let args = EdgeArgs::parse(&["--token-file=/t".into()], &env).unwrap();
        assert_eq!(args.name.as_str(), "acme");
        assert_eq!(args.ca_sha256, "ab");
        let config = micold_core::daemon_config::parse(&args.config_text(), "edge").unwrap();
        assert_eq!(config.wire_id().as_str(), "acme");
        let o = config.orchestrator.unwrap();
        assert_eq!(o.url.as_deref(), Some("https://orch:8443"));
    }

    #[test]
    fn a_missing_token_file_or_name_is_refused() {
        assert!(EdgeArgs::parse(&[], &env).is_err());
        assert!(EdgeArgs::parse(&["--token-file=/t".into()], &|_| None).is_err());
    }
}
