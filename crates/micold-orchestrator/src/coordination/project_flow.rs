//! What a project's flow combines to (#3060 FR-014, #3061 FR-019): the files of the harness repository's
//! default branch, checked. A start and the settings read it here, so both say the same of the same commit.

use std::collections::BTreeMap;
use std::time::Instant;

use micold_core::coordination::task_flow::{ContextRepository, TaskFlow};
use micold_core::fleet::daemon_instance::worker_settings::WorkerSettingsSpec;
use micold_core::fleet::worker_file::WorkerFile;
use micold_core::platform::client_api::flow_refusal::{FlowRefusal, FlowUnread};
use micold_core::sessions::session_env::{is_basic, BASICS, PLUGIN_SEED_DIR};
use micold_core::trackers::github::GithubRepo;
use micold_daemon::trackers::github_http::HttpGh;

use crate::coordination::coordinator_calls::display_name;
use crate::coordination::flow_program::{Checked, FlowProgram, TIME_LIMIT};
use crate::coordination::flow_source::{at_once, Keeping, Repository, Unread};
use crate::coordination::pr_watch::source_in;
use crate::coordination::service::CoordinationService;
use crate::workspaces::projects_store::ProjectRow;

/// The variables that a step's command gets from the flow itself (contracts/flow-files.md).
const OF_THE_FLOW: &[&str] = &[
    "MICOLD_FLOW_TASK",
    "MICOLD_FLOW_ISSUE",
    "MICOLD_FLOW_COLUMN",
    "MICOLD_FLOW_BASE",
    "MICOLD_FLOW_HEAD",
    "MICOLD_FLOW_STEP",
    "MICOLD_FLOW_REPOS",
];

/// Until when a flow may be read and checked.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Bounds {
    /// GitHub has answered.
    pub github: Instant,
    /// The check is over, when anything but its own limit bounds it.
    pub check: Option<Instant>,
}

/// A project's flow as its default branches give it now.
pub(crate) struct Combined {
    /// The label of the harness repository, whose files these are.
    pub harness: String,
    /// The commit of its default branch they were read from.
    pub commit: String,
    /// Whether it has flow files of its own.
    pub has_files: bool,
    /// The combined flow, as the text that is stored.
    pub bundle: String,
    /// What it says.
    pub flow: Box<TaskFlow>,
    /// The project's repositories with their default branches.
    pub repositories: Vec<ContextRepository>,
}

/// The names of the variables that a worker of `row` in a pod has (#3060, FR-021), values never:
/// the basics, what the template sets and its daemon passes on (`session_env::build`), what the image
/// sets of that kind, what a user confirmed for the project's workers, and those of the flow.
pub(crate) fn variables_of(
    row: &ProjectRow,
    of_template: &[String],
    settings: Option<&WorkerSettingsSpec>,
) -> Vec<String> {
    let let_through = of_template
        .iter()
        .filter(|name| is_basic(name) || row.env_allowlist.contains(name));
    let own = BASICS.iter().chain([&PLUGIN_SEED_DIR]).chain(OF_THE_FLOW);
    let own = own.map(|&n| n.to_owned());
    own.chain(let_through.cloned())
        .chain(WorkerFile::of(settings).env.into_keys())
        .collect()
}

/// The flow of the project `row`, one of `rows`: the files of the harness repository's default branch,
/// checked, or why there is none. `variables`: the names a worker has, when they are known. `branches`:
/// the default branches that GitHub named to the caller already. `done` is told as each part ends.
/// **Blocking**, not past `bounds`.
pub(crate) fn combined_flow(
    coordination: &CoordinationService,
    (rows, row): (&[ProjectRow], &ProjectRow),
    variables: Option<&[String]>,
    (branches, bounds): (&BTreeMap<String, String>, Bounds),
    done: &mut dyn FnMut(&str),
) -> Result<Combined, FlowRefusal> {
    let unreadable = |why: Unread| FlowRefusal::Unreadable {
        reason: why.reason,
        detail: why.detail,
    };
    let base = coordination.github_api();
    let of_github = |label: &str| -> Result<(GithubRepo, HttpGh), Unread> {
        let source = source_in(coordination, rows, &row.identity, label);
        let repo = source.repo.ok_or_else(|| Unread {
            reason: FlowUnread::NotOnGithub,
            detail: format!(
                "repository {label} is not on github.com, and only there Micold reads a project's \
                 flow files and default branches"
            ),
        })?;
        let token = source.token.ok_or_else(|| Unread {
            reason: FlowUnread::Refused,
            detail: format!("no saved token reads repository {label}"),
        })?;
        Ok((repo, HttpGh::new(&base, token).until(bounds.github)))
    };
    let repositories = at_once(&row.repositories, |one| {
        // The row's own branch may be that of the repository which was the harness before.
        let known = one.default_branch.as_ref().filter(|b| !b.trim().is_empty());
        let base = match known.or_else(|| branches.get(&one.label)) {
            Some(base) => base.clone(),
            None => {
                let (repo, gh) = of_github(&one.label)?;
                let github = Repository {
                    repo: &repo,
                    gh: &gh,
                };
                github.default_branch()?
            }
        };
        Ok(ContextRepository {
            label: one.label.clone(),
            base,
            harness: one.harness,
        })
    });
    done("default branches");
    let repositories = repositories.map_err(unreadable)?;
    let project = display_name(&row.identity, &row.name);
    let harness = repositories.iter().find(|one| one.harness).ok_or_else(|| {
        unreadable(Unread {
            reason: FlowUnread::NotFound,
            detail: format!("project {project} has no harness repository"),
        })
    })?;
    let (repo, gh) = of_github(&harness.label).map_err(unreadable)?;
    let kept = Keeping {
        gh: &gh,
        kept: &coordination.flow_objects,
    };
    let github = Repository {
        repo: &repo,
        gh: &kept,
    };
    let files = github.files(&harness.base);
    done("files");
    let files = files.map_err(unreadable)?;
    let left = |end: Instant| end.saturating_duration_since(Instant::now());
    let within = bounds.check.map_or(TIME_LIMIT, left);
    let checked = FlowProgram::installed().combine(&files, variables, &project, within);
    done("check");
    let (bundle, flow) = match checked {
        Ok(Checked::Flow(bundle, flow)) => (bundle, flow),
        Ok(Checked::Mistakes(mistakes)) => {
            return Err(FlowRefusal::of_mistakes(files.commit, mistakes))
        }
        Err(detail) => {
            return Err(unreadable(Unread {
                reason: FlowUnread::CheckFailed,
                detail,
            }))
        }
    };
    let harness = harness.label.clone();
    let has_files = files.has_flow_files();
    Ok(Combined {
        harness,
        commit: files.commit,
        has_files,
        bundle,
        flow,
        repositories,
    })
}
