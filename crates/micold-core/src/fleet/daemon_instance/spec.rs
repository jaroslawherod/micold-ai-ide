//! The two resources' fields (data-model.md): what a template allows, what an instance asks for,
//! and the status the listener writes. An instance names a template, a role and a daemon; it never
//! carries an image, command, env, volume or privilege (FR-005).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use crate::platform::client_api::worker_tuning::SizeRange;

use super::termination::{CountedPod, Termination};
use crate::fleet::provisioning::settings::is_quantity;
use crate::fleet::provisioning::{AllowedSecret, KubernetesSettings};

/// Smallest processor request, millicpus.
pub const CPU_MILLI_MIN: u32 = 50;
/// Largest processor request, millicpus.
pub const CPU_MILLI_MAX: u32 = 64_000;
/// Smallest memory request, bytes (64 MiB).
pub const MEMORY_BYTES_MIN: u64 = 64 * 1024 * 1024;
/// Instances a template allows when it does not say.
pub const DEFAULT_MAX_INSTANCES: u32 = 10;

/// The role a daemon plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// One pod of its own.
    Coordinator,
    /// Runs inside a coordinator's pod; not made by the listener in this version (FR-008).
    Worker,
}

/// One resource as Kubernetes writes it: `requests` and, optionally, `limits`, both quantities
/// (`500m`, `8Gi`). A limit may be above the request (#3110, #3143), never below it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ResourceQuantities {
    /// The request, a Kubernetes quantity.
    pub requests: String,
    /// The limit; empty means the request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limits: Option<String>,
}

impl ResourceQuantities {
    /// Both quantities of the same value, as the tests and defaults write them.
    pub fn both(quantity: &str) -> Self {
        Self {
            requests: quantity.into(),
            limits: Some(quantity.into()),
        }
    }
}

/// Resources of one role, in the standard Kubernetes shape.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Resources {
    /// Processor, millicpus 50 to 64000 (`500m`, `2`, `0.5`).
    pub cpu: ResourceQuantities,
    /// Memory, at least 64 MiB (`8Gi`, `512Mi`, bytes).
    pub memory: ResourceQuantities,
}

/// A processor quantity (`500m`, `2`, `0.5`) in millicpus.
pub(crate) fn parse_cpu_milli(text: &str) -> Option<u32> {
    let text = text.trim();
    if let Some(m) = text.strip_suffix('m') {
        return m.parse::<u32>().ok();
    }
    let cores: f64 = text.parse().ok()?;
    let milli = (cores * 1000.0).round();
    (milli >= 0.0 && milli <= f64::from(u32::MAX)).then_some(milli as u32)
}

/// A memory quantity (`8Gi`, `512Mi`, bytes) in bytes.
pub(super) fn memory_bytes(text: &str) -> Option<u64> {
    crate::fleet::kube_settings::Quantity::parse_k8s(text.trim()).map(|q| q.0)
}

impl Resources {
    /// The processor request in millicpus; `None` when it is not a quantity.
    pub fn cpu_milli(&self) -> Option<u32> {
        parse_cpu_milli(&self.cpu.requests)
    }

    /// The processor limit in millicpus, the request without one; `None` when it is not a
    /// quantity.
    pub fn cpu_limit_milli(&self) -> Option<u32> {
        parse_cpu_milli(self.cpu.limits.as_ref().unwrap_or(&self.cpu.requests))
    }

    /// The memory request in bytes; `None` when it is not a quantity.
    pub fn memory_bytes(&self) -> Option<u64> {
        memory_bytes(&self.memory.requests)
    }

    /// The memory limit in bytes, the request without one; `None` when it is not a quantity.
    pub fn memory_limit_bytes(&self) -> Option<u64> {
        memory_bytes(self.memory.limits.as_ref().unwrap_or(&self.memory.requests))
    }
}

/// Resources per role.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Roles {
    /// A coordinator's pod.
    pub coordinator: Resources,
    /// A worker's share; unused for pods in this version.
    pub worker: Resources,
}

/// What releasing an instance does to its volume claim.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Retention {
    /// The claim is deleted with the instance.
    #[default]
    Delete,
    /// The claim stays.
    Keep,
}

/// The volume of an instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Storage {
    /// The claim's size, a Kubernetes quantity such as `5Gi`.
    #[schemars(length(min = 1))]
    pub size: String,
    /// The storage class; the cluster default when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class_name: Option<String>,
    /// What release does to the claim.
    #[serde(default)]
    pub retention: Retention,
}

/// A credential an instance's pod may mount.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TemplateSecret {
    /// The AI CLI whose sign-in Secret is mounted.
    #[schemars(length(min = 1))]
    pub sign_in: String,
}

/// One environment variable every pod of a template gets (#2722). Set by whoever installs the
/// template, never by an instance (FR-005).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TemplateEnv {
    /// The variable's name.
    #[schemars(length(min = 1))]
    pub name: String,
    /// Its value.
    #[serde(default)]
    pub value: String,
}

/// Variables the pod builder sets itself; a template may not change them.
pub const RESERVED_ENV: [&str; 2] = ["HOME", "MICOLD_LOG_STDERR"];

fn default_max_instances() -> u32 {
    DEFAULT_MAX_INSTANCES
}

fn default_rollout_concurrency() -> u32 {
    1
}

fn is_one(n: &u32) -> bool {
    *n == 1
}

fn default_memory_limits() -> SizeRange {
    SizeRange::new("1Gi", "12Gi")
}

fn default_cpu_limits() -> SizeRange {
    SizeRange::new("500m", "8")
}

/// The limits of the values a project's workers may get (#2996, FR-017).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerLimits {
    /// Memory, 1Gi to 12Gi when it is not given.
    #[serde(default = "default_memory_limits")]
    pub memory: SizeRange,
    /// Processor, 500m to 8 when it is not given.
    #[serde(default = "default_cpu_limits")]
    pub cpu: SizeRange,
}

impl Default for WorkerLimits {
    fn default() -> Self {
        Self {
            memory: default_memory_limits(),
            cpu: default_cpu_limits(),
        }
    }
}

/// The desired shape of every instance made from a template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DaemonTemplateSpec {
    /// The daemon image.
    #[schemars(length(min = 1))]
    pub image: String,
    /// Resources per role.
    pub roles: Roles,
    /// The volume.
    pub storage: Storage,
    /// Credentials an instance's pod may mount.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_secrets: Vec<TemplateSecret>,
    /// Extra environment of the daemon container of every pod (#2722).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env: Vec<TemplateEnv>,
    /// The most instances that may use the template at once.
    #[serde(default = "default_max_instances")]
    #[schemars(range(min = 1))]
    pub max_instances: u32,
    /// How many instances of the template roll out a template change at once (#2794).
    #[serde(
        default = "default_rollout_concurrency",
        skip_serializing_if = "is_one"
    )]
    #[schemars(range(min = 1))]
    pub rollout_concurrency: u32,
    /// The limits of a project's own worker sizes (#2996); not in the template hash, so a changed
    /// limit rolls nothing out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_limits: Option<WorkerLimits>,
}

fn resources_refusal(role: &str, r: &Resources) -> Option<String> {
    let Some(cpu) = r.cpu_milli() else {
        return Some(format!(
            "roles.{role}.cpu.requests must be a quantity like 500m"
        ));
    };
    let Some(memory) = r.memory_bytes() else {
        return Some(format!(
            "roles.{role}.memory.requests must be a quantity like 8Gi"
        ));
    };
    if !(CPU_MILLI_MIN..=CPU_MILLI_MAX).contains(&cpu) {
        Some(format!("roles.{role}.cpu.requests must be 50m to 64"))
    } else if memory < MEMORY_BYTES_MIN {
        Some(format!(
            "roles.{role}.memory.requests must be at least 64Mi"
        ))
    } else if r.cpu_limit_milli().is_none_or(|limit| limit < cpu) {
        Some(format!(
            "roles.{role}.cpu.limits must be a quantity not below requests"
        ))
    } else if r.memory_limit_bytes().is_none_or(|limit| limit < memory) {
        Some(format!(
            "roles.{role}.memory.limits must be a quantity not below requests"
        ))
    } else {
        None
    }
}

/// Why `limits` cannot be kept: each is a size that a role may have, the smallest first.
fn limits_refusal(limits: &WorkerLimits) -> Option<String> {
    let cpu = |text: &str| parse_cpu_milli(text).map(u64::from);
    let cpu_bounds = u64::from(CPU_MILLI_MIN)..=u64::from(CPU_MILLI_MAX);
    let Some((min, max)) = limits.memory.range(memory_bytes) else {
        return Some("workerLimits.memory must be quantities like 8Gi".into());
    };
    let Some((cpu_min, cpu_max)) = limits.cpu.range(cpu) else {
        return Some("workerLimits.cpu must be quantities like 500m".into());
    };
    if min > max {
        Some("workerLimits.memory.min must not be above max".into())
    } else if cpu_min > cpu_max {
        Some("workerLimits.cpu.min must not be above max".into())
    } else if min < MEMORY_BYTES_MIN {
        Some("workerLimits.memory.min must be at least 64Mi".into())
    } else if !cpu_bounds.contains(&cpu_min) || !cpu_bounds.contains(&cpu_max) {
        Some("workerLimits.cpu must be 50m to 64".into())
    } else {
        None
    }
}

impl DaemonTemplateSpec {
    /// The limits of a project's worker sizes, the defaults where the template has none.
    pub fn limits(&self) -> WorkerLimits {
        self.worker_limits.clone().unwrap_or_default()
    }

    /// Why the template cannot make pods, in plain words; `None` when it can.
    pub fn refusal(&self) -> Option<String> {
        if self.image.trim().is_empty() {
            return Some("image must not be empty".into());
        }
        if let Some(r) = resources_refusal("coordinator", &self.roles.coordinator)
            .or_else(|| resources_refusal("worker", &self.roles.worker))
        {
            return Some(r);
        }
        if !is_quantity(self.storage.size.trim()) {
            return Some("storage.size must be a Kubernetes quantity like 5Gi".into());
        }
        if self.max_instances == 0 {
            return Some("maxInstances must be at least 1".into());
        }
        if self.rollout_concurrency == 0 {
            return Some("rolloutConcurrency must be at least 1".into());
        }
        if let Some(r) = self.worker_limits.as_ref().and_then(limits_refusal) {
            return Some(r);
        }
        let mut seen = std::collections::BTreeSet::new();
        for secret in &self.allowed_secrets {
            if !seen.insert(secret.sign_in.as_str()) {
                return Some(format!("allowedSecrets lists {} twice", secret.sign_in));
            }
        }
        let mut names = std::collections::BTreeSet::new();
        for var in &self.env {
            if RESERVED_ENV.contains(&var.name.as_str()) {
                return Some(format!("env must not set {}: the pod sets it", var.name));
            }
            if !names.insert(var.name.as_str()) {
                return Some(format!("env lists {} twice", var.name));
            }
        }
        None
    }
}

/// `size` where it is another one than `other`: the second memory or processor number of a pod is
/// only there then, so that every pod with two equal ones stays as it is (#3110 FR-007).
pub(super) fn apart<T: PartialEq>(size: Option<T>, other: T) -> Option<T> {
    size.filter(|size| *size != other)
}

/// The settings the pod of a `role` instance is built from (FR-007).
pub fn settings_for(template: &DaemonTemplateSpec, role: Role) -> KubernetesSettings {
    let resources = match role {
        Role::Coordinator => &template.roles.coordinator,
        Role::Worker => &template.roles.worker,
    };
    // `refusal` has checked the sizes; a template that fails it makes no pod.
    let memory_bytes = resources.memory_bytes().unwrap_or(0);
    let cpu_milli = resources.cpu_milli().unwrap_or(0);
    KubernetesSettings {
        image: template.image.clone(),
        storage_size: template.storage.size.clone(),
        storage_class: template.storage.class_name.clone(),
        cpu_milli,
        cpu_limit_milli: apart(resources.cpu_limit_milli(), cpu_milli),
        memory_bytes,
        memory_limit_bytes: apart(resources.memory_limit_bytes(), memory_bytes),
        allowed_secrets: template
            .allowed_secrets
            .iter()
            .map(|s| AllowedSecret::SignIn {
                cli: s.sign_in.clone(),
            })
            .collect(),
        project_repo: None,
    }
}

/// What the listener last saw of a template.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DaemonTemplateStatus {
    /// The template generation this status answers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_generation: Option<i64>,
    /// Instances counted against `maxInstances`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instances: Option<u32>,
}

/// The template an instance is made from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TemplateRef {
    /// The template's name.
    #[schemars(length(min = 1, max = 253))]
    pub name: String,
}

/// The coordinator a worker runs in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ParentRef {
    /// The coordinator instance's name.
    #[schemars(length(min = 1, max = 253))]
    pub name: String,
}

/// The project's values for a worker's pod (#2996).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerSettingsRef {
    /// The `WorkerSettings` object's name. There may be none: the project then has no value.
    #[schemars(length(min = 1, max = 253))]
    pub name: String,
}

/// One daemon the orchestrator asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DaemonInstanceSpec {
    /// The template.
    pub template_ref: TemplateRef,
    /// The role.
    pub role: Role,
    /// The coordinator, for a worker only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<ParentRef>,
    /// The orchestrator's daemon id.
    #[schemars(regex(pattern = r"^[A-Za-z0-9_.-]{1,64}$"))]
    pub daemon_id: String,
    /// The daemon's name as people see it.
    #[schemars(length(min = 1, max = 80))]
    pub display_name: String,
    /// The project's values, for a worker only; may be set once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_settings_ref: Option<WorkerSettingsRef>,
    /// Delete the pod and keep the volume.
    #[serde(default)]
    pub suspended: bool,
    /// The next pod of a worker takes the sizes of `status.applied` (#3079).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_last_size: bool,
}

impl DaemonInstanceSpec {
    /// Why the instance is not acceptable, as the CRD's validation says it.
    pub fn refusal(&self) -> Option<&'static str> {
        let id_ok = (1..=64).contains(&self.daemon_id.len())
            && self
                .daemon_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'));
        let name_chars = self.display_name.chars().count();
        if !id_ok {
            Some("daemonId must be 1 to 64 of A-Z a-z 0-9 _ . -")
        } else if !(1..=80).contains(&name_chars) || self.display_name.chars().any(char::is_control)
        {
            Some("displayName must be 1 to 80 characters, no control characters")
        } else if (self.role == Role::Worker) != self.parent.is_some() {
            Some("parent is required for a worker and forbidden for a coordinator")
        } else if self.role != Role::Worker && self.worker_settings_ref.is_some() {
            Some("workerSettingsRef is for a worker only")
        } else if self.role != Role::Worker && self.keep_last_size {
            Some("keepLastSize is for a worker only")
        } else {
            None
        }
    }
}

/// Where an instance is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Phase {
    /// Waiting: see the reason.
    Pending,
    /// The listener is making the objects.
    Creating,
    /// The pod exists and is not running yet.
    Starting,
    /// The pod runs.
    Ready,
    /// A template change is rolling out to the instance, or waits its turn (#2794).
    Updating,
    /// The pod is deleted, the volume kept.
    Suspended,
    /// The listener gave up; terminal until replaced.
    Failed,
    /// Deleted; the listener is releasing the objects.
    Terminating,
}

impl Phase {
    /// Whether an instance in this phase counts against its template's `maxInstances`.
    pub fn counts(self) -> bool {
        matches!(
            self,
            Phase::Creating | Phase::Starting | Phase::Ready | Phase::Updating | Phase::Suspended
        )
    }
}

/// Why an instance is where it is (a closed set; messages never carry a secret, FR-012).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Reason {
    /// The named template does not exist.
    TemplateMissing,
    /// The template is not valid.
    TemplateInvalid,
    /// The template's `maxInstances` is reached.
    TemplateFull,
    /// The role is not made by the listener.
    Unsupported,
    /// The image could not be pulled.
    ImagePull,
    /// No node can run the pod.
    Unschedulable,
    /// The quota refused an object.
    QuotaExceeded,
    /// The daemon keeps crashing.
    CrashLoop,
    /// The volume could not be made or bound.
    StorageFailed,
    /// The orchestrator gave no enrolment token.
    EnrollmentTokenUnavailable,
    /// An object of the daemon's name exists and belongs to something else.
    NameClash,
    /// Something unexpected.
    Internal,
    /// A template change waits for other instances of the template to finish rolling out.
    RolloutPending,
    /// The template's storage differs from the instance's claim, which is not changed.
    StorageDrift,
    /// The daemon enrolled and its volume holds no certificate: the volume is new or was emptied.
    IdentityMissing,
}

impl DaemonInstanceStatus {
    /// Whether the instance holds a slot of its template's `maxInstances`: a counting phase, or
    /// `Pending` after it passed the capacity check and its objects could not be made yet (an
    /// enrolment token, a quota, a name clash). Without this, instances admitted but waiting on the
    /// orchestrator never fill the template and a later one is admitted beyond the limit. A worker
    /// that is suspended and has no pod left holds none (#2968).
    pub fn counts(&self) -> bool {
        if self.is_away() {
            return false;
        }
        self.phase.counts()
            || (self.phase == Phase::Pending
                && self.reason.is_some_and(|r| {
                    !matches!(
                        r,
                        Reason::TemplateMissing
                            | Reason::TemplateInvalid
                            | Reason::TemplateFull
                            | Reason::Unsupported
                    )
                }))
    }

    /// Whether it is suspended and none of its pods is left, for certain: its place is free (#2968).
    pub fn is_away(&self) -> bool {
        self.phase == Phase::Suspended && self.pod_left == Some(false)
    }
}

impl Reason {
    /// Whether the instance waits for room: a place in its template, a node, the quota (#2915 R4).
    pub fn is_room(self) -> bool {
        matches!(
            self,
            Reason::TemplateFull | Reason::Unschedulable | Reason::QuotaExceeded
        )
    }

    /// Every reason.
    pub const ALL: [Reason; 15] = [
        Reason::TemplateMissing,
        Reason::TemplateInvalid,
        Reason::TemplateFull,
        Reason::Unsupported,
        Reason::ImagePull,
        Reason::Unschedulable,
        Reason::QuotaExceeded,
        Reason::CrashLoop,
        Reason::StorageFailed,
        Reason::EnrollmentTokenUnavailable,
        Reason::NameClash,
        Reason::Internal,
        Reason::RolloutPending,
        Reason::StorageDrift,
        Reason::IdentityMissing,
    ];

    /// The reason in plain words.
    pub fn message(self) -> &'static str {
        match self {
            Reason::TemplateMissing => "the daemon template does not exist",
            Reason::TemplateInvalid => "the daemon template is not valid",
            Reason::TemplateFull => "the daemon template's instance limit is reached",
            Reason::Unsupported => "this listener does not make a daemon of the role",
            Reason::ImagePull => "the daemon image could not be pulled",
            Reason::Unschedulable => "no node can run the daemon pod",
            Reason::QuotaExceeded => "the namespace quota refused the daemon's objects",
            Reason::CrashLoop => "the daemon keeps crashing",
            Reason::StorageFailed => "the daemon volume could not be created or bound",
            Reason::EnrollmentTokenUnavailable => {
                "the orchestrator did not give an enrolment token yet"
            }
            Reason::NameClash => "an object of the daemon's name belongs to something else",
            Reason::Internal => "the listener failed unexpectedly",
            Reason::RolloutPending => {
                "a template change waits for other instances of the template to roll out"
            }
            Reason::StorageDrift => {
                "the template's storage differs from the volume claim, which is not changed"
            }
            Reason::IdentityMissing => {
                "the daemon volume holds no certificate: it is new or was emptied, so the daemon \
                 cannot link"
            }
        }
    }
}

/// The project's values that a worker's pod is made from (#2996).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AppliedSettings {
    /// The hash of the values, as the pod carries it.
    pub settings_hash: String,
    /// The pod's memory limit, a quantity.
    pub memory: String,
    /// Its memory request, when that is another one than the limit (#3110).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_request: Option<String>,
    /// The pod's processor limit, a quantity.
    pub cpu: String,
    /// Its processor request, when that is another one than the limit (#3143).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_request: Option<String>,
}

/// What the listener last did with an instance; written only by the listener.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DaemonInstanceStatus {
    /// The phase.
    pub phase: Phase,
    /// Why, as a code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<Reason>,
    /// Why, in plain words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// The instance's current pod, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pod_name: Option<String>,
    /// Worker only: whether a pod of the instance may still run, one that terminates included
    /// (#2968). Absent, from an older listener: it may.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pod_left: Option<bool>,
    /// The instance's Deployment (#2794), once applied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workload_name: Option<String>,
    /// The template generation the pod was built from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_generation: Option<i64>,
    /// The hash of the template inputs the Deployment's pod template was built from (#2794).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_hash: Option<String>,
    /// Worker only: what the pod last bound to a node was made from; kept while there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applied: Option<AppliedSettings>,
    /// Worker only: what the next pod is made from, while no pod is bound to a node.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wanted: Option<AppliedSettings>,
    /// How the daemon's container ended last (#2996), kept over its pods.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_termination: Option<Termination>,
    /// How often the container started again or the pod was replaced since the instance was made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restarts: Option<u32>,
    /// The pod that `restarts` counted last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counted_pod: Option<CountedPod>,
    /// Failed attempts so far.
    #[serde(default)]
    pub attempts: u32,
    /// When the phase last changed, RFC 3339.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_transition_time: Option<String>,
    /// The instance generation this status answers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_generation: Option<i64>,
}

impl DaemonInstanceStatus {
    /// A status in `phase`, no reason.
    pub fn new(phase: Phase) -> Self {
        Self {
            phase,
            reason: None,
            message: None,
            pod_name: None,
            pod_left: None,
            workload_name: None,
            template_generation: None,
            template_hash: None,
            applied: None,
            wanted: None,
            last_termination: None,
            restarts: None,
            counted_pod: None,
            attempts: 0,
            last_transition_time: None,
            observed_generation: None,
        }
    }

    /// The same status with `reason` and its message.
    pub fn with_reason(mut self, reason: Reason) -> Self {
        self.reason = Some(reason);
        self.message = Some(reason.message().to_owned());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::super::worker_settings::pod_values;
    use super::super::workload::template_hash;
    use super::*;
    use serde_json::json;

    pub(crate) fn template() -> DaemonTemplateSpec {
        serde_json::from_value(json!({
            "image": "micold-daemon:1",
            "roles": {
                "coordinator": {"cpu": {"requests": "250m"}, "memory": {"requests": "256Mi"}},
                "worker": {"cpu": {"requests": "100m"}, "memory": {"requests": "128Mi"}}
            },
            "storage": {"size": "1Gi"},
            "allowedSecrets": [{"signIn": "claude"}]
        }))
        .unwrap()
    }

    /// #2968: a place is free only when it is certain that nothing runs in it.
    #[test]
    fn a_suspended_instance_counts_unless_it_says_that_no_pod_is_left() {
        let suspended = |pod_left| DaemonInstanceStatus {
            pod_left,
            ..DaemonInstanceStatus::new(Phase::Suspended)
        };
        assert!(suspended(None).counts(), "an older listener wrote it");
        assert!(suspended(Some(true)).counts());
        assert!(!suspended(Some(false)).counts());
        let ready = DaemonInstanceStatus {
            pod_left: Some(false),
            ..DaemonInstanceStatus::new(Phase::Ready)
        };
        assert!(ready.counts() && !ready.is_away());
    }

    /// #3079: only a worker may be told to keep its last size; left out it is not set.
    #[test]
    fn keep_last_size_is_for_a_worker_only_and_left_out_when_false() {
        let worker: DaemonInstanceSpec = serde_json::from_value(json!({
            "templateRef": {"name": "default"}, "role": "worker", "daemonId": "d1",
            "displayName": "w", "parent": {"name": "coordinator-c1"}
        }))
        .unwrap();
        assert!(!worker.keep_last_size);
        assert_eq!(
            serde_json::to_value(&worker).unwrap().get("keepLastSize"),
            None
        );
        let kept = DaemonInstanceSpec {
            keep_last_size: true,
            ..worker
        };
        assert_eq!(
            serde_json::to_value(&kept).unwrap()["keepLastSize"],
            json!(true)
        );
        assert_eq!(kept.refusal(), None);
        let coordinator = DaemonInstanceSpec {
            role: Role::Coordinator,
            parent: None,
            ..kept
        };
        assert_eq!(
            coordinator.refusal(),
            Some("keepLastSize is for a worker only")
        );
    }

    #[test]
    fn a_template_defaults_retention_and_max_instances() {
        let t = template();
        assert_eq!(t.storage.retention, Retention::Delete);
        assert_eq!(t.max_instances, 10);
        assert_eq!(t.refusal(), None);
    }

    #[test]
    fn a_template_refuses_reserved_and_repeated_env() {
        let var = |name: &str| TemplateEnv {
            name: name.into(),
            value: "x".into(),
        };
        let mut t = template();
        t.env = vec![var("MICOLD_GITHUB_API_URL"), var("PATH")];
        assert_eq!(t.refusal(), None);
        t.env.push(var("HOME"));
        assert!(t.refusal().unwrap().contains("must not set HOME"));
        t.env = vec![var("PATH"), var("PATH")];
        assert!(t.refusal().unwrap().contains("env lists PATH twice"));
    }

    #[test]
    fn a_template_refuses_out_of_bound_values_and_duplicates() {
        let mut t = template();
        t.roles.coordinator.cpu = ResourceQuantities::both("10m");
        assert!(t.refusal().unwrap().contains("cpu.requests"));
        let mut t = template();
        t.roles.coordinator.cpu.limits = Some("100m".into());
        assert_eq!(
            t.refusal().as_deref(),
            Some("roles.coordinator.cpu.limits must be a quantity not below requests")
        );
        let mut t = template();
        t.roles.worker.memory = ResourceQuantities::both("1");
        assert!(t.refusal().unwrap().contains("memory.requests"));
        let mut t = template();
        t.storage.size = "lots".into();
        assert!(t.refusal().unwrap().contains("storage.size"));
        let mut t = template();
        t.allowed_secrets.push(TemplateSecret {
            sign_in: "claude".into(),
        });
        assert!(t.refusal().unwrap().contains("twice"));
        let mut t = template();
        t.image = " ".into();
        assert!(t.refusal().is_some());
    }

    /// `template()` whose `role` has `memory`.
    fn with_memory(role: Role, memory: serde_json::Value) -> DaemonTemplateSpec {
        let mut t = template();
        let of_role = match role {
            Role::Coordinator => &mut t.roles.coordinator,
            Role::Worker => &mut t.roles.worker,
        };
        of_role.memory = serde_json::from_value(memory).unwrap();
        t
    }

    /// #3110 FR-001, FR-007: the second number is there only where it is another one.
    #[test]
    fn a_memory_limit_above_the_request_reaches_the_settings_of_its_role() {
        for role in [Role::Coordinator, Role::Worker] {
            for (memory, request, limit) in [
                (json!({"requests": "2Gi"}), 2 << 30, None),
                (json!({"requests": "2Gi", "limits": "2Gi"}), 2 << 30, None),
                (
                    json!({"requests": "2Gi", "limits": "2048Mi"}),
                    2 << 30,
                    None,
                ),
                (
                    json!({"requests": "2Gi", "limits": "6Gi"}),
                    2 << 30,
                    Some(6 << 30),
                ),
            ] {
                let t = with_memory(role, memory.clone());
                assert_eq!(t.refusal(), None, "{memory}");
                let made = settings_for(&t, role);
                assert_eq!(
                    (made.memory_bytes, made.memory_limit_bytes),
                    (request, limit),
                    "{role:?} {memory}"
                );
            }
        }
    }

    /// #3110 FR-002.
    #[test]
    fn a_memory_limit_below_the_request_is_refused_for_its_role() {
        for (role, name) in [(Role::Coordinator, "coordinator"), (Role::Worker, "worker")] {
            for limit in ["1Gi", "2047Mi", "lots", ""] {
                let t = with_memory(role, json!({"requests": "2Gi", "limits": limit}));
                assert_eq!(
                    t.refusal(),
                    Some(format!(
                        "roles.{name}.memory.limits must be a quantity not below requests"
                    )),
                    "{limit}"
                );
            }
        }
    }

    #[test]
    fn a_template_refuses_limits_that_no_size_can_keep() {
        let limits = |memory: (&str, &str), cpu: (&str, &str)| {
            let mut t = template();
            t.worker_limits = Some(WorkerLimits {
                memory: SizeRange::new(memory.0, memory.1),
                cpu: SizeRange::new(cpu.0, cpu.1),
            });
            t.refusal()
        };
        assert_eq!(limits(("1Gi", "1Gi"), ("500m", "0.5")), None);
        let refused = [
            (limits(("4Gi", "2Gi"), ("500m", "8")), "workerLimits.memory"),
            (limits(("1Gi", "12Gi"), ("2", "1500m")), "workerLimits.cpu"),
            (
                limits(("1Gi", "lots"), ("500m", "8")),
                "workerLimits.memory",
            ),
            (limits(("1Gi", "12Gi"), ("some", "8")), "workerLimits.cpu"),
            (
                limits(("1Mi", "12Gi"), ("500m", "8")),
                "workerLimits.memory",
            ),
            (limits(("1Gi", "12Gi"), ("1m", "8")), "workerLimits.cpu"),
            (limits(("1Gi", "12Gi"), ("500m", "65")), "workerLimits.cpu"),
        ];
        for (got, field) in refused {
            assert!(got.as_deref().is_some_and(|g| g.contains(field)), "{got:?}");
        }
    }

    #[test]
    fn a_limit_that_is_not_given_is_the_default() {
        assert_eq!(template().limits(), WorkerLimits::default());
        let some: WorkerLimits =
            serde_json::from_value(json!({"cpu": {"min": "1", "max": "2"}})).unwrap();
        assert_eq!(some.memory, SizeRange::new("1Gi", "12Gi"));
    }

    #[test]
    fn settings_take_the_role_resources_and_the_template_rest() {
        let t = template();
        let c = settings_for(&t, Role::Coordinator);
        assert_eq!((c.cpu_milli, c.memory_bytes), (250, 268435456));
        assert_eq!(c.image, "micold-daemon:1");
        assert_eq!(c.storage_size, "1Gi");
        assert_eq!(
            c.allowed_secrets,
            [AllowedSecret::SignIn {
                cli: "claude".into()
            }]
        );
        let w = settings_for(&t, Role::Worker);
        assert_eq!((w.cpu_milli, w.memory_bytes), (100, 134217728));
    }

    /// #3143: the processor limit may be above the request, and is a second number only then.
    #[test]
    fn a_processor_limit_above_the_request_reaches_the_settings_of_its_role() {
        for role in [Role::Coordinator, Role::Worker] {
            let with_cpu = |limit: Option<&str>| {
                let mut t = template();
                let resources = match role {
                    Role::Coordinator => &mut t.roles.coordinator,
                    Role::Worker => &mut t.roles.worker,
                };
                resources.cpu.requests = "1".into();
                resources.cpu.limits = limit.map(str::to_owned);
                t
            };
            for (limit, made_limit) in [
                (None, None),
                (Some("1"), None),
                (Some("1000m"), None),
                (Some("4"), Some(4000)),
            ] {
                let t = with_cpu(limit);
                assert_eq!(t.refusal(), None, "{limit:?}");
                let made = settings_for(&t, role);
                assert_eq!(
                    (made.cpu_milli, made.cpu_limit_milli),
                    (1000, made_limit),
                    "{role:?} {limit:?}"
                );
            }
            for limit in ["500m", "lots"] {
                let refusal = with_cpu(Some(limit)).refusal().unwrap();
                assert!(
                    refusal.ends_with(".cpu.limits must be a quantity not below requests"),
                    "{refusal}"
                );
            }
        }
    }

    /// The template of a real installation, whose limits equal its requests.
    fn installed() -> DaemonTemplateSpec {
        serde_json::from_value(json!({
            "image": "registry.example/micold-daemon:1.2.3",
            "roles": {
                "coordinator": {"cpu": {"requests": "1", "limits": "1"},
                    "memory": {"requests": "2Gi", "limits": "2Gi"}},
                "worker": {"cpu": {"requests": "4", "limits": "4"},
                    "memory": {"requests": "6Gi", "limits": "6Gi"}}
            },
            "storage": {"size": "20Gi", "className": "fast"},
            "allowedSecrets": [{"signIn": "claude"}],
            "env": [{"name": "A", "value": "1"}]
        }))
        .unwrap()
    }

    /// #3110 FR-007: the hash of today. Another one rolls out every daemon when the listener is
    /// upgraded, so do not change these values without a new `POD_BUILDER_VERSION`.
    #[test]
    fn the_template_hash_of_equal_limits_is_that_of_an_earlier_release() {
        let hash = |t: &DaemonTemplateSpec, role| template_hash(&settings_for(t, role), &t.env);
        let (plain, installed) = (template(), installed());
        assert_eq!(
            [
                hash(&plain, Role::Coordinator),
                hash(&plain, Role::Worker),
                hash(&installed, Role::Coordinator),
                hash(&installed, Role::Worker),
            ],
            [
                "f08122f31f53ae78",
                "b318b490131b1876",
                "8e257077219e76a9",
                "aa045d7f087dd3fa"
            ]
        );
    }

    /// #3110 FR-007: another hash replaces the pod of every worker that waits for room.
    #[test]
    fn the_settings_hashes_without_a_request_are_those_of_an_earlier_release() {
        let hashes = |values: serde_json::Value| {
            let spec = serde_json::from_value(values).unwrap();
            let made = pod_values(Some(&spec), &installed()).unwrap();
            [made.settings_hash, made.source_hash]
        };
        assert_eq!(
            hashes(json!({"project": "p"})),
            ["bd9b47bd68c88b66", "726f850681f8f5d9"]
        );
        let some = json!({"project": "p", "memory": {"value": "16Gi", "aboveLimit": "12Gi"},
            "cpu": {"value": "2"}, "env": [{"name": "A", "value": "1"}]});
        assert_eq!(hashes(some), ["0ff9a095dcd6711f", "4dc593a8bb50456d"]);
    }

    #[test]
    fn an_instance_spec_is_camel_case_and_checks_role_and_parent() {
        let spec: DaemonInstanceSpec = serde_json::from_value(json!({
            "templateRef": {"name": "default"}, "role": "coordinator",
            "daemonId": "d1", "displayName": "coord-1"
        }))
        .unwrap();
        assert!(!spec.suspended);
        assert_eq!(spec.refusal(), None);
        let mut worker = spec.clone();
        worker.role = Role::Worker;
        assert!(worker.refusal().is_some());
        worker.parent = Some(ParentRef { name: "c".into() });
        let settings = Some(WorkerSettingsRef {
            name: "project-1".into(),
        });
        worker.worker_settings_ref = settings.clone();
        assert_eq!(worker.refusal(), None);
        let mut coordinator = spec.clone();
        coordinator.worker_settings_ref = settings;
        assert!(coordinator
            .refusal()
            .is_some_and(|r| r.contains("workerSettingsRef")));
        let mut bad = spec;
        bad.daemon_id = "a b".into();
        assert!(bad.refusal().is_some());
    }

    #[test]
    fn the_status_uses_the_documented_words() {
        let status = DaemonInstanceStatus::new(Phase::Pending).with_reason(Reason::TemplateFull);
        assert_eq!(
            serde_json::to_value(&status).unwrap(),
            json!({"phase": "Pending", "reason": "TemplateFull",
                   "message": Reason::TemplateFull.message(), "attempts": 0})
        );
        assert!(Phase::Suspended.counts() && !Phase::Pending.counts() && !Phase::Failed.counts());
        let pending = |r| DaemonInstanceStatus::new(Phase::Pending).with_reason(r);
        assert!(pending(Reason::EnrollmentTokenUnavailable).counts());
        assert!(!pending(Reason::TemplateFull).counts() && !pending(Reason::Unsupported).counts());
        assert!(!DaemonInstanceStatus::new(Phase::Pending).counts());
    }
}
