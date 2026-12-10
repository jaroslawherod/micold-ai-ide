//! The container kind (#1957, contracts/provisioner.md *Per kind*): a daemon in a container the
//! orchestrator creates through the host's runtime (`sandbox::cli::CliRuntime`). A start acquires
//! the image, creates and starts the container, runs the shared sequence over its loopback SSH
//! port, starts the daemon detached with an enrollment token and waits for it to link. Stop and
//! remove are not supported yet (M5).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures_util::future::BoxFuture;
use micold_core::orchestrator::provisioning::container::{
    advertise_url, image_choice, mounts_of, profile_of, ImageRefusal, SSH_HOST,
};
use micold_core::orchestrator::provisioning::{FieldError, KindSettings, ProvisionKind};
use micold_core::provision::attempt::CancelToken;
use micold_core::provision::failure::{FailureCause, ProvisionFailure, Step};
use micold_core::provision::keys::DaemonKeys;
use micold_core::provision::{
    self, AiCliTable, ConfigDelivery, Egress, LinkedStart, Ownership, ProvisionEvent,
    ProvisionTarget, StepBounds,
};
use micold_core::sandbox::runtime::{ContainerId, ContainerRuntime, RuntimeError, RuntimeKind};
use micold_core::sandbox::{DeliveryMount, SandboxSpec, SANDBOX_HOME_DIR, STATE_CONTAINER_DIR};
use micold_core::ssh::argv::{current_build_id, PinnedReach, Reach, REMOTE_HOME_PLACEHOLDER};
use micold_core::ssh::provision::ProvisionOptions;
use micold_core::ssh::{ClientPlatform, SystemSsh};

use super::secrets::SecretFiles;
use super::{
    Availability, CreatedResource, Leftovers, Prepared, Provisioner, StartRun, Started, TargetState,
};
use crate::orchestrator::db::provisioned::ProvisionedRow;

/// The name of the enrollment token file the daemon reads, under `secrets/`.
const TOKEN_FILE: &str = "enrollment_token";

/// What the container kind needs from the orchestrator.
#[derive(Debug, Clone)]
pub struct ContainerConfig {
    /// Where each daemon's files live: `<root>/<daemon id>/`.
    pub root: PathBuf,
    /// `[provisioning] advertise_url`.
    pub advertise_url: Option<String>,
    /// The home the container's sessions see.
    pub host_home: PathBuf,
}

/// The container [`Provisioner`] over a runtime.
pub struct ContainerProvisioner {
    runtime: Arc<dyn ContainerRuntime + Send + Sync>,
    kind: RuntimeKind,
    config: ContainerConfig,
}

fn failure(step: Step, cause: FailureCause, output: impl Into<String>) -> ProvisionFailure {
    ProvisionFailure::new(step, cause).with_output(output)
}

fn not_supported(step: Step, what: &str) -> ProvisionFailure {
    failure(
        step,
        FailureCause::ContainerStart,
        format!("{what} of a container daemon is not yet supported"),
    )
}

fn runtime_output(e: &RuntimeError) -> String {
    format!("{}: {}", e.reason(), e.remedy())
}

impl ContainerProvisioner {
    /// A provisioner over `runtime`, which runs as `kind`.
    pub fn new(
        runtime: Arc<dyn ContainerRuntime + Send + Sync>,
        kind: RuntimeKind,
        config: ContainerConfig,
    ) -> Self {
        Self {
            runtime,
            kind,
            config,
        }
    }

    /// The first of Docker and Podman whose runtime answers, as a provisioner.
    pub fn detect(config: ContainerConfig) -> Option<Self> {
        [RuntimeKind::Docker, RuntimeKind::Podman]
            .into_iter()
            .find_map(|kind| Self::detect_kind(kind, config.clone()))
    }

    /// The provisioner over `kind`'s runtime, when it answers.
    pub fn detect_kind(kind: RuntimeKind, config: ContainerConfig) -> Option<Self> {
        use micold_core::sandbox::cli::CliRuntime;
        use micold_core::sandbox::exec::SystemRunner;
        let runtime = CliRuntime::new(kind, SystemRunner);
        runtime.detect().ok()?;
        Some(Self::new(Arc::new(runtime), kind, config))
    }

    fn daemon_dir(&self, id: &str) -> PathBuf {
        self.config.root.join(id)
    }

    fn container_name(id: &str) -> String {
        format!("micold-prov-{id}")
    }

    /// Run `work` off the async threads, ending early when `cancel` fires.
    async fn blocking<T: Send + 'static>(
        cancel: &CancelToken,
        step: Step,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, ProvisionFailure> {
        let task = tokio::task::spawn_blocking(work);
        tokio::select! {
            () = cancel.cancelled() => Err(failure(step, FailureCause::Cancelled, "")),
            done = task => done.map_err(|e| failure(step, FailureCause::ContainerStart, e.to_string())),
        }
    }

    async fn run_start(&self, run: &StartRun) -> Result<Started, ProvisionFailure> {
        let id = run.daemon.id.clone();
        let KindSettings::Container {
            image,
            limits,
            ai_clis,
            credential_shares,
        } = &run.daemon.settings
        else {
            return Err(failure(
                Step::Acquire,
                FailureCause::ContainerStart,
                "not a container daemon",
            ));
        };
        let emit = |step| (run.events)(ProvisionEvent::Entered(step));
        let bounds = StepBounds::container();
        let dir = self.daemon_dir(&id);
        let state = dir.join("state");
        let io = |step| {
            move |e: std::io::Error| failure(step, FailureCause::ContainerStart, e.to_string())
        };
        micold_core::owner_only::ensure_dir(&self.config.root).map_err(io(Step::Acquire))?;
        run.ledger.record("state_dir", &dir.to_string_lossy());
        micold_core::owner_only::ensure_dir(&dir).map_err(io(Step::Acquire))?;

        // Acquire: the image.
        emit(Step::Acquire);
        let archive = SecretFiles::new(&self.config.root)
            .archive_path(&id)
            .map_err(io(Step::Acquire))?;
        let choice = image_choice(image, &archive).map_err(|r| {
            failure(
                Step::Acquire,
                FailureCause::PullOrLoad {
                    image: String::new(),
                },
                format!("{r:?}"),
            )
        })?;
        let reference = choice.reference().to_owned();
        let runtime = Arc::clone(&self.runtime);
        let source = choice.clone();
        Self::blocking(&run.cancel, Step::Acquire, move || {
            runtime.acquire_image(&source, &mut |_| {})
        })
        .await?
        .map_err(|e| {
            failure(
                Step::Acquire,
                FailureCause::PullOrLoad {
                    image: reference.clone(),
                },
                runtime_output(&e),
            )
        })?;

        // CreateContainer: keys, files, then the container.
        emit(Step::CreateContainer);
        let ssh = SystemSsh {
            own_daemon: std::env::current_exe().map_err(io(Step::CreateContainer))?,
            bundled_dir: None,
            ssh_path: None,
            cancel: None,
        };
        let keys = DaemonKeys::ensure(&state.join("ssh"), ClientPlatform::current(), &ssh).await?;
        let port = free_port().map_err(io(Step::CreateContainer))?;
        keys.write_known_hosts(port)
            .map_err(io(Step::CreateContainer))?;
        std::fs::create_dir_all(state.join(SANDBOX_HOME_DIR)).map_err(io(Step::CreateContainer))?;
        let token = micold_core::owner_only::write(&dir, "container_token", b"")
            .map_err(io(Step::CreateContainer))?;
        let delivery = DeliveryMount::beside(&state);
        for sub in [&delivery.config, &delivery.secrets] {
            std::fs::create_dir_all(sub).map_err(io(Step::CreateContainer))?;
        }
        let profile = profile_of(self.kind, choice, limits, ai_clis, credential_shares);
        let mut mounts = mounts_of(&profile, &state, &self.config.host_home, token);
        mounts.delivery = Some(delivery);
        let name = Self::container_name(&id);
        let (uid, gid) = micold_core::sandbox::host_identity();
        let spec = SandboxSpec {
            name: name.clone(),
            profile: profile.clone(),
            mounts,
            uid,
            gid,
            control_port: port,
            published_ports: Vec::new(),
            network_name: name.clone(),
            time_zone: None,
            home: self.config.host_home.clone(),
        };
        run.ledger.record("network", &name);
        run.ledger.record("container", &name);
        let runtime = Arc::clone(&self.runtime);
        let container = Self::blocking(&run.cancel, Step::CreateContainer, move || {
            let created = runtime.create(&spec)?;
            runtime.start(&created)?;
            Ok::<_, RuntimeError>(created)
        })
        .await?
        .map_err(|e| {
            failure(
                Step::CreateContainer,
                FailureCause::ContainerStart,
                runtime_output(&e),
            )
        })?;

        // The shared sequence over the published SSH port.
        let login = provision::login::wait_for_login(
            &ssh,
            argv_program(self.kind),
            &name,
            bounds.create_container,
        )
        .await
        .map_err(|reason| failure(Step::CreateContainer, FailureCause::ContainerStart, reason))?;
        let target = ProvisionTarget {
            reach: Reach::Pinned(PinnedReach {
                host: SSH_HOST.to_owned(),
                port,
                user: login,
                key: keys.client_key(),
                known_hosts: keys.known_hosts(),
            }),
            owned: Ownership::AppOwned {
                ai_clis: profile.ai_clis.clone(),
                table: AiCliTable::pinned(),
                state_dir: PathBuf::from(STATE_CONTAINER_DIR),
                egress: Egress::Direct,
            },
            bounds: bounds.clone(),
            env: Vec::new(),
            config: None,
        };
        let opts = ProvisionOptions {
            platform: ClientPlatform::current(),
            client_arch: std::env::consts::ARCH.to_owned(),
            timeout_secs: 30,
            build_id: current_build_id(),
            client_build: "micold-ai-ide/orchestrator".to_owned(),
            link: None,
        };
        let (probe, _warnings) =
            provision::prepare_linked(&ssh, &target, &opts, &run.cancel, &run.events).await?;

        // StartLinked: mint late, register for the link before the daemon can dial.
        let grant = run
            .minter
            .mint(&id)
            .await
            .map_err(|e| failure(Step::Start, FailureCause::DaemonStart, format!("{e:?}")))?;
        let url = |u: &str| advertise_url(self.config.advertise_url.as_deref(), u, self.kind);
        let secret = format!("{REMOTE_HOME_PLACEHOLDER}/.micold/remote/secrets/{TOKEN_FILE}");
        let config = format!(
            "[orchestrator]\nurl = {:?}\nenroll_url = {:?}\nca_sha256 = {:?}\n\
             enrollment_token_file = {secret:?}\n\n[orchestrator_link]\nenabled = true\n",
            url(&grant.url),
            url(&grant.enroll_url),
            grant.ca_sha256,
        );
        let delivery = ConfigDelivery {
            config: config.into_bytes(),
            secrets: vec![(
                TOKEN_FILE.to_owned(),
                grant.token.expose().as_bytes().to_vec(),
            )],
        };
        let waiting = run.links.expect(&id);
        provision::start_linked(
            &ssh,
            &target,
            &opts,
            &run.cancel,
            &LinkedStart {
                delivery: &delivery,
                probe_dir: &probe.dir,
            },
        )
        .await?;
        // AwaitLink, then the version check the link layer reports.
        waiting.wait(bounds.start, &run.cancel).await?;
        Ok(Started {
            target_ref: Some(container.0),
        })
    }
}

fn argv_program(kind: RuntimeKind) -> &'static str {
    kind.program()
}

/// A loopback port nothing listens on now.
fn free_port() -> std::io::Result<u16> {
    Ok(std::net::TcpListener::bind((SSH_HOST, 0))?
        .local_addr()?
        .port())
}

impl Provisioner for ContainerProvisioner {
    fn kind(&self) -> ProvisionKind {
        ProvisionKind::Container
    }

    fn availability(&self) -> Availability {
        match self.runtime.detect() {
            Ok(_) => Availability::Offered,
            Err(e) => Availability::Unavailable(e.reason()),
        }
    }

    fn validate(&self, settings: &KindSettings) -> Result<(), Vec<FieldError>> {
        let KindSettings::Container { image, .. } = settings else {
            return Ok(());
        };
        match image_choice(image, Path::new("")) {
            Ok(_) => Ok(()),
            Err(refusal) => Err(vec![FieldError {
                field: "image".to_owned(),
                reason: match refusal {
                    ImageRefusal::ReleasedImage => {
                        "the released daemon image runs its own daemon".to_owned()
                    }
                    ImageRefusal::EmptyReference => "the image reference is empty".to_owned(),
                },
            }]),
        }
    }

    fn create<'a>(
        &'a self,
        _daemon: &'a ProvisionedRow,
    ) -> BoxFuture<'a, Result<Prepared, ProvisionFailure>> {
        Box::pin(async { Ok(Prepared::default()) })
    }

    fn start(&self, run: StartRun) -> BoxFuture<'_, Result<Started, ProvisionFailure>> {
        Box::pin(async move { self.run_start(&run).await })
    }

    fn stop<'a>(
        &'a self,
        _daemon: &'a ProvisionedRow,
    ) -> BoxFuture<'a, Result<(), ProvisionFailure>> {
        Box::pin(async { Err(not_supported(Step::Start, "stopping")) })
    }

    fn remove<'a>(
        &'a self,
        _daemon: &'a ProvisionedRow,
    ) -> BoxFuture<'a, Result<Leftovers, ProvisionFailure>> {
        Box::pin(async { Err(not_supported(Step::Start, "removing")) })
    }

    fn state<'a>(&'a self, daemon: &'a ProvisionedRow) -> BoxFuture<'a, TargetState> {
        Box::pin(async move {
            let runtime = Arc::clone(&self.runtime);
            let name = Self::container_name(&daemon.id);
            match tokio::task::spawn_blocking(move || runtime.find(&name)).await {
                Ok(Ok(Some(_))) => TargetState::Present,
                Ok(Ok(None)) => TargetState::Absent,
                _ => TargetState::Unknown,
            }
        })
    }

    fn rollback<'a>(
        &'a self,
        _daemon: &'a ProvisionedRow,
        created: &'a [CreatedResource],
    ) -> BoxFuture<'a, Result<(), Vec<String>>> {
        Box::pin(async move {
            let mut left = Vec::new();
            for resource in created.iter().rev() {
                let name = resource.name.clone();
                let runtime = Arc::clone(&self.runtime);
                let program = argv_program(self.kind);
                let kind = resource.kind.clone();
                let done = tokio::task::spawn_blocking(move || match kind.as_str() {
                    "container" => runtime.remove(&ContainerId(name.clone())).is_ok(),
                    "network" => std::process::Command::new(program)
                        .args(["network", "rm", &name])
                        .output()
                        .is_ok_and(|o| {
                            o.status.success()
                                || String::from_utf8_lossy(&o.stderr).contains("not found")
                                || String::from_utf8_lossy(&o.stderr).contains("no such")
                        }),
                    "state_dir" => match std::fs::remove_dir_all(&name) {
                        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
                        Ok(()) => true,
                    },
                    _ => true,
                })
                .await
                .unwrap_or(false);
                if !done {
                    left.push(format!("{} {}", resource.kind, resource.name));
                }
            }
            if left.is_empty() {
                Ok(())
            } else {
                Err(left)
            }
        })
    }
}
