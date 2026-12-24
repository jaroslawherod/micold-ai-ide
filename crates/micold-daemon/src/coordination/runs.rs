//! Run groups held by the service (feature 483, contracts/run-group-wire.md W1, W2, W5).
//!
//! One list of [`RunGroup`]s per project, read from its runs file the first time anything asks for
//! it. A new group is written through the catalog before memory changes (W5), so a failed write
//! creates nothing. Each run then progresses in a task of its own ([`spawn_runs`]): no run waits
//! on, or rolls back, another (research R3, R4, FR-005). The prompt is never logged.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use micold_core::coordination::runs::naming::derive_group;
use micold_core::coordination::runs::store::RunsFile;
use micold_core::coordination::runs::{
    GroupId, NewGroup, Run, RunGroup, RunStatus, RunStep, MAX_RUNS, MIN_RUNS,
};
use micold_core::platform::protocol::messages::{DaemonMsg, ErrorKind};
use micold_core::sessions::session::{AiCli, SessionId};
use micold_core::workspaces::git::{Git, GitCli};
use micold_core::workspaces::naming::WorktreeNaming;
use micold_core::workspaces::worktree::{
    explain_directory_taken, explain_reserved_name, remove_worktree, remove_worktree_dir,
    CreateError, CreateMode,
};

use crate::platform::catalog::Catalog;
use crate::platform::state::DaemonState;
use crate::review::comments::Refusal;
use crate::workspaces::ops;

/// Every project's run groups the service has read so far.
#[derive(Debug, Default)]
pub struct Runs {
    projects: HashMap<PathBuf, Vec<RunGroup>>,
}

impl Runs {
    /// `project`'s groups, read from its runs file on first use.
    ///
    /// The first read also settles what a restart found half done (FR-019, research R10), and
    /// writes that before anything is pushed.
    fn project(&mut self, catalog: &mut Catalog, project: &Path) -> &mut Vec<RunGroup> {
        if !self.projects.contains_key(project) {
            let mut groups = catalog.load_runs(project).groups;
            if settle_interrupted(catalog, project, &mut groups) {
                let file = RunsFile {
                    groups: groups.clone(),
                };
                if let Err(err) = catalog.save_runs(project, &file) {
                    tracing::warn!(project = %project.display(), %err, "interrupted runs not written");
                }
            }
            self.projects.insert(project.to_path_buf(), groups);
        }
        self.projects.entry(project.to_path_buf()).or_default()
    }

    /// The `RunGroupsChanged` that carries `project`'s whole list now.
    pub fn changed(&mut self, catalog: &mut Catalog, project: &Path) -> DaemonMsg {
        DaemonMsg::RunGroupsChanged {
            project: project.to_path_buf(),
            groups: self.project(catalog, project).clone(),
        }
    }

    /// A copy of group `group` of `project`.
    pub fn group(
        &mut self,
        catalog: &mut Catalog,
        project: &Path,
        group: GroupId,
    ) -> Option<RunGroup> {
        self.project(catalog, project)
            .iter()
            .find(|g| g.id == group)
            .cloned()
    }

    /// Record that run `number` of `group` won: the winner and the run's `Picked` status, written
    /// after the base branch moved (W3). Memory follows the ref even when the file cannot be
    /// written; the next successful write catches the file up. The list to push, or `None` when
    /// the group or run is gone or the group already has a winner.
    pub fn pick(
        &mut self,
        catalog: &mut Catalog,
        project: &Path,
        group: GroupId,
        number: u8,
    ) -> Option<DaemonMsg> {
        let groups = self.project(catalog, project);
        let held = groups.iter_mut().find(|g| g.id == group)?;
        if held.winner.is_some() {
            return None;
        }
        let run = held.runs.iter_mut().find(|run| run.number == number)?;
        if !run.status.can_become(&RunStatus::Picked) {
            return None;
        }
        run.status = RunStatus::Picked;
        held.winner = Some(number);
        let file = RunsFile {
            groups: groups.clone(),
        };
        if let Err(err) = catalog.save_runs(project, &file) {
            tracing::warn!(project = %project.display(), %group, run = number, %err, "winner not written");
        }
        Some(self.changed(catalog, project))
    }

    /// Add `group` to `project`: written first, then held (W5). On a refusal nothing changed.
    pub fn add(
        &mut self,
        catalog: &mut Catalog,
        project: &Path,
        group: RunGroup,
    ) -> Result<(), Refusal> {
        let groups = self.project(catalog, project);
        let mut next = groups.clone();
        next.push(group);
        let file = RunsFile { groups: next };
        catalog.save_runs(project, &file).map_err(|err| {
            tracing::warn!(project = %project.display(), %err, "run group not written");
            Refusal::new(
                ErrorKind::IoFailed,
                format!("the run group could not be saved: {err}"),
            )
        })?;
        *groups = file.groups;
        Ok(())
    }

    /// Move run `number` of `group` to `status`, recording `session` when given, if
    /// [`RunStatus::can_become`] allows it. `None` when the run is gone or the move is not allowed.
    ///
    /// The run's worktree or session already changed when this is called, so memory follows it
    /// even when the file cannot be written; the next successful write catches the file up.
    pub fn set_run(
        &mut self,
        catalog: &mut Catalog,
        project: &Path,
        group: GroupId,
        number: u8,
        status: RunStatus,
        session: Option<SessionId>,
    ) -> Option<DaemonMsg> {
        let groups = self.project(catalog, project);
        let run = groups
            .iter_mut()
            .find(|g| g.id == group)?
            .runs
            .iter_mut()
            .find(|run| run.number == number)?;
        if !run.status.can_become(&status) {
            tracing::warn!(%group, run = number, "run status change not allowed; ignored");
            return None;
        }
        run.status = status;
        if session.is_some() {
            run.session = session;
        }
        let file = RunsFile {
            groups: groups.clone(),
        };
        if let Err(err) = catalog.save_runs(project, &file) {
            tracing::warn!(project = %project.display(), %group, run = number, %err, "run status not written");
        }
        Some(self.changed(catalog, project))
    }

    /// Remove group `group` of `project` and nothing else (W4, FR-020): written first, then held.
    /// Its worktrees, branches and sessions are not touched.
    pub fn dismiss(
        &mut self,
        catalog: &mut Catalog,
        project: &Path,
        group: GroupId,
    ) -> Result<(), Refusal> {
        let groups = self.project(catalog, project);
        if !groups.iter().any(|g| g.id == group) {
            return Err(Refusal::new(ErrorKind::NotFound, "no such run group"));
        }
        let mut next = groups.clone();
        next.retain(|g| g.id != group);
        let file = RunsFile { groups: next };
        catalog.save_runs(project, &file).map_err(|err| {
            tracing::warn!(project = %project.display(), %group, %err, "run group not dismissed");
            Refusal::new(
                ErrorKind::IoFailed,
                format!("the run group could not be dismissed: {err}"),
            )
        })?;
        *groups = file.groups;
        tracing::info!(project = %project.display(), %group, "run group dismissed");
        Ok(())
    }

    /// Worktree `dir_name` of `project` was deleted: its run leaves its group, the others keep
    /// their numbers, an emptied group is dropped and a winner stays set (W5, FR-008). The list to
    /// push, or `None` when no run had that worktree.
    pub fn forget_worktree(
        &mut self,
        catalog: &mut Catalog,
        project: &Path,
        dir_name: &str,
    ) -> Option<DaemonMsg> {
        let groups = self.project(catalog, project);
        // A run that failed at its worktree never owned that folder: an unrelated worktree of the
        // same name must not take the run out of its group.
        let owns = |run: &Run| {
            run.names.dir_name == dir_name
                && !matches!(
                    run.status,
                    RunStatus::Failed {
                        step: RunStep::Worktree,
                        ..
                    }
                )
        };
        let at = groups.iter().position(|g| g.runs.iter().any(owns))?;
        groups[at].runs.retain(|run| !owns(run));
        if groups[at].runs.is_empty() {
            groups.remove(at);
        }
        let file = RunsFile {
            groups: groups.clone(),
        };
        if let Err(err) = catalog.save_runs(project, &file) {
            tracing::warn!(project = %project.display(), worktree = dir_name, %err, "deleted worktree's run not removed from its group on disk");
        }
        Some(self.changed(catalog, project))
    }

    /// Forget `project`'s groups; the catalog removes its runs file (W5).
    pub fn forget_project(&mut self, project: &Path) {
        self.projects.remove(project);
    }
}

/// Mark the runs a restart found half done as interrupted, and clean up after a `Creating` one.
/// `true` when anything changed.
fn settle_interrupted(catalog: &mut Catalog, project: &Path, groups: &mut [RunGroup]) -> bool {
    let mut changed = false;
    for group in groups {
        for (number, step) in group.interrupted_on_load() {
            changed = true;
            if step != RunStep::Worktree {
                // A `Starting` run's worktree finished creating: kept.
                continue;
            }
            let Some(run) = group.runs.iter_mut().find(|run| run.number == number) else {
                continue;
            };
            if let Some(note) = clean_half_created(catalog, project, &run.names) {
                run.status = RunStatus::Failed {
                    step: RunStep::Worktree,
                    reason: format!("interrupted: {note}"),
                };
            }
        }
    }
    changed
}

/// Remove the folder and branch an interrupted create may have left (research R10): only a
/// worktree that hosts no session. A `Creating` run's folder at its derived name is the app's,
/// because create refuses a taken directory. `None` when nothing is left behind; otherwise what
/// was left, for the run's reason.
fn clean_half_created(
    catalog: &mut Catalog,
    project: &Path,
    names: &micold_core::workspaces::naming::DerivedNames,
) -> Option<String> {
    let dir = &names.dir_name;
    let folder = project.join(".claude/worktrees").join(dir);
    if !folder.exists() {
        return None;
    }
    // Any record counts, a closed session too: a worktree somebody worked in is not leftover.
    let hosts_session = catalog
        .workspace()
        .sessions
        .get(project)
        .is_some_and(|list| list.iter().any(|s| s.location.is_worktree(dir)));
    if hosts_session {
        return Some(format!(
            "the folder {dir} was left because a session runs in it"
        ));
    }
    // #2763: nothing a session started here outlives the folder.
    crate::sessions::worktree_procs::end_in(std::slice::from_ref(&folder));
    let git = GitCli::new();
    let mut left = Vec::new();
    match remove_worktree(&git, project, &folder, Some(&names.branch)) {
        Ok(outcome) if outcome.branch_delete_failed => {
            left.push(format!("the branch {} could not be removed", names.branch));
        }
        Ok(_) => {}
        Err(err) => {
            // Not a registered worktree (killed before git finished): remove what is there.
            tracing::info!(project = %project.display(), worktree = %dir, %err, "interrupted run: removing the folder by hand");
            let _ = git.worktree_prune(project);
            if git.branch_delete(project, &names.branch).is_err()
                && git.branch_tip(project, &names.branch).is_some()
            {
                left.push(format!("the branch {} could not be removed", names.branch));
            }
        }
    }
    if !remove_worktree_dir(&folder).is_empty() {
        left.push(format!("part of the folder {dir} could not be removed"));
    }
    (!left.is_empty()).then(|| left.join("; "))
}

/// What a `RunGroupCreate` asks for (W1).
#[derive(Debug, Clone)]
pub struct CreateRequest {
    /// The project.
    pub project: PathBuf,
    /// What the runs' names derive from.
    pub naming: WorktreeNaming,
    /// The prompt every run gets.
    pub prompt: String,
    /// The branch every run starts from.
    pub base_branch: String,
    /// One provider per run, in run order.
    pub providers: Vec<AiCli>,
}

/// Check `request` in the order of W1, record the new group with every run `Creating`, and return
/// it. Nothing is created, written or pushed on a refusal. The caller answers, pushes the list and
/// then [`spawn_runs`].
pub async fn create(state: &Arc<DaemonState>, request: CreateRequest) -> Result<RunGroup, Refusal> {
    let CreateRequest {
        project,
        naming,
        prompt,
        base_branch,
        providers,
    } = request;
    let repo = match state.project_repo(&project) {
        // The catalog's flag is from when the project was last looked at: look again.
        Some((repo, true)) if repo.join(".git").exists() => repo,
        _ => {
            return Err(Refusal::new(
                ErrorKind::InvalidInput,
                format!("{} is not a known git repository", project.display()),
            ))
        }
    };
    let count = providers.len();
    if !(MIN_RUNS..=MAX_RUNS).contains(&count) {
        return Err(Refusal::new(
            ErrorKind::InvalidInput,
            format!("a run group takes {MIN_RUNS} to {MAX_RUNS} runs, not {count}"),
        ));
    }
    // `count` is at most MAX_RUNS here, so it fits.
    let names = derive_group(&naming, count as u8)
        .map_err(|err| Refusal::new(ErrorKind::InvalidInput, err.to_string()))?;
    if prompt.trim().is_empty() {
        return Err(Refusal::new(
            ErrorKind::InvalidInput,
            "the prompt is empty: enter what every run should do",
        ));
    }
    let base_commit = {
        let (repo, branch) = (repo.clone(), base_branch.clone());
        tokio::task::spawn_blocking(move || GitCli::new().branch_tip(&repo, &branch))
            .await
            .ok()
            .flatten()
    };
    let Some(base_commit) = base_commit else {
        return Err(Refusal::new(
            ErrorKind::NotFound,
            format!("the base branch {base_branch} is not a local branch"),
        ));
    };
    let runs = providers
        .into_iter()
        .zip(names)
        .zip(1..)
        .map(|((provider, names), number)| Run {
            number,
            provider,
            names,
            session: None,
            status: RunStatus::Creating,
        })
        .collect();
    let group = RunGroup::new(NewGroup {
        id: GroupId::new(),
        name: naming.name.trim().to_owned(),
        naming,
        prompt,
        base_branch,
        base_commit,
        created: SystemTime::now(),
        runs,
    })
    .map_err(|err| Refusal::new(ErrorKind::InvalidInput, err.to_string()))?;
    state.add_run_group(&project, group.clone())?;
    tracing::info!(
        project = %project.display(),
        group = %group.id,
        runs = count,
        base = %group.base_branch,
        "run group created"
    );
    Ok(group)
}

/// Start one task per run of `group` (W2): its worktree at the base commit, then its session
/// with the prompt as first input. Each reports its own transitions.
pub fn spawn_runs(state: &Arc<DaemonState>, project: &Path, group: &RunGroup) {
    let prompt: Arc<str> = Arc::from(group.prompt.as_str());
    for run in &group.runs {
        tokio::spawn(run_one(
            Arc::clone(state),
            project.to_path_buf(),
            group.id,
            // The tip recorded at create time, not the branch name: every run starts at the same
            // commit even if the branch moves meanwhile or a tag shares its name.
            group.base_commit.clone(),
            Arc::clone(&prompt),
            run.clone(),
        ));
    }
}

/// One run, start to end. Never returns an error: every failure is the run's status.
async fn run_one(
    state: Arc<DaemonState>,
    project: PathBuf,
    group: GroupId,
    base_commit: String,
    prompt: Arc<str>,
    run: Run,
) {
    let number = run.number;
    let set = |status: RunStatus, session: Option<SessionId>| {
        state.set_run_status(&project, group, number, status, session)
    };
    let mode = CreateMode::NewBranchAt { start: base_commit };
    if let Err(failure) =
        ops::create_unparented_worktree(&state, project.clone(), run.names.clone(), mode, None)
            .await
    {
        let reason = worktree_reason(failure, &run.names.branch);
        set(
            RunStatus::Failed {
                step: RunStep::Worktree,
                reason,
            },
            None,
        );
        return;
    }
    if !set(RunStatus::Starting, None) {
        // The group is no longer held (its project was forgotten): start no session for it.
        return;
    }

    let Some((repo, _)) = state.project_repo(&project) else {
        set(session_failed("the project is no longer known"), None);
        return;
    };
    let cwd = repo.join(".claude/worktrees").join(&run.names.dir_name);
    let cli = run.provider;
    if let Some(why) = ops::cli_unavailable(&state, &cwd, cli).await {
        set(session_failed(why), None);
        return;
    }
    let first = ops::FirstPrompt {
        text: &prompt,
        asked: tokio::time::Instant::now(),
        // A run's prompt goes in as one paste, or not at all (R4).
        require_bracketed: true,
    };
    let created = ops::create_session_with_prompt(
        &state,
        ops::NewSession {
            project: &project,
            worktree_dir: &run.names.dir_name,
            cwd: &cwd,
            cli,
            // #2225 D19: a run is not one of FR-002's entry points; its prompt goes in as one
            // terminal paste (R4), so it stays a terminal session.
            structured: Some(false),
            additional: micold_core::sessions::occupancy::Additional::No,
            parameters: None,
            standing: state.location_standing(&project, &run.names.dir_name),
        },
        Some(first),
    )
    .await;
    match created {
        Err(err) => {
            set(
                session_failed(format!("could not create the session: {err}")),
                None,
            );
        }
        Ok((session, Ok(()))) => {
            set(RunStatus::Prompted, Some(session));
        }
        Ok((session, Err(why))) => {
            if matches!(why, ops::FirstPromptUndelivered::NotStarted) {
                // No agent ran, so there is nothing to pick: the run failed at its session.
                set(session_failed(why.message(session)), Some(session));
                return;
            }
            let reason = match why {
                // A terminal that went away or refused the write: said as for a CLI never ready,
                // as the MCP create does.
                ops::FirstPromptUndelivered::Typing(_) => {
                    ops::FirstPromptUndelivered::NotReady(cli, state.first_prompt_bound())
                        .message(session)
                }
                why => why.message(session),
            };
            set(RunStatus::PromptNotDelivered { reason }, Some(session));
        }
    }
}

fn session_failed(reason: impl Into<String>) -> RunStatus {
    RunStatus::Failed {
        step: RunStep::Session,
        reason: reason.into(),
    }
}

/// Why run's worktree on `branch` was not created, in the words the single create uses.
fn worktree_reason(failure: ops::CreateFailure, branch: &str) -> String {
    match failure {
        ops::CreateFailure::NotARepository => "the project is not a git repository".into(),
        ops::CreateFailure::Task(why) => format!("the worktree could not be created: {why}"),
        ops::CreateFailure::Create(err) => match err {
            CreateError::BranchInUse { branch, reason } => reason.explain(&branch),
            // A run's branch is always new: one that exists already is left as it is.
            CreateError::SituationChanged => format!("the branch {branch} already exists"),
            CreateError::DuplicateDir { dir } => explain_directory_taken(&dir).to_string(),
            CreateError::ReservedName { dir } => explain_reserved_name(&dir),
            CreateError::RolledBack(stderr) => {
                format!("git failed to create the worktree: {}", stderr.trim())
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_runs_reserved_worktree_name_is_explained_as_the_create_does() {
        let failure = ops::CreateFailure::Create(CreateError::ReservedName {
            dir: "default".into(),
        });
        assert_eq!(
            worktree_reason(failure, "default"),
            explain_reserved_name("default")
        );
    }
    use micold_core::platform::settings::JsonFileSettingsStore;
    use micold_core::workspaces::naming::{ConventionalType, DerivedNames};
    use micold_core::workspaces::store::JsonFileStore;

    fn run(number: u8, status: RunStatus) -> Run {
        Run {
            number,
            provider: AiCli::ClaudeCode,
            names: DerivedNames {
                dir_name: format!("feat-login-page-{number}"),
                branch: format!("feat/login-page-{number}"),
            },
            session: None,
            status,
        }
    }

    /// FR-018: a group that has a winner takes no second pick, even of a run that could be picked;
    /// the winner and every status stay as they were.
    #[test]
    fn a_second_pick_on_a_group_with_a_winner_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let mut catalog = Catalog::load(
            Box::new(JsonFileStore::at(dir.path().join("catalog.json"))),
            Box::new(JsonFileSettingsStore::at(dir.path().join("settings.json"))),
        );
        let project = dir.path().join("project");
        let group = RunGroup {
            id: GroupId::new(),
            name: "login page".into(),
            naming: WorktreeNaming {
                type_: Some(ConventionalType::Feat),
                ticket: None,
                name: "login page".into(),
            },
            prompt: "p".into(),
            base_branch: "main".into(),
            base_commit: "0".repeat(40),
            created: SystemTime::UNIX_EPOCH,
            runs: vec![run(1, RunStatus::Picked), run(2, RunStatus::Prompted)],
            winner: Some(1),
        };
        let mut runs = Runs::default();
        runs.projects.insert(project.clone(), vec![group.clone()]);

        assert!(runs.pick(&mut catalog, &project, group.id, 2).is_none());
        assert_eq!(runs.group(&mut catalog, &project, group.id), Some(group));
    }
}
