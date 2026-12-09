//! The image archive upload endpoint (#1957, T022, FR-012): an owner's `PUT` is streamed to an
//! owner-only `image.tar` within the size cap and answered `{bytes, sha256}`; anyone else gets 403
//! and an audit entry.

use std::net::SocketAddr;
use std::sync::Arc;

use micold_core::client_api::origin::OriginAllowList;
use micold_core::orchestrator::audit::MemoryAuditStore;
use micold_core::orchestrator::{AuditStore, MemoryRegistryStore, Role, TenantId};
use micold_daemon::orchestrator::authn::{StaticAuthenticator, STATIC_TOKEN};
use micold_daemon::orchestrator::provisioning::secrets::SecretFiles;
use micold_daemon::orchestrator::provisioning::upload::UploadService;
use micold_daemon::orchestrator::ws::{self, ApiOptions};
use micold_daemon::orchestrator::{Detached, SystemClock};
use sha2::{Digest as _, Sha256};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;

const CAP: u64 = 1024;

struct Rig {
    addr: SocketAddr,
    audit: MemoryAuditStore,
    dir: tempfile::TempDir,
}

async fn rig(role: Role) -> Rig {
    let dir = tempfile::tempdir().unwrap();
    let audit = MemoryAuditStore::new(TenantId::default());
    let authenticator = StaticAuthenticator::new(role);
    let upload = UploadService::new(
        Arc::clone(&authenticator) as _,
        Arc::new(audit.clone()),
        SecretFiles::new(dir.path().join("provisioning")),
        CAP,
    );
    let directory = Detached::new(
        Arc::new(SystemClock),
        Arc::new(MemoryRegistryStore::default()),
    )
    .unwrap()
    .directory();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(ws::serve(
        listener,
        OriginAllowList::new(["http://127.0.0.1:8731"]).unwrap(),
        directory,
        ApiOptions {
            authenticator: Some(authenticator),
            provision_upload: Some(Arc::new(upload)),
            ..ApiOptions::default()
        },
    ));
    Rig { addr, audit, dir }
}

impl Rig {
    /// `PUT` `body` (declared `length` long) to `path`; the status and the reply body.
    async fn put(&self, path: &str, token: &str, length: usize, body: &[u8]) -> (u16, String) {
        let mut stream = TcpStream::connect(self.addr).await.unwrap();
        let head = format!(
            "PUT {path} HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {token}\r\nContent-Length: {length}\r\n\r\n"
        );
        stream.write_all(head.as_bytes()).await.unwrap();
        let _ = stream.write_all(body).await;
        // A body that stops short ends with the client's side closed.
        let _ = stream.shutdown().await;
        let mut reply = String::new();
        let _ = stream.read_to_string(&mut reply).await;
        let status = reply.split(' ').nth(1).unwrap().parse().unwrap();
        let body = reply
            .split("\r\n\r\n")
            .nth(1)
            .unwrap_or_default()
            .to_owned();
        (status, body)
    }

    fn archive(&self, id: &str) -> std::path::PathBuf {
        self.dir
            .path()
            .join("provisioning")
            .join(id)
            .join("image.tar")
    }
}

const PATH: &str = "/api/provision/image-archive/d1";

#[tokio::test(flavor = "multi_thread")]
async fn an_owner_upload_is_stored_owner_only_and_answered_with_its_size_and_hash() {
    let rig = rig(Role::Owner).await;
    let body = vec![7_u8; 700];
    let (status, reply) = rig.put(PATH, STATIC_TOKEN, body.len(), &body).await;
    assert_eq!(status, 200, "{reply}");
    let reply: serde_json::Value = serde_json::from_str(&reply).unwrap();
    assert_eq!(reply["bytes"], 700);
    assert_eq!(reply["sha256"], format!("{:x}", Sha256::digest(&body)));
    let path = rig.archive("d1");
    assert_eq!(std::fs::read(&path).unwrap(), body);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_upload_over_the_cap_is_refused_and_stores_nothing() {
    let rig = rig(Role::Owner).await;
    let body = vec![1_u8; CAP as usize + 1];
    let (status, _) = rig.put(PATH, STATIC_TOKEN, body.len(), &body).await;
    assert_eq!(status, 413);
    assert!(!rig.archive("d1").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_non_owner_gets_403_and_an_audit_entry_and_nothing_is_stored() {
    for role in [Role::Operator, Role::Viewer] {
        let rig = rig(role).await;
        let (status, _) = rig.put(PATH, STATIC_TOKEN, 3, b"abc").await;
        assert_eq!(status, 403);
        assert!(!rig.archive("d1").exists());
        let rows = rig.audit.recent(10, None).unwrap();
        assert_eq!(rows.len(), 1, "{role:?}");
        assert_eq!(rows[0].target, "d1");
        assert_eq!(rows[0].detail, "not_permitted");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bad_token_a_bad_id_and_a_cut_body_are_refused() {
    let rig = rig(Role::Owner).await;
    assert_eq!(rig.put(PATH, "wrong", 3, b"abc").await.0, 401);
    assert_eq!(
        rig.put(
            "/api/provision/image-archive/..%2Fx",
            STATIC_TOKEN,
            3,
            b"abc"
        )
        .await
        .0,
        400
    );
    // The body stops short of its declared length: the earlier archive stays.
    assert_eq!(rig.put(PATH, STATIC_TOKEN, 3, b"abc").await.0, 200);
    assert_eq!(rig.put(PATH, STATIC_TOKEN, 10, b"abc").await.0, 400);
    assert_eq!(std::fs::read(rig.archive("d1")).unwrap(), b"abc");
}
