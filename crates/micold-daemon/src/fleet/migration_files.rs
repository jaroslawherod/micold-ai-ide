//! The daemon's side of migration step 1 (#2126 M6, FR-012, FR-024, contracts/migration.md): the
//! upload of its projects and per-daemon token, the marker that keeps a retry's id, and the
//! deletion of the token file once the orchestrator confirmed; and of step 2 (#2126 M8,
//! `migration/2`): the upload of each project's Jira settings in format 2, under a marker and a
//! record of its own, deleting nothing.
//!
//! The markers and the "step confirmed" records live beside the token file they guard (the
//! daemon's GitHub tokens directory), not in `<data_dir>` itself (drift-M6.md). `projects.json`
//! and the per-project settings are never touched here: M9 deletes them.

use std::path::Path;

use micold_core::access::scoped_credential::SecretToken;
use micold_core::fleet::migration::{
    MigrationAck, MigrationUpload, UploadedProject, FORMAT_1, FORMAT_2, MAX_UPLOAD_BYTES,
};
use micold_core::platform::protocol::messages::{DaemonSettings, OperationResult, ProjectSnapshot};
use micold_core::trackers::github_tokens;
use micold_core::workspaces::project_registry::ProjectJira;

/// The marker that holds the id of an upload not yet confirmed.
pub const MARKER: &str = "migration.pending";

/// The record that step 1 was confirmed: the daemon uploads nothing again.
pub const CONFIRMED: &str = "migration-1.confirmed";

/// The marker that holds the id of a step 2 upload not yet confirmed (#2126 M8).
pub const MARKER_2: &str = "migration-2.pending";

/// The record that step 2 was confirmed: the daemon uploads its settings no more.
pub const CONFIRMED_2: &str = "migration-2.confirmed";

/// One step's marker and record.
#[derive(Clone, Copy)]
struct Step {
    marker: &'static str,
    confirmed: &'static str,
}

const STEP_1: Step = Step {
    marker: MARKER,
    confirmed: CONFIRMED,
};

const STEP_2: Step = Step {
    marker: MARKER_2,
    confirmed: CONFIRMED_2,
};

impl Step {
    /// The id in this step's marker in `dir`, when there is one.
    fn pending(self, dir: &Path) -> Option<String> {
        read_id(&dir.join(self.marker))
    }

    /// The marker's id, written first when there is none, so a retry sends the same id.
    fn id(self, dir: &Path) -> Result<String, Refusal> {
        if let Some(id) = self.pending(dir) {
            return Ok(id);
        }
        let id = uuid::Uuid::new_v4().to_string();
        micold_core::platform::owner_only::write(dir, self.marker, id.as_bytes())
            .map_err(|e| io_failed("write its marker", &e))?;
        Ok(id)
    }

    /// Record the step confirmed under `migration_id`, then remove its marker.
    fn record(self, dir: &Path, migration_id: &str) -> Result<OperationResult, Refusal> {
        micold_core::platform::owner_only::write(dir, self.confirmed, migration_id.as_bytes())
            .map_err(|e| io_failed("record the confirmation", &e))?;
        match std::fs::remove_file(dir.join(self.marker)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(io_failed("delete its marker", &e))
            }
            _ => Ok(OperationResult::Ack),
        }
    }
}

fn read_id(path: &Path) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

/// A refusal: its reason and message, as `send_refusable_answer` takes them.
pub type Refusal = (&'static str, String);

fn io_failed(what: &str, error: &std::io::Error) -> Refusal {
    tracing::warn!(kind = ?error.kind(), "migration: {what} failed");
    ("io_failed", format!("the migration could not {what}"))
}

/// The id in `dir`'s step 1 marker, when there is one.
pub fn pending(dir: &Path) -> Option<String> {
    STEP_1.pending(dir)
}

/// The id in `dir`'s step 2 marker, when there is one (#2126 M8).
pub fn pending_2(dir: &Path) -> Option<String> {
    STEP_2.pending(dir)
}

/// Whether step 1 is recorded confirmed in `dir`.
pub fn confirmed(dir: &Path) -> bool {
    dir.join(CONFIRMED).exists()
}

/// Whether step 2 is recorded confirmed in `dir` (#2126 M9: the daemon may run stateless).
pub fn step_2_confirmed(dir: &Path) -> bool {
    dir.join(CONFIRMED_2).exists()
}

/// The answer to `MigrationStart`: the upload of `projects` and the token stored in `dir`, under
/// the marker's id (written first, so a retry sends the same id); `MigrationDone` once confirmed.
/// An upload over [`MAX_UPLOAD_BYTES`] is refused `too_large` and nothing is deleted.
pub fn start(dir: &Path, projects: &[ProjectSnapshot]) -> Result<OperationResult, Refusal> {
    if confirmed(dir) {
        return Ok(OperationResult::MigrationDone);
    }
    let migration_id = STEP_1.id(dir)?;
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
    bounded(upload)
}

/// The answer to `MigrationStart { format }`: step 1 for an absent format or format 1, step 2 for
/// format 2, and a refusal for any other, so a later orchestrator's step never runs as step 1
/// (review A F5).
pub fn start_step(
    dir: &Path,
    format: Option<u32>,
    projects: &[ProjectSnapshot],
    settings: &DaemonSettings,
) -> Result<OperationResult, Refusal> {
    match format {
        None | Some(FORMAT_1) => start(dir, projects),
        Some(FORMAT_2) => start_settings(dir, projects, settings),
        Some(other) => Err((
            "unsupported",
            format!("migration format {other} is not known to this daemon"),
        )),
    }
}

/// The answer to `MigrationStart` with format 2 (#2126 M8): the upload of `projects` with the Jira
/// settings `settings` keeps for each, and no token, under the step 2 marker's id;
/// `MigrationDone` once step 2 is confirmed. Bounded as step 1 is; nothing is deleted.
pub fn start_settings(
    dir: &Path,
    projects: &[ProjectSnapshot],
    settings: &DaemonSettings,
) -> Result<OperationResult, Refusal> {
    if dir.join(CONFIRMED_2).exists() {
        return Ok(OperationResult::MigrationDone);
    }
    let migration_id = STEP_2.id(dir)?;
    let projects = projects
        .iter()
        .filter_map(|project| {
            let key = micold_core::trackers::jira::connection_key(&project.path);
            let mut uploaded = uploaded(project)?;
            uploaded.jira = ProjectJira::from_daemon(
                settings.jira_connections.get(&key),
                settings.jira_base_urls.get(&key),
            );
            Some(uploaded)
        })
        .collect();
    bounded(MigrationUpload {
        format: FORMAT_2,
        migration_id,
        projects,
        token: None,
    })
}

/// `upload` as the answer, or `too_large` over [`MAX_UPLOAD_BYTES`].
fn bounded(upload: MigrationUpload) -> Result<OperationResult, Refusal> {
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
        jira: None,
    })
}

/// The answer to `MigrationAck`: neither step has anything to adopt (the daemon keeps
/// `projects.json`, its settings and every session runs on), so it answers `MigrationComplete`
/// for the id of either step's marker.
pub fn adopt(dir: &Path, ack: &MigrationAck) -> Result<OperationResult, Refusal> {
    let id = &ack.migration_id;
    if [STEP_1, STEP_2]
        .iter()
        .any(|step| step.pending(dir).as_ref() == Some(id))
    {
        return Ok(OperationResult::MigrationComplete {
            migration_id: id.clone(),
        });
    }
    Err(unknown(id))
}

/// The answer to `MigrationConfirmed`. Step 1: the token file goes, then the record is written
/// and the marker removed. Step 2: the record is written and the marker removed; nothing else goes
/// (M9 deletes `projects.json` and the settings). Confirmed again (a retry after a cut) answers
/// `Ack` and changes nothing.
pub fn confirm(dir: &Path, migration_id: &str) -> Result<OperationResult, Refusal> {
    if STEP_2.pending(dir).as_deref() == Some(migration_id) {
        return STEP_2.record(dir, migration_id);
    }
    match pending(dir) {
        Some(id) if id == migration_id => {}
        None if confirmed(dir) => return Ok(OperationResult::Ack),
        _ if read_id(&dir.join(CONFIRMED_2)).as_deref() == Some(migration_id) => {
            return Ok(OperationResult::Ack)
        }
        _ => return Err(unknown(migration_id)),
    }
    github_tokens::save_token(dir, None).map_err(|e| io_failed("delete the token file", &e))?;
    STEP_1.record(dir, migration_id)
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

    fn connected(project: &str, key: &str) -> DaemonSettings {
        let mut settings = micold_core::platform::settings::Settings::default();
        settings.jira_connections.insert(
            project.to_owned(),
            micold_core::trackers::jira::JiraConnection::parse(
                "https://acme.atlassian.net",
                key,
                "dev@acme.test",
            )
            .unwrap(),
        );
        crate::platform::catalog::wire_settings(&settings)
    }

    fn snapshot(path: &str) -> ProjectSnapshot {
        ProjectSnapshot {
            daemon: micold_core::platform::protocol::routing::WireDaemonId::local(),
            identity: micold_core::workspaces::project_identity::ProjectIdentity::new(
                "remote:github.com/acme/app".to_owned(),
            )
            .unwrap(),
            path: path.into(),
            display_name: "app".into(),
            is_git_repo: true,
            available: true,
            worktrees: vec![],
            sessions: vec![],
            github_repo: None,
            clone: None,
            area: None,
            pane_layout: None,
        }
    }

    /// #2126 M8: step 2 uploads each project's Jira settings and no token under its own id, keeps
    /// every file on confirmation, and is done afterwards; step 1 is left as it was.
    #[test]
    fn step_two_uploads_jira_settings_and_deletes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        github_tokens::save_token(dir.path(), Some("ghp_OLD")).unwrap();
        let settings = connected("/w/app", "APP");
        let projects = [snapshot("/w/app")];
        let first = upload_of(start_settings(dir.path(), &projects, &settings).unwrap());
        assert_eq!(first.format, FORMAT_2);
        assert!(first.token.is_none());
        let jira = first.projects[0].jira.as_ref().expect("the project's Jira");
        assert_eq!(jira.connection.as_ref().unwrap().project_key, "APP");
        let again = upload_of(start_settings(dir.path(), &projects, &settings).unwrap());
        assert_eq!(again.migration_id, first.migration_id);
        assert_eq!(pending(dir.path()), None, "step 1's marker is untouched");
        assert!(matches!(
            adopt(dir.path(), &ack(&first.migration_id)),
            Ok(OperationResult::MigrationComplete { .. })
        ));
        assert_eq!(
            confirm(dir.path(), &first.migration_id),
            Ok(OperationResult::Ack)
        );
        assert!(
            github_tokens::token_saved(dir.path()),
            "step 2 deletes nothing"
        );
        assert!(!confirmed(dir.path()), "step 1 is not recorded by step 2");
        assert_eq!(pending_2(dir.path()), None);
        assert_eq!(
            confirm(dir.path(), &first.migration_id),
            Ok(OperationResult::Ack)
        );
        assert_eq!(
            start_settings(dir.path(), &projects, &settings),
            Ok(OperationResult::MigrationDone)
        );
    }

    /// Review A F5: an unknown format is refused and writes no marker; an absent format and
    /// format 1 are step 1, format 2 is step 2.
    #[test]
    fn an_unknown_format_is_refused_and_starts_no_step() {
        let dir = tempfile::tempdir().unwrap();
        let settings = connected("/w/app", "APP");
        let refused = start_step(dir.path(), Some(3), &[], &settings);
        assert!(matches!(&refused, Err(("unsupported", _))), "{refused:?}");
        assert_eq!((pending(dir.path()), pending_2(dir.path())), (None, None));
        for (format, expected) in [
            (None, FORMAT_1),
            (Some(FORMAT_1), FORMAT_1),
            (Some(FORMAT_2), FORMAT_2),
        ] {
            let upload = upload_of(start_step(dir.path(), format, &[], &settings).unwrap());
            assert_eq!(upload.format, expected);
        }
    }
}
