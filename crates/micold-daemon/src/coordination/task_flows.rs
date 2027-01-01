//! The flows of the tasks that this daemon has a worker of (#3060, FR-015, FR-016,
//! `specs/3060-project-flows/contracts/runtime.md`).
//!
//! The orchestrator hands the combined flow of a task with its facts, as they were stored at the start.
//! Both texts are kept under `<data>/task-flows/<task>/`, out of every worktree. Each launch of the
//! worker makes the flow's files as these texts say again, read-only, and starts the CLI on those files alone,
//! so nothing on the worker's branch and no later change of the project reaches a running task.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

use base64::Engine as _;
use micold_core::coordination::role_prompt::{render_flow_parts, RoleFacts};
use micold_core::coordination::task_flow::{digest, FrozenContent, TaskContext, TaskFlow};
use micold_core::coordination::task_steps::StepsReport;
use micold_core::platform::owner_only;
use micold_core::platform::protocol::messages::TaskFlowRef;
use micold_core::sessions::token_use::Source;
use serde_json::{json, Value};

use crate::platform::task_flows::{FlowLaunch, FlowNames, LaunchParts, TaskFlows};

/// The folder under the data directory.
const FLOWS_DIR: &str = "task-flows";
/// Where the images have the flow framework (`flow/seed.sh`).
const SEED: &str = "/opt/micold-flow/seed";
/// The major version of the file format whose program is in [`plugin_in`].
const FRAMEWORK: u32 = 1;
/// How long a shell call of the CLI may ask for, at least: its own limit.
const SHELL_MINUTES: u64 = 10;

/// The folder of the framework's plugin in the seed folder `seed`, in this daemon's own version: the
/// release that wrote a flow names none.
fn plugin_in(seed: &Path) -> PathBuf {
    let own = env!("CARGO_PKG_VERSION");
    seed.join("cache/micold/micold-flow").join(own)
}

/// The most milliseconds a shell call may ask for, so that the longest command step of `flow` ends in one
/// call (contracts/runner.md, *Long commands*). It is said for every flow: else the worker's branch could
/// lower it, and end a step that is well within its time.
fn shell_limit(flow: &TaskFlow) -> u64 {
    let steps = flow.actions.iter().flat_map(|action| &action.steps);
    let commands = steps.filter(|step| step["runs"] == "process");
    let longest = commands.filter_map(|step| step["minutes"].as_u64()).max();
    longest.map_or(0, |minutes| minutes + 1).max(SHELL_MINUTES) * 60_000
}

/// The flows kept in one data directory.
pub struct StoredFlows {
    root: PathBuf,
    plugin: PathBuf,
    /// What is known of each flow asked about: whether it is here.
    known: Mutex<HashMap<(String, String), bool>>,
    /// The digest of each flow whose steps could not be told, with why: each is logged once.
    untold: Mutex<HashSet<(String, String)>>,
}

/// The files of one flow.
struct Files {
    dir: PathBuf,
    digest: String,
}

impl Files {
    fn of(&self, what: &str) -> PathBuf {
        self.dir.join(format!("{}.{what}", self.digest))
    }

    /// The folder that a launch lays out.
    fn frozen(&self) -> PathBuf {
        self.dir.join(&self.digest)
    }

    /// Where the flow program keeps what ran.
    fn journal(&self) -> PathBuf {
        self.of("journal.json")
    }

    /// Both texts, when they are those that the digest names.
    fn read(&self) -> Option<(String, String)> {
        let text = |what| std::fs::read_to_string(self.of(what)).ok();
        let (bundle, context) = (text("bundle.json")?, text("context.json")?);
        (digest(&bundle, &context) == self.digest).then_some((bundle, context))
    }

    fn forget(&self) {
        if let Err(error) = clear(&self.frozen()) {
            tracing::warn!(%error, "the files of a flow could not be removed");
        }
        for what in [
            "bundle.json",
            "context.json",
            "journal.json",
            "workspace",
            "new",
        ] {
            let _ = std::fs::remove_file(self.of(what));
        }
    }
}

impl StoredFlows {
    /// The flows in the data directory `data`, run by the framework of this installation: that of the
    /// image, and in tests that of the checkout.
    pub fn installed(data: &Path) -> Self {
        let plugin = if cfg!(any(test, feature = "test-env")) {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../flow")
        } else {
            plugin_in(Path::new(SEED))
        };
        Self::at(data, plugin)
    }

    /// Those in `data`, run by the framework in the folder `plugin`.
    pub fn at(data: &Path, plugin: PathBuf) -> Self {
        Self {
            root: data.join(FLOWS_DIR),
            plugin,
            known: Mutex::default(),
            untold: Mutex::default(),
        }
    }

    /// The files of `flow`; `None` when its names are no names of a file.
    fn files(&self, flow: &TaskFlowRef) -> Option<Files> {
        let task = flow.task.as_str();
        let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
        let is_name = (1..=64).contains(&task.len()) && task.chars().all(plain);
        let is_digest = flow.digest.len() == 64 && flow.digest.chars().all(plain);
        (is_name && is_digest).then(|| Files {
            dir: self.root.join(task),
            digest: flow.digest.clone(),
        })
    }

    fn note(&self, flow: &TaskFlowRef, here: bool) {
        let key = (flow.task.as_str().to_owned(), flow.digest.clone());
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        known.insert(key, here);
    }

    /// What the texts say, when this daemon can run it.
    fn read(&self, bundle: &str, context: &str) -> Result<(TaskFlow, TaskContext), String> {
        let own = env!("CARGO_PKG_VERSION");
        let cannot = |what: &str, why: &dyn std::fmt::Display| {
            format!(
                "release {own} of the worker's daemon cannot read the {what} of this task: {why}"
            )
        };
        let flow = TaskFlow::read(bundle).map_err(|why| cannot("flow", &why))?;
        let context = TaskContext::read(context).map_err(|why| cannot("facts", &why))?;
        if flow.framework != FRAMEWORK {
            let why = format!(
                "its flow framework is version {}, this release has version {FRAMEWORK}",
                flow.framework
            );
            return Err(cannot("flow", &why));
        }
        if !self.plugin.join("bin/micold-flow").is_file() {
            let at = self.plugin.display();
            return Err(format!(
                "the flow framework of the worker's daemon (release {own}) is not at {at}"
            ));
        }
        Ok((flow, context))
    }

    /// Forget every flow whose worker ran in the folder `workspace`, or on it as one of several; those of
    /// no worker yet when it is `None`. Of `task` alone when one is named, and none of those `in_use`.
    fn forget_where(&self, task: Option<&str>, workspace: Option<&Path>, in_use: &[TaskFlowRef]) {
        let names = |dir: &Path| -> Vec<String> {
            let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
            entries
                .filter_map(|entry| entry.file_name().into_string().ok())
                .collect()
        };
        let tasks = task.map_or_else(|| names(&self.root), |task| vec![task.to_owned()]);
        for task in tasks {
            let dir = self.root.join(&task);
            for name in names(&dir) {
                let Some(digest) = name.strip_suffix(".bundle.json") else {
                    continue;
                };
                let is_used =
                    |flow: &TaskFlowRef| flow.task.as_str() == task && flow.digest == digest;
                if in_use.iter().any(is_used) {
                    continue;
                }
                let files = Files {
                    dir: dir.clone(),
                    digest: digest.to_owned(),
                };
                let ran_in = std::fs::read_to_string(files.of("workspace")).ok();
                let gone = match (&ran_in, workspace) {
                    (Some(ran_in), Some(gone)) => {
                        ran_in.lines().any(|one| *one == *gone.to_string_lossy())
                    }
                    (ran_in, gone) => ran_in.is_none() && gone.is_none(),
                };
                if gone {
                    files.forget();
                    let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
                    known.remove(&(task.clone(), digest.to_owned()));
                }
            }
            // Only one with nothing left in it goes.
            let _ = std::fs::remove_dir(&dir);
        }
    }
}

impl TaskFlows for StoredFlows {
    fn put(&self, flow: &TaskFlowRef, bundle: &str, context: &str) -> Result<(), String> {
        let files = self
            .files(flow)
            .ok_or("the flow's task or digest is no name of one")?;
        if digest(bundle, context) != flow.digest {
            return Err("the flow is not the one its digest names".to_owned());
        }
        let (_, facts) = self.read(bundle, context)?;
        if facts.task != flow.task.as_str() {
            return Err("the flow is that of another task".to_owned());
        }
        if files.read().is_none() {
            // One that was handed for a start that came to nothing.
            self.forget_where(Some(flow.task.as_str()), None, &[]);
            let write = |what: &str, text: &str| {
                let name = format!("{}.{what}", files.digest);
                owner_only::write(&files.dir, &name, text.as_bytes())
            };
            // The bundle last: with it the flow is here.
            write("context.json", context)
                .and_then(|_| write("bundle.json", bundle))
                .map_err(|error| format!("the flow of this task could not be stored: {error}"))?;
        }
        self.note(flow, true);
        Ok(())
    }

    fn has(&self, flow: &TaskFlowRef) -> bool {
        let key = (flow.task.as_str().to_owned(), flow.digest.clone());
        let known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(here) = known.get(&key).copied() {
            return here;
        }
        drop(known);
        let here = self.files(flow).is_some_and(|files| files.read().is_some());
        self.note(flow, here);
        here
    }

    fn launch(&self, flow: &TaskFlowRef, launch: &FlowLaunch<'_>) -> Result<LaunchParts, String> {
        let stored = self.files(flow).and_then(|files| {
            let texts = files.read()?;
            Some((files, texts))
        });
        let Some((files, (bundle, context))) = stored else {
            self.note(flow, false);
            return Err(
                "this daemon does not have the flow of the session's task; it starts once the \
                 orchestrator handed it again"
                    .to_owned(),
            );
        };
        let (flow, facts) = self.read(&bundle, &context)?;
        if facts.repositories.len() > 1 && launch.worktrees.is_empty() {
            return Err(
                "the task works in several repositories, and this daemon was not told where they are; \
                 its session starts once the orchestrator handed it the access to them"
                    .to_owned(),
            );
        }
        let failed = |error: io::Error| format!("the flow could not be laid out: {error}");
        let frozen = files.frozen();
        freeze(&frozen, &flow).map_err(failed)?;
        let others = launch.worktrees.iter().map(|(_, path)| path.as_path());
        let folders = std::iter::once(launch.workspace).chain(others);
        let folders: Vec<_> = folders.map(Path::to_string_lossy).collect();
        std::fs::write(files.of("workspace"), folders.join("\n")).map_err(failed)?;

        let role = RoleFacts {
            rules: launch.rules.map(str::to_owned),
            project: launch.project.map(str::to_owned),
            task: Some(facts.task.clone()),
            auto_fix: launch.auto_fix,
        };
        let program = self.plugin.join("bin/micold-flow");
        let program = program.to_string_lossy().into_owned();
        let pieces = render_flow_parts(&role, &program, &flow.worker_prompt, &flow.index)
            .map_err(|why| format!("the worker's instructions cannot be used: {why}"))?;
        let mut args = vec![
            "--plugin-dir".into(),
            self.plugin.clone().into_os_string(),
            "--plugin-dir".into(),
            frozen.clone().into_os_string(),
        ];
        if flow.agents != "{}" {
            args.extend(["--agents".into(), flow.agents.clone().into()]);
        }
        if !flow.mcp.is_empty() {
            let file = frozen.join(MCP_FILE).into_os_string();
            args.extend(["--mcp-config".into(), file]);
        }
        let alone;
        let worktrees = if launch.worktrees.is_empty() {
            let known = &facts.repositories;
            let harness = known.iter().find(|one| one.harness).or(known.first());
            let label = harness.map(|one| one.label.clone()).unwrap_or_default();
            alone = [(label, launch.workspace.to_owned())];
            &alone[..]
        } else {
            launch.worktrees
        };
        let repositories: Value = worktrees
            .iter()
            .map(|(label, path)| json!({ "label": label, "path": path.to_string_lossy() }))
            .collect();
        let path = |path: PathBuf| path.to_string_lossy().into_owned();
        let env = [
            // For a worker whose own instructions name no program: the prompt of its hand-off does.
            ("MICOLD_FLOW_PROGRAM", program),
            ("MICOLD_FLOW_DIR", path(frozen)),
            ("MICOLD_FLOW_CONTEXT", path(files.of("context.json"))),
            ("MICOLD_FLOW_JOURNAL", path(files.journal())),
            ("MICOLD_FLOW_REPOS", repositories.to_string()),
            ("MICOLD_FLOW_LAUNCH", launch.id.to_owned()),
        ];
        let env = env.map(|(name, value)| (name.to_owned(), value));
        // A variable in the branch's `.claude/settings.json` wins over one of the process, not over
        // these: else a branch could name another flow.
        let mut settings_env = BTreeMap::from(env.clone());
        let limit = shell_limit(&flow).to_string();
        settings_env.insert("BASH_MAX_TIMEOUT_MS".to_owned(), limit);
        Ok(LaunchParts {
            prompt: pieces.iter().map(|(_, text)| text.as_str()).collect(),
            prompt_pieces: pieces,
            args,
            env: env.into(),
            settings_env,
            names: names_of(&flow),
        })
    }

    fn steps(&self, flow: &TaskFlowRef) -> Result<Option<String>, String> {
        let files = self
            .files(flow)
            .ok_or("the flow's task or digest is no name of one")?;
        let report = match std::fs::read(files.journal()) {
            Ok(journal) => StepsReport::from_journal(&String::from_utf8_lossy(&journal)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(StepsReport::default()),
            Err(error) => {
                return Err(format!(
                    "the journal of the task could not be read: {error}"
                ))
            }
        };
        let told = report.and_then(|report| report.write());
        if let Err(why) = &told {
            let mut untold = self.untold.lock().unwrap_or_else(PoisonError::into_inner);
            if untold.insert((flow.digest.clone(), why.to_string())) {
                let task = flow.task.as_str();
                tracing::warn!(task, %why, "which steps of the task ran cannot be told");
            }
        }
        Ok(told.ok())
    }

    fn steps_stamp(&self, flow: &TaskFlowRef) -> Option<(SystemTime, u64)> {
        let about = std::fs::metadata(self.files(flow)?.journal()).ok()?;
        Some((about.modified().ok()?, about.len()))
    }

    fn remove(&self, workspace: &Path, in_use: &[TaskFlowRef]) {
        self.forget_where(None, Some(workspace), in_use);
    }
}

/// The MCP servers of the steps, in the frozen folder.
const MCP_FILE: &str = "mcp.json";

/// The content of each file of a frozen folder, and whether it can be run.
type Wanted = BTreeMap<PathBuf, (Vec<u8>, bool)>;

/// Make the folder `to` hold the files of `flow` and nothing else, read-only. What is there as it should be stays
/// where it is, and what changed is replaced in one move: a step of the task may be reading while its session is
/// launched again (#3437).
fn freeze(to: &Path, flow: &TaskFlow) -> io::Result<()> {
    let mut wanted = Wanted::new();
    for (name, file) in &flow.files {
        let bytes = match &file.content {
            FrozenContent::Text(text) => text.clone().into_bytes(),
            FrozenContent::Base64(text) => base64::engine::general_purpose::STANDARD
                .decode(text)
                .map_err(io::Error::other)?,
        };
        // `TaskFlow::read` refused every path that leaves the folder.
        wanted.insert(to.join(name), (bytes, file.executable));
    }
    let servers = json!({ "mcpServers": flow.mcp });
    wanted.insert(to.join(MCP_FILE), (servers.to_string().into_bytes(), false));

    if std::fs::symlink_metadata(to).is_ok_and(|about| !about.is_dir()) {
        std::fs::remove_file(to)?;
    }
    std::fs::create_dir_all(to)?;
    prune(to, &wanted)?;
    // Beside the folder, so that no name of the flow's can be its name.
    let new = to.with_extension("new");
    for (path, (bytes, executable)) in &wanted {
        place(path, &new, bytes, *executable)?;
    }
    for_each_dir(to, &|dir| read_only(dir, true))
}

/// Remove from the folder `dir` all that is no file of `wanted` and no folder of one, and leave what stays
/// writable.
fn prune(dir: &Path, wanted: &Wanted) -> io::Result<()> {
    writable(dir)?;
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let (path, kind) = (entry.path(), entry.file_type()?);
        if kind.is_dir() {
            prune(&path, wanted)?;
            if !wanted
                .keys()
                .any(|file| file.starts_with(&path) && *file != path)
            {
                std::fs::remove_dir(&path)?;
            }
        } else if !(kind.is_file() && wanted.contains_key(&path)) {
            std::fs::remove_file(&path)?;
        }
    }
    Ok(())
}

/// Have the file `path` hold `bytes`, read-only: one that does not is written as `new` and moved over it.
fn place(path: &Path, new: &Path, bytes: &[u8], executable: bool) -> io::Result<()> {
    if std::fs::read(path).is_ok_and(|there| there == bytes) {
        return read_only(path, executable);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // Left by a launch that was cut off.
    match std::fs::remove_file(new) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    std::fs::write(new, bytes)?;
    read_only(new, executable)?;
    std::fs::rename(new, path)
}

/// The frozen folder's skills are files of the project's repository, so they are the project's. An
/// agent is Micold's unless a step that it runs is the project's own.
fn names_of(flow: &TaskFlow) -> FlowNames {
    let about = flow.files.get(".claude-plugin/plugin.json");
    let plugin = about.and_then(|file| match &file.content {
        FrozenContent::Text(text) => serde_json::from_str::<Value>(text).ok(),
        FrozenContent::Base64(_) => None,
    });
    let plugin = plugin.as_ref().and_then(|about| about["name"].as_str());
    let plugin = plugin.unwrap_or("task-flow");
    let skills = flow.files.keys().filter_map(|path| {
        let skill = path.strip_prefix("skills/")?.strip_suffix("/SKILL.md")?;
        Some((format!("{plugin}:{skill}"), Source::Harness))
    });
    let agents: Value = serde_json::from_str(&flow.agents).unwrap_or_default();
    let steps = || flow.actions.iter().flat_map(|action| &action.steps);
    let agents = agents.as_object().into_iter().flatten().map(|(name, _)| {
        let own = steps().any(|step| step["agent"] == **name && step["layer"] == "project");
        let source = if own { Source::Harness } else { Source::Micold };
        (name.clone(), source)
    });
    FlowNames {
        skills: skills.collect(),
        agents: agents.collect(),
    }
}

/// Remove the folder `dir`, whose own folders cannot be written to.
fn clear(dir: &Path) -> io::Result<()> {
    if !dir.is_dir() {
        return Ok(());
    }
    for_each_dir(dir, &writable)?;
    std::fs::remove_dir_all(dir)
}

/// `then` on `dir` and on every folder in it, those within first.
fn for_each_dir(dir: &Path, then: &dyn Fn(&Path) -> io::Result<()>) -> io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            for_each_dir(&entry.path(), then)?;
        }
    }
    then(dir)
}

#[cfg(unix)]
fn mode(path: &Path, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

#[cfg(unix)]
fn read_only(path: &Path, executable: bool) -> io::Result<()> {
    mode(path, if executable { 0o500 } else { 0o400 })
}

#[cfg(unix)]
fn writable(dir: &Path) -> io::Result<()> {
    mode(dir, 0o700)
}

/// A folder has no such mark there, and a file that has it cannot be removed.
#[cfg(not(unix))]
fn read_only(_: &Path, _: bool) -> io::Result<()> {
    Ok(())
}

#[cfg(not(unix))]
fn writable(_: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests;
