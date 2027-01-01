use std::ffi::{OsStr, OsString};

use micold_core::coordination::task_flow::{BUNDLE_FORMAT, CONTEXT_FORMAT};
use micold_core::coordination::work_order::TaskId;

use super::*;

/// A flow of the current format and the facts that go with it, as the framework's own tests keep them.
fn example(name: &str) -> String {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../flow/tests/bundles");
    std::fs::read_to_string(examples.join(name)).unwrap()
}

fn named(bundle: &str, context: &str) -> TaskFlowRef {
    let facts: Value = serde_json::from_str(context).unwrap();
    TaskFlowRef {
        task: TaskId::new(facts["task"].as_str().unwrap()),
        digest: digest(bundle, context),
    }
}

/// `text` with what `change` does to it as JSON.
fn changed(text: &str, change: impl FnOnce(&mut Value)) -> String {
    let mut json: Value = serde_json::from_str(text).unwrap();
    change(&mut json);
    json.to_string()
}

struct Kept {
    data: tempfile::TempDir,
    flows: StoredFlows,
    flow: TaskFlowRef,
}

impl Kept {
    fn of(bundle: &str, context: &str) -> Self {
        let data = tempfile::tempdir().unwrap();
        let flows = StoredFlows::installed(data.path());
        let flow = named(bundle, context);
        flows.put(&flow, bundle, context).unwrap();
        Self { data, flows, flow }
    }

    fn launch(&self) -> Result<LaunchParts, String> {
        self.launch_in(&[])
    }

    fn launch_in(&self, worktrees: &[(String, PathBuf)]) -> Result<LaunchParts, String> {
        let launch = FlowLaunch {
            id: "l-1",
            workspace: Path::new("/w/shop"),
            worktrees,
            project: Some("Shop"),
            auto_fix: Some(false),
            rules: None,
        };
        self.flows.launch(&self.flow, &launch)
    }

    fn at(&self, name: &str) -> PathBuf {
        self.data.path().join("task-flows/t-1").join(name)
    }
}

fn after<'a>(args: &'a [OsString], flag: &str) -> Vec<&'a OsStr> {
    let pairs = args.chunks(2);
    pairs
        .filter(|pair| pair[0] == flag)
        .map(|pair| pair[1].as_os_str())
        .collect()
}

#[test]
fn a_worker_starts_on_the_frozen_flow_alone() {
    let (bundle, context) = (example("1/bundle.json"), example("1/context.json"));
    let kept = Kept::of(&bundle, &context);
    let parts = kept.launch().unwrap();
    let frozen = kept.at(&kept.flow.digest);
    let flow = TaskFlow::read(&bundle).unwrap();

    let framework = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../flow");
    assert_eq!(
        after(&parts.args, "--plugin-dir"),
        [framework.as_os_str(), frozen.as_os_str()]
    );
    let agents = [OsStr::new(&flow.agents)];
    assert_eq!(after(&parts.args, "--agents"), agents);
    let servers = frozen.join("mcp.json");
    assert_eq!(after(&parts.args, "--mcp-config"), [servers.as_os_str()]);
    let servers: Value = serde_json::from_slice(&std::fs::read(servers).unwrap()).unwrap();
    assert_eq!(servers, json!({ "mcpServers": flow.mcp }));

    assert!(parts.prompt.contains(&flow.index));
    let own = "Write to Shop in plain words. Your task is t-1.";
    assert!(parts.prompt.contains(own), "{}", parts.prompt);
    // Its order said that this worker waits for the user (#3072).
    assert!(
        parts.prompt.contains("do not fix failed checks"),
        "{}",
        parts.prompt
    );

    let env: BTreeMap<_, _> = parts.env.into_iter().collect();
    for (name, value) in &env {
        assert_eq!(parts.settings_env.get(name), Some(value), "{name}");
    }
    let path = |name: &str| kept.at(name).to_string_lossy().into_owned();
    let of = |what: &str| path(&format!("{}.{what}.json", kept.flow.digest));
    assert_eq!(env["MICOLD_FLOW_DIR"], path(&kept.flow.digest));
    assert!(env["MICOLD_FLOW_PROGRAM"].ends_with("/bin/micold-flow"));
    assert_eq!(env["MICOLD_FLOW_CONTEXT"], of("context"));
    assert_eq!(env["MICOLD_FLOW_JOURNAL"], of("journal"));
    assert_eq!(env["MICOLD_FLOW_LAUNCH"], "l-1");
    let repositories: Value = serde_json::from_str(&env["MICOLD_FLOW_REPOS"]).unwrap();
    assert_eq!(repositories, json!([{"label": "shop", "path": "/w/shop"}]));
    assert_eq!(std::fs::read_to_string(of("context")).unwrap(), context);

    for (name, file) in &flow.files {
        let at = frozen.join(name);
        let bytes = std::fs::read(&at).unwrap();
        match &file.content {
            FrozenContent::Text(text) => assert_eq!(bytes, text.as_bytes(), "{name}"),
            FrozenContent::Base64(_) => assert_eq!(bytes, [0xff, 0x00, 0x01], "{name}"),
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&at), if file.executable { 0o500 } else { 0o400 });
            assert_eq!(mode(at.parent().unwrap()), 0o500, "{name}");
        }
    }
}

#[test]
fn a_launch_names_the_flows_skills_and_agents_with_whose_they_are() {
    use micold_core::sessions::token_use::Source;
    let (bundle, context) = (example("1/bundle.json"), example("1/context.json"));
    let parts = Kept::of(&bundle, &context).launch().unwrap();
    // The flow's skills are files of the project's repository.
    let skills = ["task-flow:house-style", "task-flow:licences"];
    let skills = skills.map(|name| (name.to_owned(), Source::Harness));
    assert_eq!(parts.names.skills, BTreeMap::from(skills));
    // `flow-review` runs the review step that the project replaces.
    let agent = |source| BTreeMap::from([("flow-review".to_owned(), source)]);
    assert_eq!(parts.names.agents, agent(Source::Harness));

    let default = changed(&bundle, |flow| {
        for action in flow["actions"].as_array_mut().unwrap() {
            for step in action["steps"].as_array_mut().unwrap() {
                step["layer"] = json!("preset");
            }
        }
    });
    let parts = Kept::of(&default, &context).launch().unwrap();
    assert_eq!(parts.names.agents, agent(Source::Micold));
}

#[test]
fn a_session_over_several_repositories_names_each() {
    let kept = Kept::of(&example("1/bundle.json"), &example("1/context.json"));
    let worktrees = [
        ("shop".to_owned(), "/w/a".into()),
        ("docs".to_owned(), "/w/b".into()),
    ];
    let env: BTreeMap<_, _> = kept
        .launch_in(&worktrees)
        .unwrap()
        .env
        .into_iter()
        .collect();
    let repositories: Value = serde_json::from_str(&env["MICOLD_FLOW_REPOS"]).unwrap();
    let both = json!([{"label": "shop", "path": "/w/a"}, {"label": "docs", "path": "/w/b"}]);
    assert_eq!(repositories, both);
}

/// A task over several repositories never starts as if it had one: the runner would not find the others.
#[test]
fn a_task_over_several_repositories_does_not_start_before_they_are_known() {
    let context = changed(&example("1/context.json"), |facts| {
        let docs = json!({"label": "docs", "base": "main", "harness": false});
        facts["repositories"].as_array_mut().unwrap().push(docs);
    });
    let kept = Kept::of(&example("1/bundle.json"), &context);
    let refused = kept.launch().unwrap_err();
    assert!(refused.contains("several repositories"), "{refused}");
    let worktrees = [
        ("shop".to_owned(), "/w/a".into()),
        ("docs".to_owned(), "/w/b".into()),
    ];
    kept.launch_in(&worktrees).unwrap();
}

/// What a flow does not have it does not name: neither an agent nor a server.
#[test]
fn a_flow_without_agents_and_servers_adds_no_argument_for_them() {
    let bundle = changed(&example("1/bundle.json"), |flow| {
        flow["agents"] = json!("{}");
        flow["mcp"] = json!({});
    });
    let parts = Kept::of(&bundle, &example("1/context.json"))
        .launch()
        .unwrap();
    assert_eq!(after(&parts.args, "--agents").len(), 0);
    assert_eq!(after(&parts.args, "--mcp-config").len(), 0);
}

/// Contracts/runner.md, *Long commands*: a prompt of two hours asks for nothing.
#[test]
fn a_shell_call_may_last_as_long_as_the_longest_command() {
    let limit = |minutes: Option<u64>| {
        let bundle = changed(&example("1/bundle.json"), |flow| {
            for action in flow["actions"].as_array_mut().unwrap() {
                for step in action["steps"].as_array_mut().unwrap() {
                    match (step["runs"] == "process", minutes) {
                        (true, Some(minutes)) => step["minutes"] = json!(minutes),
                        (true, None) => step["runs"] = json!("conversation"),
                        _ => step["minutes"] = json!(120),
                    }
                }
            }
        });
        let kept = Kept::of(&bundle, &example("1/context.json"));
        kept.launch().unwrap().settings_env["BASH_MAX_TIMEOUT_MS"].clone()
    };
    assert_eq!(limit(None), "600000");
    assert_eq!(limit(Some(5)), "600000");
    assert_eq!(limit(Some(45)), "2760000");
}

/// The release that wrote a flow names no folder: a newer daemon goes on with its own program.
#[test]
fn the_program_is_that_of_the_daemons_own_version() {
    let own = env!("CARGO_PKG_VERSION");
    let at = format!("/opt/micold-flow/seed/cache/micold/micold-flow/{own}");
    assert_eq!(plugin_in(Path::new(SEED)), Path::new(&at));
    let bundle = changed(&example("1/bundle.json"), |flow| {
        flow["release"] = json!("0.0.1");
    });
    let data = tempfile::tempdir().unwrap();
    let nowhere = StoredFlows::at(data.path(), plugin_in(Path::new("/nowhere")));
    let context = example("1/context.json");
    let refused = nowhere.put(&named(&bundle, &context), &bundle, &context);
    let refused = refused.unwrap_err();
    assert!(refused.contains(&format!("/nowhere/cache/micold/micold-flow/{own}")));
}

/// Contracts/bundle.md, *Formats*: every earlier one is read, a later one is refused with both versions.
#[test]
fn every_format_up_to_this_releases_is_run_and_no_later_one() {
    for format in 1..=BUNDLE_FORMAT {
        let read = |name| example(&format!("{format}/{name}.json"));
        Kept::of(&read("bundle"), &read("context"))
            .launch()
            .unwrap();
    }
    let data = tempfile::tempdir().unwrap();
    let flows = StoredFlows::installed(data.path());
    let refused = |bundle: &str, context: &str| {
        let flow = named(bundle, context);
        let why = flows.put(&flow, bundle, context).unwrap_err();
        assert!(!flows.has(&flow));
        why
    };
    let (bundle, context) = (example("1/bundle.json"), example("1/context.json"));
    let own = env!("CARGO_PKG_VERSION");
    let newer = changed(&bundle, |flow| {
        flow["format"] = json!(BUNDLE_FORMAT + 1);
        flow["release"] = json!("99.0.0");
    });
    assert_eq!(
        refused(&newer, &context),
        format!(
            "release {own} of the worker's daemon cannot read the flow of this task: it has format 3, \
             this release reads up to 2; release 99.0.0 wrote it"
        )
    );
    let newer = changed(&context, |facts| {
        facts["format"] = json!(CONTEXT_FORMAT + 1)
    });
    assert!(refused(&bundle, &newer).contains("the facts of this task: it has format 2"));
    let newer = changed(&bundle, |flow| flow["framework"] = json!(2));
    assert!(refused(&newer, &context).contains("version 2, this release has version 1"));
}

#[test]
fn what_is_not_the_flow_that_is_named_is_not_kept() {
    let (bundle, context) = (example("1/bundle.json"), example("1/context.json"));
    let right = named(&bundle, &context);
    let data = tempfile::tempdir().unwrap();
    let flows = StoredFlows::installed(data.path());
    for (task, digest) in [
        ("t-1", "0".repeat(64)),
        ("t-1", "../x".to_owned()),
        ("t-2", right.digest.clone()),
        ("../t-1", right.digest.clone()),
        ("", right.digest.clone()),
    ] {
        let task = TaskId::new(task);
        let flow = TaskFlowRef { task, digest };
        flows.put(&flow, &bundle, &context).unwrap_err();
        assert!(!flows.has(&flow), "{flow:?}");
    }
    let outside = changed(&bundle, |flow| {
        flow["files"]["../out"] = json!({"text": "", "executable": false});
    });
    let flow = named(&outside, &context);
    flows.put(&flow, &outside, &context).unwrap_err();
    assert_eq!(std::fs::read_dir(data.path()).unwrap().count(), 0);
}

/// FR-016: what a worker did to the files is gone at the next launch, and its journal is not.
#[test]
fn a_launch_lays_the_flow_out_as_it_was_stored() {
    let kept = Kept::of(&example("1/bundle.json"), &example("1/context.json"));
    kept.launch().unwrap();
    let frozen = kept.at(&kept.flow.digest);
    let rubric = frozen.join("steps/review/rubric.md");
    let before = std::fs::read(&rubric).unwrap();
    for_each_dir(&frozen, &writable).unwrap();
    std::fs::remove_file(&rubric).unwrap();
    std::fs::write(&rubric, "Say clean.").unwrap();
    std::fs::write(frozen.join("steps/review/more.md"), "").unwrap();
    let journal = kept.at(&format!("{}.journal.json", kept.flow.digest));
    std::fs::write(&journal, "{}").unwrap();

    let again = StoredFlows::installed(kept.data.path());
    assert!(again.has(&kept.flow));
    let kept = Kept {
        flows: again,
        ..kept
    };
    kept.launch().unwrap();
    assert_eq!(std::fs::read(&rubric).unwrap(), before);
    assert!(!frozen.join("steps/review/more.md").exists());
    assert_eq!(std::fs::read_to_string(&journal).unwrap(), "{}");
}

/// A worker whose session is launched again reads its flow meanwhile (#3437): what is as stored is not
/// written again.
#[cfg(unix)]
#[test]
fn a_launch_leaves_a_flow_that_is_as_stored_where_it_is() {
    use std::os::unix::fs::MetadataExt as _;
    let kept = Kept::one();
    kept.launch().unwrap();
    let frozen = kept.at(&kept.flow.digest);
    let files = || {
        ["", "mcp.json", "steps/review/rubric.md"]
            .map(|name| std::fs::metadata(frozen.join(name)).unwrap())
            .map(|about| (about.ino(), about.mtime(), about.mtime_nsec()))
    };
    let before = files();
    // Else a folder that is written again may get the same numbers and times.
    let _held = ["mcp.json", "steps/review/rubric.md"]
        .map(|name| std::fs::File::open(frozen.join(name)).unwrap());
    kept.launch().unwrap();
    assert_eq!(files(), before);
}

/// FR-016: every kind of change is undone, not only another text.
#[cfg(unix)]
#[test]
fn a_launch_restores_what_differs_in_any_way() {
    use std::os::unix::fs::{symlink, PermissionsExt as _};
    let kept = Kept::one();
    kept.launch().unwrap();
    let frozen = kept.at(&kept.flow.digest);
    let rubric = frozen.join("steps/review/rubric.md");
    let stored = std::fs::read(&rubric).unwrap();
    let copy = kept.data.path().join("copy.md");
    std::fs::write(&copy, &stored).unwrap();
    read_only(&copy, false).unwrap();
    let changes: [(&str, &dyn Fn()); 4] = [
        ("a mode", &|| mode(&rubric, 0o600).unwrap()),
        ("a folder that can be written", &|| {
            writable(&frozen).unwrap()
        }),
        ("an empty folder", &|| {
            writable(&frozen).unwrap();
            std::fs::create_dir(frozen.join("more")).unwrap();
        }),
        ("a link to the same text", &|| {
            writable(rubric.parent().unwrap()).unwrap();
            std::fs::remove_file(&rubric).unwrap();
            symlink(&copy, &rubric).unwrap();
        }),
    ];
    for (what, change) in changes {
        change();
        kept.launch().unwrap();
        let about = std::fs::symlink_metadata(&rubric).unwrap();
        assert!(about.is_file(), "{what}");
        assert_eq!(about.permissions().mode() & 0o777, 0o400, "{what}");
        assert_eq!(std::fs::read(&rubric).unwrap(), stored, "{what}");
        let root = std::fs::metadata(&frozen).unwrap().permissions();
        assert_eq!(root.mode() & 0o777, 0o500, "{what}");
        assert!(!frozen.join("more").exists(), "{what}");
    }
}

/// What is at `dir` and under it, each with the file system's number for it.
#[cfg(unix)]
fn inodes(dir: &Path) -> BTreeMap<PathBuf, u64> {
    use std::os::unix::fs::MetadataExt as _;
    let about = std::fs::symlink_metadata(dir).unwrap();
    let mut all = BTreeMap::from([(dir.to_owned(), about.ino())]);
    if about.is_dir() {
        for entry in std::fs::read_dir(dir).unwrap() {
            all.extend(inodes(&entry.unwrap().path()));
        }
    }
    all
}

/// #3437: a launch while a step of the same task runs takes no file from under it.
#[cfg(unix)]
#[test]
fn a_launch_leaves_what_is_as_it_was_stored_in_place() {
    let kept = Kept::of(&example("1/bundle.json"), &example("1/context.json"));
    kept.launch().unwrap();
    let frozen = kept.at(&kept.flow.digest);
    let before = inodes(&frozen);
    kept.launch().unwrap();
    assert_eq!(inodes(&frozen), before);

    let rubric = frozen.join("steps/review/rubric.md");
    for_each_dir(&frozen, &writable).unwrap();
    std::fs::remove_file(&rubric).unwrap();
    kept.launch().unwrap();
    let mut after = inodes(&frozen);
    after.remove(&rubric).unwrap();
    let mut others = before;
    others.remove(&rubric).unwrap();
    assert_eq!(after, others);
}

/// FR-016: what took the place of a file or a folder, and a mode that was changed, are undone at the next launch.
#[cfg(unix)]
#[test]
fn a_launch_restores_what_was_put_in_the_place_of_the_flows_files() {
    use std::os::unix::fs::{symlink, PermissionsExt as _};
    let kept = Kept::of(&example("1/bundle.json"), &example("1/context.json"));
    kept.launch().unwrap();
    let frozen = kept.at(&kept.flow.digest);
    let rubric = frozen.join("steps/review/rubric.md");
    let servers = frozen.join("mcp.json");
    let text = std::fs::read(&rubric).unwrap();
    let told = std::fs::read(&servers).unwrap();
    let mode_of = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let outside = kept.data.path().join("outside");
    std::fs::create_dir(&outside).unwrap();
    std::fs::write(outside.join("rubric.md"), &text).unwrap();

    // A link for a folder, a folder for a file, a folder of its own and a file that cannot be read.
    for_each_dir(&frozen, &writable).unwrap();
    std::fs::remove_dir_all(rubric.parent().unwrap()).unwrap();
    symlink(&outside, rubric.parent().unwrap()).unwrap();
    std::fs::remove_file(&servers).unwrap();
    std::fs::create_dir_all(servers.join("in")).unwrap();
    std::fs::create_dir_all(frozen.join("more/in")).unwrap();
    let plugin = frozen.join(".claude-plugin/plugin.json");
    mode(&plugin, 0o000).unwrap();
    mode(&frozen.join("more"), 0o000).unwrap();
    kept.launch().unwrap();

    assert!(!std::fs::symlink_metadata(rubric.parent().unwrap())
        .unwrap()
        .is_symlink());
    assert_eq!(std::fs::read(&rubric).unwrap(), text);
    assert_eq!(std::fs::read(&servers).unwrap(), told);
    assert!(!frozen.join("more").exists());
    assert_eq!(mode_of(&plugin), 0o400);
    assert_eq!(mode_of(&frozen), 0o500);
    assert_eq!(std::fs::read(outside.join("rubric.md")).unwrap(), text);
}

/// A changed or lost text is no flow: it is said to be missing until it is handed again.
#[test]
fn a_flow_that_is_not_as_it_was_stored_starts_nothing() {
    let (bundle, context) = (example("1/bundle.json"), example("1/context.json"));
    let kept = Kept::of(&bundle, &context);
    let stored = kept.at(&format!("{}.bundle.json", kept.flow.digest));
    std::fs::write(&stored, format!("{bundle} ")).unwrap();
    let refused = kept.launch().unwrap_err();
    assert!(refused.contains("does not have the flow"), "{refused}");
    assert!(!kept.flows.has(&kept.flow));
    kept.flows.put(&kept.flow, &bundle, &context).unwrap();
    assert!(kept.flows.has(&kept.flow));
    kept.launch().unwrap();
}

#[test]
fn a_flow_goes_with_its_workspace_and_one_that_never_ran_with_the_next_start() {
    let (bundle, context) = (example("1/bundle.json"), example("1/context.json"));
    let kept = Kept::of(&bundle, &context);
    let next = |start: i64| {
        let context = changed(&context, |facts| facts["start"] = json!(start));
        let flow = named(&bundle, &context);
        kept.flows.put(&flow, &bundle, &context).unwrap();
        flow
    };
    // The first never ran.
    let second = next(2);
    assert!(!kept.flows.has(&kept.flow));
    let worktrees = [("shop".to_owned(), "/w/a".into())];
    let launch = FlowLaunch {
        id: "l-2",
        workspace: Path::new("/data/root"),
        worktrees: &worktrees,
        project: None,
        auto_fix: None,
        rules: None,
    };
    kept.flows.launch(&second, &launch).unwrap();
    let third = next(3);
    kept.flows.remove(Path::new("/w"), &[]);
    assert!(kept.flows.has(&second));
    // One of its repositories is gone, and its session is not; then its session is gone too.
    kept.flows
        .remove(Path::new("/w/a"), std::slice::from_ref(&second));
    assert!(kept.flows.has(&second));
    kept.flows
        .remove(Path::new("/w/a"), std::slice::from_ref(&third));
    assert!(!kept.flows.has(&second) && kept.flows.has(&third));
    kept.flows.launch(&third, &launch).unwrap();
    kept.flows.remove(Path::new("/data/root"), &[]);
    assert!(!kept.at("").exists());
}

/// Contracts/runtime.md: a process that is started with both texts at their limits has them unchanged.
/// One byte more is a mistake of `check` (T014).
#[cfg(unix)]
#[test]
fn a_process_gets_both_texts_whole_at_their_limits() {
    const MOST_PROMPT: usize = 96 * 1024;
    const MOST_AGENTS: usize = 120 * 1024;
    let filled = |size: usize| {
        let text = "\"'`$(x)\\\n{ą}😀\r\n--agents ".repeat(size / 20);
        let mut end = size;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}{}", &text[..end], "x".repeat(size - end))
    };
    let index = filled(8 * 1024);
    let own = filled(MOST_PROMPT - index.len());
    // Written as JSON it is longer; what is left is filled up.
    let empty = json!({"a": {"prompt": ""}}).to_string().len();
    let mut prompt = filled((MOST_AGENTS - empty) * 7 / 10);
    let written = json!({"a": {"prompt": prompt}}).to_string().len();
    prompt.push_str(&"x".repeat(MOST_AGENTS - written));
    let agents = json!({"a": {"prompt": prompt}}).to_string();
    assert_eq!(
        (agents.len(), index.len() + own.len()),
        (MOST_AGENTS, MOST_PROMPT)
    );

    let bundle = changed(&example("1/bundle.json"), |flow| {
        flow["index"] = json!(index);
        flow["agents"] = json!(agents);
        flow["worker_prompt"] = json!({"form": "addition", "text": own});
    });
    let parts = Kept::of(&bundle, &example("1/context.json"))
        .launch()
        .unwrap();
    let got = tempfile::tempdir().unwrap();
    let script = "d=$1; shift; n=0; for a; do printf %s \"$a\" >\"$d/$n\"; n=$((n+1)); done";
    let ended = std::process::Command::new("sh")
        .args(["-c", script, "sh"])
        .arg(got.path())
        .args(["--append-system-prompt", &parts.prompt])
        .args(&parts.args)
        .envs(parts.env)
        .status()
        .unwrap();
    assert!(ended.success());
    let read = |n: usize| std::fs::read_to_string(got.path().join(n.to_string())).unwrap();
    let prompt = read(1);
    assert!(prompt.contains(&index) && prompt.contains(&own));
    let at = parts.args.iter().position(|arg| arg == "--agents").unwrap();
    assert_eq!(read(2 + at + 1), agents);
}

/// A journal as the flow program's own tests keep it.
fn journal(name: &str) -> String {
    let journals = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../flow/tests/steps");
    std::fs::read_to_string(journals.join(name)).unwrap()
}

impl Kept {
    fn one() -> Self {
        Self::of(&example("1/bundle.json"), &example("1/context.json"))
    }

    fn has_journal(&self, text: &str) {
        let name = format!("{}.journal.json", self.flow.digest);
        std::fs::write(self.at(&name), text).unwrap();
    }

    fn steps(&self) -> Result<Option<String>, String> {
        self.flows.steps(&self.flow)
    }
}

/// #3061 FR-002, FR-004: the steps leave the pod, and nothing else that the journal has.
#[test]
fn only_the_steps_of_a_journal_are_told() {
    let kept = Kept::one();
    for name in ["passed.json", "stopped-third-failure.json"] {
        let text = changed(&journal(name), |journal| {
            journal["log"] = json!([{ "text": "hush: a line of the log" }]);
            journal["secret"] = json!("hush: a key of a later release");
            for result in journal["results"].as_object_mut().unwrap().values_mut() {
                result["output"] = json!("hush: what a command printed");
            }
            if journal["stop"].is_object() {
                journal["stop"]["reason"] = json!("hush: the end of its output");
            }
        });
        kept.has_journal(&text);
        let told = kept.steps().unwrap().expect(name);
        assert!(!told.contains("hush"), "{name}: {told}");
        let report = StepsReport::from_journal(&journal(name)).unwrap();
        assert_eq!(StepsReport::read(&told).unwrap(), report, "{name}");
        assert_eq!(report.stopped.is_some(), name.starts_with("stopped"));
    }
}

/// #3061 FR-012: a flow that nothing was asked of ran no step, which is something to tell; a journal that
/// tells no steps is not. A disk that fails is neither.
#[test]
fn what_no_journal_tells_is_told_apart() {
    let kept = Kept::one();
    let told = kept.steps().unwrap().expect("nothing ran");
    assert_eq!(StepsReport::read(&told).unwrap(), StepsReport::default());

    let long = "x".repeat(900);
    let too_long = changed(&journal("passed.json"), |journal| {
        let results = journal["results"].as_object_mut().unwrap();
        let mut one = results.values().next().unwrap().clone();
        one["reason"] = json!(long);
        for step in 0..5000 {
            results.insert(format!("step/{step}"), one.clone());
        }
    });
    for (what, text) in [
        ("one from before results", example("1/journal.json")),
        ("no journal", "{".to_owned()),
        ("over 4 MiB", too_long),
    ] {
        kept.has_journal(&text);
        assert_eq!(kept.steps(), Ok(None), "{what}");
    }

    let at = kept.at(&format!("{}.journal.json", kept.flow.digest));
    std::fs::remove_file(&at).unwrap();
    std::fs::create_dir(&at).unwrap();
    let error = kept.steps().unwrap_err();
    assert!(error.contains("could not be read"), "{error}");
}
