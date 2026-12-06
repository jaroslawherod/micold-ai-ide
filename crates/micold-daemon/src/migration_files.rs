//! The daemon's side of migration step 1 (#2126 M6, FR-012, FR-024, contracts/migration.md): the
//! upload of its projects and per-daemon token, the marker that keeps a retry's id, and the
//! deletion of the token file once the orchestrator confirmed.
//!
//! The marker and the "step 1 confirmed" record live beside the token file they guard (the
//! daemon's GitHub tokens directory), not in `<data_dir>` itself (drift-M6.md). `projects.json`
//! and the per-project settings are never touched here: step 2 and M9 delete them.

use std::path::Path;

use micold_core::github_tokens;
use micold_core::migration::{
    MigrationAck, MigrationUpload, UploadedProject, FORMAT_1, MAX_UPLOAD_BYTES,
};
use micold_core::protocol::messages::{OperationResult, ProjectSnapshot};
use micold_core::scoped_credential::SecretToken;

/// The marker that holds the id of an upload not yet confirmed.
pub const MARKER: &str = "migration.pending";

/// The record that step 1 was confirmed: the daemon uploads nothing again.
pub const CONFIRMED: &str = "migration-1.confirmed";

/// A refusal: its reason and message, as `send_refusable_answer` takes them.
pub type Refusal = (&'static str, String);

fn io_failed(what: &str, error: &std::io::Error) -> Refusal {
    tracing::warn!(kind = ?error.kind(), "migration: {what} failed");
    ("io_failed", format!("the migration could not {what}"))
}

/// The id in `dir`'s marker, when there is one.
pub fn pending(dir: &Path) -> Option<String> {
    std::fs::read_to_string(dir.join(MARKER))
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

/// Whether step 1 is recorded confirmed in `dir`.
pub fn confirmed(dir: &Path) -> bool {
    dir.join(CONFIRMED).exists()
}

/// The answer to `MigrationStart`: the upload of `projects` and the token stored in `dir`, under
/// the marker's id (written first, so a retry sends the same id); `MigrationDone` once confirmed.
/// An upload over [`MAX_UPLOAD_BYTES`] is refused `too_large` and nothing is deleted.
pub fn start(dir: &Path, projects: &[ProjectSnapshot]) -> Result<OperationResult, Refusal> {
    if confirmed(dir) {
        return Ok(OperationResult::MigrationDone);
    }
    let migration_id = match pending(dir) {
        Some(id) => id,
        None => {
            let id = uuid::Uuid::new_v4().to_string();
            micold_core::owner_only::write(dir, MARKER, id.as_bytes())
                .map_err(|e| io_failed("write its marker", &e))?;
            id
        }
    };
    let token = github_tokens::token_saved(dir)
        .then(|| std::fs::read_to_string(github_tokens::token_path(dir)).ok())
        .flatten()
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty())
        .map(SecretToken::new);
    let upload = MigrationUpload {
        format: FORMAT_1,
        migration_id,
        projects: projects.iter().filter_map(uploaded).collect(),
        token,
    };
    let size = serde_json::to_vec(&upload).map_or(usize::MAX, |bytes| bytes.len());
    if size > MAX_UPLOAD_BYTES {
        return Err((
            "too_large",
            format!("the migration upload is {size} bytes, over {MAX_UPLOAD_BYTES}"),
        ));
    }
    Ok(OperationResult::MigrationUpload { upload })
}

/// One project as the upload carries it; a project still being cloned is left out.
fn uploaded(project: &ProjectSnapshot) -> Option<UploadedProject> {
    if project.clone.is_some() {
        return None;
    }
    Some(UploadedProject {
        path: project.path.to_string_lossy().into_owned(),
        name: project.display_name.clone(),
        remote_url: project
            .github_repo
            .as_ref()
            .map(|repo| format!("https://github.com/{}/{}", repo.owner(), repo.name())),
        identity: project.identity.as_str().to_owned(),
        default_branch: None,
    })
}

/// The answer to `MigrationAck`: step 1 has nothing to adopt (the daemon keeps `projects.json`
/// and every session runs on), so it answers `MigrationComplete` for the marker's id.
pub fn adopt(dir: &Path, ack: &MigrationAck) -> Result<OperationResult, Refusal> {
    match pending(dir) {
        Some(id) if id == ack.migration_id => {
            Ok(OperationResult::MigrationComplete { migration_id: id })
        }
        _ => Err(unknown(&ack.migration_id)),
    }
}

/// The answer to `MigrationConfirmed`: the token file goes, then the record is written and the
/// marker removed. Confirmed again (a retry after a cut) answers `Ack` and changes nothing.
pub fn confirm(dir: &Path, migration_id: &str) -> Result<OperationResult, Refusal> {
    match pending(dir) {
        Some(id) if id == migration_id => {}
        None if confirmed(dir) => return Ok(OperationResult::Ack),
        _ => return Err(unknown(migration_id)),
    }
    github_tokens::save_token(dir, None).map_err(|e| io_failed("delete the token file", &e))?;
    micold_core::owner_only::write(dir, CONFIRMED, migration_id.as_bytes())
        .map_err(|e| io_failed("record the confirmation", &e))?;
    match std::fs::remove_file(dir.join(MARKER)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(io_failed("delete its marker", &e))
        }
        _ => Ok(OperationResult::Ack),
    }
}

fn unknown(migration_id: &str) -> Refusal {
    (
        "unknown_migration",
        format!("no migration {migration_id} is pending on this daemon"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ack(id: &str) -> MigrationAck {
        MigrationAck {
            migration_id: id.to_owned(),
            project_ids: Vec::new(),
            token_name: None,
            renamed: false,
        }
    }

    fn upload_of(answer: OperationResult) -> MigrationUpload {
        match answer {
            OperationResult::MigrationUpload { upload } => upload,
            other => panic!("not an upload: {other:?}"),
        }
    }

    #[test]
    fn a_retry_sends_the_same_id_and_the_token_goes_only_on_confirmation() {
        let dir = tempfile::tempdir().unwrap();
        github_tokens::save_token(dir.path(), Some("ghp_OLD")).unwrap();
        let first = upload_of(start(dir.path(), &[]).unwrap());
        assert_eq!(
            first.token.as_ref().map(SecretToken::expose),
            Some("ghp_OLD")
        );
        let again = upload_of(start(dir.path(), &[]).unwrap());
        assert_eq!(again.migration_id, first.migration_id);
        assert!(adopt(dir.path(), &ack("other")).is_err());
        assert!(matches!(
            adopt(dir.path(), &ack(&first.migration_id)),
            Ok(OperationResult::MigrationComplete { .. })
        ));
        assert!(
            github_tokens::token_saved(dir.path()),
            "kept until confirmed"
        );
        assert!(confirm(dir.path(), "other").is_err());
        assert!(github_tokens::token_saved(dir.path()));
        assert_eq!(
            confirm(dir.path(), &first.migration_id),
            Ok(OperationResult::Ack)
        );
        assert!(!github_tokens::token_saved(dir.path()));
        assert_eq!(pending(dir.path()), None);
        assert_eq!(
            confirm(dir.path(), &first.migration_id),
            Ok(OperationResult::Ack)
        );
        assert_eq!(start(dir.path(), &[]), Ok(OperationResult::MigrationDone));
    }

    #[test]
    fn no_token_uploads_projects_only() {
        let dir = tempfile::tempdir().unwrap();
        let upload = upload_of(start(dir.path(), &[]).unwrap());
        assert!(upload.token.is_none());
        assert_eq!(upload.format, FORMAT_1);
    }
}
