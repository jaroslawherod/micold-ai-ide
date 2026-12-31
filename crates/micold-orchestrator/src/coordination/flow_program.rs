//! The run of `micold-flow combine` over the files a start read (#3060, FR-020, FR-024): the program in
//! `flow/` holds every rule for a project's files, so a start says what a developer's check says. It gets
//! those files, an empty environment and little time, and runs nothing of the project.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use micold_core::coordination::task_flow::TaskFlow;
use micold_core::platform::client_api::flow_refusal::FlowMistake;
use micold_core::platform::process::{run_bounded, RunOutcome};
use micold_core::sessions::provider::resolve_on_path;
use serde_json::Value;

use super::flow_source::{Entry, Files};

/// How long the check may take, when its start has as much time.
pub(crate) const TIME_LIMIT: Duration = Duration::from_secs(3);
/// The address space it may have. It is set in the process itself: where the system does not know such a
/// limit, as on a developer's Mac, there is none.
const LIMITED: &str = "\
import runpy, sys
try:
    import resource
    resource.setrlimit(resource.RLIMIT_AS, (256 << 20, 256 << 20))
except (ImportError, ValueError, OSError):
    pass
sys.argv = sys.argv[1:]
runpy.run_path(sys.argv[0], run_name='__main__')
";

const FLOW_FILE: &str = ".micold/flow/flow.toml";

/// Whether `name` can be that of a preset or a step.
fn is_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Every text that stands under a key `key`, at any depth.
fn stated_under(key: &str, item: &toml_edit::Item, found: &mut BTreeSet<String>) {
    use toml_edit::{Item, Value};
    fn value(key: &str, one: &Value, found: &mut BTreeSet<String>) {
        match one {
            Value::Array(all) => all.iter().for_each(|one| value(key, one, found)),
            Value::InlineTable(table) => table.iter().for_each(|(name, one)| {
                if name == key {
                    texts(one, found);
                } else {
                    value(key, one, found);
                }
            }),
            _ => {}
        }
    }
    fn texts(one: &Value, found: &mut BTreeSet<String>) {
        match one {
            Value::String(text) => {
                found.insert(text.value().clone());
            }
            Value::Array(all) => all.iter().for_each(|one| texts(one, found)),
            _ => {}
        }
    }
    match item {
        Item::Table(table) => table.iter().for_each(|(name, one)| match one {
            Item::Value(one) if name == key => texts(one, found),
            one => stated_under(key, one, found),
        }),
        Item::Value(one) => value(key, one, found),
        _ => {}
    }
}

/// The flow framework.
#[derive(Debug, Clone)]
pub struct FlowProgram {
    framework: PathBuf,
}

/// What the check found.
#[derive(Debug, Clone, PartialEq)]
pub enum Checked {
    /// The combined flow, as the text that is stored, and what it says.
    Flow(String, Box<TaskFlow>),
    /// Every mistake.
    Mistakes(Vec<FlowMistake>),
}

impl FlowProgram {
    /// The framework of this release: where the image has it (`flow/seed.sh`), and in tests the one of
    /// the checkout.
    pub fn installed() -> Self {
        let framework = if cfg!(any(test, feature = "test-env")) {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../flow")
        } else {
            let release = env!("CARGO_PKG_VERSION");
            Path::new("/opt/micold-flow/seed/cache/micold/micold-flow").join(release)
        };
        Self { framework }
    }

    /// The framework in the folder `framework`.
    pub fn at(framework: PathBuf) -> Self {
        Self { framework }
    }

    /// The skills that the steps of the preset of `files` use (`needs`, #3062 FR-011): a start reads them from
    /// the project beside those that its own steps name. A preset or a step that cannot be read adds none, and
    /// the check says what is wrong.
    pub fn preset_needs(&self, files: &Files) -> BTreeSet<String> {
        let mut needs = BTreeSet::new();
        let Some(Entry::File { content, .. }) = files.entries.get(FLOW_FILE) else {
            return needs;
        };
        let text = std::str::from_utf8(content).unwrap_or_default();
        let stated = text.parse::<toml_edit::DocumentMut>().ok();
        let preset = stated
            .as_ref()
            .and_then(|flow| flow.get("preset")?.as_str());
        // A name is that of a file of the framework, never a path.
        let Some(preset) = preset.filter(|name| is_name(name)) else {
            return needs;
        };
        let read = |path: String| {
            let text = std::fs::read_to_string(self.framework.join(path)).ok()?;
            text.parse::<toml_edit::DocumentMut>().ok()
        };
        let Some(preset) = read(format!("presets/{preset}.toml")) else {
            return needs;
        };
        let mut steps = BTreeSet::new();
        stated_under("step", preset.as_item(), &mut steps);
        for step in steps.iter().filter(|name| is_name(name)) {
            if let Some(step) = read(format!("steps/{step}/step.toml")) {
                stated_under("needs", step.as_item(), &mut needs);
            }
        }
        needs
    }

    /// The combined flow of `files` for a task of `project`, or every mistake in them. `variables`: the
    /// names a worker of the project has, when that is known. Any other end of the run is an error, in
    /// words for a person. **Blocking**, up to [`TIME_LIMIT`] and not longer than `within`.
    pub fn combine(
        &self,
        files: &Files,
        variables: Option<&[String]>,
        project: &str,
        within: Duration,
    ) -> Result<Checked, String> {
        let program = self.framework.join("bin/micold-flow");
        if !program.is_file() {
            return Err(format!(
                "the flow framework of this installation is not at {}",
                program.display()
            ));
        }
        // Looked up here: the process has no `PATH`.
        let path = std::env::var_os("PATH").unwrap_or_default();
        let python = resolve_on_path("python3", &path)
            .ok_or("this installation has no Python for the check")?;
        let failed = |error: std::io::Error| format!("the files could not be laid out: {error}");
        let scratch = tempfile::tempdir().map_err(failed)?;
        let root = scratch.path().join("files");
        lay_out(files, &root).map_err(failed)?;

        let mut command = Command::new(python);
        command
            .args(["-I", "-B", "-c", LIMITED])
            .arg(program)
            .args(["combine", "--json", "--root"])
            .arg(&root)
            // As one argument each: a name may begin with `-`.
            .arg(format!("--commit={}", files.commit))
            .arg(format!("--project={project}"))
            .env_clear()
            .current_dir(scratch.path())
            .stdin(Stdio::null());
        if let Some(names) = variables {
            let list = scratch.path().join("variables");
            std::fs::write(&list, names.join("\n")).map_err(failed)?;
            command.arg("--variables").arg(list);
        }
        let limit = within.min(TIME_LIMIT);
        match run_bounded(command, limit) {
            RunOutcome::Exited { code, stdout, .. } if matches!(code, 0 | 1) => {
                answer(code == 0, stdout)
            }
            RunOutcome::Exited { code, stderr, .. } => {
                tracing::warn!(code, %stderr, "flow: the check failed");
                Err(format!("the check ended with {code}"))
            }
            RunOutcome::TimedOut { .. } => Err(format!(
                "the check took longer than {:.1} s",
                limit.as_secs_f32()
            )),
            RunOutcome::SpawnFailed(error) => Err(format!(
                "Python could not be started for the check: {error}"
            )),
        }
    }
}

/// The documented answers: the flow with exit 0, mistakes with exit 1.
fn answer(correct: bool, stdout: Vec<u8>) -> Result<Checked, String> {
    let unusable = |why: &dyn std::fmt::Display| {
        tracing::warn!(%why, "flow: the check's answer cannot be used");
        format!("the check's answer cannot be used: {why}")
    };
    let mut text = String::from_utf8(stdout).map_err(|_| unusable(&"it is no UTF-8"))?;
    text.truncate(text.trim_end().len());
    if correct {
        let flow = TaskFlow::read(&text).map_err(|why| unusable(&why))?;
        return Ok(Checked::Flow(text, Box::new(flow)));
    }
    let mut said: Value = serde_json::from_str(&text).unwrap_or_default();
    let mistakes = serde_json::from_value(said["mistakes"].take()).unwrap_or(Vec::new());
    if mistakes.is_empty() {
        return Err(unusable(&"it found mistakes and names none"));
    }
    Ok(Checked::Mistakes(mistakes))
}

/// `files` below `root`, a link as a link that leads nowhere and a file over the limit without its
/// content: the check refuses both by what they are.
fn lay_out(files: &Files, root: &Path) -> std::io::Result<()> {
    std::fs::create_dir(root)?;
    for (path, entry) in &files.entries {
        let path = root.join(path);
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        match entry {
            Entry::File {
                content,
                executable,
            } => {
                std::fs::write(&path, content)?;
                if *executable {
                    make_executable(&path)?;
                }
            }
            Entry::TooLarge(size) => std::fs::File::create(&path)?.set_len(*size)?,
            Entry::Link => link(&path)?,
        }
    }
    Ok(())
}

#[cfg(unix)]
fn make_executable(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
}

#[cfg(unix)]
fn link(path: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink("not-in-the-commit", path)
}

// The orchestrator runs on Linux; the crate is built elsewhere for its types.
#[cfg(not(unix))]
fn make_executable(_: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(not(unix))]
fn link(_: &Path) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    /// A framework whose program is `script`.
    fn program(script: &str) -> (tempfile::TempDir, FlowProgram) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("bin")).unwrap();
        std::fs::write(dir.path().join("bin/micold-flow"), script).unwrap();
        let program = FlowProgram::at(dir.path().to_path_buf());
        (dir, program)
    }

    fn end_of(script: &str) -> Result<Checked, String> {
        let (_dir, program) = program(script);
        program.combine(&Files::default(), None, "p", TIME_LIMIT)
    }

    #[test]
    fn the_skills_that_a_presets_steps_use_are_those_a_start_reads() {
        let stating = |text: &str| {
            let mut files = Files::default();
            let entry = Entry::File {
                content: text.as_bytes().to_vec(),
                executable: false,
            };
            files.entries.insert(FLOW_FILE.to_owned(), entry);
            FlowProgram::installed().preset_needs(&files)
        };
        let spec_kit = stating("framework = 1\npreset = \"spec-kit\"\n");
        assert!(spec_kit.contains("speckit-bugfix-patch"), "{spec_kit:?}");
        for none in [
            "preset = \"light\"",
            "preset = \"../light\"",
            "preset = \"no\"",
            "[",
        ] {
            assert_eq!(stating(none), BTreeSet::new(), "{none}");
        }
    }

    #[test]
    fn a_project_without_files_gets_the_preset() {
        let names = ["HOME".to_owned()];
        // The name of a project is no option of the program's.
        let program = FlowProgram::installed();
        let checked = program.combine(&Files::default(), Some(&names), "--p", TIME_LIMIT);
        let Ok(Checked::Flow(text, flow)) = checked else {
            panic!("{checked:?}");
        };
        assert_eq!(flow.actions.len(), 13);
        assert!(text.starts_with('{') && text.ends_with('}'), "{text}");
    }

    /// Any end but the documented ones is a check that failed, never a flow and never a mistake.
    #[test]
    fn a_check_that_does_not_answer_is_no_mistake_of_the_project() {
        let gone = FlowProgram::at("/nowhere".into());
        let gone = gone.combine(&Files::default(), None, "p", TIME_LIMIT);
        assert!(gone.unwrap_err().contains("/nowhere"));
        for (script, says) in [
            ("import sys; sys.exit(2)", "ended with 2"),
            ("raise ValueError('no')", "names none"),
            ("print('no')", "cannot be used"),
            ("print('{\"format\": 99}')", "cannot be used"),
            (
                "import sys; print('{\"mistakes\": []}'); sys.exit(1)",
                "names none",
            ),
        ] {
            let failed = end_of(script).unwrap_err();
            assert!(failed.contains(says), "{script}: {failed}");
        }
    }

    #[test]
    fn a_check_gets_little_time_little_memory_and_no_environment() {
        let asked = Instant::now();
        let failed = end_of("import time; time.sleep(60)").unwrap_err();
        assert!(failed.contains("longer than 3.0 s"), "{failed}");
        // A start that has less time left gives it less.
        let (_dir, slow) = program("import time; time.sleep(60)");
        let little = Duration::from_millis(200);
        let failed = slow.combine(&Files::default(), None, "p", little);
        assert!(failed.unwrap_err().contains("longer than 0.2 s"));
        assert!(
            asked.elapsed() < Duration::from_secs(20),
            "{:?}",
            asked.elapsed()
        );
        let failed = end_of(
            "import os, sys\n\
             assert set(os.environ) <= {'LC_CTYPE'}, dict(os.environ)\n\
             try:\n    big = bytearray(512 << 20)\n\
             except MemoryError:\n    sys.exit(7)\n",
        );
        if cfg!(target_os = "linux") {
            assert!(
                failed.as_ref().unwrap_err().contains("ended with 7"),
                "{failed:?}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_files_are_laid_out_as_the_commit_has_them() {
        use std::os::unix::fs::PermissionsExt as _;
        let file = |executable| Entry::File {
            content: b"x".to_vec(),
            executable,
        };
        let entries = [
            ("a/run", file(true)),
            ("a/text", file(false)),
            ("a/link", Entry::Link),
            ("a/large", Entry::TooLarge(300 << 10)),
        ];
        let files = Files {
            commit: "c".to_owned(),
            entries: entries
                .into_iter()
                .map(|(p, e)| (p.to_owned(), e))
                .collect(),
        };
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("files");
        lay_out(&files, &root).unwrap();
        let mode = |name: &str| root.join(name).symlink_metadata().unwrap();
        assert_eq!(mode("a/run").permissions().mode() & 0o111, 0o111);
        assert_eq!(mode("a/text").permissions().mode() & 0o111, 0);
        assert!(mode("a/link").is_symlink());
        assert_eq!(mode("a/large").len(), 300 << 10);
    }
}
