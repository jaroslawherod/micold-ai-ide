//! R1 to R3 (#3015, specs/3015-pod-network-policy/spec.md US1 to US4): what the pods of real daemons reach on the network, on kind's
//! own network. The same policy on Calico, with pods the test makes itself, is `daemons` of the `policy` suite.

use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

use micold_e2e::fleet::cluster::{Cluster, OPS_PORT};
use micold_e2e::fleet::daemons;
use micold_e2e::fleet::network_policy::{check, setting, upgrade, Checked, Deleted};
use micold_e2e::fleet::outside::{self, clone_and_push};
use micold_e2e::fleet::probe::{self, pod_ip, Probe};
use micold_e2e::platform::env::cluster_or_skip;
use serde_json::{json, Value};

use crate::crew::{kubectl, Crew};
use crate::support::{claude_sessions_lock, ok, Api};

/// How long a worker may take from its start until its session runs, as in `rows`.
const STARTS: Duration = Duration::from_secs(180);
/// How long a change of the policy may take to reach a running pod (SC-003).
const APPLIED: Duration = Duration::from_secs(60);
/// How long the check may take (SC-004).
const CHECKED: Duration = Duration::from_secs(180);

const LINK_PORT: u16 = 8443;
const ENROLL_PORT: u16 = 8444;
/// The relay that publishes the client API to the cluster (`orchestrator.api.relayPort`).
const API_RELAY_PORT: u16 = 8732;
const KUBELET_PORT: u16 = 10250;
/// The port of the fake GitHub that the release's one exception names, and one it does not.
const FAKE_PORT: u16 = 8080;
const FAKE_OTHER_PORT: u16 = 8081;
/// A port that a process in a worker's pod listens on.
const WORKER_PORT: u16 = 9555;

/// A destination and whether a daemon pod may open it. An ordinary pod opens every one.
struct Target {
    what: &'static str,
    host: String,
    port: u16,
    open: bool,
}

/// What the pod of `daemon` opens of `targets`, all tried at once; a pod that does not answer fails the test.
fn opened(cluster: &Cluster, daemon: &str, targets: &[Target]) -> Vec<bool> {
    let tries: String = targets
        .iter()
        .enumerate()
        .map(|(i, t)| {
            format!(
                "(if timeout 3 bash -c 'exec 3<>/dev/tcp/{}/{}' 2>/dev/null; then echo {i} open; else echo {i} closed; fi) & ",
                t.host, t.port
            )
        })
        .collect();
    let out = daemons::exec(cluster, daemon, &["bash", "-c", &format!("{tries} wait")])
        .expect("kubectl exec into the daemon");
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    (0..targets.len())
        .map(|i| {
            let answer = |word: &str| said.lines().any(|l| l == format!("{i} {word}"));
            assert!(
                answer("open") || answer("closed"),
                "{daemon} did not try {}: {said}{}",
                targets[i].what,
                String::from_utf8_lossy(&out.stderr)
            );
            answer("open")
        })
        .collect()
}

/// Waits until the pod of `daemon` opens the targets it may and no other, twice in a row.
fn opens_what_it_may(cluster: &Cluster, daemon: &str, targets: &[Target], within: Duration) {
    let end = Instant::now() + within;
    let mut agreed = 0;
    loop {
        let opened = opened(cluster, daemon, targets);
        let wrong: Vec<String> = targets
            .iter()
            .zip(&opened)
            .filter(|(t, open)| t.open != **open)
            .map(|(t, open)| {
                let state = if *open { "open" } else { "closed" };
                format!("{} ({}:{}) is {state}", t.what, t.host, t.port)
            })
            .collect();
        agreed = if wrong.is_empty() { agreed + 1 } else { 0 };
        if agreed == 2 {
            return;
        }
        assert!(
            Instant::now() < end,
            "from the pod of {daemon} after {within:?}: {wrong:?}"
        );
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// A process that listens on `port` in a container that has perl, until this is dropped or five minutes passed.
struct Listener(Child);

impl Listener {
    fn start(pods: &Cluster, target: &str, container: &str, port: u16) -> Self {
        let script = format!(
            "alarm 300; my $s = IO::Socket::INET->new(Listen => 5, LocalPort => {port}, ReuseAddr => 1) or die $!; \
             while (my $c = $s->accept) {{ close $c }}"
        );
        let child = pods
            .kubectl(["exec", target, "-c", container, "--"])
            .args(["perl", "-MIO::Socket::INET", "-e", &script])
            .stdout(Stdio::null())
            .spawn()
            .expect("kubectl exec");
        Self(child)
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A daemon a user added, removed when dropped.
struct Added<'a> {
    api: &'a Api,
    id: String,
}

impl<'a> Added<'a> {
    fn start(api: &'a Api, name: &str) -> Self {
        let mut ws = api.connect();
        let added = ok(
            ws.ask(
                json!({"type":"add_provisioned_daemon","name":name,"settings":{"kind":"kubernetes",
                "image":"micold-daemon:e2e","storage_size":"1Gi","cpu_milli":250,"memory_bytes":268_435_456}}),
            )
            .expect("add_provisioned_daemon"),
            "add_provisioned_daemon",
        );
        let id = added["row"]["id"].as_str().expect("an id").to_owned();
        let added = Self { api, id };
        ok(
            ws.ask(json!({"type":"start_provisioned_daemon","daemon":added.id}))
                .expect("start_provisioned_daemon"),
            "start_provisioned_daemon",
        );
        api.wait_online(&added.id, STARTS);
        added
    }
}

impl Drop for Added<'_> {
    fn drop(&mut self) {
        if let Some(mut ws) = self.api.try_connect() {
            let _ =
                ws.ask(json!({"type":"remove_provisioned_daemon","daemon":self.id,"confirm":true}));
        }
    }
}

/// The daemons' pods: name, uid and restart counts. One that restarted or was made again is another line.
fn daemon_pods(cluster: &Cluster) -> Vec<String> {
    let all = kubectl(
        cluster,
        &[
            "get",
            "pods",
            "-l",
            "micold.dev/daemon,app.kubernetes.io/managed-by=micold",
            "-o",
            "jsonpath={range .items[*]}{.metadata.name} {.metadata.uid} {.status.containerStatuses[*].restartCount}{\"\\n\"}{end}",
        ],
    );
    let mut lines: Vec<String> = all.lines().map(str::to_owned).collect();
    lines.sort();
    lines
}

/// The ids of the owner's list of daemons.
fn listed_daemons(api: &Api) -> Vec<String> {
    let reply = ok(
        api.connect()
            .ask(json!({"type":"list_provisioned_daemons"}))
            .expect("list_provisioned_daemons"),
        "list_provisioned_daemons",
    );
    let mut ids: Vec<String> = reply["rows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| r["id"].as_str().map(str::to_owned))
        .collect();
    ids.sort();
    ids
}

fn neighbour(cluster: &Cluster, namespace: &str) -> Probe {
    // An ordinary pod with two ports, one of them 443, so that a closed 443 is the range and not the port.
    Probe::start(
        cluster,
        namespace,
        &[("micold-e2e-reach", "neighbour")],
        false,
        "httpd -p 443 -h /tmp && exec httpd -f -p 8080 -h /tmp",
    )
}

#[test]
fn r1_daemon_pods_open_what_the_policy_names_and_nothing_else() {
    let Some(cluster) = cluster_or_skip("workers::r1") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    let crew = Crew::start(&api, "e2e-r1");
    let (_, worker) = crew.run_task(&crew.enqueue("one"), STARTS);
    let added = Added::start(&api, "e2e-r1-added");

    let pods = daemons::sessions(&cluster);
    let release = &cluster.namespace;
    let neighbour = neighbour(&cluster, &pods.namespace);
    let ordinary = Probe::idle(&cluster, &pods.namespace, &[]);
    let node = Probe::start(&cluster, &pods.namespace, &[], true, "sleep 3600");
    let orchestrator = pod_ip(
        &cluster,
        release,
        "app.kubernetes.io/component=orchestrator",
    );
    let fake = pod_ip(&cluster, release, "app.kubernetes.io/name=fake-github");
    let _fake_other = Listener::start(&cluster, "pod/fake-github", "fake-github", FAKE_OTHER_PORT);

    let target = |what, host: &str, port, open| Target {
        what,
        host: host.to_owned(),
        port,
        open,
    };
    let mut targets = vec![
        target(
            "the cluster's DNS",
            &pod_ip(&cluster, "kube-system", "k8s-app=kube-dns"),
            53,
            true,
        ),
        target("the daemon-link port", &orchestrator, LINK_PORT, true),
        target("the enrolment port", &orchestrator, ENROLL_PORT, true),
        target("the client API", &orchestrator, API_RELAY_PORT, false),
        target("the monitoring port", &orchestrator, OPS_PORT, false),
        target(
            "the database",
            &pod_ip(&cluster, release, "app.kubernetes.io/component=postgres"),
            5432,
            false,
        ),
        target("another pod on 443", &neighbour.ip(false), 443, false),
        target(
            "a service that no exception names",
            &neighbour.ip(false),
            FAKE_PORT,
            false,
        ),
        target("the named service", &fake, FAKE_PORT, true),
        target(
            "another port of the named service",
            &fake,
            FAKE_OTHER_PORT,
            false,
        ),
        target(
            "a public address on 443",
            outside::PUBLIC,
            outside::TLS_PORT,
            true,
        ),
        target(
            "a public address on another port",
            outside::PUBLIC,
            outside::OTHER_PORT,
            false,
        ),
        target("a public address on 80", outside::PUBLIC, 80, false),
        // What the guide says of the pod's own node (research R10): kind's network filters this too.
        target("the pod's own node", &node.ip(true), KUBELET_PORT, false),
    ];
    targets.extend(
        outside::PRIVATE
            .iter()
            .map(|a| target("a blocked range on 443", a, outside::TLS_PORT, false)),
    );
    for t in &targets {
        assert!(
            ordinary.reaches_within(&t.host, t.port, APPLIED),
            "an ordinary pod reaches {} ({}:{})",
            t.what,
            t.host,
            t.port
        );
    }
    // FR-002: the same for each kind of daemon.
    for daemon in [&worker, &crew.daemon, &added.id] {
        opens_what_it_may(&cluster, daemon, &targets, APPLIED);
    }

    // FR-003: nobody opens a port of a worker's pod, the coordinator's pod included.
    let deployment = format!("deployment/micold-{worker}");
    let _listening = Listener::start(&pods, &deployment, "daemon", WORKER_PORT);
    let own = [target("its own loopback", "127.0.0.1", WORKER_PORT, true)];
    opens_what_it_may(&cluster, &worker, &own, APPLIED);
    let address = pod_ip(
        &cluster,
        &pods.namespace,
        &format!("micold.dev/daemon={worker}"),
    );
    assert!(
        ordinary.closed_within(&address, WORKER_PORT, APPLIED),
        "an ordinary pod opens a port of a worker's pod"
    );
    let worker_port = [target("a worker's port", &address, WORKER_PORT, false)];
    opens_what_it_may(&cluster, &crew.daemon, &worker_port, APPLIED);
    assert!(
        node.reaches_within(&address, WORKER_PORT, APPLIED),
        "a process of the node opens a port of its own daemon pod, as the guide says"
    );

    clone_and_push(&pods, &deployment, "daemon", "r1").expect("a clone and a push over TLS on 443");
}

/// The release's `networkPolicy.daemons`, put back when dropped.
struct Restored<'a> {
    cluster: &'a Cluster,
    setting: Value,
}

impl Drop for Restored<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            // A second panic would hide the first; the next test says what is left.
            let _ = std::panic::catch_unwind(|| upgrade(self.cluster, &self.setting));
        } else {
            upgrade(self.cluster, &self.setting);
        }
    }
}

#[test]
fn r2_off_on_and_an_exception_more_reach_running_pods_and_restart_none() {
    let Some(cluster) = cluster_or_skip("workers::r2") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    let crew = Crew::start(&api, "e2e-r2");
    let (_, worker) = crew.run_task(&crew.enqueue("one"), STARTS);
    let pods = daemons::sessions(&cluster);
    let neighbour = neighbour(&cluster, &pods.namespace);
    let address = neighbour.ip(false);
    let before = daemon_pods(&cluster);
    assert_eq!(
        before.len(),
        2,
        "a coordinator's and a worker's: {before:?}"
    );
    let reaches = |on_443, on_8080| {
        let to = |port, open| Target {
            what: "a pod beside it",
            host: address.clone(),
            port,
            open,
        };
        for daemon in [&worker, &crew.daemon] {
            opens_what_it_may(
                &cluster,
                daemon,
                &[to(443, on_443), to(8080, on_8080)],
                APPLIED,
            );
        }
        assert_eq!(daemon_pods(&cluster), before, "a pod restarted");
    };

    let on = setting(&cluster);
    assert_eq!(on["enabled"], json!(true), "{on}");
    let _restored = Restored {
        cluster: &cluster,
        setting: on.clone(),
    };
    reaches(false, false);
    let with = |key: &str, value: Value| {
        let mut changed = on.clone();
        changed[key] = value;
        changed
    };
    upgrade(&cluster, &with("enabled", json!(false)));
    reaches(true, true);
    upgrade(&cluster, &on);
    reaches(false, false);
    let mut exceptions = on["exceptions"].as_array().cloned().unwrap_or_default();
    exceptions.push(json!({"podLabels": {"micold-e2e-reach": "neighbour"}, "ports": [443]}));
    upgrade(&cluster, &with("exceptions", json!(exceptions)));
    reaches(true, false);
}

/// kind's network pods away, so that nothing enforces a policy; put back when dropped.
struct NotEnforced<'a>(&'a Cluster);

impl<'a> NotEnforced<'a> {
    const AWAY: &'static str =
        r#"{"spec":{"template":{"spec":{"nodeSelector":{"micold-e2e":"away"}}}}}"#;
    const BACK: &'static str =
        r#"{"spec":{"template":{"spec":{"nodeSelector":{"micold-e2e":null}}}}}"#;

    fn start(cluster: &'a Cluster) -> Self {
        let away = Self(cluster);
        assert!(away.patch(Self::AWAY), "kindnet is patched");
        let gone = away.kube_system(&[
            "wait",
            "pod",
            "-l",
            "app=kindnet",
            "--for=delete",
            "--timeout=90s",
        ]);
        assert!(gone, "kind's network pods are gone");
        away
    }

    fn kube_system(&self, args: &[&str]) -> bool {
        probe::kubectl(self.0, &["-n", "kube-system"])
            .args(args)
            .stdout(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    fn patch(&self, patch: &str) -> bool {
        self.kube_system(&["patch", "daemonset", "kindnet", "--type=merge", "-p", patch])
    }
}

impl Drop for NotEnforced<'_> {
    fn drop(&mut self) {
        let back = self.patch(Self::BACK)
            && self.kube_system(&["rollout", "status", "daemonset/kindnet", "--timeout=120s"]);
        if !back {
            eprintln!("kind's network is not back: the tests after this one have no policy");
        }
    }
}

/// A policy that lets nobody connect to the check's target, removed when dropped.
struct TargetClosed(Cluster);

impl TargetClosed {
    fn start(pods: &Cluster) -> Self {
        let manifest = json!({"apiVersion": "networking.k8s.io/v1", "kind": "NetworkPolicy",
            "metadata": {"name": "e2e-r3-closed"},
            "spec": {"podSelector": {"matchLabels": {"app.kubernetes.io/component": "policy-target"}},
                "policyTypes": ["Ingress"], "ingress": []}});
        let file = std::env::temp_dir().join(format!("micold-e2e-r3-{}.json", std::process::id()));
        std::fs::write(&file, manifest.to_string()).expect("the manifest");
        kubectl(pods, &["apply", "-f", file.to_str().expect("UTF-8")]);
        let _ = std::fs::remove_file(&file);
        Self(pods.clone())
    }
}

impl Drop for TargetClosed {
    fn drop(&mut self) {
        let _ = self
            .0
            .kubectl(["delete", "networkpolicy", "e2e-r3-closed"])
            .stdout(Stdio::null())
            .status();
    }
}

#[test]
fn r3_the_check_tells_enforced_deleted_not_enforced_and_a_dead_target_apart() {
    let Some(cluster) = cluster_or_skip("workers::r3") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    let _crew = Crew::start(&api, "e2e-r3");
    let pods = daemons::sessions(&cluster);
    let before = (listed_daemons(&api), daemon_pods(&cluster));
    // Each run follows another, whatever that one's result was (FR-012).
    let checked = |what: &str, right: fn(&Checked) -> bool| {
        let started = Instant::now();
        let said = check(&cluster);
        assert!(right(&said), "{what}: {}", said.output);
        let took = started.elapsed();
        assert!(took < CHECKED, "{what}: {took:?}");
        let now = (listed_daemons(&api), daemon_pods(&cluster));
        assert_eq!(now, before, "{what}: the daemons are as they were");
    };
    let enforced: fn(&Checked) -> bool =
        |c| c.success && c.output.contains("ok: a daemon pod cannot reach ");
    let not_restricted: fn(&Checked) -> bool =
        |c| !c.success && c.not_restricted() && !c.did_not_work();
    let did_not_work: fn(&Checked) -> bool =
        |c| !c.success && c.did_not_work() && !c.not_restricted();

    checked("enforced", enforced);
    {
        let _deleted = Deleted::policy(&pods);
        checked("deleted", not_restricted);
    }
    {
        let _not_enforced = NotEnforced::start(&cluster);
        checked("not enforced", not_restricted);
    }
    {
        let _closed = TargetClosed::start(&pods);
        checked("the target is closed to everybody", did_not_work);
    }
    checked("enforced again", enforced);
}
