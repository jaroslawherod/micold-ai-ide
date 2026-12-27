//! The TLS rig (#1730 T022): a test CA issuing to #1729's profile (research R3), certificates good
//! and bad, an orchestrator with a real `[link_listener]` and a daemon whose real dialer links over
//! mTLS WebSocket.
#![allow(dead_code)]

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use micold_core::access::ca::{BuiltinCa, CertLifetime, ValidCsr};
use micold_core::access::revocation::RevocationSource;
use micold_core::fleet::announce::LinkAnnouncement;
use micold_core::fleet::dial::LinkStatus;
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::JsonRegistryStore;
use micold_core::platform::daemon_config::{self, DaemonConfig};
use micold_core::platform::protocol::routing::WireDaemonId;
use micold_daemon::fleet::orchestrator_link::{announcement, LinkHandle};
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::state::DaemonState;
use micold_orchestrator::fleet::link_listener::LinkListener;
use micold_orchestrator::platform::config::LinkListenerSettings;
use micold_orchestrator::platform::runtime::Clock;
use micold_orchestrator::platform::shutdown::Shutdown;

use crate::support::{Orchestrator, TestClock, WITHIN};

const DAY: u64 = 24 * 3600;

pub fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

/// A CA and the files it issued, in a directory of their own.
pub struct Pki {
    pub dir: tempfile::TempDir,
    ca: BuiltinCa,
    ca_key: String,
    pub ca_file: PathBuf,
    next: Mutex<u8>,
}

/// A certificate and key on disk.
#[derive(Clone)]
pub struct Pair {
    pub cert: PathBuf,
    pub key: PathBuf,
    /// The serial, lower-case hex.
    pub serial: String,
}

impl Pki {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (ca, ca_key) = BuiltinCa::generate(unix_now()).unwrap();
        let ca_file = dir.path().join("ca.pem");
        std::fs::write(
            &ca_file,
            micold_core::access::ca::CertificateAuthority::ca_certificate(&ca),
        )
        .unwrap();
        Self {
            dir,
            ca,
            ca_key: BuiltinCa::key_pem(&ca_key),
            ca_file,
            next: Mutex::new(1),
        }
    }

    /// The same CA again, for a service that owns one.
    pub fn ca(&self) -> BuiltinCa {
        let pem = std::fs::read_to_string(&self.ca_file).unwrap();
        BuiltinCa::load(&pem, &self.ca_key).unwrap()
    }

    pub fn write(&self, name: &str, cert: &str, key: &str) -> (PathBuf, PathBuf) {
        let (c, k) = (
            self.dir.path().join(format!("{name}.crt")),
            self.dir.path().join(format!("{name}.key")),
        );
        std::fs::write(&c, cert).unwrap();
        std::fs::write(&k, key).unwrap();
        (c, k)
    }

    /// A daemon certificate for `id` (and `tenant`) valid from `now`, as #1729 issues it.
    pub fn daemon_at(&self, name: &str, id: &str, tenant: Option<&str>, now: u64) -> Pair {
        let key = rcgen::KeyPair::generate().unwrap();
        let csr = rcgen::CertificateParams::default()
            .serialize_request(&key)
            .unwrap()
            .pem()
            .unwrap();
        let csr = ValidCsr::parse(csr.as_bytes()).unwrap();
        let serial = {
            let mut next = self.next.lock().unwrap();
            *next += 1;
            *next
        };
        let tenant = tenant.map(|t| TenantId::new(Some(t)));
        let issued = self
            .ca
            .sign_with_serial(
                &csr,
                &WireDaemonId::new(id).unwrap(),
                tenant.as_ref(),
                CertLifetime::unchecked_for_tests(Duration::from_secs(DAY)),
                now,
                &[0x40, serial],
            )
            .unwrap();
        let (cert, key) = self.write(name, &issued.pem, &key.serialize_pem());
        Pair {
            cert,
            key,
            serial: issued.serial.as_str().to_owned(),
        }
    }

    /// A valid daemon certificate for `id`.
    pub fn daemon(&self, name: &str, id: &str) -> Pair {
        self.daemon_at(name, id, None, unix_now())
    }

    /// A daemon certificate for `id` that expired days ago.
    pub fn expired_daemon(&self, name: &str, id: &str) -> Pair {
        self.daemon_at(name, id, None, unix_now() - 10 * DAY)
    }

    /// A server certificate for `host` valid from `now`.
    pub fn server_at(&self, name: &str, host: &str, now: u64) -> Pair {
        let (cert, key) = self
            .ca
            .issue_server(
                host,
                CertLifetime::unchecked_for_tests(Duration::from_secs(DAY)),
                now,
            )
            .unwrap();
        let (cert, key) = self.write(name, &cert, &key);
        Pair {
            cert,
            key,
            serial: String::new(),
        }
    }

    pub fn server(&self, name: &str) -> Pair {
        self.server_at(name, "localhost", unix_now())
    }
}

/// Copy `from`'s certificate and key over `to`'s files (a renewal on disk).
pub fn replace(to: &Pair, from: &Pair) {
    std::fs::copy(&from.cert, &to.cert).unwrap();
    std::fs::copy(&from.key, &to.key).unwrap();
}

/// Whether the caller is on a runtime's own thread: starting a runtime there panics (a blocking
/// pool thread may), which is the check the SQL store's `block_on` makes.
fn in_async_context() -> bool {
    std::panic::catch_unwind(|| {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("a runtime")
            .block_on(async {});
    })
    .is_err()
}

/// Revokes the serials it holds. Like the SQL store behind the real source, it refuses a caller
/// inside the async runtime and then answers "revoked" (fail closed): a link check run on the
/// runtime's own thread fails every link of this suite (found by the #1729 M3 stack e2e).
#[derive(Default)]
pub struct Revoked(pub Mutex<Vec<String>>);

impl RevocationSource for Revoked {
    fn is_revoked(&self, _daemon: &WireDaemonId, serial: &str) -> bool {
        if in_async_context() {
            return true;
        }
        self.0.lock().unwrap().iter().any(|s| s == serial)
    }
}

/// An orchestrator with a link listener on `addr`, its server certificate `server` and client CA
/// `client_ca`.
pub async fn tls_orchestrator(
    addr: SocketAddr,
    server: &Pair,
    client_ca: &Path,
    revoked: Arc<Revoked>,
) -> (Orchestrator, SocketAddr) {
    tls_orchestrator_draining(addr, server, client_ca, revoked, Shutdown::default()).await
}

/// [`tls_orchestrator`] that drains with `shutdown` (#1742).
pub async fn tls_orchestrator_draining(
    addr: SocketAddr,
    server: &Pair,
    client_ca: &Path,
    revoked: Arc<Revoked>,
    shutdown: Shutdown,
) -> (Orchestrator, SocketAddr) {
    let dir = Arc::new(tempfile::tempdir().unwrap());
    let settings = LinkListenerSettings {
        listen: addr,
        cert_file: server.cert.clone(),
        key_file: server.key.clone(),
        client_ca_file: client_ca.to_path_buf(),
    };
    let mut listener = LinkListener::bind(&settings)
        .await
        .unwrap()
        .with_revocations(revoked);
    listener.shutdown = shutdown;
    let bound = listener.local_addr().unwrap();
    let socket = dir.path().join("orchestrator.sock");
    let clock = TestClock::new(1_700_000_000);
    let store = Arc::new(JsonRegistryStore::in_data_dir(dir.path()));
    let task = tokio::spawn(
        micold_orchestrator::platform::runtime::run_with_link_listener(
            socket.clone(),
            Arc::clone(&clock) as Arc<dyn Clock>,
            store,
            listener,
        ),
    );
    (Orchestrator::spawned(dir, socket, clock, task).await, bound)
}

/// A free loopback port, by binding and dropping a listener.
pub fn free_port() -> SocketAddr {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
}

/// The configuration of host daemon `id` dialling `https://localhost:<port>`.
pub fn daemon_config(id: &str, port: u16, ca: &Path, pair: &Pair) -> Arc<DaemonConfig> {
    daemon_config_at(id, "localhost", port, ca, pair)
}

/// [`daemon_config`] dialling `https://<host>:<port>`.
pub fn daemon_config_at(
    id: &str,
    host: &str,
    port: u16,
    ca: &Path,
    pair: &Pair,
) -> Arc<DaemonConfig> {
    let text = format!(
        "schema = 1\n[daemon]\nname = \"Daemon {id}\"\nid = \"{id}\"\nkind = \"kubernetes\"\n\
         [orchestrator]\nurl = \"https://{host}:{port}\"\nca_file = \"{}\"\n\
         cert_file = \"{}\"\nkey_file = \"{}\"\n",
        ca.display(),
        pair.cert.display(),
        pair.key.display()
    );
    Arc::new(
        daemon_config::parse(&text, "daemon.toml")
            .unwrap_or_else(|errors| panic!("a valid test config: {errors:#?}")),
    )
}

/// A daemon dialling over TLS: its state and link.
pub struct TlsDaemon {
    pub state: Arc<DaemonState>,
    pub link: LinkHandle,
}

impl TlsDaemon {
    pub fn start(config: &Arc<DaemonConfig>) -> Self {
        Self::announcing(config, announcement(config))
    }

    pub fn announcing(config: &Arc<DaemonConfig>, announced: LinkAnnouncement) -> Self {
        let state = Arc::new(DaemonState::new(Catalog::ephemeral()));
        let link = micold_daemon::fleet::orchestrator_link::spawn_with(
            config,
            announced,
            Some(Arc::clone(&state)),
        )
        .expect("[orchestrator] with a certificate dials");
        Self { state, link }
    }

    /// Wait (up to `wait`) for a status `ready` accepts, and return it.
    pub async fn status_when(
        &self,
        wait: Duration,
        ready: impl Fn(&LinkStatus) -> bool,
    ) -> LinkStatus {
        let started = std::time::Instant::now();
        loop {
            let status = self.link.status();
            if ready(&status) {
                return status;
            }
            assert!(started.elapsed() < wait, "status never matched: {status:?}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    pub async fn linked(&self) {
        self.status_when(WITHIN, |s| *s == LinkStatus::Linked).await;
    }
}

/// The time a refused or TLS-failed daemon waits before its next dial, with jitter, and margin.
pub const REDIAL: Duration = Duration::from_secs(25);
