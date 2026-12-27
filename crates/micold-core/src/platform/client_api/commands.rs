//! A structured session's command list on `/api/ws` (#2351, `contracts/commands-ws.md`): the wire
//! shape of one command, and the tracker an open transcript's relay keeps to tell when the list
//! changed (research R4).

use crate::sessions::structured::commands::{
    Command, CommandKind, CommandList, ListSource, TerminalMark,
};
use crate::sessions::structured::{SequencedEvent, StructuredEvent};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One command of a session's own list, as the web menu gets it (FR-003).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SessionCommand {
    /// The name, without the `/`.
    pub name: String,
    /// Its kind.
    pub kind: CommandKindName,
    /// What it does, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Its argument hint, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub argument_hint: Option<String>,
    /// Other names it answers to.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    /// Why it needs the terminal; absent for a command that can be sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal_only: Option<TerminalReason>,
}

/// A command's kind on the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CommandKindName {
    /// A skill.
    Skill,
    /// A custom command.
    Custom,
    /// A built-in command of Claude Code.
    BuiltIn,
    /// Handled by the app, never sent (`model`, `effort`, `shortcuts`).
    App,
}

/// Why a command needs the terminal, by identity: the client words it (FR-003).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TerminalReason {
    /// The documented `config`.
    Config,
    /// The documented `mcp`.
    Mcp,
    /// The documented `agents`.
    Agents,
    /// The documented `login`.
    Login,
    /// The documented `logout`.
    Logout,
    /// Marked terminal-only by the session's Claude Code.
    Cli,
}

impl From<TerminalMark> for TerminalReason {
    fn from(mark: TerminalMark) -> Self {
        match mark {
            TerminalMark::Documented(entry) => match entry.name {
                "config" => Self::Config,
                "mcp" => Self::Mcp,
                "agents" => Self::Agents,
                "login" => Self::Login,
                "logout" => Self::Logout,
                other => unreachable!("{other} has no TerminalReason: add one with its entry"),
            },
            TerminalMark::Cli => Self::Cli,
        }
    }
}

impl From<CommandKind> for CommandKindName {
    fn from(kind: CommandKind) -> Self {
        match kind {
            CommandKind::Skill => Self::Skill,
            CommandKind::Custom => Self::Custom,
            CommandKind::BuiltIn => Self::BuiltIn,
            CommandKind::App => Self::App,
        }
    }
}

impl From<&Command> for SessionCommand {
    fn from(command: &Command) -> Self {
        Self {
            name: command.name.clone(),
            kind: command.kind.into(),
            description: command.description.clone(),
            argument_hint: command.argument_hint.clone(),
            aliases: command.aliases.clone(),
            terminal_only: command.terminal_only.map(TerminalReason::from),
        }
    }
}

/// The session's own list for the wire; `None` for the fallback, which the client knows itself
/// (FR-005).
pub fn session_commands(list: &CommandList) -> Option<Vec<SessionCommand>> {
    (list.source() == ListSource::Session)
        .then(|| list.commands().iter().map(SessionCommand::from).collect())
}

/// One open transcript's view of its session's list (research R4).
#[derive(Debug, Default)]
pub struct CommandTracker {
    init: Option<SequencedEvent>,
    reported: Option<SequencedEvent>,
    sent: Option<Vec<SessionCommand>>,
}

impl CommandTracker {
    /// Takes in a batch of the session's events. Returns the session's list with the `seq` of the
    /// newer event it was built from, when the batch changed it from the last one returned; never
    /// the fallback.
    pub fn observe(&mut self, events: &[SequencedEvent]) -> Option<(u64, Vec<SessionCommand>)> {
        let mut changed = false;
        for event in events {
            let slot = match event.event {
                StructuredEvent::Init { .. } => &mut self.init,
                StructuredEvent::CommandsReported { .. } => &mut self.reported,
                _ => continue,
            };
            *slot = Some(event.clone());
            changed = true;
        }
        if !changed {
            return None;
        }
        // `from_history` reads only the latest of each, so the two held give the whole history's
        // list (R4). Kept in `seq` order, as a history is.
        let mut held: Vec<SequencedEvent> =
            self.init.iter().chain(&self.reported).cloned().collect();
        held.sort_by_key(|e| e.seq);
        let seq = held.last()?.seq;
        let list = session_commands(&CommandList::from_history(&held))?;
        if self.sent.as_ref() == Some(&list) {
            return None;
        }
        self.sent = Some(list.clone());
        Some((seq, list))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sessions::structured::commands::TERMINAL_ONLY;
    use crate::sessions::structured::{parse_line, ReportedCommand};
    use serde_json::json;

    fn at(seq: u64, event: StructuredEvent) -> SequencedEvent {
        SequencedEvent { seq, event }
    }

    fn init(names: &[&str]) -> StructuredEvent {
        parse_line(
            &json!({
                "type": "system", "subtype": "init", "session_id": "s",
                "slash_commands": names, "skills": ["greet"],
                "terminal_slash_commands": ["doctor"],
            })
            .to_string(),
        )
    }

    fn report(names: &[&str]) -> StructuredEvent {
        let commands = names
            .iter()
            .map(|name| ReportedCommand {
                name: name.to_string(),
                description: Some(format!("{name} described")),
                argument_hint: None,
                aliases: vec![],
                builtin: false,
            })
            .collect();
        StructuredEvent::CommandsReported {
            commands,
            models: vec![],
        }
    }

    fn names(list: &[SessionCommand]) -> Vec<&str> {
        list.iter().map(|c| c.name.as_str()).collect()
    }

    fn list_of(history: &[SequencedEvent]) -> Vec<SessionCommand> {
        session_commands(&CommandList::from_history(history)).expect("a session list")
    }

    // T002

    #[test]
    fn every_documented_entry_maps_to_the_reason_named_like_it_and_the_cli_mark_to_cli() {
        for entry in TERMINAL_ONLY {
            let reason = TerminalReason::from(TerminalMark::Documented(entry));
            assert_ne!(reason, TerminalReason::Cli, "{}", entry.name);
            assert_eq!(serde_json::to_value(reason).unwrap(), json!(entry.name));
        }
        assert_eq!(TerminalReason::from(TerminalMark::Cli), TerminalReason::Cli);
    }

    #[test]
    fn a_session_command_copies_the_command_and_leaves_out_what_is_unknown() {
        let config = TERMINAL_ONLY.iter().find(|t| t.name == "config").unwrap();
        let full = Command {
            name: "config".into(),
            kind: CommandKind::BuiltIn,
            description: Some("Open the settings".into()),
            argument_hint: Some("<key>".into()),
            aliases: vec!["settings".into()],
            terminal_only: Some(TerminalMark::Documented(config)),
        };
        assert_eq!(
            serde_json::to_value(SessionCommand::from(&full)).unwrap(),
            json!({
                "name": "config", "kind": "built_in", "description": "Open the settings",
                "argument_hint": "<key>", "aliases": ["settings"], "terminal_only": "config",
            })
        );
        for (kind, wire) in [
            (CommandKind::Skill, "skill"),
            (CommandKind::Custom, "custom"),
            (CommandKind::BuiltIn, "built_in"),
            (CommandKind::App, "app"),
        ] {
            let bare = Command {
                name: "x".into(),
                kind,
                description: None,
                argument_hint: None,
                aliases: vec![],
                terminal_only: None,
            };
            assert_eq!(
                serde_json::to_value(SessionCommand::from(&bare)).unwrap(),
                json!({"name": "x", "kind": wire})
            );
        }
    }

    #[test]
    fn the_fallback_gives_no_list_and_a_session_list_gives_every_command_in_order() {
        assert_eq!(session_commands(&CommandList::fallback()), None);
        let history = [
            at(1, report(&["greet", "review", "doctor"])),
            at(2, init(&["greet", "review", "doctor"])),
        ];
        let list = CommandList::from_history(&history);
        let wire = session_commands(&list).expect("a session list");
        let expected: Vec<SessionCommand> =
            list.commands().iter().map(SessionCommand::from).collect();
        assert_eq!(wire, expected);
        let find = |name: &str| wire.iter().find(|c| c.name == name).unwrap();
        assert_eq!(find("greet").kind, CommandKindName::Skill);
        assert_eq!(
            find("greet").description.as_deref(),
            Some("greet described")
        );
        assert_eq!(find("doctor").terminal_only, Some(TerminalReason::Cli));
        assert_eq!(find("config").terminal_only, Some(TerminalReason::Config));
        assert_eq!(find("config").aliases, ["settings"]);
        assert_eq!(find("model").kind, CommandKindName::App);
        assert!(find("effort").argument_hint.is_some(), "hints kept");
    }

    // T003

    #[test]
    fn an_init_alone_gives_its_names() {
        let history = [at(3, init(&["greet", "hello"]))];
        let (seq, list) = CommandTracker::default().observe(&history).expect("a list");
        assert_eq!(seq, 3);
        assert_eq!(list, list_of(&history));
        assert!(names(&list).contains(&"hello"));
        assert_eq!(
            list.iter().find(|c| c.name == "greet").unwrap().description,
            None
        );
    }

    #[test]
    fn a_report_alone_gives_the_report() {
        let history = [at(5, report(&["solo"]))];
        let (seq, list) = CommandTracker::default().observe(&history).expect("a list");
        assert_eq!(seq, 5);
        assert_eq!(list, list_of(&history));
        assert!(names(&list).contains(&"solo"));
    }

    #[test]
    fn both_give_their_merge_at_the_higher_seq() {
        let mut tracker = CommandTracker::default();
        let first = [at(7, report(&["greet", "hello"]))];
        tracker.observe(&first).expect("the report");
        let second = [at(9, init(&["greet", "hello"]))];
        let (seq, list) = tracker.observe(&second).expect("the merge differs");
        assert_eq!(seq, 9);
        assert_eq!(list, list_of(&[first[0].clone(), second[0].clone()]));
        assert_eq!(
            list.iter().find(|c| c.name == "greet").unwrap().kind,
            CommandKindName::Skill
        );
    }

    #[test]
    fn a_batch_without_either_event_or_with_the_same_list_gives_nothing() {
        let mut tracker = CommandTracker::default();
        let other = [at(1, StructuredEvent::ModelChanged { model: "m".into() })];
        assert_eq!(tracker.observe(&other), None);
        assert!(tracker.observe(&[at(2, report(&["a"]))]).is_some());
        assert_eq!(tracker.observe(&[at(3, report(&["a"]))]), None, "deduped");
        let (seq, list) = tracker
            .observe(&[at(4, report(&["b"]))])
            .expect("another list");
        assert_eq!(seq, 4);
        assert!(names(&list).contains(&"b") && !names(&list).contains(&"a"));
    }

    #[test]
    fn a_history_that_gives_the_fallback_gives_nothing() {
        let empty_report = [at(1, report(&[]))];
        assert_eq!(
            CommandList::from_history(&empty_report).source(),
            crate::sessions::structured::commands::ListSource::Fallback
        );
        assert_eq!(CommandTracker::default().observe(&empty_report), None);
    }
}
