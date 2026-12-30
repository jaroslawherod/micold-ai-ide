//! Token use (#3141): the launch note.

use std::path::Path;

use micold_core::platform::mcp::jsonrpc::ListScope;
use micold_core::sessions::token_use::estimate::is_code;
use micold_core::sessions::token_use::{LaunchNote, Owner, PartKind, Piece, Source, Thing};
use micold_daemon::platform::task_flows::FlowNames;
use micold_daemon::sessions::token_use::launch_note::{take, Launch};

/// Every file holds this, and no note may.
const SECRET: &str = "SECRET-TEXT";

fn put(dir: &Path, path: &str, text: &str) {
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn servers(names: &[&str]) -> String {
    let all: Vec<String> = names
        .iter()
        .map(|name| format!(r#""{name}":{{"command":"{SECRET}"}}"#))
        .collect();
    format!("{{\"mcpServers\":{{{}}}}}", all.join(","))
}

fn hooks(event: &str, matcher: &str) -> String {
    format!(
        r#"{{"hooks":{{"{event}":[{{"matcher":"{matcher}","hooks":[{{"type":"command","command":"{SECRET}"}}]}}]}}}}"#
    )
}

struct Dirs {
    root: tempfile::TempDir,
}

impl Dirs {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let at = root.path();
        for (path, text) in [
            ("repo/.claude/skills/build/SKILL.md", SECRET.to_owned()),
            ("repo/.claude/skills/both/SKILL.md", SECRET.to_owned()),
            ("repo/.claude/commands/ship.md", SECRET.to_owned()),
            ("repo/.claude/agents/reviewer.md", SECRET.to_owned()),
            ("repo/.claude/settings.json", hooks("PreToolUse", "Bash")),
            ("repo/.claude/settings.local.json", hooks("Stop", "")),
            ("repo/.mcp.json", servers(&["gh"])),
            ("other/.claude/skills/deploy/SKILL.md", SECRET.to_owned()),
            ("plugin/.mcp.json", servers(&["added"])),
            ("plugin/hooks/hooks.json", hooks("PostToolUse", "Edit")),
            ("plugin/skills/tests/SKILL.md", SECRET.to_owned()),
            ("user/skills/both/SKILL.md", SECRET.to_owned()),
            ("user/skills/mine/SKILL.md", SECRET.to_owned()),
            ("user/commands/note.md", SECRET.to_owned()),
            ("user/agents/reviewer.md", SECRET.to_owned()),
            ("user/agents/helper.md", SECRET.to_owned()),
            ("user/settings.json", hooks("SessionStart", "startup")),
            ("user/.claude.json", servers(&["own", "gh"])),
        ] {
            put(at, path, &text);
        }
        Self { root }
    }

    fn take(&self, pieces: &[(Owner, String)], tools: Option<ListScope>) -> LaunchNote {
        self.take_with(None, pieces, tools)
    }

    fn take_with(
        &self,
        flow: Option<&FlowNames>,
        pieces: &[(Owner, String)],
        tools: Option<ListScope>,
    ) -> LaunchNote {
        let at = self.root.path();
        take(&Launch {
            at: 7,
            conversation: "c-1",
            terminal: false,
            role: "worker",
            pieces,
            tools,
            cwd: &at.join("repo"),
            others: &[at.join("other")],
            plugin: Some(&at.join("plugin")),
            flow,
            user: Some(&at.join("user")),
            user_file: Some(&at.join("user/.claude.json")),
        })
    }
}

#[test]
fn a_launch_note_has_the_sizes_of_the_pieces_and_of_the_listed_tools() {
    let owner = Owner::new(Source::Micold, PartKind::RolePrompt, Thing::Other, "");
    let prose = format!("{SECRET} you are a worker");
    let code = "{}();=<>[]".to_owned();
    let pieces = [
        (owner.clone(), prose.clone()),
        (owner.clone(), code.clone()),
    ];
    let dirs = Dirs::new();
    let note = dirs.take(&pieces, Some(ListScope::Structured));
    assert_eq!(
        (
            note.at,
            note.conversation.as_str(),
            note.terminal,
            note.role.as_str()
        ),
        (7, "c-1", false, "worker")
    );
    let piece = |text: &str| Piece {
        owner: owner.clone(),
        bytes: text.len() as u64,
        code: is_code(text),
    };
    assert_eq!(note.pieces, [piece(&prose), piece(&code)]);
    assert!(!note.pieces[0].code && note.pieces[1].code);

    let listed = micold_core::platform::mcp::tools::list_result_with_prompt();
    let listed = listed["tools"].as_array().unwrap();
    assert_eq!(note.tools.len(), listed.len());
    for (size, tool) in note.tools.iter().zip(listed) {
        let mut tool = tool.clone();
        let name = format!("mcp__micold__{}", tool["name"].as_str().unwrap());
        tool["name"] = name.clone().into();
        assert_eq!(size.name, name);
        assert_eq!(size.bytes, tool.to_string().len() as u64);
    }
    let terminal = dirs.take(&[], Some(ListScope::Terminal));
    assert_eq!(terminal.tools.len() + 1, note.tools.len());
    assert!(dirs.take(&[], None).tools.is_empty());
}

#[test]
fn a_launch_note_says_whose_each_name_is_and_keeps_no_text() {
    use Source::{ClaudeCode as User, Harness as Project};
    let note = Dirs::new().take(&[], None);
    let names = |of: &std::collections::BTreeMap<String, Source>| {
        of.iter()
            .map(|(name, source)| (name.clone(), *source))
            .collect::<Vec<_>>()
    };
    let expected = |of: &[(&str, Source)]| {
        of.iter()
            .map(|(name, source)| ((*name).to_owned(), *source))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(&note.servers),
        expected(&[
            ("gh", Project),
            ("own", User),
            ("plugin_project-additions_added", Project),
        ])
    );
    // The user's own skill goes before the repository's, the repository's agent before the user's.
    assert_eq!(
        names(&note.skills),
        expected(&[
            ("both", User),
            ("build", Project),
            ("deploy", Project),
            ("mine", User),
            ("note", User),
            ("project-additions:tests", Project),
            ("ship", Project),
        ])
    );
    assert_eq!(
        names(&note.agents),
        expected(&[("helper", User), ("reviewer", Project)])
    );
    assert_eq!(
        names(&note.hooks),
        expected(&[
            ("PostToolUse:Edit", Project),
            ("PreToolUse:Bash", Project),
            ("SessionStart:startup", User),
            ("Stop", Project),
        ])
    );
    let text = serde_json::to_string(&note).unwrap();
    assert!(!text.contains(SECRET), "{text}");
}

#[test]
fn a_launch_note_names_what_the_tasks_flow_passes() {
    let names = |name: &str, source| [(name.to_owned(), source)].into();
    let flow = FlowNames {
        skills: names("task-flow:house-style", Source::Harness),
        agents: names("flow-review", Source::Micold),
    };
    let note = Dirs::new().take_with(Some(&flow), &[], None);
    assert_eq!(note.skills["task-flow:house-style"], Source::Harness);
    assert_eq!(note.agents["flow-review"], Source::Micold);
    assert_eq!(note.agents["reviewer"], Source::Harness);
}

/// T027: the state file and the collector.
mod collector {
    use std::collections::BTreeMap;
    use std::io::Write;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicI64, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use micold_core::sessions::token_use::transcript::time_ms;
    use micold_core::sessions::token_use::{Incomplete, Kinds, LaunchNote, UseBatch, UseRecord};
    use micold_daemon::sessions::token_use::collector::{Collector, Handle, Outbox, Setting, Tap};
    use micold_daemon::sessions::token_use::state::SessionFile;
    use serde_json::json;

    const SESSION: &str = "s1";
    const CONVERSATION: &str = "11111111-1111-1111-1111-111111111111";
    const OTHER: &str = "22222222-2222-2222-2222-222222222222";

    /// A second start of token use starts no second collector (#3141).
    #[tokio::test]
    async fn token_use_starts_once() {
        use micold_core::platform::settings::JsonFileSettingsStore;
        use micold_core::workspaces::store::JsonFileStore;
        use micold_daemon::platform::catalog::Catalog;
        use micold_daemon::platform::state::DaemonState;

        let dir = tempfile::tempdir().unwrap();
        let state = DaemonState::new(Catalog::load(
            Box::new(JsonFileStore::at(dir.path().join("projects.json"))),
            Box::new(JsonFileSettingsStore::at(dir.path().join("settings.json"))),
        ));
        let tasks = || {
            tokio::runtime::Handle::current()
                .metrics()
                .num_alive_tasks()
        };
        state.start_token_use(dir.path(), Duration::from_secs(60));
        let after_one = tasks();
        state.start_token_use(dir.path(), Duration::from_secs(60));
        assert_eq!(tasks(), after_one);
    }

    fn time(at: u32) -> String {
        format!("2026-12-29T10:00:{at:02}.000Z")
    }

    fn ms(at: u32) -> i64 {
        time_ms(&time(at)).unwrap()
    }

    fn prompt(at: u32) -> String {
        json!({"type": "user", "timestamp": time(at), "cwd": "/repo", "message": {"content": "go"}})
            .to_string()
    }

    fn answer(id: &str, at: u32, input: u64) -> String {
        json!({"type": "assistant", "timestamp": time(at), "message": {"id": id, "model": "m",
            "content": [], "usage": {"input_tokens": input, "output_tokens": 0}}})
        .to_string()
    }

    struct Stand {
        root: tempfile::TempDir,
        clock: Arc<AtomicI64>,
        outbox: Arc<Outbox>,
        collector: Collector,
    }

    impl Stand {
        fn new() -> Self {
            let root = tempfile::tempdir().unwrap();
            let clock = Arc::new(AtomicI64::new(ms(0)));
            let outbox = Arc::new(Outbox::default());
            let collector = Self::collector(root.path().into(), &clock, &outbox);
            Self {
                root,
                clock,
                outbox,
                collector,
            }
        }

        fn collector(root: PathBuf, clock: &Arc<AtomicI64>, outbox: &Arc<Outbox>) -> Collector {
            let clock = Arc::clone(clock);
            let setting = Setting {
                dir: root.join("token-use"),
                home: "/home/u".into(),
                mask: Box::default_mask(),
                clock: Box::new(move || clock.load(Ordering::SeqCst)),
            };
            Collector::new(setting, Arc::clone(outbox))
        }

        /// A new collector over the same files, as after a restart.
        fn restart(&mut self) {
            // Later than every line the test wrote.
            self.clock.fetch_add(30_000, Ordering::SeqCst);
            self.outbox = Arc::new(Outbox::default());
            self.collector = Self::collector(self.root.path().into(), &self.clock, &self.outbox);
        }

        fn state_dir(&self) -> PathBuf {
            self.root.path().join("token-use")
        }

        fn file(&self) -> SessionFile {
            SessionFile::load(&self.state_dir(), SESSION)
        }

        fn dir(&self) -> PathBuf {
            self.root.path().join("config/projects/-repo")
        }

        fn append(&self, path: &str, text: &str) {
            let path = self.dir().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .unwrap();
            file.write_all(text.as_bytes()).unwrap();
        }

        fn lines(&self, conversation: &str, lines: &[String]) {
            for line in lines {
                self.append(&format!("{conversation}.jsonl"), &format!("{line}\n"));
            }
        }

        fn launch(&mut self, at: u32) {
            let note = LaunchNote {
                at: ms(at),
                conversation: CONVERSATION.into(),
                ..LaunchNote::default()
            };
            self.collector.tap(Tap::Launch {
                session: SESSION.into(),
                note: Box::new(note),
                cwd: "/repo".into(),
                config_dir: self.root.path().join("config"),
                project: Some("local:/repo".into()),
            });
        }

        fn result(&mut self, at: u32, input: u64) {
            let kinds = Kinds {
                input,
                ..Kinds::default()
            };
            self.collector.tap(Tap::Reading {
                session: SESSION.into(),
                at: ms(at),
                usage: BTreeMap::from([("m".to_owned(), kinds)]),
            });
        }

        fn gone(&mut self, at: u32) {
            self.collector.tap(Tap::Gone {
                session: SESSION.into(),
                at: ms(at),
            });
        }

        /// Takes a look and gives what it handed out, confirming nothing.
        fn look(&mut self) -> Vec<UseBatch> {
            self.clock.fetch_add(1_000, Ordering::SeqCst);
            self.collector.look();
            let mut all = Vec::new();
            while let Some(batch) = self.outbox.front() {
                all.push(batch);
                self.outbox.confirm();
            }
            all
        }
    }

    trait DefaultMask {
        fn default_mask() -> Box<dyn Fn() -> micold_core::sessions::secret_mask::SecretMask + Send>;
    }

    impl DefaultMask for Box<dyn Fn() -> micold_core::sessions::secret_mask::SecretMask + Send> {
        fn default_mask() -> Self {
            Box::new(Default::default)
        }
    }

    fn requests(batches: &[UseBatch]) -> Vec<UseRecord> {
        batches.iter().flat_map(|b| b.requests.clone()).collect()
    }

    fn inputs(batches: &[UseBatch]) -> Vec<(String, u64)> {
        requests(batches)
            .iter()
            .map(|r| (r.id.clone(), r.kinds.input))
            .collect()
    }

    #[test]
    fn the_state_file_is_written_whole_and_a_damaged_one_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(SessionFile::load(dir.path(), "a"), SessionFile::default());
        let file = SessionFile {
            terminal: true,
            stored: ["msg_1".to_owned()].into(),
            ..SessionFile::default()
        };
        file.save(dir.path(), "a").unwrap();
        assert_eq!(SessionFile::load(dir.path(), "a"), file);
        assert_eq!(SessionFile::sessions(dir.path()), ["a"]);
        let names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["a.json"]);
        std::fs::write(dir.path().join("a.json"), "{\"terminal\":").unwrap();
        assert_eq!(SessionFile::load(dir.path(), "a"), SessionFile::default());
    }

    #[test]
    fn the_excess_is_noted_before_a_record_is_handed_out() {
        let mut stand = Stand::new();
        stand.launch(1);
        assert!(stand.file().excess.contains_key(CONVERSATION), "empty note");
        stand.lines(CONVERSATION, &[prompt(2), answer("a", 3, 100)]);
        stand.result(4, 130);
        stand.clock.fetch_add(1_000, Ordering::SeqCst);
        stand.collector.look();
        let batch = stand.outbox.front().unwrap();
        assert_eq!(inputs(std::slice::from_ref(&batch)), [("a".into(), 130)]);
        assert_eq!(batch.project.as_deref(), Some("local:/repo"));
        assert_eq!(batch.session, SESSION);
        assert_eq!(stand.file().excess[CONVERSATION].given.len(), 1);
    }

    #[test]
    fn a_result_is_read_before_the_next_turns_request_that_is_in_the_file_already() {
        let mut stand = Stand::new();
        stand.launch(1);
        stand.lines(
            CONVERSATION,
            &[
                prompt(2),
                answer("a", 3, 100),
                prompt(5),
                answer("b", 6, 40),
            ],
        );
        stand.result(4, 100);
        let first = stand.look();
        assert_eq!(inputs(&first), [("a".into(), 100)]);
        stand.result(7, 150);
        assert_eq!(inputs(&stand.look()), [("b".into(), 50)]);
    }

    #[test]
    fn a_file_that_grows_gives_each_request_once_and_a_half_line_waits() {
        let mut stand = Stand::new();
        stand.launch(1);
        stand.lines(CONVERSATION, &[prompt(2)]);
        let line = answer("a", 3, 100);
        let (head, tail) = line.split_at(20);
        stand.append(&format!("{CONVERSATION}.jsonl"), head);
        assert!(requests(&stand.look()).is_empty());
        stand.append(&format!("{CONVERSATION}.jsonl"), &format!("{tail}\n"));
        stand.result(4, 100);
        assert_eq!(inputs(&stand.look()), [("a".into(), 100)]);
        stand.lines(CONVERSATION, &[prompt(5), answer("b", 6, 10)]);
        stand.result(7, 110);
        assert_eq!(inputs(&stand.look()), [("b".into(), 10)]);
        assert!(stand.look().is_empty(), "nothing new");
    }

    #[test]
    fn a_subagent_file_found_late_is_read_once() {
        let mut stand = Stand::new();
        stand.launch(1);
        stand.lines(CONVERSATION, &[prompt(2), answer("a", 3, 100)]);
        stand.result(4, 100);
        stand.look();
        let subagents = format!("{CONVERSATION}/subagents");
        stand.append(
            &format!("{subagents}/agent-x.jsonl"),
            &format!("{}\n", answer("s", 5, 7)),
        );
        stand.append(
            &format!("{subagents}/agent-x.meta.json"),
            r#"{"agentType":"general-purpose","toolUseId":"toolu_1","finished":true}"#,
        );
        let found = stand.look();
        assert_eq!(inputs(&found), [("s".into(), 7)]);
        assert!(requests(&found)[0].subagent);
        assert!(stand.look().is_empty());
    }

    #[test]
    fn a_restarted_collector_gives_the_same_records_and_confirmed_ones_are_skipped() {
        let mut stand = Stand::new();
        stand.launch(1);
        stand.lines(CONVERSATION, &[prompt(2), answer("a", 3, 100)]);
        stand.result(4, 130);
        stand.clock.fetch_add(1_000, Ordering::SeqCst);
        stand.collector.look();
        let before = stand.outbox.front().unwrap();

        stand.restart();
        let again = stand.look();
        assert_eq!(
            requests(&again),
            before.requests,
            "not confirmed: sent again"
        );

        // The next look puts the confirmation in the file.
        stand.look();
        stand.restart();
        assert!(requests(&stand.look()).is_empty(), "confirmed: skipped");
    }

    #[test]
    fn a_state_that_was_lost_between_two_turns_counts_nothing_twice() {
        let mut stand = Stand::new();
        stand.launch(1);
        stand.lines(CONVERSATION, &[prompt(2), answer("a", 3, 100)]);
        stand.result(4, 130);
        stand.look();
        std::fs::remove_dir_all(stand.state_dir()).unwrap();
        stand.restart();
        stand.launch(5);
        stand.lines(CONVERSATION, &[prompt(6), answer("b", 7, 40)]);
        stand.result(8, 180);
        let after = stand.look();
        let b: Vec<_> = inputs(&after).into_iter().filter(|r| r.0 == "b").collect();
        assert_eq!(b, [("b".into(), 40)], "the first reading is the start");
        assert!(after.iter().any(|batch| batch.at_least));
    }

    #[test]
    fn a_process_that_went_without_a_cost_state_is_noted_before_the_next_launch() {
        let mut stand = Stand::new();
        stand.launch(1);
        stand.lines(CONVERSATION, &[prompt(2), answer("a", 3, 100)]);
        stand.gone(4);
        stand.look();
        assert!(stand.file().excess[CONVERSATION].restart);

        let mut stand = Stand::new();
        stand.launch(1);
        stand.lines(CONVERSATION, &[prompt(2), answer("a", 3, 100)]);
        stand.launch(9);
        stand.look();
        assert!(stand.file().excess[CONVERSATION].restart);
    }

    #[test]
    fn a_cleared_conversation_gets_an_empty_note_and_stays_listed() {
        let mut stand = Stand::new();
        stand.launch(1);
        stand.lines(CONVERSATION, &[prompt(2), answer("a", 3, 100)]);
        stand.clock.store(ms(4), Ordering::SeqCst);
        stand.collector.tap(Tap::Conversation {
            session: SESSION.into(),
            conversation: OTHER.into(),
        });
        let file = stand.file();
        assert!(file.excess.contains_key(OTHER));
        let ids: Vec<_> = file.conversations.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, [CONVERSATION, OTHER]);
        assert_eq!(
            inputs(&stand.look()),
            [("a".into(), 100)],
            "the old turn ended"
        );
        stand.lines(OTHER, &[prompt(5), answer("b", 6, 10)]);
        stand.result(7, 25);
        assert_eq!(inputs(&stand.look()), [("b".into(), 25)]);
    }

    /// A conversation forked from an older one of the daemon repeats its requests; an older file
    /// that grew since it was last looked at counts with what it has now.
    #[test]
    fn what_an_older_conversation_has_gives_no_record_again() {
        let mut stand = Stand::new();
        stand.launch(1);
        stand.lines(CONVERSATION, &[prompt(2), answer("a", 3, 100)]);
        stand.look();
        let clear = |stand: &mut Stand, to: &str| {
            stand.collector.tap(Tap::Conversation {
                session: SESSION.into(),
                conversation: to.into(),
            });
        };
        let third = "00000000-0000-4000-8000-000000000003";
        std::thread::sleep(Duration::from_millis(20));
        stand.lines(OTHER, &[prompt(4), answer("a", 3, 100), answer("b", 5, 10)]);
        clear(&mut stand, OTHER);
        stand.look();
        stand.lines(CONVERSATION, &[answer("c", 6, 1)]);
        stand.look();
        std::thread::sleep(Duration::from_millis(20));
        stand.lines(third, &[prompt(7), answer("c", 6, 1), answer("d", 8, 2)]);
        clear(&mut stand, third);
        stand.gone(9);
        let ids: Vec<String> = requests(&stand.look()).into_iter().map(|r| r.id).collect();
        assert!(
            !ids.contains(&"a".to_owned()) && !ids.contains(&"c".to_owned()),
            "{ids:?}"
        );
        assert!(ids.contains(&"d".to_owned()), "{ids:?}");
    }

    #[test]
    fn a_session_of_another_cli_is_said_once() {
        let mut stand = Stand::new();
        let other = || Tap::OtherCli {
            session: SESSION.into(),
            terminal: false,
            project: None,
        };
        stand.collector.tap(other());
        let first = stand.look();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].incomplete, Some(Incomplete::OtherCli));
        assert!(first[0].requests.is_empty());
        stand.collector.tap(other());
        assert!(stand.look().is_empty());
        stand.restart();
        assert!(stand.look().is_empty());
    }

    fn idle() -> Tap {
        Tap::Idle {
            session: SESSION.into(),
            at: ms(4),
        }
    }

    #[tokio::test]
    async fn a_turns_end_wakes_the_collector_and_a_full_channel_delays_nothing() {
        let stand = Stand::new();
        let setting = Setting {
            dir: stand.state_dir(),
            home: "/home/u".into(),
            mask: Box::default_mask(),
            clock: Box::new(|| ms(20)),
        };
        let handle = Handle::start(setting, Duration::from_secs(600));
        // No task runs between these: the channel is full long before the last.
        let started = Instant::now();
        for _ in 0..5_000 {
            handle.tap(idle());
        }
        assert!(started.elapsed() < Duration::from_secs(1));
        tokio::time::sleep(Duration::from_millis(100)).await;

        let note = LaunchNote {
            at: ms(1),
            conversation: CONVERSATION.into(),
            ..LaunchNote::default()
        };
        handle.tap(Tap::Launch {
            session: SESSION.into(),
            note: Box::new(note),
            cwd: "/repo".into(),
            config_dir: stand.root.path().join("config"),
            project: None,
        });
        stand.lines(CONVERSATION, &[prompt(2), answer("a", 3, 100)]);
        let woken = Instant::now();
        handle.tap(Tap::Reading {
            session: SESSION.into(),
            at: ms(4),
            usage: BTreeMap::new(),
        });
        while handle.outbox().front().is_none() {
            assert!(woken.elapsed() < Duration::from_secs(10), "no look");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(woken.elapsed() >= Duration::from_millis(900), "after 1 s");
    }
}

/// T031: `token-use-check`.
mod check {
    use std::path::{Path, PathBuf};

    use micold_core::sessions::token_use::estimate::median_difference;
    use micold_core::sessions::token_use::Step;
    use micold_daemon::sessions::token_use::check::check;
    use serde_json::{json, Value};

    /// A copy of a recorded conversation alone, with the subagents when they are its own.
    fn alone(name: &str, subagents: bool) -> (tempfile::TempDir, PathBuf) {
        let from =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../micold-core/tests/fixtures/transcripts");
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(name);
        std::fs::copy(from.join(name), &file).unwrap();
        if subagents {
            std::fs::create_dir(dir.path().join("subagents")).unwrap();
            for entry in std::fs::read_dir(from.join("subagents")).unwrap() {
                let entry = entry.unwrap();
                let to = dir.path().join("subagents").join(entry.file_name());
                std::fs::copy(entry.path(), to).unwrap();
            }
        }
        (dir, file)
    }

    fn figures(totals: &Value) -> [u64; 4] {
        let of = |key: &str| totals[key].as_u64().unwrap();
        [
            of("input"),
            of("write_5m") + of("write_1h"),
            of("read"),
            of("output"),
        ]
    }

    #[test]
    fn the_totals_of_the_recorded_conversations_are_those_of_their_readme() {
        for (name, subagents, expected) in [
            ("compact.jsonl", false, [12, 1200, 90051, 4012]),
            ("fork.jsonl", false, [6, 1300, 45505, 2013]),
            ("tool-reference.jsonl", false, [6, 300, 45359, 2003]),
            (
                "tools-subagent-resume.jsonl",
                true,
                [18 + 6, 2700 + 900, 151233 + 24006, 6027 + 2009],
            ),
        ] {
            let (_dir, file) = alone(name, subagents);
            let out = check(&file, false).unwrap();
            assert_eq!(figures(&out["totals"]), expected, "{name}");
            for by in ["sources", "parts"] {
                let sum: u64 = out[by]
                    .as_object()
                    .unwrap()
                    .values()
                    .flat_map(figures)
                    .sum();
                assert_eq!(sum, expected.iter().sum::<u64>(), "{name} {by}");
            }

            let sizes = check(&file, true).unwrap();
            assert_eq!(sizes["v"], 1);
            let steps: Vec<Step> = serde_json::from_value(sizes["steps"].clone()).unwrap();
            assert!(!steps.is_empty());
            assert_eq!(out["median_difference"], json!(median_difference(&steps)));
        }
    }

    #[test]
    fn no_text_of_the_file_is_in_either_output() {
        const MARK: &str = "MARKER-7f3a";
        let at = "2026-12-29T10:00:00.000Z";
        let usage = json!({"input_tokens": 500, "output_tokens": 20});
        let lines = [
            json!({"type": "user", "timestamp": at, "cwd": "/repo", "message": {"content": MARK}}),
            json!({"type": "attachment", "timestamp": at, "attachment": {"type": "instructions",
                "files": [{"path": "/repo/a.md", "type": "Project", "content": MARK}]}}),
            json!({"type": "assistant", "timestamp": at, "message": {"id": "a", "model": "m",
                "usage": usage, "content": [{"type": "text", "text": MARK},
                {"type": "tool_use", "id": "t", "name": "Bash",
                    "input": {"command": format!("cat {MARK}")}}]}}),
            json!({"type": "user", "timestamp": at, "message": {"content":
                [{"type": "tool_result", "tool_use_id": "t", "content": MARK}]}}),
            json!({"type": "assistant", "timestamp": at, "message": {"id": "b", "model": "m",
                "usage": {"input_tokens": 700, "output_tokens": 5},
                "content": [{"type": "text", "text": MARK}]}}),
        ];
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("c.jsonl");
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        std::fs::write(&file, text).unwrap();
        for sizes in [false, true] {
            let out = check(&file, sizes).unwrap().to_string();
            assert!(!out.contains(MARK), "{out}");
        }
    }
}

/// T042, daemon side: what is left is handed over before the instance goes (FR-003).
mod drain {
    use std::time::Duration;

    use micold_core::sessions::token_use::LaunchNote;
    use micold_daemon::sessions::token_use::collector::{Handle, Setting, Tap};

    const CONVERSATION: &str = "33333333-3333-3333-3333-333333333333";

    /// A collector that has one turn with a request and no end of it.
    fn open_turn() -> (tempfile::TempDir, Handle) {
        let root = tempfile::tempdir().unwrap();
        let projects = root.path().join("config/projects/-repo");
        std::fs::create_dir_all(&projects).unwrap();
        let handle = Handle::start(
            Setting {
                dir: root.path().join("token-use"),
                home: "/home/u".into(),
                mask: Box::new(Default::default),
                clock: Box::new(|| i64::MAX / 2),
            },
            Duration::from_secs(600),
        );
        handle.tap(Tap::Launch {
            session: "s".into(),
            note: Box::new(LaunchNote {
                at: 1,
                conversation: CONVERSATION.into(),
                terminal: true,
                ..LaunchNote::default()
            }),
            cwd: "/repo".into(),
            config_dir: root.path().join("config"),
            project: None,
        });
        let lines = concat!(
            r#"{"type":"user","timestamp":"2026-12-29T10:00:00.000Z","message":{"content":"go"}}"#,
            "\n",
            r#"{"type":"assistant","timestamp":"2026-12-29T10:00:01.000Z","message":{"id":"a","model":"m","content":[],"usage":{"input_tokens":5,"output_tokens":1}}}"#,
            "\n",
        );
        std::fs::write(projects.join(format!("{CONVERSATION}.jsonl")), lines).unwrap();
        (root, handle)
    }

    #[tokio::test]
    async fn a_turn_without_a_process_is_closed_and_sent() {
        let (_root, handle) = open_turn();
        let outbox = handle.outbox().clone();
        let stored = tokio::spawn(async move {
            let batch = outbox.next().await;
            outbox.confirm();
            batch.requests.len()
        });
        let left = handle.drain(Vec::new(), Duration::from_secs(30)).await;
        assert_eq!(left, 0);
        assert_eq!(stored.await.unwrap(), 1);
    }

    #[tokio::test]
    async fn what_is_not_confirmed_in_time_is_left() {
        let (_root, handle) = open_turn();
        let left = handle.drain(Vec::new(), Duration::from_millis(500)).await;
        assert_eq!(left, 1);
    }

    #[tokio::test]
    async fn the_turn_of_a_running_session_stays_open() {
        let (_root, handle) = open_turn();
        let left = handle
            .drain(vec!["s".into()], Duration::from_millis(500))
            .await;
        assert_eq!(left, 0);
        assert!(handle.outbox().front().is_none());
    }
}

/// T045: the stand-in writes a transcript the collector reads.
#[cfg(unix)]
mod stand_in {
    use std::process::{Command, Stdio};
    use std::time::Duration;

    use micold_core::sessions::token_use::LaunchNote;
    use micold_daemon::sessions::token_use::collector::{unix_ms, Handle, Setting, Tap};

    const CONVERSATION: &str = "44444444-4444-4444-4444-444444444444";

    #[tokio::test]
    async fn the_transcript_the_stand_in_writes_is_read() {
        let root = tempfile::tempdir().unwrap();
        let (cwd, config) = (root.path().join("repo"), root.path().join("config"));
        std::fs::create_dir_all(&cwd).unwrap();
        let prepared = root.path().join("turn.jsonl");
        std::fs::write(
            &prepared,
            concat!(
                r#"{"type":"user","timestamp":"__NOW__","sessionId":"__SESSION__","message":{"content":"go"}}"#,
                "\n",
                r#"{"type":"assistant","timestamp":"__NOW__","sessionId":"__SESSION__","message":{"id":"msg_1","model":"m","content":[],"usage":{"input_tokens":7,"output_tokens":3}}}"#,
                "\n",
                r#"{"type":"result","subtype":"success","is_error":false,"modelUsage":{"m":{"inputTokens":9,"outputTokens":3}}}"#,
                "\n",
            ),
        )
        .unwrap();
        std::fs::write(
            cwd.join(".fake-stream"),
            format!("transcript {}\nexit 0\n", prepared.display()),
        )
        .unwrap();
        let handle = Handle::start(
            Setting {
                dir: root.path().join("token-use"),
                home: "/home/u".into(),
                mask: Box::new(Default::default),
                clock: Box::new(unix_ms),
            },
            Duration::from_secs(600),
        );
        handle.tap(Tap::Launch {
            session: "s".into(),
            note: Box::new(LaunchNote {
                at: unix_ms(),
                conversation: CONVERSATION.into(),
                ..LaunchNote::default()
            }),
            cwd: cwd.canonicalize().unwrap(),
            config_dir: config.clone(),
            project: None,
        });
        let dir = tokio::task::spawn_blocking(crate::structured_support::stand_in_dir)
            .await
            .unwrap();
        let output = Command::new(dir.join("claude"))
            .args(["--session-id", CONVERSATION])
            .current_dir(&cwd)
            .env("CLAUDE_CONFIG_DIR", &config)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let printed = String::from_utf8(output.stdout).unwrap();
        let line = printed.lines().find(|l| l.contains("\"result\"")).unwrap();
        let result: serde_json::Value = serde_json::from_str(line).unwrap();
        handle.tap(Tap::Reading {
            session: "s".into(),
            at: unix_ms(),
            usage: micold_core::sessions::token_use::transcript::reading_usage(
                &result["modelUsage"],
            ),
        });
        let batch = tokio::time::timeout(Duration::from_secs(10), handle.outbox().next())
            .await
            .expect("the collector read it");
        assert_eq!(batch.requests.len(), 1);
        assert_eq!(batch.requests[0].kinds.input, 9);
    }
}
