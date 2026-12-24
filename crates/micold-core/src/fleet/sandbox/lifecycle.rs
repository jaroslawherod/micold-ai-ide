//! Bringing a sandbox up, and the state the user watches while it happens (FR-032 … FR-036).
//!
//! The sequence is probe → acquire → create → start, and the reason it lives here rather than in
//! the client is that every decision in it is testable: which stage failed, what the user is told,
//! and — the one that matters most — that **no path through it ends in an unsandboxed daemon**.
//!
//! # The guarantee this file exists to hold
//!
//! FR-035 says the app never silently falls back out of the sandbox. That is easy to state and easy
//! to lose: one `unwrap_or_else(|| HostProcess)` written in a hurry, in any of four stages, and the
//! feature is gone while every test still passes and the app still works. So the state machine has
//! no edge from [`SandboxState::Failed`] to a working unsandboxed daemon at all — leaving that
//! state requires a [`ConsentedFallback`](super::placement::ConsentedFallback), which only the user
//! can produce, and `lifecycle_never_falls_back_on_its_own` asserts it as a property of the graph.

use super::basic_image::is_released_image;
use super::image::ImageChoice;
use super::parse::ContainerFacts;
use super::placement::ConsentedFallback;
use super::runtime::{
    ContainerId, ContainerRuntime, Progress, RuntimeCapabilities, RuntimeError, UnsatisfiableLimit,
};
use super::{MountSet, SandboxProfile, SandboxSpec};
use crate::fleet::provision::{AttemptLedger, CancelToken};

/// Where the sandbox is in coming up (data-model §7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SandboxState {
    /// The host placement is selected; nothing to do.
    Disabled,
    /// Asking the runtime what it is and what it can enforce.
    Probing,
    /// Making the image available. The only stage that may last minutes, and the first thing a new
    /// user sees — which is why it reports progress (SC-004).
    Acquiring(Progress),
    /// Creating and starting the container.
    Starting,
    /// Up, with a container to talk to.
    Running(ContainerId),
    /// The registered projects changed, so what the sandbox can see is out of date. The mount set
    /// is fixed at creation — neither runtime can add a bind mount to a running container — so the
    /// only question is who decides when to take the interruption, and the answer is the user
    /// (research R9, rule M-4).
    Stale(ContainerId),
    /// Down, with a reason and a remedy. There is no edge out of here to a working unsandboxed
    /// daemon; see this module's header.
    Failed(Failure),
}

/// Why the sandbox is not running, in terms a user can act on (FR-034).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// Which stage failed, so the message can say *when* as well as *what*.
    pub stage: Stage,
    /// The classified cause.
    pub error: RuntimeError,
}

/// The stage a failure happened in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Probing,
    Acquiring,
    Creating,
    Starting,
}

impl Stage {
    /// The provisioning step this stage belongs to: getting the image is `Acquire`, everything
    /// else that happens to the container is `CreateContainer`.
    pub fn step(self) -> crate::fleet::provision::Step {
        use crate::fleet::provision::Step;
        match self {
            Stage::Probing | Stage::Acquiring => Step::Acquire,
            Stage::Creating | Stage::Starting => Step::CreateContainer,
        }
    }

    /// The user-facing name, used in the failure message.
    pub fn label(self) -> &'static str {
        match self {
            Stage::Probing => "checking the container runtime",
            Stage::Acquiring => "getting the sandbox image",
            Stage::Creating => "creating the sandbox",
            Stage::Starting => "starting the sandbox",
        }
    }
}

impl Failure {
    /// One sentence naming the cause.
    pub fn reason(&self) -> String {
        format!(
            "The sandbox failed while {}. {}",
            self.stage.label(),
            self.error.reason()
        )
    }

    /// What the user can do about it. Every failure has one (FR-034).
    pub fn remedy(&self) -> String {
        self.error.remedy()
    }

    /// [`Self::reason`], then the last [`OUTPUT_LINES`](crate::fleet::provision::failure::OUTPUT_LINES)
    /// lines of what the runtime printed, the way a provisioning failure carries its tool's output
    /// (#1280). The reason names the failure in one line; the runtime's own words are what fix it.
    pub fn report(&self) -> String {
        let reason = self.reason();
        let Some(output) = self.error.runtime_output() else {
            return reason;
        };
        let lines: Vec<&str> = output.lines().collect();
        let tail = &lines[lines
            .len()
            .saturating_sub(crate::fleet::provision::failure::OUTPUT_LINES)..];
        format!("{reason}\n{}", tail.join("\n"))
    }
}

impl SandboxState {
    /// Whether this state should be shown persistently rather than as a passing notification
    /// (FR-035b). A failed or stale sandbox is a condition, not an event: a toast that scrolls away
    /// is how a sandbox stays broken for weeks without anyone noticing.
    pub fn is_persistent(&self) -> bool {
        matches!(self, SandboxState::Failed(_) | SandboxState::Stale(_))
    }

    /// The container, when there is one.
    pub fn container(&self) -> Option<&ContainerId> {
        match self {
            SandboxState::Running(id) | SandboxState::Stale(id) => Some(id),
            _ => None,
        }
    }

    /// Whether a session may be started against this state.
    ///
    /// `Stale` says yes: what is out of date is the *mount set*, and sessions already running are
    /// unaffected. Refusing here would turn a background settings change into an outage.
    pub fn accepts_sessions(&self) -> bool {
        matches!(self, SandboxState::Running(_) | SandboxState::Stale(_))
    }

    /// Whether a bring-up is under way — the daemon is not listening *yet* (FR-036b).
    ///
    /// A refused connection in one of these states is the bring-up still running, not a failure,
    /// and reporting it as one is half of BUG-005.
    pub fn is_coming_up(&self) -> bool {
        match self {
            SandboxState::Probing | SandboxState::Acquiring(_) | SandboxState::Starting => true,
            SandboxState::Disabled
            | SandboxState::Running(_)
            | SandboxState::Stale(_)
            | SandboxState::Failed(_) => false,
        }
    }
}

/// What a successful bring-up produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Started {
    /// The running container.
    pub id: ContainerId,
    /// What the runtime turned out to be able to enforce, for the view to render.
    pub capabilities: RuntimeCapabilities,
    /// Limits the user set that this runtime cannot enforce. Not an error — the sandbox runs — but
    /// the view must say so rather than let the user believe a bound exists (FR-015).
    pub unsatisfiable: Vec<UnsatisfiableLimit>,
    /// What the container this bring-up ended up with really mounts, when it is not one this
    /// bring-up made (feature 031, FR-018; research R10 decision 1).
    ///
    /// `None` when the container was created or replaced from the spec: it shares exactly the
    /// [`MountSet`] it was handed, so there is nothing further to say. `Some(destinations)` when
    /// this bring-up attached to, or started, a container that already existed — `adopt` accepts
    /// one by image and fingerprint alone, and a sandbox outlives the application, so that
    /// container may have been created with other projects. Feature 031 then shares only the
    /// locations in this list, because on Linux and macOS a container path equals its host path and
    /// translating one the container lacks would open the host's own file of the same name (C16c).
    pub mounted: Option<Vec<String>>,
    /// Whether the container is a running released-image one, attached as it is
    /// ([`Adoption::Legacy`]): it is reached over the token channel, not provisioned.
    pub legacy: bool,
}

/// What to do about a container that already carries our name (US6 scenario 5, FR-024d).
///
/// A sandbox outlives the application by design, so on almost every start there is one already
/// there. The question is whether it is *ours* — the same image, from the same build — because a
/// container left over from a previous or mismatched version looks identical from the outside and
/// misbehaves from the inside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Adoption {
    /// Nothing there; create one.
    Create,
    /// Ours and running. Use it: this is the ordinary case, and re-creating it would end every
    /// session the user left running.
    Attach(ContainerId),
    /// A running container of the released all-in-one daemon image, which carries its own daemon
    /// and is reached over the token channel. Attached, not recreated, so its sessions survive;
    /// the user moves it to the basic image by restarting it when no session runs.
    Legacy(ContainerId),
    /// Ours but stopped. Start it — the state is intact, only the process is gone.
    Start(ContainerId),
    /// Not ours. Replace it, naming why.
    ///
    /// Replace rather than *accumulate beside*: a second container under a different name would
    /// leave the first holding the control port and the state directory, and the user with two
    /// sandboxes and no way to tell which is which.
    Replace {
        id: ContainerId,
        reason: StaleReason,
    },
}

/// Why an existing container is not ours.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StaleReason {
    /// Built from a different image than the profile now names — the user changed the image
    /// setting, or upgraded the application.
    DifferentImage { found: String, expected: String },
    /// Mounts where a sandbox made before #1002 shared the user's SSH agent or git credential
    /// store (FR-001): adopting it would leave the user's whole git identity inside.
    RetiredCredentialMount { destination: String },
    /// Lacks the [`GIT_IDENTITY_LABEL`](super::parse::GIT_IDENTITY_LABEL) every sandbox created
    /// since #1002 carries: it may mount the user's SSH agent or git credential store from wherever
    /// they were at its creation, which no path known today can rule out (FR-001, decision D17).
    MadeBeforeCredentialRemoval,
    /// Mounts no `/run/micold/config` (#1527): a container made before the daemon's configuration
    /// was delivered by mount, in which the daemon would start with no configuration.
    MadeBeforeConfigDelivery,
    /// Not attached to the network this posture needs: after a switch between `Outbound` and
    /// `NoOutbound` it would keep the old posture's network (#1290).
    DifferentNetwork {
        found: Vec<String>,
        expected: String,
    },
}

impl StaleReason {
    /// One sentence, for the log and for the diagnostics the user can ask for.
    pub fn describe(&self) -> String {
        match self {
            StaleReason::DifferentImage { found, expected } => {
                format!("the existing sandbox was built from `{found}`, not `{expected}`")
            }
            StaleReason::RetiredCredentialMount { destination } => format!(
                "the existing sandbox mounts `{destination}`, a git credential no sandbox may hold"
            ),
            StaleReason::DifferentNetwork { found, expected } => format!(
                "the existing sandbox is on network(s) {found:?}, not `{expected}`, which the \
                 network setting needs"
            ),
            StaleReason::MadeBeforeCredentialRemoval => "the existing sandbox was made before git \
                credentials were withdrawn from sandboxes, and may still hold them"
                .to_string(),
            StaleReason::MadeBeforeConfigDelivery => "the existing sandbox was made before the \
                daemon's configuration was delivered to it, and has none to read"
                .to_string(),
        }
    }
}

/// Decide what to do about whatever is already using our container name.
///
/// Pure: it takes the facts and returns the decision, so every branch is testable without a
/// runtime — including the ones that are awkward to arrange with one (an image that changed under
/// a running container, a build with no fingerprint at all).
///
/// `retired` names the container paths where a sandbox made before #1002 mounted the user's SSH
/// agent or git credential store. A container mounting one is replaced whatever else holds, even
/// running and even of a released image: attaching to it would keep the user's whole git identity
/// inside the sandbox (FR-001).
///
/// Before that, least privilege (decision D17): a container without the label every sandbox
/// created since #1002 carries is replaced too. An agent socket's path is per login, so the one
/// such a container mounted need not be among `retired` today; attaching to it could keep the
/// user's agent inside. Replacing a running one ends its sessions, once, which the
/// `RemovedGitCredentials` notice tells the user.
pub fn adopt(
    existing: Option<&ContainerFacts>,
    expected_image: &str,
    retired: &[std::path::PathBuf],
    expected_network: &str,
) -> Adoption {
    let Some(facts) = existing else {
        return Adoption::Create;
    };
    let id = ContainerId(facts.id.clone());

    if !facts.git_identity_free {
        return Adoption::Replace {
            id,
            reason: StaleReason::MadeBeforeCredentialRemoval,
        };
    }

    if let Some(destination) = facts.mount_destinations.iter().find(|d| {
        retired
            .iter()
            .any(|r| r.as_path() == std::path::Path::new(d.as_str()))
    }) {
        return Adoption::Replace {
            id,
            reason: StaleReason::RetiredCredentialMount {
                destination: destination.clone(),
            },
        };
    }

    // A running container of a released all-in-one daemon image is attached as it is (FR-017): the
    // daemon inside it may have sessions, and replacing it would end them. Stopped, it holds
    // nothing, and is replaced by the basic image like any other difference.
    if facts.running && facts.image != expected_image && is_released_image(&facts.image) {
        return Adoption::Legacy(id);
    }

    // Each network posture has its own network, and a container keeps the one it was created on:
    // reusing it after a switch to `NoOutbound` would leave outbound open (#1290). Running or not.
    if !facts.networks.iter().any(|n| n == expected_network) {
        return Adoption::Replace {
            id,
            reason: StaleReason::DifferentNetwork {
                found: facts.networks.clone(),
                expected: expected_network.to_string(),
            },
        };
    }

    if facts.image != expected_image {
        return Adoption::Replace {
            id,
            reason: StaleReason::DifferentImage {
                found: facts.image.clone(),
                expected: expected_image.to_string(),
            },
        };
    }

    // A container made before #1527 mounts no configuration, and the daemon the client starts in
    // it over SSH is passed no environment either: it would run on defaults. Judged only when the
    // mounts are known, which every container the runtime reports has (the home, at least).
    if !facts.mount_destinations.is_empty()
        && !facts
            .mount_destinations
            .iter()
            .any(|d| d == super::CONTAINER_CONFIG_DIR)
    {
        return Adoption::Replace {
            id,
            reason: StaleReason::MadeBeforeConfigDelivery,
        };
    }

    if facts.running {
        Adoption::Attach(id)
    } else {
        Adoption::Start(id)
    }
}

/// Bring the sandbox up, reporting each state as it is entered.
///
/// `spec_for` builds the spec once the capabilities are known, because reconciliation needs them:
/// a limit this runtime cannot enforce must be absent from the argv, not merely absent from the UI.
pub fn bring_up<R, F>(
    runtime: &R,
    profile: &SandboxProfile,
    mounts: &MountSet,
    spec_for: F,
    observe: &mut dyn FnMut(SandboxState),
) -> Result<Started, Failure>
where
    R: ContainerRuntime,
    F: FnOnce(&RuntimeCapabilities) -> SandboxSpec,
{
    bring_up_attempt(
        runtime,
        profile,
        mounts,
        spec_for,
        &CancelToken::new(),
        &mut AttemptLedger::new(),
        observe,
    )
}

/// [`bring_up`] as one cancellable attempt (feature 806, FR-019, FR-020, FR-023): `cancel` is
/// checked between steps, and `ledger` records the container this attempt creates so the caller can
/// [`rollback`](crate::fleet::provision::rollback) a failure or a cancel.
///
/// A `create` that loses a name race to another client's `create` looks the winner up and adopts
/// it, once (R12): one container, never a second attempt beside it.
pub fn bring_up_attempt<R, F>(
    runtime: &R,
    profile: &SandboxProfile,
    mounts: &MountSet,
    spec_for: F,
    cancel: &CancelToken,
    ledger: &mut AttemptLedger,
    observe: &mut dyn FnMut(SandboxState),
) -> Result<Started, Failure>
where
    R: ContainerRuntime,
    F: FnOnce(&RuntimeCapabilities) -> SandboxSpec,
{
    let stopped = |stage| {
        cancel.is_cancelled().then_some(Failure {
            stage,
            error: RuntimeError::Cancelled,
        })
    };
    observe(SandboxState::Probing);
    if let Some(failure) = stopped(Stage::Probing) {
        return Err(failure);
    }
    let capabilities = runtime.probe().map_err(|error| Failure {
        stage: Stage::Probing,
        error,
    })?;

    let unsatisfiable = super::runtime::reconcile(profile, &capabilities);

    acquire(runtime, &profile.image, observe)?;
    if let Some(failure) = stopped(Stage::Acquiring) {
        return Err(failure);
    }

    observe(SandboxState::Starting);
    let spec = spec_for(&capabilities);
    debug_assert_eq!(
        spec.mounts, *mounts,
        "the spec must carry the mount set it was built for"
    );

    // A sandbox outlives the application by design, so on almost every start there is already one
    // carrying our name. Whether it is *ours* is what `adopt` decides — and getting this wrong in
    // the direction of "always create" would end every session the user left running, on every
    // launch (US6 scenario 5).
    let existing = runtime.find(&spec.name).map_err(|error| Failure {
        stage: Stage::Creating,
        error,
    })?;
    let decision = adopt(
        existing.as_ref(),
        profile.image.reference(),
        &mounts.retired,
        &spec.network_name,
    );

    // Read before the decision is consumed, and only for the two branches that keep a container
    // somebody else created: what *it* mounts is what a sandboxed session's paths can reach, and
    // this client's own mount set describes the container it would have made instead (C16c).
    let mut mounted = match &decision {
        Adoption::Attach(_) | Adoption::Start(_) | Adoption::Legacy(_) => {
            existing.as_ref().map(|f| f.mount_destinations.clone())
        }
        Adoption::Create | Adoption::Replace { .. } => None,
    };

    let mut legacy = matches!(decision, Adoption::Legacy(_));
    let id = match decision {
        Adoption::Attach(id) | Adoption::Legacy(id) => id,
        Adoption::Start(id) => {
            runtime.start(&id).map_err(|error| Failure {
                stage: Stage::Starting,
                error,
            })?;
            id
        }
        Adoption::Create => {
            match create_and_start(runtime, &spec, profile.image.reference(), ledger)? {
                Created::Ours(id) => id,
                Created::Won {
                    id,
                    facts,
                    legacy: won_legacy,
                } => {
                    mounted = Some(facts.mount_destinations);
                    legacy = won_legacy;
                    id
                }
            }
        }
        Adoption::Replace { id, .. } => {
            // Replace, never accumulate beside: a second container under another name would leave
            // the first holding the control port and the state directory.
            runtime.remove(&id).map_err(|error| Failure {
                stage: Stage::Creating,
                error,
            })?;
            match create_and_start(runtime, &spec, profile.image.reference(), ledger)? {
                Created::Ours(id) => id,
                Created::Won {
                    id,
                    facts,
                    legacy: won_legacy,
                } => {
                    mounted = Some(facts.mount_destinations);
                    legacy = won_legacy;
                    id
                }
            }
        }
    };

    observe(SandboxState::Running(id.clone()));
    Ok(Started {
        id,
        capabilities,
        unsatisfiable,
        mounted,
        legacy,
    })
}

/// How a `create` ended.
enum Created {
    /// This attempt made the container (it is in the ledger).
    Ours(ContainerId),
    /// Another client made it first; this attempt attached to it.
    Won {
        id: ContainerId,
        facts: ContainerFacts,
        legacy: bool,
    },
}

fn create_and_start<R: ContainerRuntime>(
    runtime: &R,
    spec: &SandboxSpec,
    expected_image: &str,
    ledger: &mut AttemptLedger,
) -> Result<Created, Failure> {
    let id = match runtime.create(spec) {
        Ok(id) => id,
        Err(RuntimeError::NameInUse { .. }) => return adopt_winner(runtime, spec, expected_image),
        Err(error) => {
            // A `create` stopped or timed out half way may have made the container without ever
            // reporting an id: it is rolled back by name. Any other refusal made nothing.
            if matches!(
                error,
                RuntimeError::Cancelled | RuntimeError::Timeout { .. }
            ) {
                ledger.record_created(ContainerId(spec.name.clone()));
            }
            return Err(Failure {
                stage: Stage::Creating,
                error,
            });
        }
    };
    ledger.record_created(id.clone());
    runtime.start(&id).map_err(|error| Failure {
        stage: Stage::Starting,
        error,
    })?;
    Ok(Created::Ours(id))
}

/// Another client created the container between our `find` and our `create`. Look it up again and
/// use it as it is — started if it was only created — and do not try a second time (FR-023).
fn adopt_winner<R: ContainerRuntime>(
    runtime: &R,
    spec: &SandboxSpec,
    expected_image: &str,
) -> Result<Created, Failure> {
    let fail = |stage, error| Failure { stage, error };
    let facts = runtime
        .find(&spec.name)
        .map_err(|e| fail(Stage::Creating, e))?
        .ok_or_else(|| {
            fail(
                Stage::Creating,
                RuntimeError::NameInUse {
                    name: spec.name.clone(),
                },
            )
        })?;
    match adopt(
        Some(&facts),
        expected_image,
        &spec.mounts.retired,
        &spec.network_name,
    ) {
        Adoption::Attach(id) => Ok(Created::Won {
            id,
            facts,
            legacy: false,
        }),
        Adoption::Legacy(id) => Ok(Created::Won {
            id,
            facts,
            legacy: true,
        }),
        Adoption::Start(id) => {
            runtime.start(&id).map_err(|e| fail(Stage::Starting, e))?;
            Ok(Created::Won {
                id,
                facts,
                legacy: false,
            })
        }
        // The winner is not what we would have made: replacing it would end what it is running.
        Adoption::Create | Adoption::Replace { .. } => Err(fail(
            Stage::Creating,
            RuntimeError::NameInUse {
                name: spec.name.clone(),
            },
        )),
    }
}

fn acquire<R: ContainerRuntime>(
    runtime: &R,
    image: &ImageChoice,
    observe: &mut dyn FnMut(SandboxState),
) -> Result<(), Failure> {
    let mut report = |p: Progress| observe(SandboxState::Acquiring(p));
    runtime
        .acquire_image(image, &mut report)
        .map(|_| ())
        .map_err(|error| Failure {
            stage: Stage::Acquiring,
            error,
        })
}

/// What a sandbox becomes when the container it names has gone away (FR-036, US6 scenario 3).
///
/// The trigger is a lost connection, not a poll: the application does not watch the container, it
/// notices that the service it was talking to has stopped answering and then asks *once* whether
/// the container is still there. That ordering matters — polling a container runtime every few
/// seconds for the lifetime of the application is a cost paid on every run to detect something
/// that happens almost never.
///
/// `None` when there was nothing to lose. A sandbox that never came up cannot be stopped from
/// outside, and reporting one as lost would overwrite a real failure with a vaguer one.
///
/// The result is `Failed`, which is a *defined* state with a banner and a restart action — the
/// whole point of FR-036 is that the alternative is a client retrying a connection to a container
/// that no longer exists, forever, with nothing on screen to say so.
pub fn container_lost(state: &SandboxState, name: &str) -> Option<SandboxState> {
    match state {
        SandboxState::Running(_) | SandboxState::Stale(_) => Some(SandboxState::Failed(Failure {
            // `Starting` rather than a stage of its own: the sandbox is no longer up, and that is
            // the stage whose label — "starting the sandbox" — is true of what has to happen next.
            stage: Stage::Starting,
            error: RuntimeError::SandboxStopped {
                name: name.to_string(),
            },
        })),
        SandboxState::Disabled
        | SandboxState::Probing
        | SandboxState::Acquiring(_)
        | SandboxState::Starting
        | SandboxState::Failed(_) => None,
    }
}

/// Why a running sandbox is out of date (FR-036c, data-model S-8).
///
/// Kept beside [`SandboxState::Stale`] rather than inside it, so the many matches on `Stale(_)`
/// across the client do not change shape. Two reasons, because they clear differently: the mount
/// set is measured against the running container on every catalog and clears when the two match
/// again; a keep-running change clears only with a new container.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OutOfDate {
    /// The container does not share exactly the registered projects.
    pub mount_set: bool,
    /// The keep-running answer (feature 028, FR-022a) changed since the container was created.
    pub keep_running: bool,
}

impl OutOfDate {
    /// Whether any reason holds.
    pub fn any(self) -> bool {
        self.mount_set || self.keep_running
    }
}

/// The state a sandbox with these reasons is in (FR-036c).
///
/// `Running` with a reason is `Stale`; `Stale` with none is `Running` again, with no restart.
/// Every state without a container is returned unchanged: one still coming up picks the current
/// settings up when it creates its container, and one that failed or is disabled has no mounts to
/// be out of date.
pub fn with_reasons(state: &SandboxState, reasons: OutOfDate) -> SandboxState {
    match state {
        SandboxState::Running(id) | SandboxState::Stale(id) if reasons.any() => {
            SandboxState::Stale(id.clone())
        }
        SandboxState::Running(id) | SandboxState::Stale(id) => SandboxState::Running(id.clone()),
        other => other.clone(),
    }
}

/// Whether a container sharing `container_projects` is out of date for the `registered` projects
/// (FR-036c, FR-004): a registered project it does not share, or a shared one that is no longer
/// registered. Compared as sets, so order and repetition are not a difference.
///
/// `container_projects` are container paths ([`MountSet::container_projects`]); `registered` are
/// host paths, mapped as [`MountSet::build`] maps a project. On Linux and macOS the two are equal
/// (rule M-2).
pub fn mount_set_out_of_date(
    container_projects: &[String],
    registered: &[std::path::PathBuf],
) -> bool {
    let shared: std::collections::BTreeSet<&str> =
        container_projects.iter().map(String::as_str).collect();
    let wanted: std::collections::BTreeSet<String> = registered
        .iter()
        .map(|p| {
            super::ProjectMount::project(p)
                .container
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    shared.len() != wanted.len() || wanted.iter().any(|w| !shared.contains(w.as_str()))
}

/// What a running sandbox becomes when the set of things it should be sharing changes (R9, M-4).
///
/// A container's mounts are fixed when it is created. Register a project after that and the
/// sandbox cannot see it, however many times it is asked to — so the state has to say so, and
/// `Stale` is that answer.
///
/// # Why this does not restart anything
///
/// Restarting would be the obliging thing to do and it is the wrong thing to do: the sessions
/// inside the container are the user's work, and ending them to service a settings change they
/// made in another window turns an edit into an outage. `Stale` still accepts sessions for the
/// same reason — what is out of date is the mount set, not the container.
///
/// Every other state is returned unchanged. A sandbox that is still coming up will pick the new
/// mount set up when it creates its container, and one that has failed or is disabled has no
/// mounts to be out of date.
///
/// Since BUG-574 (FR-036c) the answer is measured, not remembered: `out_of_date` is
/// [`mount_set_out_of_date`] for the running container, and `false` clears the reason, which
/// returns `Stale` to `Running` when no other reason holds.
pub fn mount_set_changed(
    state: &SandboxState,
    reasons: OutOfDate,
    out_of_date: bool,
) -> (SandboxState, OutOfDate) {
    if state.container().is_none() {
        return (state.clone(), OutOfDate::default());
    }
    let reasons = OutOfDate {
        mount_set: out_of_date,
        ..reasons
    };
    (with_reasons(state, reasons), reasons)
}

/// The keep-it-running opt-in changed, so a running sandbox no longer matches the settings
/// (feature 028, FR-022a, research R2a).
///
/// The same transition as [`mount_set_changed`], over a different reason. Both halves of the
/// opt-in — the restart policy and `MICOLD_IDLE_STOP` — are fixed when the container is created, so
/// a container already up was made under the old answer and there is no way to talk it into the
/// new one. Without this the user toggles the control, the settings say one thing, the container
/// does the other, and nothing on screen admits it.
///
/// Its own reason, because only a new container clears it: a catalog that matches the container's
/// projects must not (FR-036c).
pub fn survive_logout_changed(
    state: &SandboxState,
    reasons: OutOfDate,
) -> (SandboxState, OutOfDate) {
    if state.container().is_none() {
        return (state.clone(), OutOfDate::default());
    }
    let reasons = OutOfDate {
        keep_running: true,
        ..reasons
    };
    (with_reasons(state, reasons), reasons)
}

/// The user asked, in so many words, for the sandbox to be restarted.
///
/// A marker rather than a bare call, for the same reason [`ConsentedFallback`] is one: it makes
/// the only edge back into bring-up *from a sandbox that has a container* carry evidence that a
/// person asked for it, so "nothing restarts on its own" is a property of the type rather than a
/// rule a caller is trusted to keep. The other edge, [`service_absent`], leaves only `Failed`,
/// where there is no container and no session for R9 to protect (S-7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RestartRequested;

/// Restart the sandbox, at the user's explicit request.
///
/// `None` where there is nothing to restart: a disabled sandbox is not broken, and restarting one
/// that is already coming up would abandon the attempt in flight and start it again from the top.
pub fn restart(state: &SandboxState, _: RestartRequested) -> Option<SandboxState> {
    match state {
        // The case R9 exists for, plus the two a user would reasonably ask for by hand.
        SandboxState::Stale(_) | SandboxState::Running(_) | SandboxState::Failed(_) => {
            Some(SandboxState::Probing)
        }
        SandboxState::Disabled
        | SandboxState::Probing
        | SandboxState::Acquiring(_)
        | SandboxState::Starting => None,
    }
}

/// How long each unattended bring-up waits before it starts, in order (S-6, FR-036a).
///
/// The length is the bound. The first goes at once: the service is missing *now*, and a user who
/// stopped the container by hand, or whose launch-time bring-up hit a runtime still starting, wants
/// it back without a pause. The rest wait longer than the connection's one-second retry, because
/// that retry is what reports the absence — spaced by it, a runtime that is not installed would
/// spend every attempt in three seconds and leave nothing on screen long enough to read.
pub const UNATTENDED_BRING_UP_DELAYS: [std::time::Duration; 3] = [
    std::time::Duration::ZERO,
    std::time::Duration::from_secs(5),
    std::time::Duration::from_secs(15),
];

/// The unattended bring-ups the application has left (S-6, FR-036a).
///
/// Carried by value and handed back spent by [`service_absent`], so the only way to make another
/// attempt is to have stored the result of the last one — a caller cannot forget to count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UnattendedBringUps {
    spent: usize,
}

impl UnattendedBringUps {
    /// How many are left.
    pub fn remaining(self) -> usize {
        UNATTENDED_BRING_UP_DELAYS.len().saturating_sub(self.spent)
    }
}

/// A bring-up the application starts on its own, because the service it needs is not there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BringUpAgain {
    /// Always [`SandboxState::Probing`]. Entered *before* the wait rather than after it, so a
    /// second absence reported during the wait finds a bring-up in flight and starts nothing.
    pub state: SandboxState,
    /// The budget with this attempt paid for.
    pub budget: UnattendedBringUps,
    /// How long to wait before starting it.
    pub after: std::time::Duration,
}

/// What finding the sandboxed service absent does to the sandbox (S-6, FR-002a, FR-036a).
///
/// The host placement has always had this: `connect_or_spawn` starts a daemon on every attempt
/// that finds none. The sandboxed placement had three one-shot triggers — a launch, a placement
/// change, a person pressing Restart — and none of them covers the application being open while
/// the service is not there, which is BUG-005.
///
/// # Why this is not [`restart`]
///
/// [`RestartRequested`] exists to say a person asked, and this edge exists because nobody has to.
/// Borrowing the marker would make it mean nothing on both edges.
///
/// # What it refuses
///
/// Only [`SandboxState::Failed`] is brought up again:
///
/// - `Probing`, `Acquiring` and `Starting` are a bring-up in flight, and the connection keeps
///   failing at 1 Hz while one runs. Starting another would abandon the attempt the user is
///   watching and begin it again from the top, once a second.
/// - `Running` and `Stale` have a container, and R9 protects the sessions inside it (S-7). A
///   service that stopped answering in front of a container that is still there is
///   [`container_lost`]'s question, asked first; it turns the state into `Failed` when the answer
///   is no, and *then* this edge applies.
/// - `Disabled` is the host placement, which starts its own.
///
/// And nothing is brought up once the budget is spent: the failure stands with its reason and
/// remedy, and FR-034's manual restart is the way out (S-2). There is still no edge here to an
/// unsandboxed daemon — this returns to `Probing`, never to a fallback.
pub fn service_absent(state: &SandboxState, budget: UnattendedBringUps) -> Option<BringUpAgain> {
    match state {
        SandboxState::Failed(_) => {
            let after = *UNATTENDED_BRING_UP_DELAYS.get(budget.spent)?;
            Some(BringUpAgain {
                state: SandboxState::Probing,
                budget: UnattendedBringUps {
                    spent: budget.spent + 1,
                },
                after,
            })
        }
        SandboxState::Disabled
        | SandboxState::Probing
        | SandboxState::Acquiring(_)
        | SandboxState::Starting
        | SandboxState::Running(_)
        | SandboxState::Stale(_) => None,
    }
}

/// The only way out of [`SandboxState::Failed`] that reaches a working daemon.
///
/// Takes the consent as an argument because consent is the whole point: there is no version of this
/// function that decides on the user's behalf, and there is no other function that returns an
/// unsandboxed placement from a failed sandbox (FR-035a).
pub fn accept_fallback(
    state: &SandboxState,
    consent: ConsentedFallback,
) -> Option<ConsentedFallback> {
    match state {
        SandboxState::Failed(_) => Some(consent),
        // Offering a fallback out of a *working* sandbox would be a way to leave it without meaning
        // to, which is the same failure from the other direction.
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::sandbox::runtime::RuntimeKind;

    fn failure() -> Failure {
        Failure {
            stage: Stage::Probing,
            error: RuntimeError::NotInstalled {
                kind: RuntimeKind::Docker,
            },
        }
    }

    /// The property FR-035 rests on, asserted over the whole state space rather than one path.
    #[test]
    fn no_state_reports_itself_as_an_unsandboxed_daemon() {
        let states = [
            SandboxState::Disabled,
            SandboxState::Probing,
            SandboxState::Acquiring(Progress {
                stage: "Downloading".into(),
                detail: None,
                percent: None,
            }),
            SandboxState::Starting,
            SandboxState::Running(ContainerId("x".into())),
            SandboxState::Stale(ContainerId("x".into())),
            SandboxState::Failed(failure()),
        ];
        for s in &states {
            // Only a running or stale sandbox accepts sessions. Nothing else does, and in
            // particular `Failed` does not — which is what stops a session starting outside the
            // sandbox because the sandbox was not there.
            let accepts = s.accepts_sessions();
            assert_eq!(accepts, s.container().is_some(), "{s:?}");
        }
    }

    #[test]
    fn a_failure_cannot_reach_a_working_daemon_without_consent() {
        // There is no `From<Failure> for Placement`, and this is the only function that produces a
        // fallback at all — so the assertion is that it refuses without a `ConsentedFallback`,
        // which the type system already guarantees, and that it refuses from every other state.
        let consent = ConsentedFallback {
            because: "Docker is not installed".into(),
        };
        assert!(accept_fallback(&SandboxState::Failed(failure()), consent.clone()).is_some());
        for s in [
            SandboxState::Disabled,
            SandboxState::Probing,
            SandboxState::Starting,
            SandboxState::Running(ContainerId("x".into())),
            SandboxState::Stale(ContainerId("x".into())),
        ] {
            assert!(
                accept_fallback(&s, consent.clone()).is_none(),
                "{s:?} offered a fallback it should not have"
            );
        }
    }

    #[test]
    fn a_report_names_the_runtimes_error_and_carries_all_it_printed() {
        // #1280/#1662: podman's refusal of the credential tmpfs option, as `classify` receives it. The row's
        // sentence names its error line, not the warning before it; the runtime's own words follow.
        let stderr = "time=\"2026-10-23T10:00:00Z\" level=warning msg=\"cgroupv2 manager is set to systemd\"\n\
                      Error: unknown mount option \"uid=1000\": invalid mount option\n";
        let error = crate::fleet::sandbox::runtime::classify(
            RuntimeKind::Podman,
            &crate::fleet::sandbox::exec::CommandOutput {
                code: Some(125),
                stdout: String::new(),
                stderr: stderr.into(),
            },
        );
        let failure = Failure {
            stage: Stage::Creating,
            error,
        };
        assert_eq!(
            failure.reason(),
            "The sandbox failed while creating the sandbox. The runtime reported: \
             Error: unknown mount option \"uid=1000\": invalid mount option"
        );
        assert_eq!(
            failure.report(),
            format!("{}\n{}", failure.reason(), stderr.trim()),
            "the runtime's output is not under the reason"
        );
        // Nothing printed, nothing added.
        let quiet = Failure {
            stage: Stage::Creating,
            error: RuntimeError::Cancelled,
        };
        assert_eq!(quiet.report(), quiet.reason());
    }

    #[test]
    fn failed_and_stale_are_the_persistent_states() {
        // FR-035b. A sandbox that is broken and says so once, in a toast, is a sandbox that stays
        // broken — the spec's own edge case: "never noticing that sandboxing has been broken for
        // weeks".
        assert!(SandboxState::Failed(failure()).is_persistent());
        assert!(SandboxState::Stale(ContainerId("x".into())).is_persistent());
        assert!(!SandboxState::Running(ContainerId("x".into())).is_persistent());
        assert!(!SandboxState::Probing.is_persistent());
    }

    #[test]
    fn every_stage_and_failure_reads_as_a_sentence_with_a_remedy() {
        for stage in [
            Stage::Probing,
            Stage::Acquiring,
            Stage::Creating,
            Stage::Starting,
        ] {
            let f = Failure {
                stage,
                error: RuntimeError::NotRunning {
                    kind: RuntimeKind::Docker,
                },
            };
            assert!(f.reason().contains(stage.label()), "{stage:?}");
            assert!(!f.remedy().trim().is_empty(), "{stage:?} has no remedy");
        }
    }

    #[test]
    fn a_stale_sandbox_still_accepts_sessions() {
        // Rule M-4: what is out of date is the mount set. Refusing sessions here would turn a
        // background settings change into an outage, which is the opposite of what the daemon is
        // for.
        assert!(SandboxState::Stale(ContainerId("x".into())).accepts_sessions());
    }
}

/// What a bring-up reports about the mounts of the container it ended up with (feature 031, U58,
/// U59).
#[cfg(test)]
mod mounted_tests {
    use super::*;
    use crate::fleet::sandbox::parse::{ContainerFacts, ImageFacts};
    use crate::fleet::sandbox::runtime::{
        IdentityMapping, LimitSupport, NoOutboundSupport, RuntimeKind, RuntimeVersion,
    };
    use crate::fleet::sandbox::{CredentialLayout, MountSet, SecretMount};
    use std::path::{Path, PathBuf};

    const DESTINATIONS: [&str; 3] = ["/home/u/p", "/var/lib/micold-ai-ide", "/run/micold/config"];

    /// A runtime that answers every call, with whatever `find` should report already there.
    struct Fake {
        existing: Option<ContainerFacts>,
        /// What a rival client created: `find` reports it once `create` has been called.
        winner: Option<ContainerFacts>,
        /// What `create` answers instead of success.
        create_error: Option<RuntimeError>,
        calls: std::sync::Mutex<Vec<&'static str>>,
    }

    impl Fake {
        fn seen(existing: Option<ContainerFacts>) -> Self {
            Self {
                existing,
                winner: None,
                create_error: None,
                calls: std::sync::Mutex::default(),
            }
        }

        fn called(&self, verb: &'static str) -> usize {
            self.calls
                .lock()
                .unwrap()
                .iter()
                .filter(|c| **c == verb)
                .count()
        }

        fn caps() -> RuntimeCapabilities {
            RuntimeCapabilities {
                kind: RuntimeKind::Docker,
                version: "29.5.1".to_string(),
                cpus: LimitSupport::Supported,
                memory: LimitSupport::Supported,
                pids: LimitSupport::Supported,
                storage: LimitSupport::Supported,
                identity_mapping: IdentityMapping::ExplicitUidGid,
                no_outbound: NoOutboundSupport::docker(),
                selinux_enforcing: false,
            }
        }
    }

    impl ContainerRuntime for Fake {
        fn detect(&self) -> Result<RuntimeVersion, RuntimeError> {
            Ok(RuntimeVersion {
                kind: RuntimeKind::Docker,
                version: "29.5.1".to_string(),
            })
        }
        fn probe(&self) -> Result<RuntimeCapabilities, RuntimeError> {
            Ok(Self::caps())
        }
        fn inspect_image(&self, _reference: &str) -> Result<Option<ImageFacts>, RuntimeError> {
            Ok(None)
        }
        fn acquire_image(
            &self,
            _source: &ImageChoice,
            _progress: &mut dyn FnMut(Progress),
        ) -> Result<ImageFacts, RuntimeError> {
            Ok(ImageFacts {
                id: "sha256:x".to_string(),
                tags: Vec::new(),
                fingerprint: None,
            })
        }
        fn create(&self, _spec: &SandboxSpec) -> Result<ContainerId, RuntimeError> {
            self.calls.lock().unwrap().push("create");
            match &self.create_error {
                Some(error) => Err(error.clone()),
                None => Ok(ContainerId("created".to_string())),
            }
        }
        fn start(&self, _id: &ContainerId) -> Result<(), RuntimeError> {
            self.calls.lock().unwrap().push("start");
            Ok(())
        }
        fn stop(&self, _id: &ContainerId) -> Result<(), RuntimeError> {
            Ok(())
        }
        fn remove(&self, _id: &ContainerId) -> Result<(), RuntimeError> {
            self.calls.lock().unwrap().push("remove");
            Ok(())
        }
        fn inspect(&self, _id: &ContainerId) -> Result<ContainerFacts, RuntimeError> {
            Err(RuntimeError::Unknown {
                stderr: "not asked for".to_string(),
            })
        }
        fn find(&self, _name: &str) -> Result<Option<ContainerFacts>, RuntimeError> {
            if self.called("create") > 0 && self.winner.is_some() {
                return Ok(self.winner.clone());
            }
            Ok(self.existing.clone())
        }
        fn logs(&self, _id: &ContainerId, _lines: usize) -> Result<Vec<String>, RuntimeError> {
            Ok(Vec::new())
        }
    }

    fn mounts() -> MountSet {
        MountSet::build_for(
            &[PathBuf::from("/home/u/p")],
            &SandboxProfile::default(),
            &CredentialLayout::default(),
            PathBuf::from("/home/u/.local/share/micold-ai-ide"),
            Path::new("/home/u"),
            SecretMount {
                host: PathBuf::from("/home/u/.local/share/micold-ai-ide/sandbox.token"),
                container: PathBuf::from("/run/micold/token"),
            },
            false,
        )
    }

    /// The container already there, with the mounts it was created with.
    fn existing(image: &str, running: bool) -> ContainerFacts {
        ContainerFacts {
            id: "9f2b1c4d7e8a".to_string(),
            running,
            image: image.to_string(),
            fingerprint: None,
            mount_destinations: DESTINATIONS.map(str::to_string).to_vec(),
            git_identity_free: true,
            networks: vec!["micold-net".to_string()],
        }
    }

    fn profile_mounts_spec() -> (SandboxProfile, MountSet, SandboxSpec) {
        let profile = SandboxProfile::default();
        let mounts = mounts();
        let spec = SandboxSpec {
            name: "micold-sandbox".to_string(),
            profile: profile.clone(),
            mounts: mounts.clone(),
            uid: 1000,
            gid: 1000,
            control_port: 7727,
            published_ports: Vec::new(),
            network_name: "micold-net".to_string(),
            time_zone: None,
            home: PathBuf::from("/home/u"),
        };
        (profile, mounts, spec)
    }

    fn run(existing: Option<ContainerFacts>) -> Started {
        let (profile, mounts, spec) = profile_mounts_spec();
        bring_up(
            &Fake::seen(existing),
            &profile,
            &mounts,
            |_| spec,
            &mut |_| {},
        )
        .expect("the fake answers every call")
    }

    /// One cancellable attempt against `fake`.
    fn attempt(fake: &Fake, cancel: &CancelToken) -> (Result<Started, Failure>, AttemptLedger) {
        let (profile, mounts, spec) = profile_mounts_spec();
        let mut ledger = AttemptLedger::new();
        let result = bring_up_attempt(
            fake,
            &profile,
            &mounts,
            |_| spec,
            cancel,
            &mut ledger,
            &mut |_| {},
        );
        (result, ledger)
    }

    fn basic() -> String {
        SandboxProfile::default().image.reference().to_string()
    }

    /// #1290: a container left on the other posture's network is replaced, not attached to, so a
    /// switch to `NoOutbound` cannot keep an open network. Running or stopped.
    #[test]
    fn a_container_on_another_postures_network_is_replaced_and_recreated() {
        for running in [true, false] {
            let mut old = existing(&basic(), running);
            old.networks = vec!["micold-net-outbound".to_string()];
            let fake = Fake::seen(Some(old));
            let (result, _) = attempt(&fake, &CancelToken::new());
            result.unwrap();
            assert_eq!(fake.called("remove"), 1, "running={running}");
            assert_eq!(fake.called("create"), 1, "running={running}");
        }
    }

    #[test]
    fn a_container_made_by_the_attempt_is_recorded_in_its_ledger() {
        let (result, ledger) = attempt(&Fake::seen(None), &CancelToken::new());
        assert_eq!(result.unwrap().id, ContainerId("created".into()));
        assert_eq!(
            ledger.created_container,
            Some(ContainerId("created".into()))
        );
    }

    #[test]
    fn an_adopted_container_is_not_in_the_ledger() {
        let fake = Fake::seen(Some(existing(&basic(), true)));
        let (result, ledger) = attempt(&fake, &CancelToken::new());
        result.unwrap();
        assert!(ledger.is_empty());
        assert_eq!(fake.called("create"), 0);
    }

    #[test]
    fn a_create_that_loses_a_name_race_adopts_the_winner_once() {
        let mut fake = Fake::seen(None);
        fake.create_error = Some(RuntimeError::NameInUse {
            name: "micold-sandbox".into(),
        });
        fake.winner = Some(existing(&basic(), true));
        let (result, ledger) = attempt(&fake, &CancelToken::new());
        let started = result.expect("the winner is attached to");
        assert_eq!(started.id, ContainerId("9f2b1c4d7e8a".into()));
        assert_eq!(fake.called("create"), 1, "no second create");
        assert!(ledger.is_empty(), "the winner is not ours to roll back");
        assert_eq!(started.mounted.as_deref().map(<[String]>::len), Some(3));
    }

    #[test]
    fn a_name_conflict_with_no_container_to_adopt_fails_without_retrying() {
        let mut fake = Fake::seen(None);
        fake.create_error = Some(RuntimeError::NameInUse {
            name: "micold-sandbox".into(),
        });
        let (result, ledger) = attempt(&fake, &CancelToken::new());
        assert!(matches!(
            result.unwrap_err().error,
            RuntimeError::NameInUse { .. }
        ));
        assert_eq!(fake.called("create"), 1);
        assert!(ledger.is_empty());
    }

    #[test]
    fn a_cancelled_attempt_creates_nothing() {
        let cancel = CancelToken::new();
        cancel.cancel();
        let fake = Fake::seen(None);
        let (result, ledger) = attempt(&fake, &cancel);
        assert_eq!(result.unwrap_err().error, RuntimeError::Cancelled);
        assert_eq!(fake.called("create"), 0);
        assert!(ledger.is_empty());
    }

    #[test]
    fn a_create_stopped_half_way_is_recorded_by_name_for_rollback() {
        let mut fake = Fake::seen(None);
        fake.create_error = Some(RuntimeError::Cancelled);
        let (result, ledger) = attempt(&fake, &CancelToken::new());
        assert!(result.is_err());
        assert_eq!(
            ledger.created_container,
            Some(ContainerId("micold-sandbox".into()))
        );
    }

    #[test]
    fn a_create_the_runtime_refused_made_nothing_to_roll_back() {
        let mut fake = Fake::seen(None);
        fake.create_error = Some(RuntimeError::PortUnavailable { port: 7727 });
        let (_, ledger) = attempt(&fake, &CancelToken::new());
        assert!(ledger.is_empty());
    }

    /// U58: a container this bring-up made shares exactly this mount set, so there is nothing to
    /// report — and `None` is what makes every location shared.
    #[test]
    fn a_created_or_replaced_container_reports_no_mounts_of_its_own() {
        assert_eq!(
            run(None).mounted,
            None,
            "nothing was there, so this bring-up created the container from the set it was handed"
        );
        assert_eq!(
            run(Some(existing("some-other-image", true))).mounted,
            None,
            "an existing container from another image is replaced, and the replacement is this \
             set's — reporting the *old* one's mounts here would translate links through a \
             container that no longer exists"
        );
    }

    /// U59: a container this bring-up attached to or started may have been created with other
    /// projects, and what it really mounts is the only honest answer (C16c).
    #[test]
    fn an_attached_or_started_container_reports_the_mounts_it_has() {
        let expected = Some(DESTINATIONS.map(str::to_string).to_vec());
        assert_eq!(
            run(Some(existing(
                SandboxProfile::default().image.reference(),
                true
            )))
            .mounted,
            expected,
            "attaching to a running sandbox adopts its mounts, not this client's wishes"
        );
        assert_eq!(
            run(Some(existing(
                SandboxProfile::default().image.reference(),
                false
            )))
            .mounted,
            expected,
            "starting a stopped one of ours is the same container, with the same mounts"
        );
    }
}

#[cfg(test)]
mod adoption_tests {
    use super::*;
    use crate::fleet::sandbox::parse::ContainerFacts;

    fn facts(image: &str, fingerprint: Option<&str>, running: bool) -> ContainerFacts {
        ContainerFacts {
            id: "9f2b".to_string(),
            running,
            image: image.to_string(),
            fingerprint: fingerprint.map(str::to_string),
            mount_destinations: Vec::new(),
            git_identity_free: true,
            networks: vec!["micold-net".to_string()],
        }
    }

    #[test]
    fn nothing_there_means_create_one() {
        assert_eq!(
            adopt(None, "micold-daemon:0.27.0", &[], "micold-net"),
            Adoption::Create
        );
    }

    #[test]
    fn our_running_sandbox_is_attached_to_not_recreated() {
        // The ordinary case, and the important one: re-creating here would end every session the
        // user left running, on every launch.
        let f = facts("micold-daemon:0.27.0", Some("abc"), true);
        assert_eq!(
            adopt(Some(&f), "micold-daemon:0.27.0", &[], "micold-net"),
            Adoption::Attach(ContainerId("9f2b".into()))
        );
    }

    #[test]
    fn our_stopped_sandbox_is_started_not_replaced() {
        // The state is intact; only the process is gone. Replacing it would be a data loss dressed
        // up as a recovery.
        let f = facts("micold-daemon:0.27.0", Some("abc"), false);
        assert_eq!(
            adopt(Some(&f), "micold-daemon:0.27.0", &[], "micold-net"),
            Adoption::Start(ContainerId("9f2b".into()))
        );
    }

    #[test]
    fn a_different_image_is_replaced_with_the_reason_named() {
        let f = facts("micold-daemon:0.26.0", Some("abc"), true);
        match adopt(Some(&f), "micold-daemon:0.27.0", &[], "micold-net") {
            Adoption::Replace { reason, .. } => {
                let text = reason.describe();
                assert!(text.contains("0.26.0"), "{text}");
                assert!(text.contains("0.27.0"), "{text}");
            }
            other => panic!("expected Replace, got {other:?}"),
        }
    }

    #[test]
    fn a_fingerprint_difference_never_replaces_a_container() {
        // Release 806 compares nothing but the image: the handshake version rule decides whether a
        // daemon is current, and provisioning replaces a stale one in place (R10).
        let f = facts("micold-basic:dev", Some("old"), true);
        assert_eq!(
            adopt(Some(&f), "micold-basic:dev", &[], "micold-net"),
            Adoption::Attach(ContainerId("9f2b".into()))
        );
    }

    #[test]
    fn a_running_released_image_container_is_adopted_as_legacy_and_a_stopped_one_replaced() {
        let released = "ghcr.io/jaroslawherod/micold-daemon:0.30.0";
        let running = facts(released, Some("abc"), true);
        assert_eq!(
            adopt(
                Some(&running),
                crate::fleet::sandbox::basic_image::BASIC_IMAGE,
                &[],
                "micold-net"
            ),
            Adoption::Legacy(ContainerId("9f2b".into()))
        );
        let stopped = facts(released, Some("abc"), false);
        assert!(matches!(
            adopt(
                Some(&stopped),
                crate::fleet::sandbox::basic_image::BASIC_IMAGE,
                &[],
                "micold-net"
            ),
            Adoption::Replace { .. }
        ));
        let other = facts("acme/x:1", None, true);
        assert!(matches!(
            adopt(
                Some(&other),
                crate::fleet::sandbox::basic_image::BASIC_IMAGE,
                &[],
                "micold-net"
            ),
            Adoption::Replace { .. }
        ));
    }

    #[test]
    fn a_container_without_the_configuration_mount_is_replaced_not_attached() {
        // #1527: its daemon, started over SSH with no environment, would run on defaults.
        let mut old = facts("micold-daemon:0.27.0", None, true);
        old.mount_destinations = vec!["/home/u/p".into(), "/var/lib/micold-ai-ide".into()];
        assert!(matches!(
            adopt(Some(&old), "micold-daemon:0.27.0", &[], "micold-net"),
            Adoption::Replace {
                reason: StaleReason::MadeBeforeConfigDelivery,
                ..
            }
        ));
        let mut current = facts("micold-daemon:0.27.0", None, true);
        current.mount_destinations = vec![
            "/home/u/p".into(),
            "/var/lib/micold-ai-ide".into(),
            "/run/micold/config".into(),
        ];
        assert!(matches!(
            adopt(Some(&current), "micold-daemon:0.27.0", &[], "micold-net"),
            Adoption::Attach(_)
        ));
    }

    #[test]
    fn a_container_mounting_a_retired_credential_is_replaced_even_running_or_legacy() {
        let retired = vec![std::path::PathBuf::from("/home/u/.git-credentials")];
        let mut ours = facts("micold-daemon:0.27.0", Some("abc"), true);
        ours.mount_destinations = vec!["/home/u/.git-credentials".into()];
        assert_eq!(
            adopt(Some(&ours), "micold-daemon:0.27.0", &retired, "micold-net"),
            Adoption::Replace {
                id: ContainerId("9f2b".into()),
                reason: StaleReason::RetiredCredentialMount {
                    destination: "/home/u/.git-credentials".into(),
                },
            }
        );
        let mut legacy = facts(
            "ghcr.io/jaroslawherod/micold-daemon:0.30.0",
            Some("abc"),
            true,
        );
        legacy.mount_destinations = vec!["/home/u/.git-credentials".into()];
        assert!(matches!(
            adopt(
                Some(&legacy),
                crate::fleet::sandbox::basic_image::BASIC_IMAGE,
                &retired,
                "micold-net"
            ),
            Adoption::Replace {
                reason: StaleReason::RetiredCredentialMount { .. },
                ..
            }
        ));
        // Without the mount the same container is attached as before.
        ours.mount_destinations = vec!["/home/u/project".into(), "/run/micold/config".into()];
        assert_eq!(
            adopt(Some(&ours), "micold-daemon:0.27.0", &retired, "micold-net"),
            Adoption::Attach(ContainerId("9f2b".into()))
        );
    }

    #[test]
    fn a_container_without_the_git_identity_label_is_replaced_even_running_or_legacy() {
        let replaced = Adoption::Replace {
            id: ContainerId("9f2b".into()),
            reason: StaleReason::MadeBeforeCredentialRemoval,
        };
        let mut ours = facts("micold-daemon:0.27.0", Some("abc"), true);
        ours.git_identity_free = false;
        assert_eq!(
            adopt(Some(&ours), "micold-daemon:0.27.0", &[], "micold-net"),
            replaced
        );
        let mut legacy = facts(
            "ghcr.io/jaroslawherod/micold-daemon:0.30.0",
            Some("abc"),
            true,
        );
        legacy.git_identity_free = false;
        assert_eq!(
            adopt(
                Some(&legacy),
                crate::fleet::sandbox::basic_image::BASIC_IMAGE,
                &[],
                "micold-net"
            ),
            replaced
        );
        // Labelled, the same container is attached as before.
        ours.git_identity_free = true;
        assert_eq!(
            adopt(Some(&ours), "micold-daemon:0.27.0", &[], "micold-net"),
            Adoption::Attach(ContainerId("9f2b".into()))
        );
    }

    #[test]
    fn stages_map_onto_provisioning_steps() {
        use crate::fleet::provision::Step;
        assert_eq!(Stage::Acquiring.step(), Step::Acquire);
        assert_eq!(Stage::Probing.step(), Step::Acquire);
        assert_eq!(Stage::Creating.step(), Step::CreateContainer);
        assert_eq!(Stage::Starting.step(), Step::CreateContainer);
    }
}
