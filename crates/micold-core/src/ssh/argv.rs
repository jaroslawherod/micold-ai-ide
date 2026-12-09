//! The command lines of every `ssh` the client runs (contracts/ssh-transport.md). Pure builders.

use std::path::PathBuf;

use super::target::SshTarget;

/// The client's platform, as data (like `pathmap::map_for` takes `windows_host`), so one CI
/// platform exercises all three.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClientPlatform {
    /// A Linux client.
    Linux,
    /// A macOS client.
    MacOs,
    /// A Windows client.
    Windows,
}

impl ClientPlatform {
    /// The platform this build runs on.
    pub fn current() -> Self {
        ClientPlatform::Linux
    }

    /// The `os` string a remote probe prints for this platform's own OS.
    pub fn os(self) -> &'static str {
        match self {
            ClientPlatform::Linux => "linux",
            ClientPlatform::MacOs => "macos",
            ClientPlatform::Windows => "windows",
        }
    }
}

/// One process to run: program, arguments and environment overrides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshCommand {
    /// The `ssh` executable name (`ssh.exe` on Windows); a runner may resolve a full path.
    pub program: String,
    /// The arguments, in order.
    pub args: Vec<String>,
    /// Environment variables set for the child.
    pub env: Vec<(String, String)>,
}

/// How a command reaches its SSH server (contracts/provisioning.md, *What a runtime supplies*).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reach {
    /// A host the user owns, reached through their own SSH configuration (feature 489).
    UserConfig(SshTarget),
    /// An app-owned target (a container, a pod) reached on loopback with the app's own key and
    /// `known_hosts`, never the user's configuration, keys or agent.
    Pinned(PinnedReach),
}

/// Everything a pinned reach needs; nothing is read from the user's SSH setup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedReach {
    /// The host, always loopback (`127.0.0.1`).
    pub host: String,
    /// The port the target's SSH server is published on.
    pub port: u16,
    /// The user name to log in as.
    pub user: String,
    /// The app's private key for this target.
    pub key: PathBuf,
    /// The app's own `known_hosts` for this target.
    pub known_hosts: PathBuf,
}

/// The loopback port an install command's relay is forwarded to inside the target.
pub const RELAY_REMOTE_PORT: u16 = 17728;

/// The seconds a connect may take when the user's SSH configuration sets no `ConnectTimeout`
/// (FR-009).
pub const DEFAULT_CONNECT_TIMEOUT_SECS: u32 = 15;

/// `<PACKAGE_VERSION>-<first 12 hex of the build fingerprint>`: the per-build directory name on the
/// remote host. Built from this build's own constants, never from user input.
pub fn build_id(package_version: &str, fingerprint: &str) -> String {
    let short: String = fingerprint.chars().take(12).collect();
    format!("{package_version}-{short}")
}

/// This build's [`build_id`].
pub fn current_build_id() -> String {
    build_id(
        crate::protocol::version::PACKAGE_VERSION,
        crate::protocol::version::BUILD_FINGERPRINT,
    )
}

/// The directory of a build on the remote host, as the remote shell expands it.
pub fn remote_dir(build: &str) -> String {
    format!("$HOME/.micold/remote/{build}")
}

fn program(platform: ClientPlatform) -> String {
    match platform {
        ClientPlatform::Windows => "ssh.exe".to_string(),
        _ => "ssh".to_string(),
    }
}

/// The common prefix, in order, then `--`, the host and the remote command. `forward` is the one
/// remote forward: the install relay ([`install`]) or the orchestrator link ([`bridge_with_link`]);
/// only a command carrying one lacks `ClearAllForwardings`.
fn command(
    reach: &Reach,
    platform: ClientPlatform,
    connect_timeout_secs: u32,
    remote: &str,
    forward: Option<Forward<'_>>,
) -> SshCommand {
    let mut args: Vec<String> = Vec::new();
    if matches!(reach, Reach::Pinned(_)) {
        args.extend(["-F".into(), "none".into()]);
    }
    args.extend(
        [
            "-T",
            "-o",
            "BatchMode=yes",
            "-o",
            "StrictHostKeyChecking=yes",
        ]
        .iter()
        .map(|s| s.to_string()),
    );
    // `UpdateHostKeys=no`: never write to known_hosts on the user's behalf (FR-010). The server
    // alive options bound a network that dies mid-copy or mid-session (FR-009).
    let mut options = vec![
        "UpdateHostKeys=no",
        "ServerAliveInterval=15",
        "ServerAliveCountMax=3",
    ];
    match forward {
        None => options.insert(0, "ClearAllForwardings=yes"),
        // Explicit, so a user's `ClearAllForwardings yes` cannot clear the link's `-R` and let the
        // bridge run without it (on the command line the first value wins). Configured forwards
        // were refused before ([`link_config_allows`]).
        Some(Forward::Link(_)) => options.insert(0, "ClearAllForwardings=no"),
        Some(Forward::InstallRelay { .. }) => {}
    }
    for option in options {
        args.extend(["-o".into(), option.into()]);
    }
    args.extend([
        "-o".into(),
        format!("ConnectTimeout={connect_timeout_secs}"),
    ]);
    let host = match reach {
        Reach::UserConfig(target) => {
            if let Some(port) = target.port {
                args.extend(["-p".into(), port.to_string()]);
            }
            if let Some(user) = &target.user {
                args.extend(["-l".into(), user.clone()]);
            }
            if let Some(key) = &target.key_file {
                args.extend(["-i".into(), key.display().to_string()]);
            }
            target.host.clone()
        }
        Reach::Pinned(pinned) => {
            for option in [
                "IdentitiesOnly=yes".to_string(),
                "IdentityAgent=none".to_string(),
                format!("UserKnownHostsFile={}", pinned.known_hosts.display()),
                "GlobalKnownHostsFile=none".to_string(),
            ] {
                args.extend(["-o".into(), option]);
            }
            args.extend(["-i".into(), pinned.key.display().to_string()]);
            args.extend(["-l".into(), pinned.user.clone()]);
            args.extend(["-p".into(), pinned.port.to_string()]);
            pinned.host.clone()
        }
    };
    if let Some(forward) = forward {
        // A forward that cannot bind must end the command: the proxy address, or the link socket,
        // is then not ours (FR-005).
        args.extend(["-o".into(), "ExitOnForwardFailure=yes".into()]);
        let spec = match forward {
            Forward::InstallRelay { relay_port } => {
                format!("127.0.0.1:{RELAY_REMOTE_PORT}:127.0.0.1:{relay_port}")
            }
            // One argv element, never parsed by a shell: the checked paths go to ssh as they are.
            Forward::Link(AdmittedLink(link)) => {
                format!("{}:{}", link.remote_socket, link.local_socket.display())
            }
        };
        args.extend(["-R".into(), spec]);
    }
    args.push("--".into());
    args.push(host);
    args.push(remote.to_string());
    SshCommand {
        program: program(platform),
        args,
        env: vec![("LC_ALL".into(), "C".into())],
    }
}

/// The only two remote forwards a command may carry (FR-004): the install relay, and the
/// orchestrator link. There is no free-form `-R`.
#[derive(Clone, Copy)]
enum Forward<'a> {
    /// The install relay: the target's loopback port to the client's relay.
    InstallRelay { relay_port: u16 },
    /// The orchestrator link: a Unix socket in the remote's runtime directory to the local
    /// orchestrator's socket (#1725).
    Link(&'a AdmittedLink),
}

/// Why the orchestrator link's forward cannot be opened (#1725, FR-005). The open fails with this
/// message; it never runs silently without the forward.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkRefusal {
    /// A socket path cannot be one end of `-R`.
    Path {
        /// `remote` or `local`.
        end: &'static str,
        /// The path as given.
        path: String,
        /// What is wrong with it.
        why: &'static str,
    },
    /// `ssh -G` could not say what the user's configuration sets for the host.
    ConfigUnreadable {
        /// The host as entered.
        host: String,
        /// What `ssh -G` printed, or why it did not run.
        detail: String,
    },
    /// The user's configuration sets port forwards for the host. `ClearAllForwardings` cannot be
    /// scoped to "all but the link", so the link would open them too (research R2).
    ConfiguredForwards {
        /// The host as entered.
        host: String,
        /// The configured forward lines (`localforward ...`).
        forwards: Vec<String>,
    },
    /// `remote prepare-link` failed or printed no path.
    Prepare {
        /// What it printed.
        detail: String,
    },
    /// The remote end could not be bound: ssh ended the connection (`ExitOnForwardFailure`).
    NotBound {
        /// ssh's own text.
        detail: String,
    },
}

impl std::fmt::Display for LinkRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LinkRefusal::Path { end, path, why } => {
                write!(f, "the {end} link socket {path:?} {why}")
            }
            LinkRefusal::ConfigUnreadable { host, detail } => write!(
                f,
                "ssh -G could not read your SSH configuration for {host}: {detail}"
            ),
            LinkRefusal::ConfiguredForwards { host, forwards } => write!(
                f,
                "your SSH configuration for {host} sets port forwards ({}); the link forward would open them too",
                forwards.join("; ")
            ),
            LinkRefusal::Prepare { detail } => {
                write!(f, "the remote could not prepare the link socket: {detail}")
            }
            LinkRefusal::NotBound { detail } => write!(
                f,
                "the remote SSH server did not bind the link socket (it needs AllowStreamLocalForwarding remote or yes): {detail}"
            ),
        }
    }
}

/// The two ends of the orchestrator link's reverse forward (data-model.md, `LinkForward`). Both
/// are checked when built, so no argv text is made from unchecked input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkForward {
    remote_socket: String,
    local_socket: PathBuf,
}

/// A socket path `-R` can carry as it is: absolute, and free of `:`, whitespace and control
/// characters (ssh splits the forward on `:`).
fn checked_socket(end: &'static str, path: &str) -> Result<(), LinkRefusal> {
    let refuse = |why| {
        Err(LinkRefusal::Path {
            end,
            path: path.to_string(),
            why,
        })
    };
    if !path.starts_with('/') {
        return refuse("is not an absolute path");
    }
    if path.contains(':') {
        return refuse("contains ':'");
    }
    if path.chars().any(char::is_whitespace) {
        return refuse("contains whitespace");
    }
    if path.chars().any(char::is_control) {
        return refuse("contains a control character");
    }
    Ok(())
}

impl LinkForward {
    /// The forward from `remote_socket` (printed by `remote prepare-link`) to `local_socket` (the
    /// orchestrator's socket on this machine).
    pub fn new(remote_socket: &str, local_socket: &std::path::Path) -> Result<Self, LinkRefusal> {
        checked_socket("remote", remote_socket)?;
        let local = local_socket.to_str().ok_or_else(|| LinkRefusal::Path {
            end: "local",
            path: local_socket.display().to_string(),
            why: "is not UTF-8",
        })?;
        checked_socket("local", local)?;
        Ok(Self {
            remote_socket: remote_socket.to_string(),
            local_socket: local_socket.to_path_buf(),
        })
    }

    /// The remote end.
    pub fn remote_socket(&self) -> &str {
        &self.remote_socket
    }

    /// The local end.
    pub fn local_socket(&self) -> &std::path::Path {
        &self.local_socket
    }
}

/// A [`LinkForward`] cleared for its reach: a pinned reach reads no configuration, a user-config
/// reach only once `ssh -G` showed no configured forward (research R2). Only this type opens the
/// forward, so a bridge never drops `ClearAllForwardings` unchecked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedLink(LinkForward);

impl AdmittedLink {
    /// The forward.
    pub fn forward(&self) -> &LinkForward {
        &self.0
    }
}

/// The `localforward`, `remoteforward` and `dynamicforward` lines of an `ssh -G` answer.
pub fn configured_forwards(resolved: &str) -> Vec<String> {
    resolved
        .lines()
        .map(str::trim)
        .filter(|line| {
            let key = line.split_whitespace().next().unwrap_or_default();
            ["localforward", "remoteforward", "dynamicforward"]
                .iter()
                .any(|k| key.eq_ignore_ascii_case(k))
        })
        .map(str::to_string)
        .collect()
}

/// Clear `forward` for `reach`. `resolved` is the answer of [`resolve`] for a user-config reach:
/// `Ok(stdout)`, or `Err(what it printed)` when it failed; `None` when it was not asked. A pinned
/// reach (`-F none`) needs none.
pub fn admit_link(
    reach: &Reach,
    forward: LinkForward,
    resolved: Option<Result<&str, &str>>,
) -> Result<AdmittedLink, LinkRefusal> {
    link_config_allows(reach, resolved).map(|()| AdmittedLink(forward))
}

/// Whether `reach`'s configuration lets the link's forward drop `ClearAllForwardings`: always for
/// a pinned reach; for a user-config reach only when `resolved` (see [`admit_link`]) is a
/// successful `ssh -G` answer with no configured forward.
pub fn link_config_allows(
    reach: &Reach,
    resolved: Option<Result<&str, &str>>,
) -> Result<(), LinkRefusal> {
    let Reach::UserConfig(target) = reach else {
        return Ok(());
    };
    let host = target.host.clone();
    let stdout = match resolved {
        Some(Ok(stdout)) => stdout,
        Some(Err(detail)) => {
            return Err(LinkRefusal::ConfigUnreadable {
                host,
                detail: detail.trim().to_string(),
            })
        }
        None => {
            return Err(LinkRefusal::ConfigUnreadable {
                host,
                detail: "it was not asked".into(),
            })
        }
    };
    let forwards = configured_forwards(stdout);
    if forwards.is_empty() {
        Ok(())
    } else {
        Err(LinkRefusal::ConfiguredForwards { host, forwards })
    }
}

/// `ssh -G`: the effective settings the user's configuration gives the target, no connection made.
/// Entered fields go first so they override the file, as they will when connecting.
pub fn resolve(target: &SshTarget, platform: ClientPlatform) -> SshCommand {
    let mut args = vec!["-G".to_string()];
    if let Some(port) = target.port {
        args.extend(["-p".into(), port.to_string()]);
    }
    if let Some(user) = &target.user {
        args.extend(["-l".into(), user.clone()]);
    }
    if let Some(key) = &target.key_file {
        args.extend(["-i".into(), key.display().to_string()]);
    }
    args.extend(["--".into(), target.host.clone()]);
    SshCommand {
        program: program(platform),
        args,
        env: vec![("LC_ALL".into(), "C".into())],
    }
}

/// The probe: the fixed script goes on stdin of `sh -s`, so the user's login shell never parses it.
pub fn probe(reach: &Reach, platform: ClientPlatform, timeout: u32) -> SshCommand {
    command(reach, platform, timeout, "sh -s", None)
}

/// The reach check: runs `true`, so a pinned target's SSH server is proven up before the probe.
pub fn reach_check(reach: &Reach, platform: ClientPlatform, timeout: u32) -> SshCommand {
    command(reach, platform, timeout, "true", None)
}

/// The install: the fixed install script goes on stdin of `sh -s`. The only command that may carry
/// a forward: `-R` to the install relay, when `relay_port` is given.
pub fn install(
    reach: &Reach,
    platform: ClientPlatform,
    timeout: u32,
    relay_port: Option<u16>,
) -> SshCommand {
    command(
        reach,
        platform,
        timeout,
        "sh -s",
        relay_port.map(|relay_port| Forward::InstallRelay { relay_port }),
    )
}

/// Records which build the target should start unattended (`$HOME/.micold/remote/last`), for the
/// image's entrypoint. App-owned targets only. The build id is this build's own constant.
pub fn record_last(
    reach: &Reach,
    platform: ClientPlatform,
    timeout: u32,
    build: &str,
) -> SshCommand {
    let remote = format!(
        "sh -c 'mkdir -p \"$HOME/.micold/remote\" && printf %s \"{build}\" > \"$HOME/.micold/remote/last\"'"
    );
    command(reach, platform, timeout, &remote, None)
}

/// Starts the build's daemon detached (`nohup`, no stdin, output to `daemon.log`) in the state
/// directory beside the delivered `daemon.toml`, and records its pid in `daemon.pid` there, for a
/// daemon that dials the orchestrator itself (#1957, research D1). Nothing is read from a bridge.
pub fn start_detached(
    reach: &Reach,
    platform: ClientPlatform,
    timeout: u32,
    build: &str,
) -> SshCommand {
    let dir = remote_dir(build);
    let remote = format!(
        "sh -c 'd=\"$HOME/.micold/remote\"; mkdir -p \"$d\" && cd \"$d\" && \
         {{ nohup \"{dir}/micold-daemon\" >\"$d/daemon.log\" 2>&1 </dev/null & echo $! > \"$d/daemon.pid\"; }}'"
    );
    command(reach, platform, timeout, &remote, None)
}

/// The probe script itself, a fixed string with only the build directory name substituted.
pub fn probe_script(build: &str) -> String {
    let dir = remote_dir(build);
    format!(
        "os=$(uname -s 2>/dev/null); arch=$(uname -m 2>/dev/null)\n\
         mkdir -p \"$HOME/.micold/remote\" 2>/dev/null && test -w \"$HOME/.micold/remote\" && w=1 || w=0\n\
         test -x \"{dir}/micold-daemon\" && h=1 || h=0\n\
         echo \"MICOLD_PROBE os=$os arch=$arch home_writable=$w have=$h dir={dir}\"\n"
    )
}

/// The copy: the artefact bytes arrive on stdin and land atomically in the build's directory.
/// The partial file is the copying shell's own (`.part.$$`): two clients copying the same build
/// at once (686 FR-023) each rename a whole file, and neither moves the other's away.
pub fn copy(reach: &Reach, platform: ClientPlatform, timeout: u32, build: &str) -> SshCommand {
    let dir = remote_dir(build);
    let remote = format!(
        "sh -c 'umask 077; p=\"{dir}/.part.$$\"; mkdir -p \"{dir}\" && cat > \"$p\" && chmod 700 \"$p\" && mv \"$p\" \"{dir}/micold-daemon\" || {{ rm -f \"$p\"; exit 1; }}'"
    );
    command(reach, platform, timeout, &remote, None)
}

/// Where the delivered configuration lives on an SSH host (`$HOME` is the remote shell's).
pub const REMOTE_CONFIG: &str = "$HOME/.micold/remote/daemon.toml";

/// Stands for the remote `$HOME` in a rendered configuration. The daemon wants absolute paths and
/// the application does not know the remote home until the probe has run, so the rendered file
/// carries this absolute-looking prefix and delivery swaps in the probe's home (#1533, M4).
pub const REMOTE_HOME_PLACEHOLDER: &str = "/__MICOLD_REMOTE_HOME__";

/// The remote home the probe's build directory (`<home>/.micold/remote/<build>`) lies under.
pub fn remote_home(probe_dir: &str) -> Option<&str> {
    probe_dir.find("/.micold/remote").map(|i| &probe_dir[..i])
}

/// Where a delivered secret file named `name` lives on an SSH host.
pub fn remote_secret_path(name: &str) -> String {
    format!("$HOME/.micold/remote/secrets/{name}")
}

/// Writes stdin to `remote_path` (mode `mode`, directories `0700`) only when the file's current
/// sha256 differs from `hash`: the remote shell decides, so a rotated secret re-copies only
/// itself and an unchanged file is not rewritten. `hash` is our own hex digest and `remote_path`
/// one we build, never user text, so both are safe to interpolate.
pub fn copy_if_changed(
    reach: &Reach,
    platform: ClientPlatform,
    timeout: u32,
    remote_path: &str,
    mode: u32,
    hash: &str,
) -> SshCommand {
    let remote = format!(
        "sh -c 'umask 077; d=$(dirname \"{remote_path}\"); mkdir -p \"$d\" || exit 1; \
         cur=$( (sha256sum \"{remote_path}\" || shasum -a 256 \"{remote_path}\") 2>/dev/null | cut -d\" \" -f1); \
         if [ \"$cur\" = \"{hash}\" ]; then cat >/dev/null; chmod {mode:o} \"{remote_path}\"; else \
         p=\"$d/.part.$$\"; cat > \"$p\" && chmod {mode:o} \"$p\" && mv \"$p\" \"{remote_path}\" || {{ rm -f \"$p\"; exit 1; }}; fi'"
    );
    command(reach, platform, timeout, &remote, None)
}

/// The state directory a container's daemon keeps its data in: `data_dir` of the `daemon.toml`
/// mounted at `/run/micold/config` (#1527), which the daemon started over SSH reads as the one the
/// entrypoint starts does. Never `XDG_DATA_HOME` (1286): that would reach every session the daemon
/// starts.
pub const CONTAINER_DATA_DIR: &str = "/var/lib/micold-ai-ide";

/// The helper's `status`: prints the remote daemon's `RemoteStatus` as one JSON line.
pub fn status(reach: &Reach, platform: ClientPlatform, timeout: u32, build: &str) -> SshCommand {
    helper(reach, platform, timeout, build, "status")
}

/// The helper's `stop`: ends the remote daemon only when its status proves it has no sessions.
pub fn stop(reach: &Reach, platform: ClientPlatform, timeout: u32, build: &str) -> SshCommand {
    helper(reach, platform, timeout, build, "stop")
}

fn helper(
    reach: &Reach,
    platform: ClientPlatform,
    timeout: u32,
    build: &str,
    sub: &str,
) -> SshCommand {
    let remote = format!("\"{}/micold-daemon\" remote {sub}", remote_dir(build));
    command(reach, platform, timeout, &remote, None)
}

/// The bridge: the remote daemon binary's relay, whose stdin/stdout carry the protocol.
pub fn bridge(reach: &Reach, platform: ClientPlatform, timeout: u32, build: &str) -> SshCommand {
    bridge_with_env(reach, platform, timeout, build, &[])
}

/// [`bridge`] with the daemon's environment: sshd clears the login environment, so what the
/// daemon needs rides the remote command as `env K='v'` (no `MICOLD_*` start-up variable: the delivered file carries those, #1537).
pub fn bridge_with_env(
    reach: &Reach,
    platform: ClientPlatform,
    timeout: u32,
    build: &str,
    env: &[(String, String)],
) -> SshCommand {
    command(reach, platform, timeout, &bridge_remote(build, env), None)
}

/// [`bridge_with_env`] carrying the orchestrator link's reverse forward (#1725, FR-004): one
/// `-R <remote>:<local>` with `ExitOnForwardFailure=yes`, and no other forward.
pub fn bridge_with_link(
    reach: &Reach,
    platform: ClientPlatform,
    timeout: u32,
    build: &str,
    env: &[(String, String)],
    link: &AdmittedLink,
) -> SshCommand {
    command(
        reach,
        platform,
        timeout,
        &bridge_remote(build, env),
        Some(Forward::Link(link)),
    )
}

/// The link holder (#1726, FR-007): [`bridge_with_link`]'s prefix and forward, running the remote
/// `hold-link`, which opens no daemon connection, prints `ready` and holds the `-R` until stdin EOF.
pub fn hold_link(
    reach: &Reach,
    platform: ClientPlatform,
    timeout: u32,
    build: &str,
    link: &AdmittedLink,
) -> SshCommand {
    let remote = format!("\"{}/micold-daemon\" remote hold-link", remote_dir(build));
    command(reach, platform, timeout, &remote, Some(Forward::Link(link)))
}

/// The helper's `prepare-link`: makes the remote's owner-only runtime directory, removes a stale
/// `orchestrator.sock` and prints the path the link's `-R` binds (contracts/dial.md).
pub fn prepare_link(
    reach: &Reach,
    platform: ClientPlatform,
    timeout: u32,
    build: &str,
) -> SshCommand {
    helper(reach, platform, timeout, build, "prepare-link")
}

fn bridge_remote(build: &str, env: &[(String, String)]) -> String {
    let mut remote = String::new();
    if !env.is_empty() {
        remote.push_str("env");
        for (key, value) in env {
            remote.push_str(&format!(" {key}='{}'", value.replace('\'', "'\\''")));
        }
        remote.push(' ');
    }
    remote.push_str(&format!(
        "\"{}/micold-daemon\" remote bridge",
        remote_dir(build)
    ));
    remote
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Run `copy_if_changed`'s remote script with a throwaway `$HOME`, feeding `stdin`.
    #[cfg(unix)]
    fn run_copy_if_changed(home: &std::path::Path, hash: &str, stdin: &[u8]) {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let cmd = copy_if_changed(
            &target(),
            ClientPlatform::Linux,
            15,
            &remote_secret_path("client-token"),
            0o600,
            hash,
        );
        let script = cmd.args.last().unwrap();
        let mut child = Command::new("sh")
            .arg("-c")
            .arg(script)
            .env("HOME", home)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(stdin).unwrap();
        assert!(child.wait().unwrap().success());
    }

    /// T026 (#1526): the remote script writes `0600` under a `0700` directory, and leaves a file
    /// whose hash matches untouched (a rotated secret is the only one rewritten).
    #[cfg(unix)]
    #[test]
    fn copy_if_changed_writes_private_files_and_skips_an_unchanged_one() {
        use std::os::unix::fs::PermissionsExt;
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join(".micold/remote/secrets/client-token");
        let hash = |b: &[u8]| crate::protocol::hashing::sha256_hex(b);
        run_copy_if_changed(home.path(), &hash(b"tok1"), b"tok1");
        assert_eq!(std::fs::read(&file).unwrap(), b"tok1");
        let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&file), 0o600);
        assert_eq!(mode(file.parent().unwrap()), 0o700);
        // Same hash: stdin is drained, the file is not rewritten (a sentinel survives).
        std::fs::write(&file, b"sentinel").unwrap();
        run_copy_if_changed(home.path(), &hash(b"sentinel"), b"other");
        assert_eq!(std::fs::read(&file).unwrap(), b"sentinel");
        // A hand-widened mode is corrected even when the content is unchanged.
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        run_copy_if_changed(home.path(), &hash(b"sentinel"), b"other");
        assert_eq!(mode(&file), 0o600);
        run_copy_if_changed(home.path(), &hash(b"tok2"), b"tok2");
        assert_eq!(std::fs::read(&file).unwrap(), b"tok2");
        assert_eq!(mode(&file), 0o600);
    }

    fn target() -> Reach {
        Reach::UserConfig(SshTarget {
            host: "build".into(),
            user: Some("me".into()),
            port: Some(2222),
            key_file: Some(PathBuf::from("/home/me/.ssh/id")),
        })
    }

    fn pinned() -> Reach {
        Reach::Pinned(PinnedReach {
            host: "127.0.0.1".into(),
            port: 40222,
            user: "dev".into(),
            key: PathBuf::from("/state/ssh/client_ed25519"),
            known_hosts: PathBuf::from("/state/ssh/known_hosts"),
        })
    }

    fn all_commands(platform: ClientPlatform) -> Vec<SshCommand> {
        let t = target();
        vec![
            probe(&t, platform, 15),
            copy(&t, platform, 15, "1.0-abc"),
            bridge(&t, platform, 15, "1.0-abc"),
            reach_check(&t, platform, 15),
            record_last(&t, platform, 15, "1.0-abc"),
        ]
    }

    #[test]
    fn every_command_forces_batch_strict_host_keys_and_no_forwarding() {
        for platform in [
            ClientPlatform::Linux,
            ClientPlatform::MacOs,
            ClientPlatform::Windows,
        ] {
            for cmd in all_commands(platform) {
                let joined = cmd.args.join(" ");
                for needle in [
                    "BatchMode=yes",
                    "StrictHostKeyChecking=yes",
                    "ClearAllForwardings=yes",
                    "UpdateHostKeys=no",
                    "ServerAliveInterval=15",
                    "ConnectTimeout=15",
                ] {
                    assert!(joined.contains(needle), "{needle} missing: {joined}");
                }
                assert!(cmd.args.contains(&"-T".to_string()), "no tty: {joined}");
            }
        }
    }

    #[test]
    fn the_host_follows_a_double_dash_so_it_can_never_be_an_option() {
        for cmd in all_commands(ClientPlatform::Linux) {
            let at = cmd.args.iter().position(|a| a == "--").expect("a `--`");
            assert_eq!(cmd.args[at + 1], "build", "host directly after --");
        }
    }

    #[test]
    fn the_locale_is_pinned_so_stderr_patterns_are_stable() {
        for cmd in all_commands(ClientPlatform::Linux) {
            assert!(cmd.env.contains(&("LC_ALL".into(), "C".into())));
        }
    }

    #[test]
    fn no_command_forwards_a_port_reads_a_config_or_loosens_host_key_checking() {
        for cmd in all_commands(ClientPlatform::Linux) {
            for forbidden in ["-L", "-R", "-D", "-W", "-N", "-f", "-F", "-v"] {
                assert!(
                    !cmd.args.iter().any(|a| a == forbidden),
                    "{forbidden} must not appear: {:?}",
                    cmd.args
                );
            }
            let joined = cmd.args.join(" ");
            for forbidden in [
                "accept-new",
                "StrictHostKeyChecking=no",
                "UserKnownHostsFile",
                "PasswordAuthentication",
            ] {
                assert!(!joined.contains(forbidden), "{forbidden} in {joined}");
            }
        }
    }

    #[test]
    fn the_daemons_environment_rides_the_remote_command_quoted() {
        let env = [
            ("LC_ALL".to_string(), "C".to_string()),
            ("A".to_string(), "it's".to_string()),
        ];
        let cmd = bridge_with_env(&pinned(), ClientPlatform::Linux, 15, "b", &env);
        let remote = cmd.args.last().unwrap();
        assert_eq!(
            remote,
            "env LC_ALL='C' A='it'\\''s' \"$HOME/.micold/remote/b/micold-daemon\" remote bridge"
        );
        assert_eq!(
            bridge_with_env(&pinned(), ClientPlatform::Linux, 15, "b", &[]),
            bridge(&pinned(), ClientPlatform::Linux, 15, "b")
        );
    }

    #[test]
    fn a_key_path_may_appear_but_no_secret_does() {
        let joined = bridge(&target(), ClientPlatform::Linux, 15, "b")
            .args
            .join(" ");
        assert!(joined.contains("-i /home/me/.ssh/id"));
        assert!(!joined.to_lowercase().contains("password"));
    }

    #[test]
    fn user_and_port_are_passed_only_when_entered() {
        let bare = Reach::UserConfig(SshTarget {
            host: "h".into(),
            user: None,
            port: None,
            key_file: None,
        });
        let joined = probe(&bare, ClientPlatform::Linux, 15).args.join(" ");
        for flag in ["-p ", "-l ", "-i "] {
            assert!(!joined.contains(flag), "{flag} in {joined}");
        }
        let joined = probe(&target(), ClientPlatform::Linux, 15).args.join(" ");
        assert!(joined.contains("-p 2222") && joined.contains("-l me"));
    }

    #[test]
    fn the_program_is_ssh_exe_on_windows_and_ssh_elsewhere() {
        assert_eq!(
            probe(&target(), ClientPlatform::Windows, 15).program,
            "ssh.exe"
        );
        assert_eq!(probe(&target(), ClientPlatform::Linux, 15).program, "ssh");
        assert_eq!(probe(&target(), ClientPlatform::MacOs, 15).program, "ssh");
    }

    #[test]
    fn the_build_directory_name_is_version_and_twelve_hex_of_the_fingerprint() {
        assert_eq!(
            build_id("1.2.3", "0123456789abcdef0123"),
            "1.2.3-0123456789ab"
        );
    }

    #[test]
    fn the_bridge_runs_the_helper_from_the_build_directory() {
        let cmd = bridge(&target(), ClientPlatform::Linux, 15, "1.0-abc");
        let last = cmd.args.last().unwrap();
        assert!(
            last.ends_with("micold-daemon\" remote bridge")
                && last.contains(".micold/remote/1.0-abc/"),
            "{last}"
        );
    }

    #[test]
    fn the_copy_has_no_text_the_user_controls_beyond_the_build_directory() {
        let cmd = copy(&target(), ClientPlatform::Linux, 15, "1.0-abc");
        let last = cmd.args.last().unwrap();
        assert!(last.contains("umask 077") && last.contains(".part") && last.contains("mv "));
        assert!(
            !last.contains("build"),
            "host name must not reach the script: {last}"
        );
    }

    #[test]
    fn a_user_config_reach_is_byte_for_byte_todays_argv() {
        let cmd = probe(&target(), ClientPlatform::Linux, 15);
        let want: Vec<&str> = vec![
            "-T",
            "-o",
            "BatchMode=yes",
            "-o",
            "StrictHostKeyChecking=yes",
            "-o",
            "ClearAllForwardings=yes",
            "-o",
            "UpdateHostKeys=no",
            "-o",
            "ServerAliveInterval=15",
            "-o",
            "ServerAliveCountMax=3",
            "-o",
            "ConnectTimeout=15",
            "-p",
            "2222",
            "-l",
            "me",
            "-i",
            "/home/me/.ssh/id",
            "--",
            "build",
            "sh -s",
        ];
        assert_eq!(cmd.args, want);
    }

    #[test]
    fn a_pinned_reach_reads_no_user_configuration_key_or_agent() {
        for cmd in [
            probe(&pinned(), ClientPlatform::Linux, 15),
            reach_check(&pinned(), ClientPlatform::Linux, 15),
            copy(&pinned(), ClientPlatform::Linux, 15, "b"),
            bridge(&pinned(), ClientPlatform::Linux, 15, "b"),
            record_last(&pinned(), ClientPlatform::Linux, 15, "b"),
            install(&pinned(), ClientPlatform::Linux, 15, None),
        ] {
            let a = &cmd.args;
            let pair =
                |flag: &str, value: &str| a.windows(2).any(|w| w[0] == flag && w[1] == value);
            assert_eq!(&a[..2], ["-F", "none"], "{a:?}");
            for option in [
                "IdentitiesOnly=yes",
                "IdentityAgent=none",
                "UserKnownHostsFile=/state/ssh/known_hosts",
                "GlobalKnownHostsFile=none",
                "StrictHostKeyChecking=yes",
            ] {
                assert!(pair("-o", option), "{option} missing: {a:?}");
            }
            assert!(pair("-i", "/state/ssh/client_ed25519"), "{a:?}");
            assert!(pair("-l", "dev") && pair("-p", "40222"), "{a:?}");
            let at = a.iter().position(|x| x == "--").unwrap();
            assert_eq!(a[at + 1], "127.0.0.1");
        }
    }

    #[test]
    fn the_reach_check_runs_true() {
        for reach in [target(), pinned()] {
            let cmd = reach_check(&reach, ClientPlatform::Linux, 15);
            assert_eq!(cmd.args.last().map(String::as_str), Some("true"));
        }
    }

    #[test]
    fn install_is_the_only_command_without_clear_all_forwardings() {
        let with = install(&pinned(), ClientPlatform::Linux, 15, Some(5555));
        let joined = with.args.join(" ");
        assert!(!joined.contains("ClearAllForwardings"), "{joined}");
        assert!(
            joined.contains("-R 127.0.0.1:17728:127.0.0.1:5555"),
            "{joined}"
        );
        assert_eq!(with.args.last().map(String::as_str), Some("sh -s"));
        let without = install(&pinned(), ClientPlatform::Linux, 15, None);
        assert!(!without.args.iter().any(|a| a == "-R"));
        for platform in [ClientPlatform::Linux, ClientPlatform::Windows] {
            for reach in [target(), pinned()] {
                for cmd in [
                    probe(&reach, platform, 15),
                    copy(&reach, platform, 15, "b"),
                    bridge(&reach, platform, 15, "b"),
                    reach_check(&reach, platform, 15),
                    record_last(&reach, platform, 15, "b"),
                ] {
                    assert!(cmd.args.contains(&"ClearAllForwardings=yes".to_string()));
                }
            }
        }
    }

    #[test]
    fn a_pinned_install_is_platform_parametrised() {
        assert_eq!(
            install(&pinned(), ClientPlatform::Windows, 15, None).program,
            "ssh.exe"
        );
        assert_eq!(
            install(&pinned(), ClientPlatform::MacOs, 15, None).program,
            "ssh"
        );
    }

    #[test]
    fn resolve_asks_ssh_for_its_effective_config_with_the_host_after_the_separator() {
        let t = SshTarget::new("box", Some("me"), Some(2200), None).unwrap();
        let cmd = resolve(&t, ClientPlatform::Linux);
        assert_eq!(cmd.args.first().map(String::as_str), Some("-G"));
        let sep = cmd.args.iter().position(|a| a == "--").unwrap();
        assert_eq!(
            cmd.args[sep + 1..],
            ["box"],
            "the host is the last argument"
        );
        assert!(
            cmd.args.contains(&"-p".to_string()) && cmd.args.contains(&"me".to_string()),
            "entered fields override the file: {:?}",
            cmd.args
        );
    }

    fn link() -> LinkForward {
        LinkForward::new(
            "/tmp/micold-1000/orchestrator.sock",
            std::path::Path::new("/run/user/1000/micold/orchestrator.sock"),
        )
        .unwrap()
    }

    fn admitted(reach: &Reach) -> AdmittedLink {
        admit_link(reach, link(), Some(Ok("hostname build\nport 2222\n"))).unwrap()
    }

    #[test]
    fn a_link_forward_takes_only_absolute_paths_without_colon_whitespace_or_control() {
        let local = std::path::Path::new("/run/o.sock");
        for (bad, why) in [
            ("tmp/o.sock", "is not an absolute path"),
            ("/tmp/a:b.sock", "contains ':'"),
            ("/tmp/a b.sock", "contains whitespace"),
            ("/tmp/a\tb.sock", "contains whitespace"),
            ("/tmp/a\u{7}b.sock", "contains a control character"),
        ] {
            let refused = LinkForward::new(bad, local).unwrap_err();
            assert_eq!(
                refused,
                LinkRefusal::Path {
                    end: "remote",
                    path: bad.into(),
                    why
                }
            );
            let refused = LinkForward::new("/tmp/o.sock", std::path::Path::new(bad)).unwrap_err();
            assert!(
                matches!(refused, LinkRefusal::Path { end: "local", why: w, .. } if w == why),
                "{refused:?}"
            );
        }
        let ok = LinkForward::new("/tmp/micold-1/orchestrator.sock", local).unwrap();
        assert_eq!(ok.remote_socket(), "/tmp/micold-1/orchestrator.sock");
        assert_eq!(ok.local_socket(), local);
    }

    #[test]
    fn the_link_bridge_has_exactly_one_reverse_forward_and_exits_on_its_failure() {
        for reach in [pinned(), target()] {
            let cmd = bridge_with_link(
                &reach,
                ClientPlatform::Linux,
                15,
                "b",
                &[],
                &admitted(&reach),
            );
            let a = &cmd.args;
            let r: Vec<usize> = (0..a.len()).filter(|i| a[*i] == "-R").collect();
            assert_eq!(r.len(), 1, "one -R: {a:?}");
            // The forward is one argv element, the two checked paths joined by `:`, unquoted for a
            // shell because no shell parses it.
            assert_eq!(
                a[r[0] + 1],
                "/tmp/micold-1000/orchestrator.sock:/run/user/1000/micold/orchestrator.sock"
            );
            for forbidden in ["-L", "-D", "-W", "-N", "-f"] {
                assert!(!a.iter().any(|x| x == forbidden), "{forbidden}: {a:?}");
            }
            assert!(
                a.windows(2)
                    .any(|w| w[0] == "-o" && w[1] == "ExitOnForwardFailure=yes"),
                "{a:?}"
            );
            assert!(
                a.windows(2)
                    .any(|w| w[0] == "-o" && w[1] == "ClearAllForwardings=no"),
                "a configured `ClearAllForwardings yes` must not clear the link: {a:?}"
            );
            assert!(!a.iter().any(|x| x == "ClearAllForwardings=yes"), "{a:?}");
            let at = a.iter().position(|x| x == "--").unwrap();
            assert!(r[0] < at, "the forward is an option, before the host");
            assert_eq!(
                a.last(),
                bridge(&reach, ClientPlatform::Linux, 15, "b").args.last(),
                "the remote command is the bridge's"
            );
        }
    }

    #[test]
    fn the_link_holder_carries_the_admitted_forward_and_runs_hold_link_never_a_bridge() {
        for reach in [pinned(), target()] {
            let cmd = hold_link(&reach, ClientPlatform::Linux, 15, "b", &admitted(&reach));
            let a = &cmd.args;
            let r: Vec<usize> = (0..a.len()).filter(|i| a[*i] == "-R").collect();
            assert_eq!(r.len(), 1, "one -R: {a:?}");
            assert_eq!(
                a[r[0] + 1],
                "/tmp/micold-1000/orchestrator.sock:/run/user/1000/micold/orchestrator.sock"
            );
            for option in ["ExitOnForwardFailure=yes", "ClearAllForwardings=no"] {
                assert!(
                    a.windows(2).any(|w| w[0] == "-o" && w[1] == option),
                    "{option}: {a:?}"
                );
            }
            assert!(!a.iter().any(|x| x == "ClearAllForwardings=yes"), "{a:?}");
            assert_eq!(
                a.last().unwrap(),
                "\"$HOME/.micold/remote/b/micold-daemon\" remote hold-link"
            );
            assert!(!a.iter().any(|x| x.contains("remote bridge")), "{a:?}");
            // The same prefix as the link bridge: only the remote command differs.
            let bridge = bridge_with_link(
                &reach,
                ClientPlatform::Linux,
                15,
                "b",
                &[],
                &admitted(&reach),
            );
            assert_eq!(a[..a.len() - 1], bridge.args[..bridge.args.len() - 1]);
        }
    }

    #[test]
    fn prepare_link_runs_the_helpers_prepare_link_from_the_build_directory_quoted() {
        let cmd = prepare_link(&pinned(), ClientPlatform::Linux, 15, "1.0-abc");
        assert_eq!(
            cmd.args.last().unwrap(),
            "\"$HOME/.micold/remote/1.0-abc/micold-daemon\" remote prepare-link"
        );
        assert!(cmd.args.contains(&"ClearAllForwardings=yes".to_string()));
        assert!(!cmd.args.iter().any(|a| a == "-R"));
    }

    #[test]
    fn a_pinned_reach_admits_the_link_without_asking_the_configuration() {
        assert_eq!(
            admit_link(&pinned(), link(), None).unwrap().forward(),
            &link()
        );
    }

    #[test]
    fn a_user_config_reach_admits_the_link_only_when_ssh_g_shows_no_forward() {
        let reach = target();
        assert!(admit_link(&reach, link(), Some(Ok("hostname build\nuser me\n"))).is_ok());
        let refused = admit_link(
            &reach,
            link(),
            Some(Ok(
                "hostname build\nlocalforward 8080 [127.0.0.1]:80\nDynamicForward 1080\n",
            )),
        )
        .unwrap_err();
        assert_eq!(
            refused,
            LinkRefusal::ConfiguredForwards {
                host: "build".into(),
                forwards: vec![
                    "localforward 8080 [127.0.0.1]:80".into(),
                    "DynamicForward 1080".into()
                ],
            }
        );
        let text = refused.to_string();
        assert!(
            text.contains("build") && text.contains("sets port forwards"),
            "{text}"
        );
        let refused =
            admit_link(&reach, link(), Some(Ok("remoteforward /a.sock /b.sock\n"))).unwrap_err();
        assert!(matches!(refused, LinkRefusal::ConfiguredForwards { .. }));
    }

    #[test]
    fn a_failed_or_missing_ssh_g_fails_the_link_naming_the_cause() {
        let refused = admit_link(
            &target(),
            link(),
            Some(Err("Bad configuration option: foo\n")),
        )
        .unwrap_err();
        assert_eq!(
            refused,
            LinkRefusal::ConfigUnreadable {
                host: "build".into(),
                detail: "Bad configuration option: foo".into(),
            }
        );
        assert!(refused
            .to_string()
            .contains("Bad configuration option: foo"));
        assert!(matches!(
            admit_link(&target(), link(), None),
            Err(LinkRefusal::ConfigUnreadable { .. })
        ));
    }

    #[test]
    fn every_other_command_still_clears_forwardings_and_names_the_relay_as_its_own_shape() {
        for reach in [target(), pinned()] {
            assert!(bridge(&reach, ClientPlatform::Linux, 15, "b")
                .args
                .contains(&"ClearAllForwardings=yes".to_string()));
        }
        let relay = install(&pinned(), ClientPlatform::Linux, 15, Some(5555));
        let at = relay.args.iter().position(|a| a == "-R").unwrap();
        assert_eq!(relay.args[at + 1], "127.0.0.1:17728:127.0.0.1:5555");
    }
}
