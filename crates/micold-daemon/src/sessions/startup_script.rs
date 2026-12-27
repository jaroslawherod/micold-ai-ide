//! The start-up script and the variables of a project's workers (#2996, FR-021, FR-022, research
//! R12). The script runs once at each start of a worker's daemon, before a session starts or resumes;
//! the link to the orchestrator does not wait for it, and a session starts however it ended. The
//! daemon's own `[startup]` script is `platform/startup_script.rs`.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use micold_core::access::redact::{scrub, LineScrub, ScrubbedLine, REDACTED};
use micold_core::fleet::provisioning::worker_file::{WorkerFile, WORKER_FILE};
use micold_core::fleet::worker_report::{
    head_of, tail_of, NotInEffect, ScriptReport, ScriptResult, WorkerReport,
};
use micold_core::platform::process::Stream;
use micold_core::platform::protocol::hashing::sha256_hex;
use micold_core::sessions::additions::Additions;
use micold_core::sessions::session::{AiCli, SessionId};
use micold_core::sessions::session_env::set_by_repository;
use micold_core::workspaces::env_include::{run_script, ScriptEnd};

use super::additions::{dir_of, lay_out, Place};
use crate::platform::startup_script::Tail;
use crate::platform::state::DaemonState;

/// How long the script may run.
pub const TIME_LIMIT: Duration = Duration::from_secs(600);

/// What the pod of a worker was made with (#2996): the file that the listener writes beside the
/// configuration file `config`. Without one, or with one that cannot be read, nothing.
#[must_use]
pub fn worker_file(config: &Path) -> WorkerFile {
    let path = config.with_file_name(WORKER_FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            if error.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!(path = %path.display(), %error, "the worker's file was not read");
            }
            return WorkerFile::default();
        }
    };
    WorkerFile::parse(&text).unwrap_or_else(|error| {
        tracing::warn!(path = %path.display(), %error, "the worker's file cannot be understood");
        WorkerFile::default()
    })
}

/// What this daemon got from the settings of its project's workers, and what became of it.
#[derive(Debug, Default)]
pub struct WorkerStart(Mutex<Held>);

#[derive(Debug, Default)]
struct Held {
    env: BTreeMap<String, String>,
    additions: Additions,
    /// Without what the repositories set, which is in `set_in`.
    report: WorkerReport,
    /// What the repository sets itself where a session started last, by its directory.
    set_in: BTreeMap<PathBuf, Vec<NotInEffect>>,
    /// The additions that the session which started last in a directory did not get.
    left_out: BTreeMap<PathBuf, Vec<NotInEffect>>,
    session_started: bool,
}

impl WorkerStart {
    fn held(&self) -> std::sync::MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The pod was made with `file`.
    pub fn given(&self, file: &WorkerFile) {
        let mut held = self.held();
        held.env.clone_from(&file.env);
        held.additions.clone_from(&file.additions);
        held.report
            .settings_source
            .clone_from(&file.settings_source);
    }

    /// The variables of the script and the sessions.
    #[must_use]
    pub fn env(&self) -> BTreeMap<String, String> {
        self.held().env.clone()
    }

    /// The harness additions of the sessions.
    #[must_use]
    pub fn additions(&self) -> Additions {
        self.held().additions.clone()
    }

    /// A session that starts in `cwd` does not get the additions `left_out`.
    pub fn leaves_out(&self, cwd: &Path, left_out: Vec<NotInEffect>) {
        let mut held = self.held();
        held.left_out.retain(|dir, _| dir.exists());
        held.left_out.insert(cwd.to_owned(), left_out);
    }

    /// What a launch of `session` gets of the harness additions (FR-023): the arguments that name its
    /// plugin directory, laid out anew, and the added instructions. What it does not get is
    /// reported. `others` are the worktrees of its other repositories.
    pub fn launch_of(
        &self,
        session: SessionId,
        cwd: &Path,
        others: &[PathBuf],
        cli: AiCli,
    ) -> (Vec<OsString>, Option<String>) {
        let additions = self.additions();
        if additions == Additions::default() {
            return (Vec::new(), None);
        }
        let place = Place {
            dir: &dir_of(session),
            daemon: &std::env::current_exe().unwrap_or_else(|_| "micold-daemon".into()),
            cwd,
            others,
            cli,
        };
        let laid = lay_out(&additions, &place);
        self.leaves_out(cwd, laid.not_in_effect);
        let plugin = laid.plugin.into_iter();
        let args = plugin.flat_map(|dir| ["--plugin-dir".into(), dir.into_os_string()]);
        (args.collect(), laid.instructions)
    }

    /// `session` is gone, and its harness additions with it.
    pub fn session_is_gone(&self, session: SessionId) {
        let _ = super::additions::forget(&dir_of(session));
    }

    /// A session of `cli` starts in `cwd`: look which variables its repository sets itself. Only
    /// Claude Code reads them there.
    pub fn session_starts_in(&self, cwd: &Path, cli: AiCli) {
        let is_read = cli == AiCli::ClaudeCode;
        let settings = is_read.then(|| std::fs::read_to_string(cwd.join(".claude/settings.json")));
        let mut held = self.held();
        held.session_started = true;
        held.set_in.retain(|dir, _| dir.exists());
        if let Some(settings) = settings {
            let own = set_by_repository(&held.env, &settings.unwrap_or_default());
            held.set_in.insert(cwd.to_owned(), own);
        }
    }

    /// What the orchestrator is told.
    #[must_use]
    pub fn report(&self) -> WorkerReport {
        let held = self.held();
        let mut report = held.report.clone();
        if held.session_started {
            let all = held.set_in.values().chain(held.left_out.values());
            let mut all: Vec<NotInEffect> = all.flatten().cloned().collect();
            all.sort_by(|a, b| a.setting.cmp(&b.setting));
            all.dedup();
            report.not_in_effect = Some(all);
        }
        report
    }
}

/// Ends the hold also when the run panics.
struct Running(Arc<DaemonState>);

impl Drop for Running {
    fn drop(&mut self) {
        self.0.script_ended();
    }
}

/// Take what the pod was made with from `file`, and start its script, if it has one; the sessions
/// wait for its end. Called before anything starts. `limit` is [`TIME_LIMIT`] but in a test.
pub fn begin(state: &Arc<DaemonState>, file: WorkerFile, limit: Duration) {
    state.worker_start().given(&file);
    let Some(script) = file.startup_script else {
        return;
    };
    state.script_begins();
    let running = Running(Arc::clone(state));
    let runtime = tokio::runtime::Handle::current();
    // Not on the blocking pool: the end of the process does not wait for a thread of its own.
    std::thread::spawn(move || {
        let _runtime = runtime.enter();
        let state = &running.0;
        let home = std::env::var_os("HOME").unwrap_or_else(|| "/".into());
        let dir = std::env::temp_dir();
        let report = run(&script, &file.env, Path::new(&home), &dir, limit);
        // Its output is in the report alone: it may hold a secret in a shape that nobody knows.
        tracing::info!(
            result = ?report.result,
            exit_code = report.exit_code,
            duration_ms = report.duration_ms,
            "the start-up script of the project's workers ended"
        );
        state.worker_start().held().report.script = Some(report);
        drop(running);
    });
}

/// The program and its arguments that run a script with this `text`: what its first line names, or
/// the shell. It is not executed itself, so no volume has to allow that.
fn interpreter(text: &str) -> Vec<&str> {
    let named = text.lines().next().and_then(|line| line.strip_prefix("#!"));
    // As the kernel does it: what follows the program is one argument.
    let named = named.map(str::trim).filter(|line| !line.is_empty());
    named.map_or_else(
        || vec!["/bin/sh"],
        |line| match line.split_once([' ', '\t']) {
            Some((program, argument)) => vec![program, argument.trim_start()],
            None => vec![line],
        },
    )
}

/// Run `script` in `home` with what a session's environment starts from and `env`, for at most
/// `limit`. Its file is in `dir` meanwhile.
#[must_use]
pub fn run(
    script: &str,
    env: &BTreeMap<String, String>,
    home: &Path,
    dir: &Path,
    limit: Duration,
) -> ScriptReport {
    let began = Instant::now();
    let mut tail = Tail::default();
    let end = in_file(script, dir, |file| {
        let words = interpreter(script);
        let mut command = Command::new(words[0]);
        command.args(&words[1..]).arg(file);
        // First: what the environment is cleaned of depends on it.
        command.current_dir(home);
        crate::sessions::supervisor::apply_session_base(&mut command);
        command.envs(env);
        // Masked line by line too: a kept line is cut, and a cut token has no shape.
        let (mut out, mut err) = (LineScrub::default(), LineScrub::default());
        run_script(command, limit, |stream, line| {
            let scrubbed = match stream {
                Stream::Stdout => out.line(line),
                Stream::Stderr => err.line(line),
            };
            match scrubbed {
                // Here and not by the tail, which cuts within a word.
                ScrubbedLine::Kept(line) => tail.push(head_of(&line.replace('\0', "\u{FFFD}"))),
                ScrubbedLine::Gone => {}
                ScrubbedLine::EndsUnseen => {
                    tail = Tail::default();
                    tail.push(REDACTED);
                }
            }
        })
    });
    let (result, exit_code) = match end {
        Ok(ScriptEnd::Exited(0)) => (ScriptResult::Ok, Some(0)),
        Ok(ScriptEnd::Exited(code)) => (ScriptResult::Failed, Some(code)),
        Ok(ScriptEnd::TimedOut) => (ScriptResult::TimedOut, None),
        Ok(ScriptEnd::Signal(signal)) => {
            tail.push(&format!("ended by the signal {signal}"));
            (ScriptResult::Failed, None)
        }
        Ok(ScriptEnd::SpawnFailed(why)) => {
            tail.push(&format!("it did not run: {why}"));
            (ScriptResult::Failed, None)
        }
        Err(why) => {
            tail.push(&format!("it did not start: {why}"));
            (ScriptResult::Failed, None)
        }
    };
    let output = scrub(&tail.into_lines().join("\n"));
    ScriptReport {
        hash: sha256_hex(script.as_bytes()),
        result,
        exit_code,
        duration_ms: u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX),
        tail: tail_of(&output).to_owned(),
    }
}

/// What `run` gives with a file in `dir` that has `text`, which only its owner reads.
fn in_file<T>(
    text: &str,
    dir: &Path,
    run: impl FnOnce(&Path) -> std::io::Result<T>,
) -> std::io::Result<T> {
    let name = format!("worker-startup-{}", uuid::Uuid::new_v4());
    let path = dir.join(name);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let written = options
        .open(&path)
        .and_then(|mut file| std::io::Write::write_all(&mut file, text.as_bytes()));
    let ran = written.and_then(|()| run(&path));
    let _ = std::fs::remove_file(&path);
    ran
}
