//! The image archive upload (#1957, FR-012, contracts/client-api.md): `PUT
//! /api/provision/image-archive/<daemon-id>` with an owner's bearer streams the body to the
//! daemon's owner-only `image.tar` and answers `{bytes, sha256}`. A non-owner gets 403 and an audit
//! entry; a body over the cap gets 413; a cut body leaves the earlier archive as it was.

use std::io::{self, Write as _};
use std::sync::Arc;

use micold_core::orchestrator::AuditStore;
use micold_core::protocol::routing::WireDaemonId;
use sha2::{Digest as _, Sha256};
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite};

use super::audit::{authorize_request, ProvisionAction, RequestRefusal};
use super::secrets::SecretFiles;
use crate::orchestrator::authn::Authenticator;
use crate::orchestrator::http_min::{self, Head, Reply};

/// The path prefix of the endpoint; the daemon id follows.
pub const PREFIX: &str = "/api/provision/image-archive/";

/// Whether `path` is the upload endpoint.
pub fn is_upload_path(path: &str) -> bool {
    path.starts_with(PREFIX)
}

/// The upload endpoint.
pub struct UploadService {
    authenticator: Arc<dyn Authenticator>,
    audit: Arc<dyn AuditStore>,
    files: SecretFiles,
    max_bytes: u64,
}

impl std::fmt::Debug for UploadService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UploadService")
            .field("max_bytes", &self.max_bytes)
            .finish_non_exhaustive()
    }
}

impl UploadService {
    /// Uploads of at most `max_bytes`, kept in `files`.
    pub fn new(
        authenticator: Arc<dyn Authenticator>,
        audit: Arc<dyn AuditStore>,
        files: SecretFiles,
        max_bytes: u64,
    ) -> Self {
        Self {
            authenticator,
            audit,
            files,
            max_bytes,
        }
    }

    /// Serve the one request on `stream`.
    pub async fn serve<S>(&self, mut stream: S)
    where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let head = match http_min::read_head(&mut stream).await {
            Ok(Ok(head)) => head,
            _ => {
                let _ = http_min::write_reply(&mut stream, &Reply::error(400, "malformed_request"))
                    .await;
                return;
            }
        };
        let mut slot = Some(stream);
        let answer = self.handle(head, &mut slot).await;
        if let Some(mut stream) = slot {
            let _ = http_min::write_reply(&mut stream, &answer).await;
        }
    }

    /// The reply to `head`; `slot` holds the stream, which the body read borrows for a while and
    /// gives back (it stays empty only when that blocking task panicked).
    async fn handle<S>(&self, head: Head, slot: &mut Option<S>) -> Reply
    where
        S: AsyncRead + Unpin + Send + 'static,
    {
        let Some(id) = head.path().strip_prefix(PREFIX).map(str::to_owned) else {
            return Reply::error(404, "not_found");
        };
        if head.method != "PUT" {
            return Reply::error(400, "malformed_request");
        }
        let token = head
            .header("authorization")
            .and_then(|v| v.strip_prefix("Bearer "))
            .unwrap_or_default()
            .trim();
        let Some(principal) = self.authenticator.authenticate(token).await else {
            return Reply::error(401, "unauthenticated");
        };
        if WireDaemonId::new(&id).is_err() {
            return Reply::error(400, "invalid_daemon_id");
        }
        let actor = principal.user.to_string();
        let now = self.authenticator.now();
        match authorize_request(
            self.audit.as_ref(),
            principal.role,
            &actor,
            ProvisionAction::Add,
            &id,
            now,
        ) {
            Ok(()) => {}
            Err(RequestRefusal::NotPermitted) => {
                return Reply::error(403, "not_permitted");
            }
            Err(RequestRefusal::Audit(_)) => return Reply::error(500, "audit_failed"),
        }
        let Some(length) = head.content_length() else {
            return Reply::error(400, "malformed_request");
        };
        if u64::try_from(length).map_or(true, |n| n > self.max_bytes) {
            return Reply::error(413, "too_large");
        }
        let Some(stream) = slot.take() else {
            return Reply::error(500, "internal");
        };
        let early = head.early().to_vec();
        let files = self.files.clone();
        let handle = tokio::runtime::Handle::current();
        let joined = tokio::task::spawn_blocking(move || {
            let mut stream = stream;
            let mut sum = Sha256::new();
            let stored = files.write_archive(&id, |file| {
                handle.block_on(copy_body(&mut stream, &early, length, file, &mut sum))
            });
            (stream, stored.map(|_| sum))
        })
        .await;
        let Ok((stream, stored)) = joined else {
            return Reply::error(500, "internal");
        };
        *slot = Some(stream);
        let answer = match stored {
            Ok(sum) => Reply::json(
                200,
                serde_json::json!({ "bytes": length, "sha256": format!("{:x}", sum.finalize()) })
                    .to_string(),
            ),
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => {
                Reply::error(400, "malformed_request")
            }
            Err(_) => Reply::error(500, "store_failed"),
        };
        answer
    }
}

/// Copy `length` body bytes, the `early` ones first, to `file` and `sum`.
async fn copy_body<S: AsyncRead + Unpin>(
    stream: &mut S,
    early: &[u8],
    length: usize,
    file: &mut std::fs::File,
    sum: &mut Sha256,
) -> io::Result<()> {
    let mut left = length;
    let first = &early[..early.len().min(left)];
    file.write_all(first)?;
    sum.update(first);
    left -= first.len();
    let mut chunk = vec![0_u8; 64 * 1024];
    while left > 0 {
        let want = chunk.len().min(left);
        let read = stream.read(&mut chunk[..want]).await?;
        if read == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        file.write_all(&chunk[..read])?;
        sum.update(&chunk[..read]);
        left -= read;
    }
    Ok(())
}
