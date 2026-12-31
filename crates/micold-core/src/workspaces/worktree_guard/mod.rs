//! The worktree session guard (feature 1210): decides whether a tool call of a launched session
//! targets a worktree that is not the session's own, so the daemon can deny it.
//!
//! Pure: no I/O beyond what [`PathFacts`] does, no daemon types. The daemon feeds it the session's
//! binding, the project's worktree list and the parsed `PreToolUse` payload, and turns a
//! [`GuardVerdict::Deny`] into the hook's deny body (`contracts/pretooluse-guard.md`).

pub mod paths;
pub mod shell;

use std::path::{Path, PathBuf};

use serde_json::Value;

use self::paths::{has_root, resolve, PathFacts, ResolvedPath};

/// The instruction every denial ends with (FR-003).
pub const DENY_MESSAGE: &str =
    "Do not work here; hand the work to a dedicated session with create_session.";

/// The static `permissions.deny` rules every launched session gets (FR-005): entering a worktree
/// and every `git worktree add` form. `create_worktree` is not listed (FR-006).
pub const DENY_RULES: [&str; 3] = [
    "EnterWorktree",
    "Bash(git worktree add:*)",
    "Bash(git * worktree add*)",
];

/// The denial for a command that adds a worktree.
const WORKTREE_ADD_MESSAGE: &str = "Blocked: git worktree add is not allowed in this session. \
    Create the worktree with the create_worktree tool, then hand the work to a dedicated session \
    with create_session.";

/// A worktree whose directory name starts with this is autopilot's prefetch worktree and is
/// reachable from any session (FR-007, research R5). Compared without regard to case.
pub const AUTOPILOT_PREFETCH_PREFIX: &str = "autopilot-prefetch";

/// The main checkout's shared build output directory, reachable from any session (FR-007).
pub const SHARED_BUILD_DIR: &str = "target-shared";

/// Where a session runs: its own worktree, the project root (a Default session), or unknown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionBinding {
    Worktree(PathBuf),
    Default(PathBuf),
    /// Cannot be determined: the guard fails open (FR-009).
    Unknown,
}

/// What a session's tool call does, as far as the guard judges it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolCall {
    /// `Edit`, `Write`, `MultiEdit` (`file_path`) or `NotebookEdit` (`notebook_path`).
    Edit { tool: String, path: String },
    /// `Bash`, judged from M2.
    Bash { command: String },
    /// Reads and every tool the guard does not judge.
    Other,
}

impl ToolCall {
    /// Parse a `PreToolUse` payload's `tool_name` and `tool_input`. `Err` carries the reason the
    /// payload cannot be judged, for the fail-open log (FR-009).
    pub fn from_payload(payload: &Value) -> Result<Self, String> {
        let name = payload
            .get("tool_name")
            .and_then(Value::as_str)
            .ok_or("the payload has no tool_name")?;
        let field = |key: &str| {
            payload
                .get("tool_input")
                .and_then(|input| input.get(key))
                .and_then(Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| format!("the {name} payload has no {key}"))
        };
        match name {
            "Edit" | "Write" | "MultiEdit" => Ok(Self::Edit {
                tool: name.to_owned(),
                path: field("file_path")?,
            }),
            "NotebookEdit" => Ok(Self::Edit {
                tool: name.to_owned(),
                path: field("notebook_path")?,
            }),
            "Bash" => Ok(Self::Bash {
                command: field("command")?,
            }),
            _ => Ok(Self::Other),
        }
    }
}

/// The payload's top-level `cwd`, if it has one.
pub fn payload_cwd(payload: &Value) -> Option<PathBuf> {
    payload
        .get("cwd")
        .and_then(Value::as_str)
        .filter(|cwd| !cwd.is_empty())
        .map(PathBuf::from)
}

/// Everything one decision needs.
#[derive(Debug, Clone)]
pub struct GuardInput {
    pub binding: SessionBinding,
    pub project_root: PathBuf,
    /// Every location git lists for the project, the root included. Empty means unknown.
    pub worktrees: Vec<PathBuf>,
    /// The payload's `cwd`, which relative targets are resolved against.
    pub session_cwd: PathBuf,
    pub tool: ToolCall,
}

/// The guard's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuardVerdict {
    Allow,
    /// Allowed because the call could not be judged; `reason` is for the log (FR-009).
    AllowUnknown {
        reason: String,
    },
    Deny {
        message: String,
        target: PathBuf,
    },
}

/// Decide one tool call (FR-002, FR-007, FR-009, FR-011, FR-015).
pub fn decide(input: &GuardInput, facts: &dyn PathFacts) -> GuardVerdict {
    let verdict = decide_call(input, facts);
    let GuardVerdict::Deny { message, target } = verdict else {
        return verdict;
    };
    let Some(own) = stuck_outside(input, facts) else {
        return GuardVerdict::Deny { message, target };
    };
    if matches!(&input.tool, ToolCall::Bash { command } if recovers(input, own, facts, command)) {
        return GuardVerdict::Allow;
    }
    let message = match quoted(own) {
        Some(own) => format!(
            "{message} Your shell is in another worktree: run `cd {own}` to return to your own."
        ),
        None => message,
    };
    GuardVerdict::Deny { message, target }
}

/// The session's own worktree, when the shell's working directory is one it may not use.
fn stuck_outside<'a>(input: &'a GuardInput, facts: &dyn PathFacts) -> Option<&'a Path> {
    let (SessionBinding::Worktree(own) | SessionBinding::Default(own)) = &input.binding else {
        return None;
    };
    let cwd = judge(input, own, facts, "Bash", &input.session_cwd);
    (!input.worktrees.is_empty() && matches!(cwd, GuardVerdict::Deny { .. }))
        .then_some(own.as_path())
}

/// `path` as one shell word, or `None` when it cannot be quoted simply.
fn quoted(path: &Path) -> Option<String> {
    let text = path.to_str()?;
    let plain = |c: char| c.is_alphanumeric() || "/._-+:@%,=".contains(c);
    if text.chars().all(plain) {
        Some(text.to_owned())
    } else if !text.contains('\'') {
        Some(format!("'{text}'"))
    } else if !text.contains(['"', '$', '`', '\\']) {
        Some(format!("\"{text}\""))
    } else {
        None
    }
}

/// Whether `command` takes the shell back to `own` and stays there (FR-015): `cd <own>`, then only
/// `&&`-chained commands whose every word resolves inside `own`.
fn recovers(input: &GuardInput, own: &Path, facts: &dyn PathFacts, command: &str) -> bool {
    if shell::adds_worktree(command) {
        return false;
    }
    let Some(chain) = shell::and_chain(command) else {
        return false;
    };
    let Some((first, rest)) = chain.split_first() else {
        return false;
    };
    let [cd, dir] = first.as_slice() else {
        return false;
    };
    let home = resolve(facts, own);
    // Absolute only: a relative `cd` starts in the other worktree and may follow `CDPATH`.
    if cd != "cd" || !has_root(Path::new(dir)) || resolve(facts, Path::new(dir)) != home {
        return false;
    }
    // A word's most specific worktree must be `own` itself, not one nested in it.
    let nested: Vec<ResolvedPath> = input
        .worktrees
        .iter()
        .map(|worktree| resolve(facts, worktree))
        .filter(|worktree| *worktree != home && home.contains(worktree))
        .collect();
    let inside = |path: &Path| {
        let path = resolve(facts, path);
        home.contains(&path) && !nested.iter().any(|worktree| worktree.contains(&path))
    };
    let mut running = own.to_path_buf();
    rest.iter().all(|words| {
        let changes = matches!(words[0].as_str(), "cd" | "pushd");
        // `-` and `popd` go back to the directory the shell is being recovered from; a `cd` behind a
        // wrapper (`builtin cd`) moves unseen; a word with a space or a shell character may be a
        // script (`bash -c '…'`), which is never read.
        if words.iter().any(|word| {
            word == "-"
                || word == "popd"
                || word.contains([' ', '\t', '\n', ';', '&', '|', '$', '`'])
        }) || words[1..]
            .iter()
            .any(|word| word == "cd" || word == "pushd")
            || (changes && (words.len() != 2 || words[1].starts_with('-')))
        {
            return false;
        }
        let contained = words.iter().all(|word| {
            let (name, value) = match word.split_once('=') {
                Some((name, value)) => (name, Some(value)),
                None => (word.as_str(), None),
            };
            let value_inside = value.is_none_or(|value| inside(&running.join(value)));
            if name.starts_with('-') {
                // A path attached to an option (`-C../b`) cannot be told from the option.
                !name.contains('/') && !name.contains("..") && value_inside
            } else {
                value_inside && inside(&running.join(word))
            }
        });
        if changes {
            running = running.join(&words[1]);
        }
        contained
    })
}

/// The verdict on the call itself, before the recovery rule.
fn decide_call(input: &GuardInput, facts: &dyn PathFacts) -> GuardVerdict {
    // Syntactic: needs neither the binding nor the worktree list, so it holds when they are unknown.
    if matches!(&input.tool, ToolCall::Bash { command } if shell::adds_worktree(command)) {
        return GuardVerdict::Deny {
            message: WORKTREE_ADD_MESSAGE.to_owned(),
            target: input.session_cwd.clone(),
        };
    }
    let own = match &input.binding {
        SessionBinding::Worktree(path) | SessionBinding::Default(path) => path,
        SessionBinding::Unknown => return unknown("the session's own worktree is not known"),
    };
    if input.worktrees.is_empty() {
        return unknown("the project's worktree list is not known");
    }
    match &input.tool {
        ToolCall::Edit { tool, path } => {
            let path = Path::new(path);
            let target = if has_root(path) {
                path.to_path_buf()
            } else {
                input.session_cwd.join(path)
            };
            judge(input, own, facts, tool, &target)
        }
        ToolCall::Bash { command } => shell::targets(command, &input.session_cwd)
            .iter()
            .map(|target| judge(input, own, facts, "Bash", target))
            .find(|verdict| matches!(verdict, GuardVerdict::Deny { .. }))
            .unwrap_or(GuardVerdict::Allow),
        ToolCall::Other => GuardVerdict::Allow,
    }
}

fn unknown(reason: &str) -> GuardVerdict {
    GuardVerdict::AllowUnknown {
        reason: reason.to_owned(),
    }
}

/// Judge one absolute `target` of `tool`: the most specific worktree containing it must be the
/// session's own, an allowlisted one, or none.
fn judge(
    input: &GuardInput,
    own: &Path,
    facts: &dyn PathFacts,
    tool: &str,
    target: &Path,
) -> GuardVerdict {
    let resolved = resolve(facts, target);
    let root = resolve(facts, &input.project_root);
    let own = resolve(facts, own);
    if root.join(SHARED_BUILD_DIR).contains(&resolved) {
        return GuardVerdict::Allow;
    }
    let mut candidates: Vec<ResolvedPath> = input
        .worktrees
        .iter()
        .map(|worktree| resolve(facts, worktree))
        .collect();
    candidates.push(root.clone());
    candidates.push(own.clone());
    let Some(best) = candidates
        .into_iter()
        .filter(|candidate| candidate.contains(&resolved))
        .max_by_key(ResolvedPath::depth)
    else {
        return GuardVerdict::Allow;
    };
    // A directory under the root's worktrees folder that git no longer lists is a removed
    // worktree: nothing to protect.
    let unlisted = best == root && root.join(".claude/worktrees").contains(&resolved);
    // Autopilot's prefetch worktree is a worktree, never the checkout itself, whatever it is named.
    let prefetch = best != root && is_prefetch(&best);
    if best == own || prefetch || unlisted {
        return GuardVerdict::Allow;
    }
    GuardVerdict::Deny {
        message: format!(
            "Blocked: {tool} targets {}, which is in another worktree. {DENY_MESSAGE}",
            target.display()
        ),
        target: target.to_path_buf(),
    }
}

fn is_prefetch(worktree: &ResolvedPath) -> bool {
    worktree
        .last()
        .is_some_and(|name| name.to_lowercase().starts_with(AUTOPILOT_PREFETCH_PREFIX))
}

#[cfg(test)]
mod tests {
    use super::paths::fake::FakeFacts;
    use super::*;
    use serde_json::json;

    const ROOT: &str = "/p/proj";
    const A: &str = "/p/proj/.claude/worktrees/a";
    const B: &str = "/p/proj/.claude/worktrees/b";

    fn input(binding: SessionBinding, path: &str) -> GuardInput {
        GuardInput {
            binding,
            project_root: ROOT.into(),
            worktrees: vec![ROOT.into(), A.into(), B.into()],
            session_cwd: A.into(),
            tool: ToolCall::Edit {
                tool: "Write".into(),
                path: path.into(),
            },
        }
    }

    fn in_a() -> SessionBinding {
        SessionBinding::Worktree(A.into())
    }

    fn default_session() -> SessionBinding {
        SessionBinding::Default(ROOT.into())
    }

    fn verdict(input: &GuardInput) -> GuardVerdict {
        decide(input, &FakeFacts::default())
    }

    fn denied(v: &GuardVerdict) -> bool {
        matches!(v, GuardVerdict::Deny { .. })
    }

    #[test]
    fn a_session_is_denied_in_another_worktree_naming_create_session() {
        let v = verdict(&input(in_a(), &format!("{B}/src/x.rs")));
        let GuardVerdict::Deny { message, target } = v else {
            panic!("expected a deny, got {v:?}");
        };
        assert!(message.contains("create_session"), "{message}");
        assert!(message.contains(&format!("{B}/src/x.rs")), "{message}");
        assert!(message.contains("Write"), "{message}");
        assert_eq!(target, PathBuf::from(format!("{B}/src/x.rs")));
    }

    #[test]
    fn a_session_is_allowed_in_its_own_worktree() {
        assert_eq!(
            verdict(&input(in_a(), &format!("{A}/src/x.rs"))),
            GuardVerdict::Allow
        );
        assert_eq!(
            verdict(&input(default_session(), &format!("{ROOT}/src/x.rs"))),
            GuardVerdict::Allow
        );
    }

    #[test]
    fn a_worktree_session_is_denied_in_the_project_root_outside_the_allowlist() {
        assert!(denied(&verdict(&input(
            in_a(),
            &format!("{ROOT}/src/x.rs")
        ))));
    }

    #[test]
    fn a_default_session_is_denied_in_any_worktree() {
        assert!(denied(&verdict(&input(
            default_session(),
            &format!("{A}/src/x.rs")
        ))));
    }

    #[test]
    fn a_removed_worktree_is_allowed() {
        let gone = format!("{ROOT}/.claude/worktrees/gone/x.rs");
        assert_eq!(verdict(&input(in_a(), &gone)), GuardVerdict::Allow);
        assert_eq!(
            verdict(&input(default_session(), &gone)),
            GuardVerdict::Allow
        );
    }

    #[test]
    fn a_path_outside_every_worktree_is_allowed() {
        assert_eq!(
            verdict(&input(in_a(), "/tmp/scratch.txt")),
            GuardVerdict::Allow
        );
    }

    #[test]
    fn an_unknown_binding_or_an_empty_list_fails_open_with_a_reason() {
        let unknown_binding = input(SessionBinding::Unknown, &format!("{B}/x"));
        assert!(matches!(
            verdict(&unknown_binding),
            GuardVerdict::AllowUnknown { .. }
        ));
        let mut no_list = input(in_a(), &format!("{B}/x"));
        no_list.worktrees.clear();
        assert!(matches!(
            verdict(&no_list),
            GuardVerdict::AllowUnknown { .. }
        ));
    }

    #[test]
    fn the_shared_build_dir_and_the_prefetch_worktree_are_allowed_from_any_session() {
        let prefetch = format!("{ROOT}/.claude/worktrees/autopilot-prefetch-1210");
        for binding in [in_a(), default_session()] {
            for path in [
                format!("{ROOT}/target-shared/debug/x"),
                format!("{prefetch}/src/x.rs"),
            ] {
                let mut i = input(binding.clone(), &path);
                i.worktrees.push(prefetch.clone().into());
                assert_eq!(verdict(&i), GuardVerdict::Allow, "{binding:?} {path}");
            }
        }
        // The carve-out is exactly the build directory: a sibling stays denied.
        assert!(denied(&verdict(&input(
            in_a(),
            &format!("{ROOT}/target-shared2/x")
        ))));
    }

    #[test]
    fn a_checkout_named_like_the_prefetch_worktree_is_not_exempt() {
        let root = "/p/autopilot-prefetch-tools";
        let own = format!("{root}/.claude/worktrees/a");
        let i = GuardInput {
            binding: SessionBinding::Worktree(own.clone().into()),
            project_root: root.into(),
            worktrees: vec![root.into(), own.into()],
            session_cwd: root.into(),
            tool: ToolCall::Edit {
                tool: "Write".into(),
                path: format!("{root}/src/x.rs"),
            },
        };
        assert!(denied(&verdict(&i)));
    }

    #[test]
    fn a_relative_target_is_resolved_against_the_session_cwd() {
        assert_eq!(verdict(&input(in_a(), "src/x.rs")), GuardVerdict::Allow);
        assert!(denied(&verdict(&input(in_a(), "../b/src/x.rs"))));
    }

    #[test]
    fn the_longest_matching_worktree_wins() {
        let mut i = input(in_a(), &format!("{A}/nested/x.rs"));
        i.worktrees.push(format!("{A}/nested").into());
        assert!(denied(&verdict(&i)));
    }

    /// A test-local model of Claude Code's rule syntax (not the real matcher; the real `claude`
    /// behaviour is the manual spike in research.md R1): `Tool`, `Tool(prefix:*)` (the command starts with the prefix as
    /// whole words) and `Tool(pattern)` with `*` matching any text.
    fn rule_matches(rule: &str, tool: &str, command: &str) -> bool {
        let Some((name, spec)) = rule.split_once('(') else {
            return rule == tool;
        };
        let spec = spec.trim_end_matches(')');
        if name != tool {
            return false;
        }
        if let Some(prefix) = spec.strip_suffix(":*") {
            return command == prefix || command.starts_with(&format!("{prefix} "));
        }
        let mut rest = command;
        let mut parts = spec.split('*');
        let first = parts.next().unwrap_or("");
        let Some(after) = rest.strip_prefix(first) else {
            return false;
        };
        rest = after;
        let parts: Vec<&str> = parts.collect();
        for (i, part) in parts.iter().enumerate() {
            if i + 1 == parts.len() && !part.is_empty() {
                return rest.ends_with(part);
            }
            match rest.find(part) {
                Some(at) => rest = &rest[at + part.len()..],
                None => return false,
            }
        }
        true
    }

    fn bash(binding: SessionBinding, cwd: &str, command: &str) -> GuardVerdict {
        let mut i = input(binding, "");
        i.session_cwd = cwd.into();
        i.tool = ToolCall::Bash {
            command: command.into(),
        };
        verdict(&i)
    }

    #[test]
    fn a_bash_call_is_denied_when_its_working_directory_is_another_worktree() {
        let v = bash(in_a(), B, "ls");
        let GuardVerdict::Deny { message, .. } = v else {
            panic!("expected a deny, got {v:?}");
        };
        assert!(message.contains("create_session") && message.contains("Bash"));
    }

    #[test]
    fn a_chained_cd_or_a_path_argument_into_another_worktree_is_denied() {
        for command in [
            "cd ../b && ls",
            "true; pushd ../b",
            &format!("cd {B} && git status"),
            &format!("cat {B}/src/x.rs"),
            "cp x ../b/y",
            "echo hi > ../b/f",
        ] {
            assert!(denied(&bash(in_a(), A, command)), "{command}");
        }
        assert!(denied(&bash(default_session(), ROOT, &format!("cd {A}"))));
    }

    #[test]
    fn bash_calls_in_the_own_worktree_and_the_allowlist_are_allowed() {
        let prefetch = format!("{ROOT}/.claude/worktrees/autopilot-prefetch-1");
        for command in [
            "ls",
            "cd src && cargo test",
            "cd ./src; ls ../src",
            &format!("cargo build --target-dir {ROOT}/target-shared"),
            &format!("cd {prefetch} && ls"),
            "cat /tmp/x /dev/null",
        ] {
            assert_eq!(bash(in_a(), A, command), GuardVerdict::Allow, "{command}");
        }
        assert_eq!(
            bash(default_session(), ROOT, "cd src && ls"),
            GuardVerdict::Allow
        );
    }

    fn message(v: GuardVerdict) -> String {
        match v {
            GuardVerdict::Deny { message, .. } => message,
            v => panic!("expected a deny, got {v:?}"),
        }
    }

    #[test]
    fn a_cd_back_to_the_own_worktree_is_allowed_from_another_worktree() {
        for command in [
            format!("cd {A}"),
            format!("cd '{A}/'"),
            format!("  cd \"{A}\"\n"),
        ] {
            assert_eq!(bash(in_a(), B, &command), GuardVerdict::Allow, "{command}");
        }
        // A Default session's own worktree is the project root.
        assert_eq!(
            bash(default_session(), B, &format!("cd {ROOT}")),
            GuardVerdict::Allow
        );
    }

    #[test]
    fn commands_chained_into_the_own_worktree_are_allowed_with_the_recovery_cd() {
        for tail in [
            "git status",
            "cd src && make test",
            "git log --format=%h origin/main",
            "cat ./src/x.rs && ls src/..",
        ] {
            let command = format!("cd {A} && {tail}");
            assert_eq!(bash(in_a(), B, &command), GuardVerdict::Allow, "{command}");
        }
    }

    #[test]
    fn every_other_call_from_another_worktree_stays_denied_and_names_the_recovery_cd() {
        let mut commands: Vec<String> = [
            "ls",
            "pwd",
            "cd",
            "cd -",
            "cd ../a",
            "cd $OLDPWD",
            &format!("cd {B}"),
            &format!("cd {A}/src"),
            &format!("cd -P {A}"),
            &format!("pushd {A}"),
            &format!("ls && cd {A}"),
            &format!("X=1 cd {A}"),
        ]
        .map(String::from)
        .into();
        // Anything after the `cd` that could run, or reach, outside the own worktree.
        for tail in [
            "; rm x",
            "|| rm x",
            "| tee x",
            "& rm x",
            "\nrm x",
            "&& cd - && rm x",
            "&& cd && rm x",
            "&& popd",
            "&& builtin cd",
            "&& command cd /",
            "&& bash -c 'rm ../b/x'",
            "&& sh -c 'popd;rm'",
            "&& cd ..",
            "&& cd .. && rm x",
            "&& cat ../b/x",
            "&& cat src/../../b/x",
            &format!("&& cat {B}/x"),
            "&& cat /etc/hosts",
            "&& cat $F",
            "&& echo x > f",
            "&& git -C ../b status",
            "&& make -C../b",
            "&& git --git-dir=../b/.git log",
            "&& X=../b ./run",
            "&& git worktree add x",
        ] {
            commands.push(format!("cd {A} {tail}"));
        }
        for command in commands {
            let message = message(bash(in_a(), B, &command));
            assert!(
                message.contains(&format!("`cd {A}`")),
                "{command}: {message}"
            );
            assert!(message.contains("create_session"), "{message}");
        }
    }

    #[test]
    fn the_recovery_reaches_no_nested_worktree_and_no_link_out() {
        let mut i = input(in_a(), "");
        i.session_cwd = B.into();
        i.worktrees.push(format!("{A}/nested").into());
        i.tool = ToolCall::Bash {
            command: format!("cd {A} && ls nested"),
        };
        assert!(denied(&verdict(&i)));
        i.tool = ToolCall::Bash {
            command: format!("cd {A} && ls link"),
        };
        let facts = FakeFacts {
            links: vec![("/p/proj/.claude/worktrees/a/link", B)],
            ..Default::default()
        };
        assert!(denied(&decide(&i, &facts)));
    }

    #[test]
    fn a_denial_from_the_own_worktree_names_no_recovery_cd() {
        let message = message(bash(in_a(), A, &format!("cat {B}/x")));
        assert!(!message.contains("`cd "), "{message}");
    }

    #[test]
    fn an_edit_denied_while_the_shell_is_stuck_names_the_recovery_cd() {
        let mut i = input(in_a(), &format!("{B}/x"));
        i.session_cwd = B.into();
        assert!(message(verdict(&i)).contains(&format!("`cd {A}`")));
    }

    #[test]
    fn the_named_cd_is_quoted_and_accepted() {
        let own = "/p/my proj/.claude/worktrees/it's";
        let mut i = input(SessionBinding::Worktree(own.into()), "");
        i.session_cwd = B.into();
        i.tool = ToolCall::Bash {
            command: "ls".into(),
        };
        let text = message(verdict(&i));
        let cd = text.split('`').nth(1).expect("a quoted command");
        assert_eq!(cd, format!("cd \"{own}\""));
        i.tool = ToolCall::Bash { command: cd.into() };
        assert_eq!(verdict(&i), GuardVerdict::Allow);
    }

    #[test]
    fn a_git_worktree_add_is_denied_even_in_the_own_worktree() {
        for command in ["git worktree add ../x", "git -C . worktree add ../x"] {
            let v = bash(in_a(), A, command);
            let GuardVerdict::Deny { message, .. } = v else {
                panic!("expected a deny for {command}, got {v:?}");
            };
            assert!(message.contains("worktree add") && message.contains("create_worktree"));
        }
        assert_eq!(bash(in_a(), A, "git worktree list"), GuardVerdict::Allow);
        // Also when the session's own worktree is not known.
        assert!(denied(&bash(
            SessionBinding::Unknown,
            A,
            "git worktree add x"
        )));
    }

    #[test]
    fn the_static_deny_rules_match_the_plain_and_the_dash_c_forms() {
        // `rule_matches` below only models Claude Code's matcher; pin the exact rules so a change
        // to them is a deliberate edit here, not a silent drift from the model.
        assert_eq!(
            DENY_RULES,
            [
                "EnterWorktree",
                "Bash(git worktree add:*)",
                "Bash(git * worktree add*)"
            ]
        );
        for command in ["git worktree add x", "git -C . worktree add x"] {
            assert!(
                DENY_RULES
                    .iter()
                    .any(|rule| rule_matches(rule, "Bash", command)),
                "{command}"
            );
        }
        assert!(DENY_RULES
            .iter()
            .any(|rule| rule_matches(rule, "EnterWorktree", "")));
        assert!(!DENY_RULES.iter().any(|rule| rule_matches(
            rule,
            "mcp__micold__create_worktree",
            ""
        )));
        assert!(!DENY_RULES
            .iter()
            .any(|rule| rule_matches(rule, "Bash", "git worktree list")));
    }

    #[test]
    fn bash_paths_built_by_expansion_are_not_judged() {
        assert_eq!(bash(in_a(), A, "cd $B && ls"), GuardVerdict::Allow);
        assert_eq!(bash(in_a(), A, "bash -c 'cd ../b'"), GuardVerdict::Allow);
    }

    #[test]
    fn reads_and_unknown_tools_are_never_judged() {
        let mut i = input(in_a(), "");
        i.tool = ToolCall::Other;
        assert_eq!(verdict(&i), GuardVerdict::Allow);
    }

    #[test]
    fn fifty_worktrees_are_decided_well_under_a_second() {
        let mut i = input(in_a(), &format!("{ROOT}/.claude/worktrees/w49/x.rs"));
        i.worktrees = (0..50)
            .map(|n| PathBuf::from(format!("{ROOT}/.claude/worktrees/w{n}")))
            .collect();
        i.worktrees.push(ROOT.into());
        let start = std::time::Instant::now();
        assert!(denied(&verdict(&i)));
        // Generous against CI jitter; the verdict above is the real assertion (SC-005).
        assert!(start.elapsed() < std::time::Duration::from_secs(1));
    }

    /// One logical layout (own worktree `a`, other worktree `b`) spelled the way each platform
    /// spells it: the verdicts must agree (FR-014, SC-006).
    #[test]
    fn the_same_logical_layout_gives_the_same_verdict_on_every_platform_spelling() {
        // (root, own, other worktree as listed, target spelling of the other, case-insensitive)
        let layouts = [
            (
                "/home/me/p",
                "/home/me/p/.claude/worktrees/a",
                "/home/me/p/.claude/worktrees/b",
                "/home/me/p/.claude/worktrees/b/x.rs",
                false,
            ),
            (
                "/Users/me/P",
                "/Users/me/P/.claude/worktrees/a",
                "/Users/me/P/.claude/worktrees/b",
                "/users/ME/p/.claude/worktrees/B/x.rs",
                true,
            ),
            (
                "C:\\Me\\P",
                "C:\\Me\\P\\.claude\\worktrees\\a",
                "C:\\Me\\P\\.claude\\worktrees\\b",
                "c:/me/p/.claude/worktrees/b/x.rs",
                true,
            ),
        ];
        for (root, own, other, other_target, insensitive) in layouts {
            let facts = FakeFacts {
                insensitive,
                ..Default::default()
            };
            let at = |path: &str| GuardInput {
                binding: SessionBinding::Worktree(own.into()),
                project_root: root.into(),
                worktrees: vec![root.into(), own.into(), other.into()],
                session_cwd: own.into(),
                tool: ToolCall::Edit {
                    tool: "Edit".into(),
                    path: path.into(),
                },
            };
            let deny = decide(&at(other_target), &facts);
            let allow = decide(&at(&format!("{own}/x.rs")), &facts);
            assert!(denied(&deny), "{root}: {deny:?}");
            assert_eq!(allow, GuardVerdict::Allow, "{root}");
        }
    }

    #[test]
    fn from_payload_reads_the_edit_tools_the_bash_command_and_ignores_the_rest() {
        let edit = |tool: &str, key: &str| {
            ToolCall::from_payload(&json!({"tool_name": tool, "tool_input": {key: "/x/y"}}))
        };
        for tool in ["Edit", "Write", "MultiEdit"] {
            assert_eq!(
                edit(tool, "file_path"),
                Ok(ToolCall::Edit {
                    tool: tool.into(),
                    path: "/x/y".into()
                })
            );
        }
        assert_eq!(
            edit("NotebookEdit", "notebook_path"),
            Ok(ToolCall::Edit {
                tool: "NotebookEdit".into(),
                path: "/x/y".into()
            })
        );
        assert_eq!(
            ToolCall::from_payload(&json!({"tool_name": "Bash", "tool_input": {"command": "ls"}})),
            Ok(ToolCall::Bash {
                command: "ls".into()
            })
        );
        assert_eq!(
            ToolCall::from_payload(
                &json!({"tool_name": "Read", "tool_input": {"file_path": "/x"}})
            ),
            Ok(ToolCall::Other)
        );
    }

    #[test]
    fn an_unparsable_payload_yields_a_reason() {
        assert!(ToolCall::from_payload(&json!({})).is_err());
        let err =
            ToolCall::from_payload(&json!({"tool_name": "Write", "tool_input": {}})).unwrap_err();
        assert!(err.contains("file_path"), "{err}");
        assert_eq!(payload_cwd(&json!({"cwd": "/a"})), Some("/a".into()));
        assert_eq!(payload_cwd(&json!({})), None);
    }
}
