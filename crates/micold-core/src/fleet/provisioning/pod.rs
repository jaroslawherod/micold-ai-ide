//! The pod daemon's objects as data (#1957, research D1 and D7): the config and enrollment Secrets,
//! the persistent volume claim and the pod. Pure: no cluster call, so the shape every start creates
//! (non-root, read-only root, one namespace, attributable labels) is a unit test.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use super::settings::{AllowedSecret, KubernetesSettings};
use crate::fleet::worker_file::{WorkerFile, WORKER_FILE};

/// The label every object carries, so the orchestrator finds what it created.
pub const MANAGED_BY_LABEL: &str = "app.kubernetes.io/managed-by";
/// The value of [`MANAGED_BY_LABEL`].
pub const MANAGED_BY_VALUE: &str = "micold";
/// The label that attributes an object to one provisioned daemon.
pub const DAEMON_LABEL: &str = "micold.dev/daemon";
/// The daemon's directory on the volume (the chart's StatefulSet uses the same).
pub const DATA_DIR: &str = "/var/lib/micold-daemon";
/// The image of the `seed` and `clone` init containers: a shell and git, pinned like the chart's.
pub const DEFAULT_HELPER_IMAGE: &str = "docker.io/alpine/git:v2.54.1@sha256:f662909590ca05cad0928f1ff3957043b3cfd9e880af05a6318206e5a0a00f14";
const UID: u64 = 65532;
/// The longest repository slug in a clone directory name.
const CLONE_SLUG_MAX: usize = 40;
const SIGN_IN_DIR: &str = "/etc/micold/signin";
/// The allowed sign-in (`micold-signin-claude`) that carries Claude Code's token (#2722).
pub const CLAUDE_SIGN_IN: &str = "claude";
const GIT_CLI: &str = "git";

/// The names of one daemon's objects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Names {
    /// The pod, also the daemon's `target_ref`.
    pub pod: String,
    /// The config Secret (`daemon.toml`).
    pub config: String,
    /// The enrollment Secret (the single-use token).
    pub enroll: String,
    /// The persistent volume claim.
    pub pvc: String,
}

/// Object names for `daemon_id`: DNS-1123 safe whatever the id holds.
pub fn names(daemon_id: &str) -> Names {
    let slug: String = daemon_id
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .take(40)
        .collect();
    let pod = format!("micold-{}", slug.trim_matches('-'));
    Names {
        config: format!("{pod}-config"),
        enroll: format!("{pod}-enroll"),
        pvc: format!("{pod}-data"),
        pod,
    }
}

/// The labels of every object of `daemon_id`.
pub fn labels(daemon_id: &str) -> BTreeMap<String, String> {
    BTreeMap::from([
        (MANAGED_BY_LABEL.to_owned(), MANAGED_BY_VALUE.to_owned()),
        (DAEMON_LABEL.to_owned(), label_value(daemon_id)),
    ])
}

/// The Secret an allowed sign-in is read from; it must exist in the sessions namespace.
pub fn sign_in_secret_name(cli: &str) -> String {
    format!("micold-signin-{}", label_value(cli).to_ascii_lowercase())
}

/// A label value is at most 63 characters of `[A-Za-z0-9_.-]`.
fn label_value(text: &str) -> String {
    let value: String = text
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .take(63)
        .collect();
    value
        .trim_matches(|c: char| !c.is_ascii_alphanumeric())
        .to_owned()
}

/// What `micold-daemon enroll` needs.
pub struct EnrollInputs<'a> {
    /// The enrollment URL.
    pub enroll_url: &'a str,
    /// The CA fingerprint the daemon pins.
    pub ca_sha256: &'a str,
    /// The single-use token; written only into the enrollment Secret.
    pub token: &'a str,
}

/// Everything the builder needs.
pub struct PodInputs<'a> {
    /// The daemon's id: its name on the link and in the labels.
    pub daemon_id: &'a str,
    /// The daemon's display name.
    pub daemon_name: &'a str,
    /// The one sessions namespace.
    pub namespace: &'a str,
    /// The owner's settings.
    pub settings: &'a KubernetesSettings,
    /// The in-cluster URL the daemon dials (FR-015).
    pub advertise_url: &'a str,
    /// The enrollment URL, where the daemon asks for a new certificate when its own expired while it
    /// was off (#3064).
    pub enroll_url: &'a str,
    /// The image of the `seed` and `clone` init containers.
    pub helper_image: &'a str,
    /// The enrollment to perform on first start; none when the volume already holds one.
    pub enrollment: Option<EnrollInputs<'a>>,
    /// What a worker's pod is made with (#2996): it gets this as `worker.toml` beside `daemon.toml`.
    pub worker: Option<&'a WorkerFile>,
}

/// The objects of one start.
#[derive(Debug, Clone, PartialEq)]
pub struct PodManifest {
    /// The Secret holding `daemon.toml`, and a worker's `worker.toml`.
    pub config_secret: Value,
    /// The Secret holding the token, when there is an enrollment.
    pub enroll_secret: Option<Value>,
    /// The volume claim.
    pub pvc: Value,
    /// The pod.
    pub pod: Value,
}

fn meta(name: &str, inputs: &PodInputs<'_>) -> Value {
    json!({"name": name, "namespace": inputs.namespace, "labels": labels(inputs.daemon_id)})
}

fn toml_string(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The daemon's `daemon.toml`.
pub fn config_toml(inputs: &PodInputs<'_>) -> String {
    let mut text = format!(
        "schema = 1\n\n[daemon]\nname = {name}\nid = {id}\nkind = \"kubernetes\"\ndata_dir = \"{DATA_DIR}/daemon\"\n\n\
         [storage]\nclone_root = \"{DATA_DIR}/repos\"\n\n[orchestrator]\nurl = {url}\n\
         ca_file = \"{DATA_DIR}/enrollment/ca.crt\"\ncert_file = \"{DATA_DIR}/enrollment/daemon.crt\"\n\
         key_file = \"{DATA_DIR}/enrollment/daemon.key\"\nenroll_url = {enroll}\n",
        name = toml_string(inputs.daemon_name),
        id = toml_string(inputs.daemon_id),
        url = toml_string(inputs.advertise_url),
        enroll = toml_string(inputs.enroll_url),
    );
    // #2722: the Claude sign-in Secret holds a long-lived token (`claude setup-token`, key
    // `token`), which the daemon reads into CLAUDE_CODE_OAUTH_TOKEN at each session start.
    let claude = inputs
        .settings
        .allowed_secrets
        .iter()
        .any(|s| matches!(s, AllowedSecret::SignIn { cli } if cli == CLAUDE_SIGN_IN));
    if claude {
        text.push_str(&format!(
            "\n[[ai.cli]]\nid = \"claude_code\"\ntoken_file = \"{SIGN_IN_DIR}/{CLAUDE_SIGN_IN}/token\"\n"
        ));
    }
    text
}

/// Where the clone of `repo` goes: `<data>/repos/<slug(repo)>-<hash8(url)>`, the same directory
/// for the same URL, on the pod's data volume. Provisioning owns this layout (FR-026: nothing here
/// uses the kube module #2492 removes).
pub fn clone_dest(repo: &str) -> String {
    let url = repo.trim();
    let tail = url
        .trim_end_matches('/')
        .rsplit(['/', ':'])
        .next()
        .unwrap_or("");
    let name = tail.strip_suffix(".git").unwrap_or(tail);
    let slug = if name.is_empty() {
        "repo".to_owned()
    } else {
        dns_slug(name)
    };
    let hash = crate::platform::protocol::hashing::sha256_hex(url.as_bytes());
    format!("{DATA_DIR}/repos/{slug}-{}", &hash[..8])
}

/// Lowercase letters and digits, any other run as one `-`, at most [`CLONE_SLUG_MAX`] characters, `daemon` when
/// nothing is left.
fn dns_slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars().flat_map(char::to_lowercase) {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.truncate(CLONE_SLUG_MAX);
    let trimmed = out.trim_end_matches('-');
    if trimmed.is_empty() {
        "daemon".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn container_security() -> Value {
    json!({
        "runAsNonRoot": true, "runAsUser": UID, "runAsGroup": UID,
        "allowPrivilegeEscalation": false, "readOnlyRootFilesystem": true,
        "capabilities": {"drop": ["ALL"]},
    })
}

fn mount(name: &str, path: &str, read_only: bool) -> Value {
    json!({"name": name, "mountPath": path, "readOnly": read_only})
}

fn seed_container(inputs: &PodInputs<'_>) -> Value {
    json!({
        "name": "seed", "image": inputs.helper_image, "imagePullPolicy": "IfNotPresent",
        "command": ["sh", "-ec",
            // The copy a first start left is read-only (the Secret's 0400): replace it, as a start
            // after a stop runs the seed again on the kept volume.
            "mkdir -p \"$1/daemon\" \"$1/repos\" \"$1/home\" && rm -f \"$1/daemon.toml\" \"$1/worker.toml\" && cp /etc/micold/config/*.toml \"$1/\"",
            "seed", DATA_DIR],
        "env": [{"name": "HOME", "value": "/tmp"}],
        "securityContext": container_security(),
        "volumeMounts": [mount("daemon", DATA_DIR, false), mount("config", "/etc/micold/config", true), mount("tmp", "/tmp", false)],
    })
}

fn enroll_container(inputs: &PodInputs<'_>, enrollment: &EnrollInputs<'_>) -> Value {
    json!({
        "name": "enroll", "image": inputs.settings.image, "imagePullPolicy": "IfNotPresent",
        "command": ["sh", "-ec",
            "[ ! -s \"$1/enrollment/ca.crt\" ] || exit 0\nexec /micold-daemon enroll --token-file /etc/micold/enroll/token --enroll-url \"$2\" --ca-sha256 \"$3\" --out-dir \"$1/enrollment\"",
            "enroll", DATA_DIR, enrollment.enroll_url, enrollment.ca_sha256],
        "env": [{"name": "HOME", "value": "/tmp"}],
        "securityContext": container_security(),
        "volumeMounts": [mount("daemon", DATA_DIR, false), mount("enroll", "/etc/micold/enroll", true), mount("tmp", "/tmp", false)],
    })
}

/// The init container that finds a volume without the certificate of a daemon that enrolled.
pub const IDENTITY_CONTAINER: &str = "identity";

/// A daemon that enrolled gets no token again, so on a new or emptied volume it would run and never
/// link (BUG-2829): its pod says so instead of starting it.
fn identity_container(inputs: &PodInputs<'_>) -> Value {
    json!({
        "name": IDENTITY_CONTAINER, "image": inputs.helper_image, "imagePullPolicy": "IfNotPresent",
        "command": ["sh", "-ec",
            "[ ! -s \"$1/enrollment/daemon.crt\" ] || exit 0\necho 'the volume holds no certificate of this daemon' >&2\nexit 1",
            IDENTITY_CONTAINER, DATA_DIR],
        "terminationMessagePolicy": "FallbackToLogsOnError",
        "securityContext": container_security(),
        "volumeMounts": [mount("daemon", DATA_DIR, true), mount("tmp", "/tmp", false)],
        "env": [{"name": "HOME", "value": "/tmp"}],
    })
}

fn has_git_credential(settings: &KubernetesSettings) -> bool {
    settings
        .allowed_secrets
        .iter()
        .any(|s| matches!(s, AllowedSecret::SignIn { cli } if cli == GIT_CLI))
}

fn clone_container(inputs: &PodInputs<'_>, repo: &str) -> Value {
    let mut mounts = vec![
        mount("daemon", DATA_DIR, false),
        mount("tmp", "/tmp", false),
    ];
    let mut script = "[ -d \"$2/.git\" ] || exec git clone \"$1\" \"$2\"".to_owned();
    if has_git_credential(inputs.settings) {
        mounts.push(mount(
            "signin-git",
            &format!("{SIGN_IN_DIR}/{GIT_CLI}"),
            true,
        ));
        script = script.replace(
            "git clone",
            &format!(
                "git -c credential.helper='store --file={SIGN_IN_DIR}/{GIT_CLI}/credentials' clone"
            ),
        );
    }
    json!({
        "name": "clone", "image": inputs.helper_image, "imagePullPolicy": "IfNotPresent",
        "command": ["sh", "-ec", script, "clone", repo, clone_dest(repo)],
        "env": [{"name": "HOME", "value": "/tmp"}],
        "securityContext": container_security(),
        "volumeMounts": mounts,
    })
}

fn volumes(inputs: &PodInputs<'_>, names: &Names) -> Vec<Value> {
    let mut volumes = vec![
        json!({"name": "daemon", "persistentVolumeClaim": {"claimName": names.pvc}}),
        json!({"name": "tmp", "emptyDir": {}}),
        json!({"name": "config", "secret": {"secretName": names.config, "defaultMode": 0o400}}),
    ];
    if inputs.enrollment.is_some() {
        volumes.push(
            json!({"name": "enroll", "secret": {"secretName": names.enroll, "defaultMode": 0o400,
                "optional": true}}),
        );
    }
    for secret in &inputs.settings.allowed_secrets {
        if let AllowedSecret::SignIn { cli } = secret {
            volumes.push(
                json!({"name": format!("signin-{}", label_value(cli).to_ascii_lowercase()),
                "secret": {"secretName": sign_in_secret_name(cli), "defaultMode": 0o400}}),
            );
        }
    }
    volumes
}

fn main_container(inputs: &PodInputs<'_>) -> Value {
    let settings = inputs.settings;
    let cpu = format!("{}m", settings.cpu_milli);
    let memory = settings.memory_bytes.to_string();
    let memory_limit = settings.memory_limit_bytes.unwrap_or(settings.memory_bytes);
    let mut mounts = vec![
        mount("daemon", DATA_DIR, false),
        mount("tmp", "/tmp", false),
    ];
    for secret in &settings.allowed_secrets {
        if let AllowedSecret::SignIn { cli } = secret {
            let name = label_value(cli).to_ascii_lowercase();
            mounts.push(mount(
                &format!("signin-{name}"),
                &format!("{SIGN_IN_DIR}/{name}"),
                true,
            ));
        }
    }
    let mut limits = json!({"memory": memory_limit.to_string()});
    if let Some(limit) = settings.cpu_limit_milli {
        limits["cpu"] = json!(format!("{limit}m"));
    }
    json!({
        "name": "daemon", "image": settings.image, "imagePullPolicy": "IfNotPresent",
        "command": ["/micold-daemon", "--config", format!("{DATA_DIR}/daemon.toml")],
        // No image is required to set a locale; a template's `env` may replace `LANG`.
        "env": [{"name": "MICOLD_LOG_STDERR", "value": "1"}, {"name": "HOME", "value": format!("{DATA_DIR}/home")},
            {"name": "LANG", "value": "C.UTF-8"}],
        "securityContext": container_security(),
        "resources": {"requests": {"cpu": cpu, "memory": memory}, "limits": limits},
        "volumeMounts": mounts,
    })
}

fn secret_object(name: &str, inputs: &PodInputs<'_>, data: Value) -> Value {
    json!({"apiVersion": "v1", "kind": "Secret", "metadata": meta(name, inputs), "type": "Opaque",
        "stringData": data})
}

/// The files of the config Secret. An older daemon image ignores `worker.toml`, while its
/// `daemon.toml` refuses a key it does not know (#2996).
fn config_files(inputs: &PodInputs<'_>) -> Value {
    let mut files = json!({"daemon.toml": config_toml(inputs)});
    if let Some(worker) = inputs.worker {
        files[WORKER_FILE] = json!(worker.to_text());
    }
    files
}

/// Build the objects of one start of `inputs`' daemon.
pub fn build(inputs: &PodInputs<'_>) -> PodManifest {
    let names = names(inputs.daemon_id);
    let settings = inputs.settings;
    let mut init = vec![seed_container(inputs)];
    if let Some(enrollment) = &inputs.enrollment {
        init.push(enroll_container(inputs, enrollment));
    } else {
        init.push(identity_container(inputs));
    }
    if let Some(repo) = settings
        .project_repo
        .as_deref()
        .filter(|r| !r.trim().is_empty())
    {
        init.push(clone_container(inputs, repo));
    }
    let pull: Vec<Value> = settings
        .allowed_secrets
        .iter()
        .filter_map(|s| match s {
            AllowedSecret::RegistryPull { name } => Some(json!({"name": name})),
            AllowedSecret::SignIn { .. } => None,
        })
        .collect();
    let mut spec = json!({
        "restartPolicy": "Always",
        "automountServiceAccountToken": false,
        "securityContext": {"runAsNonRoot": true, "runAsUser": UID, "runAsGroup": UID, "fsGroup": UID,
            "seccompProfile": {"type": "RuntimeDefault"}},
        "initContainers": init,
        "containers": [main_container(inputs)],
        "volumes": volumes(inputs, &names),
    });
    if !pull.is_empty() {
        spec["imagePullSecrets"] = Value::Array(pull);
    }
    let mut pvc_spec = json!({"accessModes": ["ReadWriteOnce"],
        "resources": {"requests": {"storage": settings.storage_size.trim()}}});
    if let Some(class) = settings.storage_class.as_deref().filter(|c| !c.is_empty()) {
        pvc_spec["storageClassName"] = json!(class);
    }
    PodManifest {
        config_secret: secret_object(&names.config, inputs, config_files(inputs)),
        enroll_secret: inputs
            .enrollment
            .as_ref()
            .map(|e| secret_object(&names.enroll, inputs, json!({"token": e.token}))),
        pvc: json!({"apiVersion": "v1", "kind": "PersistentVolumeClaim", "metadata": meta(&names.pvc, inputs), "spec": pvc_spec}),
        pod: json!({"apiVersion": "v1", "kind": "Pod", "metadata": meta(&names.pod, inputs), "spec": spec}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> KubernetesSettings {
        KubernetesSettings {
            image: "registry.test/micold-daemon:1".into(),
            storage_size: "20Gi".into(),
            storage_class: Some("fast".into()),
            cpu_milli: 500,
            cpu_limit_milli: None,
            memory_bytes: 1_073_741_824,
            memory_limit_bytes: None,
            allowed_secrets: vec![],
            project_repo: None,
        }
    }

    fn manifest(settings: &KubernetesSettings, enrolled: bool) -> PodManifest {
        manifest_of(settings, enrolled, None)
    }

    fn manifest_of(
        settings: &KubernetesSettings,
        enrolled: bool,
        worker: Option<&WorkerFile>,
    ) -> PodManifest {
        build(&PodInputs {
            daemon_id: "d-42",
            daemon_name: "build box",
            namespace: "sessions",
            settings,
            advertise_url: "https://micold-link.micold.svc:7443",
            enroll_url: "https://micold-enroll.micold.svc:8444/v1/enroll",
            helper_image: "helper:1",
            enrollment: enrolled.then_some(EnrollInputs {
                enroll_url: "https://orch/enroll",
                ca_sha256: "ab12",
                token: "mce_secret_token",
            }),
            worker,
        })
    }

    fn containers(pod: &Value) -> Vec<&Value> {
        ["initContainers", "containers"]
            .iter()
            .flat_map(|k| pod["spec"][k].as_array().unwrap())
            .collect()
    }

    fn init_names(pod: &Value) -> Vec<&str> {
        pod["spec"]["initContainers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["name"].as_str().unwrap())
            .collect()
    }

    /// #2722: an allowed Claude sign-in Secret is Claude Code's long-lived token (`claude
    /// setup-token`), read from the mount into `CLAUDE_CODE_OAUTH_TOKEN`; none without it.
    #[test]
    fn an_allowed_claude_sign_in_is_claude_codes_token_file() {
        let plain = config_toml_of(&settings());
        assert!(!plain.contains("[[ai.cli]]"), "{plain}");
        let mut s = settings();
        s.allowed_secrets = vec![AllowedSecret::SignIn {
            cli: "claude".into(),
        }];
        let text = config_toml_of(&s);
        assert!(
            text.contains("[[ai.cli]]\nid = \"claude_code\"\ntoken_file = \"/etc/micold/signin/claude/token\"\n"),
            "{text}"
        );
        crate::platform::daemon_config::parse(&text, "daemon.toml").expect("a valid config");
    }

    /// #3064: also a daemon that enrolled long ago, whose pod gets no token, knows where to ask for a
    /// new certificate.
    #[test]
    fn an_enrolled_daemons_config_says_where_it_comes_back_after_an_expiry() {
        for first_start in [true, false] {
            let m = manifest(&settings(), first_start);
            let text = m.config_secret["stringData"]["daemon.toml"]
                .as_str()
                .unwrap();
            let config = crate::platform::daemon_config::parse(text, "daemon.toml").unwrap();
            assert_eq!(
                config.orchestrator.unwrap().enroll_url.as_deref(),
                Some("https://micold-enroll.micold.svc:8444/v1/enroll")
            );
        }
    }

    fn config_toml_of(settings: &KubernetesSettings) -> String {
        let m = manifest(settings, true);
        m.config_secret["stringData"]["daemon.toml"]
            .as_str()
            .unwrap()
            .to_string()
    }

    #[test]
    fn every_container_is_non_root_with_a_read_only_root() {
        let m = manifest(&settings(), true);
        assert_eq!(m.pod["spec"]["automountServiceAccountToken"], false);
        assert_eq!(m.pod["spec"]["securityContext"]["runAsNonRoot"], true);
        for c in containers(&m.pod) {
            let sc = &c["securityContext"];
            assert_eq!(sc["runAsNonRoot"], true, "{}", c["name"]);
            assert_ne!(sc["runAsUser"], 0, "{}", c["name"]);
            assert_eq!(sc["readOnlyRootFilesystem"], true, "{}", c["name"]);
            assert_eq!(sc["allowPrivilegeEscalation"], false, "{}", c["name"]);
            assert_eq!(sc["capabilities"]["drop"][0], "ALL", "{}", c["name"]);
        }
    }

    #[test]
    fn every_object_is_in_the_one_namespace_with_the_attribution_labels() {
        let m = manifest(&settings(), true);
        let objects = [
            &m.config_secret,
            m.enroll_secret.as_ref().unwrap(),
            &m.pvc,
            &m.pod,
        ];
        for o in objects {
            assert_eq!(o["metadata"]["namespace"], "sessions");
            assert_eq!(o["metadata"]["labels"][MANAGED_BY_LABEL], "micold");
            assert_eq!(o["metadata"]["labels"][DAEMON_LABEL], "d-42");
        }
    }

    #[test]
    fn config_and_token_live_in_secrets_never_in_the_pod() {
        let m = manifest(&settings(), true);
        let pod = m.pod.to_string();
        assert!(!pod.contains("mce_secret_token"));
        assert!(!pod.contains("schema = 1"));
        assert!(m.enroll_secret.as_ref().unwrap()["stringData"]["token"] == "mce_secret_token");
        let toml = m.config_secret["stringData"]["daemon.toml"]
            .as_str()
            .unwrap();
        assert!(toml.contains("id = \"d-42\"") && toml.contains("name = \"build box\""));
        assert!(toml.contains("url = \"https://micold-link.micold.svc:7443\""));
        assert!(toml.contains("kind = \"kubernetes\""));
    }

    #[test]
    fn the_seed_init_container_writes_the_config_and_makes_the_directories() {
        let m = manifest(&settings(), true);
        let seed = &m.pod["spec"]["initContainers"][0];
        assert_eq!(seed["name"], "seed");
        assert_eq!(seed["image"], "helper:1");
        let script = seed["command"][2].as_str().unwrap();
        for dir in ["$1/daemon", "$1/repos", "$1/home"] {
            assert!(script.contains(dir), "{dir}");
        }
        assert!(script.contains("daemon.toml"));
        let mounts = seed["volumeMounts"].as_array().unwrap();
        let writable = mounts.iter().find(|v| v["name"] == "daemon").unwrap();
        assert_eq!(
            writable["readOnly"], false,
            "the volume the seed writes is writable"
        );
        assert_eq!(writable["mountPath"], DATA_DIR);
    }

    /// A start after a stop runs the seed again on the kept volume (#2460 C2): the copy the first
    /// run left is read-only (the Secret's 0400), so the seed must replace it, not write into it.
    #[cfg(unix)]
    #[test]
    fn the_seed_runs_again_over_the_read_only_config_a_first_start_left() {
        use std::os::unix::fs::PermissionsExt;
        let m = manifest(&settings(), true);
        let script = m.pod["spec"]["initContainers"][0]["command"][2]
            .as_str()
            .unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        let data = tmp.path().join("data");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        let source = config.join("daemon.toml");
        let script = script.replace("/etc/micold/config", config.to_str().unwrap());
        let seed = |content: &str| {
            let _ = std::fs::set_permissions(&source, std::fs::Permissions::from_mode(0o600));
            std::fs::write(&source, content).unwrap();
            std::fs::set_permissions(&source, std::fs::Permissions::from_mode(0o400)).unwrap();
            std::process::Command::new("sh")
                .args(["-ec", &script, "seed"])
                .arg(&data)
                .output()
                .unwrap()
        };
        assert!(seed("first").status.success());
        let again = seed("second");
        assert!(
            again.status.success(),
            "the second seed failed: {}",
            String::from_utf8_lossy(&again.stderr)
        );
        assert_eq!(
            std::fs::read_to_string(data.join("daemon.toml")).unwrap(),
            "second"
        );
        // #2996: a worker's second file is taken along, and goes when the pod has none.
        std::fs::write(config.join("worker.toml"), "hold_resume = true\n").unwrap();
        assert!(seed("third").status.success());
        let copy = std::fs::read_to_string(data.join("worker.toml")).unwrap();
        assert_eq!(copy, "hold_resume = true\n");
        std::fs::remove_file(config.join("worker.toml")).unwrap();
        assert!(seed("fourth").status.success());
        assert!(!data.join("worker.toml").exists());
    }

    /// #2996: what is new for a worker stands in a file of its own, which an older daemon ignores:
    /// `daemon.toml` refuses unknown keys, so it is the same for every daemon.
    #[test]
    fn a_workers_config_secret_has_a_second_file_and_the_same_first_one() {
        let files =
            |worker| manifest_of(&settings(), true, worker).config_secret["stringData"].clone();
        let file = WorkerFile {
            startup_script: Some("true\n".into()),
            ..WorkerFile::of(None)
        };
        let (plain, worker) = (files(None), files(Some(&file)));
        assert!(plain.get("worker.toml").is_none(), "{plain}");
        let written = worker["worker.toml"].as_str().unwrap();
        assert_eq!(WorkerFile::parse(written), Ok(file));
        assert_eq!(worker["daemon.toml"], plain["daemon.toml"]);
        let text = worker["daemon.toml"].as_str().unwrap();
        crate::platform::daemon_config::parse(text, "daemon.toml").expect("no unknown key");
    }

    #[test]
    fn init_containers_run_seed_then_enroll_then_clone() {
        let mut s = settings();
        s.project_repo = Some("https://github.com/acme/widgets.git".into());
        assert_eq!(
            init_names(&manifest(&s, true).pod),
            ["seed", "enroll", "clone"]
        );
        assert_eq!(
            init_names(&manifest(&settings(), true).pod),
            ["seed", "enroll"]
        );
        assert_eq!(
            init_names(&manifest(&settings(), false).pod),
            ["seed", "identity"]
        );
        assert!(manifest(&settings(), false).enroll_secret.is_none());
    }

    /// BUG-2829: a daemon that enrolled starts only on a volume that holds its certificate.
    #[cfg(unix)]
    #[test]
    fn the_identity_check_fails_on_a_volume_without_the_certificate() {
        let m = manifest(&settings(), false);
        let script = m.pod["spec"]["initContainers"][1]["command"][2]
            .as_str()
            .unwrap();
        let data = tempfile::tempdir().unwrap();
        let check = || {
            std::process::Command::new("sh")
                .args(["-ec", script, "identity"])
                .arg(data.path())
                .output()
                .unwrap()
        };
        let empty = check();
        assert!(!empty.status.success());
        assert!(String::from_utf8_lossy(&empty.stderr).contains("no certificate"));
        std::fs::create_dir(data.path().join("enrollment")).unwrap();
        std::fs::write(data.path().join("enrollment/daemon.crt"), "pem").unwrap();
        assert!(check().status.success());
    }

    #[test]
    fn the_clone_container_clones_into_the_clone_root_and_takes_no_credential_unless_allowed() {
        let mut s = settings();
        s.project_repo = Some("https://github.com/acme/widgets.git".into());
        let m = manifest(&s, true);
        let clone = &m.pod["spec"]["initContainers"][2];
        assert_eq!(clone["command"][4], "https://github.com/acme/widgets.git");
        assert_eq!(
            clone["command"][5],
            clone_dest("https://github.com/acme/widgets.git")
        );
        assert!(!clone.to_string().contains("credential.helper"));
        assert_eq!(m.pod["spec"]["volumes"].as_array().unwrap().len(), 4);
        s.allowed_secrets = vec![AllowedSecret::SignIn { cli: "git".into() }];
        let m = manifest(&s, true);
        let clone = &m.pod["spec"]["initContainers"][2];
        assert!(clone["command"][2]
            .as_str()
            .unwrap()
            .contains("credential.helper"));
        assert!(clone["volumeMounts"].to_string().contains("signin-git"));
    }

    #[test]
    fn allowed_secrets_are_mounted_only_when_allowed() {
        let none = manifest(&settings(), true);
        assert!(none.pod["spec"].get("imagePullSecrets").is_none());
        assert!(!none.pod.to_string().contains("signin"));
        let mut s = settings();
        s.allowed_secrets = vec![
            AllowedSecret::SignIn {
                cli: "claude".into(),
            },
            AllowedSecret::RegistryPull {
                name: "regcred".into(),
            },
        ];
        let m = manifest(&s, true);
        assert_eq!(m.pod["spec"]["imagePullSecrets"][0]["name"], "regcred");
        let vol = m.pod["spec"]["volumes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["name"] == "signin-claude")
            .unwrap();
        assert_eq!(vol["secret"]["secretName"], sign_in_secret_name("claude"));
        let main = &m.pod["spec"]["containers"][0];
        let mount = main["volumeMounts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["name"] == "signin-claude")
            .unwrap();
        assert_eq!(mount["readOnly"], true);
    }

    #[test]
    fn the_daemon_container_has_a_utf8_locale() {
        let m = manifest(&settings(), true);
        let env = m.pod["spec"]["containers"][0]["env"].as_array().unwrap();
        assert!(env.contains(&json!({"name": "LANG", "value": "C.UTF-8"})));
    }

    #[test]
    fn the_volume_claim_and_resources_follow_the_settings() {
        let m = manifest(&settings(), true);
        assert_eq!(m.pvc["spec"]["resources"]["requests"]["storage"], "20Gi");
        assert_eq!(m.pvc["spec"]["storageClassName"], "fast");
        assert_eq!(m.pvc["spec"]["accessModes"][0], "ReadWriteOnce");
        let r = &m.pod["spec"]["containers"][0]["resources"];
        assert_eq!(r["requests"]["cpu"], "500m");
        assert_eq!(r["limits"]["memory"], "1073741824");
        let mut s = settings();
        s.storage_class = None;
        assert!(manifest(&s, true).pvc["spec"]
            .get("storageClassName")
            .is_none());
    }

    /// #3110 FR-001: the request and the limit of the daemon's container.
    #[test]
    fn the_pod_has_both_memory_values() {
        let memory = |limit| {
            let settings = KubernetesSettings {
                memory_limit_bytes: limit,
                ..settings()
            };
            let pod = manifest(&settings, true).pod;
            let r = &pod["spec"]["containers"][0]["resources"];
            [&r["requests"]["memory"], &r["limits"]["memory"]]
                .map(|v| v.as_str().unwrap().to_owned())
        };
        let (one, three): (String, String) = ("1073741824".into(), "3221225472".into());
        assert_eq!(memory(None), [one.clone(), one.clone()]);
        assert_eq!(memory(Some(3 << 30)), [one, three]);
    }

    /// #3143: a processor limit is written only where the settings have one.
    #[test]
    fn the_pod_has_a_processor_limit_only_where_there_is_one() {
        let cpu = |limit| {
            let settings = KubernetesSettings {
                cpu_limit_milli: limit,
                ..settings()
            };
            let pod = manifest(&settings, true).pod;
            let r = &pod["spec"]["containers"][0]["resources"];
            (r["requests"]["cpu"].clone(), r["limits"]["cpu"].clone())
        };
        assert_eq!(cpu(None), (json!("500m"), Value::Null));
        assert_eq!(cpu(Some(4000)), (json!("500m"), json!("4000m")));
    }

    #[test]
    fn names_are_dns_safe_and_unique_per_daemon() {
        let n = names("D_42/x.y");
        assert_eq!(n.pod, "micold-d-42-x-y");
        assert_eq!(n.pvc, "micold-d-42-x-y-data");
        assert_ne!(names("a").pod, names("b").pod);
        assert!(names(&"x".repeat(200)).pod.len() <= 63 - "-config".len());
    }

    #[test]
    fn the_clone_goes_where_the_daemon_looks_for_it() {
        let url = "git@github.com:acme/widgets.git";
        let dest = clone_dest(url);
        let leaf = dest.rsplit('/').next().unwrap();
        assert_eq!(dest, format!("{DATA_DIR}/repos/{leaf}"));
        assert!(leaf.starts_with("widgets-"));
        assert_eq!(leaf.len(), "widgets-".len() + 8);
        assert_ne!(clone_dest(url), clone_dest("https://h/other/widgets.git"));
    }
}
