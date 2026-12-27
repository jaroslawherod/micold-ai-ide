//! The daemon listener (#2689, research D4): watches `DaemonInstance` resources and makes each
//! coordinator's pod, volume and Secrets from its `DaemonTemplate`, repairs drift and releases
//! everything on delete. Decisions are `micold_core::fleet::daemon_instance::reconcile::plan`; this module
//! only reads the cluster and executes the actions.

pub mod executor;
pub mod lease;
pub mod run;
pub mod store;
pub mod token_client;

use std::sync::Arc;

use futures_util::StreamExt;
use kube::runtime::WatchStreamExt;

/// The listener's settings, from the environment the chart sets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListenerConfig {
    /// `MICOLD_LISTENER_NAMESPACE`: the sessions namespace.
    pub namespace: String,
    /// `MICOLD_LISTENER_ADVERTISE_URL`: the URL the daemon dials.
    pub advertise_url: String,
    /// `MICOLD_LISTENER_HELPER_IMAGE`: the init containers' image.
    pub helper_image: String,
    /// `MICOLD_LISTENER_ORCHESTRATOR_URL`: the orchestrator enrollment URL.
    pub orchestrator_url: String,
    /// `MICOLD_LISTENER_CREDENTIAL_FILE`: the bearer credential.
    pub credential_file: String,
    /// `MICOLD_LISTENER_CA_FILE`: the orchestrator CA, optional.
    pub ca_file: Option<String>,
    /// `MICOLD_LISTENER_LEASE`: the Lease name.
    pub lease: String,
    /// `POD_NAME`: this replica's identity.
    pub identity: String,
    /// `MICOLD_LISTENER_VOLUMES_PERSIST=true` (the local stack, BUG-2829): a claim made again may
    /// find the old directory of its instance, so it is not taken for an emptied volume.
    pub volumes_persist: bool,
}

impl ListenerConfig {
    /// Reads the settings through `env`; the error names every missing variable.
    pub fn from_env(env: &dyn Fn(&str) -> Option<String>) -> Result<Self, String> {
        let mut missing = Vec::new();
        let mut need = |key: &str| {
            env(key).filter(|v| !v.is_empty()).unwrap_or_else(|| {
                missing.push(key.to_owned());
                String::new()
            })
        };
        let config = Self {
            namespace: need("MICOLD_LISTENER_NAMESPACE"),
            advertise_url: need("MICOLD_LISTENER_ADVERTISE_URL"),
            helper_image: need("MICOLD_LISTENER_HELPER_IMAGE"),
            orchestrator_url: need("MICOLD_LISTENER_ORCHESTRATOR_URL"),
            credential_file: need("MICOLD_LISTENER_CREDENTIAL_FILE"),
            identity: need("POD_NAME"),
            volumes_persist: env("MICOLD_LISTENER_VOLUMES_PERSIST").is_some_and(|v| v == "true"),
            ca_file: env("MICOLD_LISTENER_CA_FILE").filter(|v| !v.is_empty()),
            lease: env("MICOLD_LISTENER_LEASE")
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| "micold-listener".into()),
        };
        if missing.is_empty() {
            Ok(config)
        } else {
            Err(format!("missing {}", missing.join(", ")))
        }
    }
}

fn wall_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// `micold-daemon listener`: runs until killed.
pub fn main() -> std::io::Result<()> {
    let invalid = |m: String| std::io::Error::new(std::io::ErrorKind::InvalidInput, m);
    micold_daemon::fleet::carrier::tls_files::install_process_provider();
    let config = ListenerConfig::from_env(&|k| std::env::var(k).ok()).map_err(invalid)?;
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_writer(std::io::stderr)
        .try_init();
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(serve(config))
}

async fn serve(config: ListenerConfig) -> std::io::Result<()> {
    let other = |m: String| std::io::Error::other(m);
    let client = kube::Client::try_default()
        .await
        .map_err(|e| other(format!("kube client: {e}")))?;
    let cluster =
        crate::fleet::provisioning::cluster_rest::RestCluster::in_cluster(&config.namespace)
            .ok_or_else(|| other("no in-cluster ServiceAccount".into()))?;
    let ca = match &config.ca_file {
        Some(path) => Some(std::fs::read(path)?),
        None => None,
    };
    let tokens = token_client::HttpTokens::new(
        &config.orchestrator_url,
        config.credential_file.clone().into(),
        ca.as_deref(),
    );
    let wake = Arc::new(tokio::sync::Notify::new());
    // An instance, a template or a project's values wake a pass; a pass reconciles every instance, so
    // an edit reaches every instance that names it. A kind that cannot be watched (its CRD is not
    // applied yet) is asked for again more and more slowly, not at once for ever.
    for watched in [
        store::instances_api(client.clone(), &config.namespace),
        store::templates_api(client.clone(), &config.namespace),
        store::settings_api(client.clone(), &config.namespace),
    ] {
        let notify = wake.clone();
        tokio::spawn(async move {
            let mut events =
                kube::runtime::watcher(watched, kube::runtime::watcher::Config::default())
                    .default_backoff()
                    .boxed();
            while let Some(event) = events.next().await {
                if event.is_ok() {
                    notify.notify_one();
                }
            }
        });
    }
    let listener = run::Listener {
        exec: executor::Executor {
            store: Arc::new(store::KubeStore::new(client.clone(), &config.namespace)),
            cluster: Arc::new(cluster),
            tokens: Arc::new(tokens),
            namespace: config.namespace.clone(),
            advertise_url: config.advertise_url,
            enroll_url: format!(
                "{}/v1/enroll",
                config.orchestrator_url.trim_end_matches('/')
            ),
            helper_image: config.helper_image,
            volumes_persist: config.volumes_persist,
            wall_secs,
        },
        lease: Arc::new(lease::KubeLease::new(
            client,
            &config.namespace,
            &config.lease,
        )),
        identity: config.identity,
        wake,
    };
    listener.run().await;
    Ok(())
}
