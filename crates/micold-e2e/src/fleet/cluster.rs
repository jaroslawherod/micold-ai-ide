//! The `kubectl` calls the suites make: `exec` into a container, and `port-forward` to a Service.
//! Every call names the harness's context and namespace, so a suite never acts on the user's
//! current context.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::process::{Child, Command, Output, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use crate::platform::listing::{parse_listing, Daemon};

/// The Service in front of the orchestrator's ops port (`templates/service.yaml`, release `micold`).
pub const OPS_SERVICE: &str = "svc/micold-orchestrator";
/// The ops port in the chart's values (`ops.port`).
pub const OPS_PORT: u16 = 9090;

/// The orchestrator pod's labels (`templates/deployment.yaml`, release `micold`).
pub const ORCHESTRATOR_SELECTOR: &str =
    "app.kubernetes.io/instance=micold,app.kubernetes.io/component=orchestrator";
/// The orchestrator's container, and the test daemon beside it (`testDaemon.enabled`).
pub const ORCHESTRATOR_CONTAINER: &str = "orchestrator";
pub const TEST_DAEMON_CONTAINER: &str = "test-daemon";
/// The orchestrator's link socket, in the volume both containers share.
pub const LINK_SOCKET: &str = "/run/micold/orchestrator.sock";
const MICOLD_DAEMON: &str = "/micold-daemon";

/// The cluster a suite runs against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cluster {
    pub namespace: String,
    pub context: String,
}

impl Cluster {
    /// `kubectl --context <ctx> -n <ns> <args>`, not yet run.
    pub fn kubectl<I, S>(&self, args: I) -> Command
    where
        I: IntoIterator<Item = S>,
        S: AsRef<std::ffi::OsStr>,
    {
        let mut cmd = Command::new("kubectl");
        cmd.arg("--context")
            .arg(&self.context)
            .arg("-n")
            .arg(&self.namespace)
            .args(args);
        cmd
    }

    /// Runs `kubectl exec <target> -c <container> -- <command...>` and returns its output.
    pub fn exec(&self, target: &str, container: &str, command: &[&str]) -> std::io::Result<Output> {
        let mut args = vec!["exec", target, "-c", container, "--"];
        args.extend_from_slice(command);
        self.kubectl(args).output()
    }

    /// The name of the orchestrator pod that is not being deleted; an error when there is none.
    pub fn orchestrator_pod(&self) -> std::io::Result<String> {
        let out = self
            .kubectl([
                "get",
                "pods",
                "-l",
                ORCHESTRATOR_SELECTOR,
                "-o",
                POD_STATE_TEMPLATE,
            ])
            .output()?;
        pod_named(&String::from_utf8_lossy(&out.stdout), false)
            .ok_or_else(|| other(format!("no orchestrator pod: {}", stderr_of(&out))))
    }

    /// Sends `signal` (`TERM`) to the orchestrator container's main process from the kind node,
    /// as the kubelet does: the image is distroless (no `sh`, no `kill`), so `kubectl exec` cannot.
    /// Finds the container's host PID with `crictl inspect` inside the node ([`in_node`]) and `kill`s
    /// it there.
    pub fn signal_orchestrator(&self, signal: &str) -> std::io::Result<()> {
        self.signal_orchestrator_process(signal, false)
    }

    /// [`Cluster::signal_orchestrator`], and `signal` again 0.1 s later to **that same process**
    /// (it may be gone by then). Two calls would look the container up twice, and the second could
    /// find the replacement: an idle drain takes milliseconds and kubelet restarts it at once
    /// (#3209).
    pub fn signal_orchestrator_twice(&self, signal: &str) -> std::io::Result<()> {
        self.signal_orchestrator_process(signal, true)
    }

    fn signal_orchestrator_process(&self, signal: &str, twice: bool) -> std::io::Result<()> {
        let pod = self.orchestrator_pod()?;
        let jsonpath = format!(
            "jsonpath={{.spec.nodeName}} {{.status.containerStatuses[?(@.name==\"{ORCHESTRATOR_CONTAINER}\")].containerID}}"
        );
        let out = self
            .kubectl(["get", "pod", &pod, "-o", &jsonpath])
            .output()?;
        if !out.status.success() {
            return Err(other(format!("kubectl get pod {pod}: {}", stderr_of(&out))));
        }
        let (node, id) = node_and_container_id(&String::from_utf8_lossy(&out.stdout))
            .ok_or_else(|| other(format!("no node or container id for pod {pod}")))?;
        let script = signal_script(signal, &id, twice);
        in_node(&node, &script).map_err(|e| {
            other(format!(
                "could not signal {pod}/{ORCHESTRATOR_CONTAINER} (container {id}): {e}"
            ))
        })
    }

    /// How often kubelet has restarted the orchestrator container.
    fn orchestrator_restarts(&self) -> std::io::Result<u32> {
        let count = self.pod_value(&format!(
            "{{.status.containerStatuses[?(@.name==\"{ORCHESTRATOR_CONTAINER}\")].restartCount}}"
        ))?;
        count
            .trim()
            .parse()
            .map_err(|e| other(format!("no restart count ({e}): {count:?}")))
    }

    /// Stops the orchestrator container (SIGTERM, [`Cluster::signal_orchestrator`]) and waits until
    /// kubelet has restarted it and the pod is Ready again.
    pub fn restart_orchestrator(&self) -> std::io::Result<()> {
        let before = self.orchestrator_restarts()?;
        self.signal_orchestrator("TERM")?;
        // Kubelet backs off longer with each restart of one container.
        let started = Instant::now();
        while self.orchestrator_restarts()? <= before {
            if started.elapsed() > Duration::from_secs(330) {
                return Err(other("the orchestrator container did not restart"));
            }
            std::thread::sleep(Duration::from_secs(2));
        }
        self.wait_ready(Duration::from_secs(180)).map(|_| ())
    }

    /// Waits until an orchestrator pod that is not being deleted is Ready.
    pub fn wait_ready(&self, within: Duration) -> std::io::Result<String> {
        let started = Instant::now();
        loop {
            let out = self
                .kubectl([
                    "get",
                    "pods",
                    "-l",
                    ORCHESTRATOR_SELECTOR,
                    "-o",
                    POD_STATE_TEMPLATE,
                ])
                .output()?;
            if let Some(pod) = pod_named(&String::from_utf8_lossy(&out.stdout), true) {
                return Ok(pod);
            }
            if started.elapsed() > within {
                return Err(other(format!(
                    "no Ready orchestrator pod within {within:?}"
                )));
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    }

    /// Whether some orchestrator pod (not being deleted) is Ready right now.
    pub fn is_ready(&self) -> std::io::Result<bool> {
        let out = self
            .kubectl([
                "get",
                "pods",
                "-l",
                ORCHESTRATOR_SELECTOR,
                "-o",
                POD_STATE_TEMPLATE,
            ])
            .output()?;
        Ok(pod_named(&String::from_utf8_lossy(&out.stdout), true).is_some())
    }

    /// Deletes the orchestrator pod and waits until it is gone; the Deployment starts another.
    pub fn delete_orchestrator_pod(&self) -> std::io::Result<()> {
        let pod = self.orchestrator_pod()?;
        let out = self
            .kubectl(["delete", "pod", &pod, "--wait=true", "--timeout=120s"])
            .output()?;
        if out.status.success() {
            Ok(())
        } else {
            Err(other(format!(
                "kubectl delete pod {pod}: {}",
                stderr_of(&out)
            )))
        }
    }

    /// A value of the orchestrator pod, by `kubectl` JSONPath (`{.spec.containers[0].image}`).
    pub fn pod_value(&self, jsonpath: &str) -> std::io::Result<String> {
        let pod = self.orchestrator_pod()?;
        let out = self
            .kubectl(["get", "pod", &pod, "-o", &format!("jsonpath={jsonpath}")])
            .output()?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        } else {
            Err(other(format!("kubectl get pod {pod}: {}", stderr_of(&out))))
        }
    }

    /// The log of `container` in the orchestrator pod; `previous` reads the one before its last
    /// restart.
    pub fn logs(&self, container: &str, previous: bool) -> std::io::Result<String> {
        let pod = self.orchestrator_pod()?;
        let mut args = vec!["logs", &pod, "-c", container];
        if previous {
            args.push("--previous");
        }
        let out = self.kubectl(args).output()?;
        Ok(format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ))
    }

    /// Starts following the log of `container` in the orchestrator pod (`kubectl logs -f`) and
    /// returns once the stream has delivered its first bytes, so a signal sent afterwards cannot
    /// race the attach. [`FollowedLog::finish`] returns everything up to the container's exit.
    /// This is how a log is read across a restart: the kubelet does not reliably keep the
    /// previous container's log for `logs --previous`.
    pub fn follow_logs(&self, container: &str) -> std::io::Result<FollowedLog> {
        let pod = self.orchestrator_pod()?;
        let cmd = self.kubectl([
            "logs",
            "-f",
            &pod,
            "-c",
            container,
            "--pod-running-timeout=60s",
        ]);
        FollowedLog::start(cmd, Duration::from_secs(60))
    }

    /// `e2e-link <verb args>` in the test daemon, against the orchestrator's socket.
    fn link_command(&self, pod: &str, interactive: bool, verb: &[&str]) -> Command {
        let mut args = vec!["exec"];
        if interactive {
            args.push("-i");
        }
        args.extend([
            pod,
            "-c",
            TEST_DAEMON_CONTAINER,
            "--",
            MICOLD_DAEMON,
            "e2e-link",
        ]);
        args.extend_from_slice(verb);
        args.extend(["--socket", LINK_SOCKET]);
        self.kubectl(args)
    }

    /// The daemons the orchestrator lists, read through the test daemon.
    pub fn list_daemons(&self) -> std::io::Result<Vec<Daemon>> {
        let pod = self.orchestrator_pod()?;
        let out = self.link_command(&pod, false, &["list"]).output()?;
        if !out.status.success() {
            return Err(other(format!("e2e-link list: {}", stderr_of(&out))));
        }
        parse_listing(&String::from_utf8_lossy(&out.stdout)).map_err(other)
    }

    /// Links a daemon named `name` and lets go at once, so the orchestrator lists it offline.
    pub fn register(&self, name: &str) -> std::io::Result<()> {
        let pod = self.orchestrator_pod()?;
        let out = self
            .link_command(&pod, false, &["register", "--name", name])
            .output()?;
        if out.status.success() {
            Ok(())
        } else {
            Err(other(format!(
                "e2e-link register {name}: {}",
                stderr_of(&out)
            )))
        }
    }

    /// Links a daemon named `name` and keeps it linked until the returned guard is dropped.
    pub fn hold(&self, name: &str) -> std::io::Result<HeldDaemon> {
        let pod = self.orchestrator_pod()?;
        let child = self
            .link_command(&pod, true, &["register", "--name", name, "--hold"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()?;
        Ok(HeldDaemon { child })
    }

    /// [`Self::hold`] a daemon that announces `protocol_version` and `capabilities` (a release
    /// other than this one, #2126 M7). Returns once the link is up or the orchestrator refused it:
    /// a refusal is the `Err`, with the command's message.
    pub fn hold_announcing(
        &self,
        name: &str,
        protocol_version: u32,
        capabilities: &[&str],
    ) -> std::io::Result<HeldDaemon> {
        let pod = self.orchestrator_pod()?;
        let version = protocol_version.to_string();
        let capabilities = if capabilities.is_empty() {
            "none".to_owned()
        } else {
            capabilities.join(",")
        };
        let child = self
            .link_command(
                &pod,
                true,
                &[
                    "register",
                    "--name",
                    name,
                    "--hold",
                    "--protocol-version",
                    &version,
                    "--capabilities",
                    &capabilities,
                ],
            )
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()?;
        Ok(HeldDaemon { child })
    }

    /// Polls the listing until daemon `id` shows `health` (`online` or `offline`).
    pub fn wait_for_daemon(
        &self,
        id: &str,
        health: &str,
        within: Duration,
    ) -> std::io::Result<Daemon> {
        let started = Instant::now();
        loop {
            let daemons = self.list_daemons()?;
            if let Some(d) = daemons.iter().find(|d| d.id == id && d.health == health) {
                return Ok(d.clone());
            }
            if started.elapsed() > within {
                return Err(other(format!(
                    "daemon {id} never listed {health} within {within:?}: {daemons:?}"
                )));
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    }

    /// A one-time local access link made in the orchestrator's own store, by running
    /// `micold-daemon orchestrator auth local-link` in its container (#1733, FR-015). `postgres`
    /// says the release keeps its state in postgres (`--config` names the database).
    pub fn local_link(&self, postgres: bool) -> std::io::Result<String> {
        let pod = self.orchestrator_pod()?;
        let mut command = vec![
            MICOLD_DAEMON,
            "orchestrator",
            "auth",
            "local-link",
            "--data-dir",
            "/var/lib/micold",
        ];
        if postgres {
            command.extend(["--config", "/etc/micold/daemon.toml"]);
        }
        let out = self.exec(&format!("pod/{pod}"), ORCHESTRATOR_CONTAINER, &command)?;
        if !out.status.success() {
            return Err(other(format!(
                "auth local-link failed: {}",
                stderr_of(&out)
            )));
        }
        let token = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if token.is_empty() {
            return Err(other("auth local-link printed no token"));
        }
        Ok(token)
    }

    /// `micold-daemon orchestrator auth bootstrap-code --reset` in the orchestrator's container
    /// (#1733 M4, FR-013): the new code, or the refusal's text (an owner exists).
    pub fn bootstrap_reset(&self) -> Result<String, String> {
        let pod = self.orchestrator_pod().map_err(|e| e.to_string())?;
        let out = self
            .exec(
                &format!("pod/{pod}"),
                ORCHESTRATOR_CONTAINER,
                &[
                    MICOLD_DAEMON,
                    "orchestrator",
                    "auth",
                    "bootstrap-code",
                    "--reset",
                    "--data-dir",
                    "/var/lib/micold",
                ],
            )
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
        } else {
            Err(stderr_of(&out))
        }
    }

    /// `micold-daemon orchestrator config check` over the configuration `toml` (sent on stdin, so
    /// no file is left in the pod), with the client API at `api_addr` when given (#1733 M4,
    /// FR-019): `Ok` when it is sound, else the `key: reason` lines it printed.
    pub fn config_check(&self, toml: &str, api_addr: Option<&str>) -> Result<(), String> {
        use std::io::Write as _;
        use std::process::Stdio;
        let pod = self.orchestrator_pod().map_err(|e| e.to_string())?;
        let mut args = vec![
            "exec".to_owned(),
            "-i".to_owned(),
            format!("pod/{pod}"),
            "-c".to_owned(),
            ORCHESTRATOR_CONTAINER.to_owned(),
            "--".to_owned(),
            MICOLD_DAEMON.to_owned(),
            "orchestrator".to_owned(),
            "config".to_owned(),
            "check".to_owned(),
            "--config".to_owned(),
            "/dev/stdin".to_owned(),
        ];
        if let Some(addr) = api_addr {
            args.extend(["--api-addr".to_owned(), addr.to_owned()]);
        }
        let mut child = self
            .kubectl(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        child
            .stdin
            .take()
            .ok_or("no stdin")?
            .write_all(toml.as_bytes())
            .map_err(|e| e.to_string())?;
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(())
        } else {
            Err(stderr_of(&out))
        }
    }

    /// Signs in as the orchestrator's owner: mints a fresh local access link (links are single
    /// use, so never share one) and redeems it at `POST /auth/local` of the client API at `api`,
    /// from `origin`.
    pub fn sign_in(
        &self,
        api: SocketAddr,
        origin: &str,
        postgres: bool,
    ) -> std::io::Result<SignedIn> {
        let link = self.local_link(postgres)?;
        redeem_local_link(api, origin, &link)
    }

    /// Starts `kubectl port-forward <target> :<port>` and waits for the local address it prints.
    pub fn port_forward(&self, target: &str, port: u16) -> std::io::Result<PortForward> {
        PortForward::start(
            self.kubectl(["port-forward", target, &format!(":{port}")]),
            target,
        )
    }
}

/// Prints, for each pod: `<name> <deletionTimestamp> <Ready status>`, one line per pod.
const POD_STATE_TEMPLATE: &str = r#"jsonpath={range .items[*]}{.metadata.name}{" "}{.metadata.deletionTimestamp}{"|"}{.status.conditions[?(@.type=="Ready")].status}{"\n"}{end}"#;

/// A command's output being collected on a thread while it runs.
pub struct FollowedLog {
    reader: std::thread::JoinHandle<String>,
}

impl FollowedLog {
    /// Spawns `cmd` with stdout and stderr merged into one capture, and waits up to `attach` for
    /// its first output.
    fn start(mut cmd: Command, attach: Duration) -> std::io::Result<Self> {
        let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        let (first_tx, first_rx) = std::sync::mpsc::channel::<()>();
        let mut pipes = Vec::new();
        for pipe in [
            child
                .stdout
                .take()
                .map(|p| Box::new(p) as Box<dyn Read + Send>),
            child
                .stderr
                .take()
                .map(|p| Box::new(p) as Box<dyn Read + Send>),
        ]
        .into_iter()
        .flatten()
        {
            let first = first_tx.clone();
            pipes.push(std::thread::spawn(move || {
                let (mut pipe, mut text, mut buf) = (pipe, String::new(), [0u8; 4096]);
                while let Ok(n @ 1..) = pipe.read(&mut buf) {
                    let _ = first.send(());
                    text.push_str(&String::from_utf8_lossy(&buf[..n]));
                }
                text
            }));
        }
        drop(first_tx);
        let attached = first_rx.recv_timeout(attach).is_ok();
        if !attached {
            let _ = child.kill();
        }
        let reader = std::thread::spawn(move || {
            let text: String = pipes
                .into_iter()
                .map(|t| t.join().unwrap_or_default())
                .collect();
            let _ = child.wait();
            text
        });
        if attached {
            Ok(Self { reader })
        } else {
            Err(other(format!(
                "no output within {attach:?}; the log stream did not attach: {}",
                reader.join().unwrap_or_default()
            )))
        }
    }

    /// Waits for the stream to end (the container exited) and returns what it carried.
    pub fn finish(self) -> String {
        self.reader.join().unwrap_or_default()
    }
}

fn other(message: impl Into<String>) -> std::io::Error {
    std::io::Error::other(message.into())
}

fn stderr_of(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).trim().to_string()
}

/// The `sh` script that `kill`s the main process of container `id` with `signal`, and with `twice`
/// signals the same PID again shortly after; the second `kill` may find it gone.
fn signal_script(signal: &str, id: &str, twice: bool) -> String {
    let again = if twice {
        format!(" && {{ sleep 0.1; kill -{signal} \"$pid\" 2>/dev/null || true; }}")
    } else {
        String::new()
    };
    format!(
        "pid=$(crictl inspect -o go-template --template '{{{{.info.pid}}}}' {id}) && \
         test -n \"$pid\" && test \"$pid\" != 0 && kill -{signal} \"$pid\"{again}"
    )
}

/// Runs `script` with `sh` in the kind node `node`, which is a container of the runtime that runs kind: docker, then podman.
pub fn in_node(node: &str, script: &str) -> std::io::Result<()> {
    let mut failures = Vec::new();
    for runtime in ["docker", "podman"] {
        match Command::new(runtime)
            .args(["exec", node, "sh", "-c", script])
            .output()
        {
            Ok(out) if out.status.success() => return Ok(()),
            Ok(out) => failures.push(format!("{runtime} exec {node}: {}", stderr_of(&out))),
            Err(e) => failures.push(format!("{runtime}: {e}")),
        }
    }
    Err(other(failures.join("; ")))
}

/// `"<node> containerd://<id>"` (the `jsonpath` of `signal_orchestrator`) as the node and the bare
/// container id; `None` when either is missing.
pub fn node_and_container_id(output: &str) -> Option<(String, String)> {
    let mut words = output.split_whitespace();
    let node = words.next()?;
    let id = words.next()?.rsplit("://").next()?;
    (!id.is_empty() && words.next().is_none()).then(|| (node.to_owned(), id.to_owned()))
}

/// The first pod of [`POD_STATE_TEMPLATE`]'s output that is not being deleted, and with
/// `ready_only` is Ready.
pub fn pod_named(output: &str, ready_only: bool) -> Option<String> {
    output.lines().find_map(|line| {
        let (head, ready) = line.split_once('|')?;
        let mut parts = head.split_whitespace();
        let name = parts.next()?;
        let deleting = parts.next().is_some();
        (!deleting && (!ready_only || ready.trim() == "True")).then(|| name.to_string())
    })
}

/// A daemon the test daemon keeps linked; killed on drop (its stdin closes, so it lets go).
pub struct HeldDaemon {
    child: Child,
}

impl Drop for HeldDaemon {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The local address in a `kubectl port-forward` line such as
/// `Forwarding from 127.0.0.1:41235 -> 9090`; `None` for any other line (the `[::1]` one too).
pub fn forwarded_addr(line: &str) -> Option<SocketAddr> {
    let rest = line.trim().strip_prefix("Forwarding from ")?;
    let (local, _) = rest.split_once(" -> ")?;
    let addr: SocketAddr = local.parse().ok()?;
    addr.is_ipv4().then_some(addr)
}

/// What `/auth/local` and `/auth/refresh` hand a signed-in client.
#[derive(Debug, Clone)]
pub struct SignedIn {
    pub access_token: String,
    /// The value of the `micold_refresh` cookie.
    pub refresh_cookie: String,
}

/// Redeems the local access link `link` at the client API `addr`: the access token and the
/// refresh cookie. A refusal is an error carrying the status.
pub fn redeem_local_link(addr: SocketAddr, origin: &str, link: &str) -> std::io::Result<SignedIn> {
    let body = serde_json::json!({ "token": link }).to_string();
    let reply = http_post(addr, "/auth/local", &[("Origin", origin)], &body)?;
    signed_in_of(&reply)
}

/// The access token and cookie of a successful `/auth/*` reply.
pub fn signed_in_of(reply: &HttpReply) -> std::io::Result<SignedIn> {
    if reply.status != 200 {
        return Err(other(format!(
            "the sign-in was refused: {} {}",
            reply.status, reply.body
        )));
    }
    let json: serde_json::Value = serde_json::from_str(&reply.body)
        .map_err(|e| other(format!("not JSON: {e}: {}", reply.body)))?;
    let access_token = json["access_token"]
        .as_str()
        .ok_or_else(|| other("no access_token in the reply"))?
        .to_owned();
    let cookie = reply
        .headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("set-cookie"))
        .find_map(|(_, v)| v.strip_prefix("micold_refresh="))
        .map(|v| v.split(';').next().unwrap_or_default().to_owned())
        .ok_or_else(|| other("no micold_refresh cookie in the reply"))?;
    Ok(SignedIn {
        access_token,
        refresh_cookie: cookie,
    })
}

/// A running `kubectl port-forward`; killed on drop.
///
/// Its process is kept in [`FORWARDS`], so [`ForwardsClosed`] finds one whose drop never ran.
pub struct PortForward {
    pid: u32,
    pub addr: SocketAddr,
}

/// A forward that runs: the thread that opened it, what it forwards to, and its process.
struct OpenForward {
    opened_by: ThreadId,
    target: String,
    child: Child,
}

impl OpenForward {
    fn end(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

static FORWARDS: Mutex<Vec<OpenForward>> = Mutex::new(Vec::new());

fn forwards() -> MutexGuard<'static, Vec<OpenForward>> {
    FORWARDS.lock().unwrap_or_else(PoisonError::into_inner)
}

impl PortForward {
    /// Runs `cmd` until it prints the local address. Neither of its outputs is the suite's own: a
    /// forward that outlives the suite would keep that pipe open, and `cargo test | tee` waits for
    /// its end (#2816).
    fn start(mut cmd: Command, target: &str) -> std::io::Result<Self> {
        let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        let stderr = BufReader::new(child.stderr.take().expect("piped stderr"));
        let errors = std::thread::spawn(move || {
            for line in stderr.lines().map_while(Result::ok) {
                eprintln!("{line}");
            }
        });
        let mut lines = BufReader::new(child.stdout.take().expect("piped stdout")).lines();
        let addr = loop {
            let Some(Ok(line)) = lines.next() else {
                let _ = child.kill();
                let status = child.wait()?;
                let _ = errors.join();
                return Err(other(format!(
                    "kubectl port-forward {target} exited ({status}) before forwarding"
                )));
            };
            if let Some(addr) = forwarded_addr(&line) {
                break addr;
            }
        };
        // Keep draining stdout so kubectl never blocks on a full pipe ("Handling connection ...").
        std::thread::spawn(move || lines.for_each(drop));
        let pid = child.id();
        forwards().push(OpenForward {
            opened_by: std::thread::current().id(),
            target: target.to_owned(),
            child,
        });
        Ok(Self { pid, addr })
    }
}

impl Drop for PortForward {
    fn drop(&mut self) {
        let mut open = forwards();
        let found = open.iter().position(|f| f.child.id() == self.pid);
        let ended = found.map(|at| open.swap_remove(at));
        drop(open);
        if let Some(forward) = ended {
            forward.end();
        }
    }
}

/// Fails the test that leaves a port-forward running: when this is dropped, every forward its
/// thread opened since [`Self::check`] must be closed. One that is not is killed and named.
pub struct ForwardsClosed {
    before: Vec<u32>,
}

impl ForwardsClosed {
    pub fn check() -> Self {
        Self {
            before: forwards().iter().map(|f| f.child.id()).collect(),
        }
    }
}

impl Drop for ForwardsClosed {
    fn drop(&mut self) {
        let this_thread = std::thread::current().id();
        let left: Vec<OpenForward> = forwards()
            .extract_if(.., |f| {
                f.opened_by == this_thread && !self.before.contains(&f.child.id())
            })
            .collect();
        let targets: Vec<String> = left.iter().map(|f| f.target.clone()).collect();
        left.into_iter().for_each(OpenForward::end);
        // A second panic would abort the suite, and hide every other test's result.
        if !targets.is_empty() && !std::thread::panicking() {
            panic!("the test left kubectl port-forward running to {targets:?}");
        }
    }
}

/// A raw HTTP/1.1 response: status, headers (names as sent) and body (a chunked body keeps its
/// framing, which leaves the JSON a test looks for intact).
#[derive(Debug, Clone)]
pub struct HttpReply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl HttpReply {
    /// The first header called `name`, any case.
    pub fn header(&self, name: &str) -> Option<&str> {
        find_header(&self.headers, name)
    }

    /// Whether the reply is all there: a body as long as `Content-Length` says, or (a chunked
    /// body) ending in its last chunk. A body that ends with the connection is never known to be.
    fn complete(&self, raw_body_len: usize) -> bool {
        match self
            .header("content-length")
            .and_then(|v| v.parse::<usize>().ok())
        {
            Some(length) => raw_body_len >= length,
            None => {
                self.header("transfer-encoding")
                    .is_some_and(|v| v.eq_ignore_ascii_case("chunked"))
                    && self.body.ends_with("0\r\n\r\n")
            }
        }
    }
}

/// The first of `headers` called `name`, any case.
pub fn find_header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

/// `POST <path>` with a JSON `body` and the extra `headers` over plain HTTP/1.1 to `addr`.
pub fn http_post(
    addr: SocketAddr,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> std::io::Result<HttpReply> {
    http_post_within(addr, path, headers, body, Duration::from_secs(15))
}

/// [`http_post`] that waits up to `timeout` for the reply: for a call that starts work (an MCP
/// `tools/call` that creates a session) and answers once it is done.
pub fn http_post_within(
    addr: SocketAddr,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
    timeout: Duration,
) -> std::io::Result<HttpReply> {
    let mut request = format!(
        "POST {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (k, v) in headers {
        request.push_str(&format!("{k}: {v}\r\n"));
    }
    request.push_str("\r\n");
    request.push_str(body);
    http_exchange(addr, &request, timeout)
}

/// `GET <path>` over plain HTTP/1.1 to `addr`; the status code and the body.
pub fn http_get(addr: SocketAddr, path: &str) -> std::io::Result<(u16, String)> {
    let request = format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
    http_exchange(addr, &request, Duration::from_secs(10)).map(|reply| (reply.status, reply.body))
}

/// `GET <path>` with the extra `headers` over plain HTTP/1.1 to `addr`; the whole reply (#1733:
/// a redirect's `Location`).
pub fn http_get_with(
    addr: SocketAddr,
    path: &str,
    headers: &[(&str, &str)],
) -> std::io::Result<HttpReply> {
    let mut request = format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n");
    for (k, v) in headers {
        request.push_str(&format!("{k}: {v}\r\n"));
    }
    request.push_str("\r\n");
    http_exchange(addr, &request, Duration::from_secs(15))
}

/// Sends the raw `request` and reads the reply to its end: a `Content-Length` body is read to that
/// length, any other until the connection closes. A read that fails is an error unless the reply
/// is already complete (a reset after its last byte), so a cut-off reply is never taken for a whole one.
fn http_exchange(addr: SocketAddr, request: &str, timeout: Duration) -> std::io::Result<HttpReply> {
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(10))?;
    stream.set_read_timeout(Some(timeout))?;
    stream.write_all(request.as_bytes())?;
    let mut response = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => response.extend_from_slice(&chunk[..n]),
            Err(e) => {
                return match reply_of(&response) {
                    Some((reply, raw_len)) if reply.complete(raw_len) => Ok(reply),
                    _ => Err(e),
                }
            }
        }
        if let Some((reply, raw_len)) = reply_of(&response) {
            if reply.header("content-length").is_some() && reply.complete(raw_len) {
                return Ok(reply);
            }
        }
    }
    reply_of(&response).map(|(reply, _)| reply).ok_or_else(|| {
        std::io::Error::other(format!(
            "not an HTTP response: {:?}",
            String::from_utf8_lossy(&response)
        ))
    })
}

/// The reply read so far, with the length of its raw body, once its header is complete.
fn reply_of(response: &[u8]) -> Option<(HttpReply, usize)> {
    let text = String::from_utf8_lossy(response);
    let (head, body) = text.split_once("\r\n\r\n")?;
    let status = head.split_whitespace().nth(1)?.parse().ok()?;
    let headers = head
        .lines()
        .skip(1)
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        .collect();
    Some((
        HttpReply {
            status,
            headers,
            body: body.to_owned(),
        },
        body.len(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in for `kubectl port-forward`: it says where it forwards from, and stays.
    fn forward() -> PortForward {
        let mut cmd = Command::new("sh");
        cmd.args([
            "-c",
            "echo 'Forwarding from 127.0.0.1:41235 -> 9090'; exec sleep 600",
        ]);
        PortForward::start(cmd, "svc/stand-in").expect("it forwards")
    }

    fn is_open(pid: u32) -> bool {
        forwards().iter().any(|f| f.child.id() == pid)
    }

    #[test]
    fn a_forward_left_running_fails_its_test_and_is_killed() {
        let closed = ForwardsClosed::check();
        let left = forward();
        let pid = left.pid;
        std::mem::forget(left);
        let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(closed)))
            .expect_err("the forward is still running");
        let message = failed.downcast_ref::<String>().expect("a message");
        assert!(message.contains("svc/stand-in"), "{message}");
        assert!(!is_open(pid));
    }

    #[test]
    fn a_closed_forward_and_one_opened_before_the_check_pass() {
        let earlier = forward();
        let closed = ForwardsClosed::check();
        let pid = forward().pid;
        assert!(!is_open(pid), "dropped, so it was killed");
        drop(closed);
        assert!(is_open(earlier.pid));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_forward_holds_neither_output_of_the_suite() {
        let running = forward();
        let output = |pid: &str, fd: u32| {
            std::fs::read_link(format!("/proc/{pid}/fd/{fd}")).expect("an open descriptor")
        };
        for fd in [1, 2] {
            let own = [output("self", 1), output("self", 2)];
            let held = output(&running.pid.to_string(), fd);
            assert!(!own.contains(&held), "descriptor {fd} is {held:?}");
        }
    }

    #[test]
    fn a_followed_log_returns_all_output_once_the_stream_ends() {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "echo first; sleep 0.3; echo last; echo err >&2"]);
        let log = FollowedLog::start(cmd, Duration::from_secs(10)).expect("attached");
        let text = log.finish();
        assert!(text.contains("first") && text.contains("last") && text.contains("err"));
    }

    #[test]
    fn a_stream_that_never_speaks_is_not_attached() {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "exec sleep 30"]);
        assert!(FollowedLog::start(cmd, Duration::from_millis(200)).is_err());
    }

    #[test]
    fn forwarded_addr_reads_the_ipv4_line_only() {
        assert_eq!(
            forwarded_addr("Forwarding from 127.0.0.1:41235 -> 9090"),
            Some("127.0.0.1:41235".parse().unwrap())
        );
        assert_eq!(forwarded_addr("Forwarding from [::1]:41235 -> 9090"), None);
        assert_eq!(forwarded_addr("Handling connection for 41235"), None);
    }

    #[test]
    fn a_reply_is_read_with_its_headers_and_complete_by_its_length() {
        let whole = b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 9\r\n\r\nnot ready";
        let (reply, raw) = reply_of(whole).expect("a reply");
        assert_eq!((reply.status, reply.body.as_str()), (503, "not ready"));
        assert_eq!(reply.header("content-length"), Some("9"));
        assert!(reply.complete(raw));
        let (cut, raw) =
            reply_of(b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nnot").expect("a reply");
        assert!(!cut.complete(raw), "a short body is not a whole reply");
        let (open, raw) = reply_of(b"HTTP/1.1 200 OK\r\n\r\npartial").expect("a reply");
        assert!(
            !open.complete(raw),
            "a body with no end is never known whole"
        );
        assert!(reply_of(b"garbage").is_none());
    }

    #[test]
    fn pod_named_skips_pods_being_deleted_and_unready_ones() {
        let out = "old 2026-01-01T00:00:00Z|True\nnew |False\n";
        assert_eq!(pod_named(out, false), Some("new".into()));
        assert_eq!(pod_named(out, true), None);
        assert_eq!(
            pod_named("old 2026-01-01T00:00:00Z|True\nnew |True\n", true),
            Some("new".into())
        );
        assert_eq!(pod_named("", false), None);
    }

    #[test]
    fn node_and_container_id_strips_the_runtime_scheme() {
        assert_eq!(
            node_and_container_id("kind-control-plane containerd://abc123"),
            Some(("kind-control-plane".into(), "abc123".into()))
        );
        assert_eq!(node_and_container_id("kind-control-plane "), None);
        assert_eq!(node_and_container_id("n containerd://"), None);
        assert_eq!(node_and_container_id(""), None);
    }

    /// Runs [`signal_script`] against `target` (a shell script that says `ready` once it traps),
    /// with a `crictl` that names its PID, and returns what the target printed after that.
    #[cfg(unix)]
    fn signalled(target: &str, twice: bool) -> String {
        let mut child = Command::new("sh")
            .args(["-c", target])
            .stdout(Stdio::piped())
            .spawn()
            .expect("sh");
        let mut out = BufReader::new(child.stdout.take().expect("piped stdout"));
        let mut ready = String::new();
        out.read_line(&mut ready).expect("the target is ready");
        let script = format!(
            "crictl() {{ echo {}; }}; {}",
            child.id(),
            signal_script("TERM", "abc", twice)
        );
        let sent = Command::new("sh")
            .args(["-c", &script])
            .status()
            .expect("sh");
        assert!(sent.success(), "{script}: {sent}");
        let mut got = String::new();
        out.read_to_string(&mut got).expect("the target's output");
        child.wait().expect("the target ends");
        got
    }

    /// Counts its SIGTERMs, and ends at the second or after about two seconds.
    #[cfg(unix)]
    const COUNTS: &str = "n=0; trap 'n=$((n+1)); echo got' TERM; echo ready; i=0; \
         while [ $n -lt 2 ] && [ $i -lt 100 ]; do sleep 0.02; i=$((i+1)); done";

    #[cfg(unix)]
    #[test]
    fn a_signal_sent_twice_reaches_one_process_twice() {
        assert_eq!(signalled(COUNTS, true), "got\ngot\n");
        assert_eq!(signalled(COUNTS, false), "got\n");
    }

    #[cfg(unix)]
    #[test]
    fn a_second_signal_that_finds_the_process_gone_is_no_error() {
        let gone = "trap 'echo got; exit 0' TERM; echo ready; while :; do sleep 0.02; done";
        assert_eq!(signalled(gone, true), "got\n");
    }

    #[test]
    fn kubectl_names_context_and_namespace_first() {
        let c = Cluster {
            namespace: "ns".into(),
            context: "ctx".into(),
        };
        let cmd = c.kubectl(["get", "pods"]);
        let args: Vec<_> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(args, ["--context", "ctx", "-n", "ns", "get", "pods"]);
    }
}
