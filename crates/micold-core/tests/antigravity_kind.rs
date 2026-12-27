//! #2740 T005 — Antigravity (`agy`) as an AI CLI: structured only, never a terminal session, and
//! kept out of the picker's listing until sign-in works (FR-001, FR-011).

use micold_core::sessions::provider::{available_in, ToolServerSupport};
use micold_core::sessions::session::{
    resolve_new_kind, AiCli, KindRefusal, Session, SessionId, SessionKind, SessionLabel,
    SessionLocation, TerminalMode,
};
use micold_core::workspaces::project::{Availability, Project};
use micold_core::workspaces::store::{JsonFileStore, LoadStatus, ProjectStore};
use micold_core::workspaces::workspace::Workspace;
use std::collections::BTreeMap;
use std::path::PathBuf;

#[test]
fn the_persisted_name_round_trips_and_the_default_stays_claude() {
    let json = serde_json::to_string(&AiCli::Antigravity).expect("serialize");
    assert_eq!(json, "\"Antigravity\"");
    let back: AiCli = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(back, AiCli::Antigravity);
    assert_eq!(AiCli::default(), AiCli::ClaudeCode);
    assert!(AiCli::ALL.contains(&AiCli::Antigravity));
}

#[test]
fn a_stored_antigravity_session_loads_back_and_old_sessions_stay_claude() {
    let path = PathBuf::from("/home/dev/proj");
    let make = |cli| {
        Session::restored_of_kind(
            SessionId::new(),
            SessionLocation::Worktree("feat-x".to_string()),
            SessionLabel::Pending,
            TerminalMode::AiCli,
            cli,
            SessionKind::Structured,
        )
    };
    let agy = make(AiCli::Antigravity);
    let claude = make(AiCli::ClaudeCode);
    let ids = (agy.id, claude.id);
    let workspace = Workspace {
        projects: vec![Project {
            path: path.clone(),
            display_name: "proj".to_string(),
            is_git_repo: true,
            availability: Availability::Available,
            area: None,
        }],
        active: Some(path.clone()),
        sessions: BTreeMap::from([(path.clone(), vec![agy, claude])]),
        ..Default::default()
    };
    let dir = tempfile::tempdir().expect("a store directory");
    let store = JsonFileStore::at(dir.path().join("projects.json"));
    store.save(&workspace).expect("the catalog saves");
    let loaded = store.load();
    assert_eq!(loaded.status, LoadStatus::Loaded);
    let list = &loaded.workspace.sessions[&path];
    let provider_of = |id| list.iter().find(|s| s.id == id).expect("listed").provider;
    assert_eq!(provider_of(ids.0), AiCli::Antigravity);
    assert_eq!(provider_of(ids.1), AiCli::ClaudeCode);
}

#[test]
fn a_terminal_session_is_refused_and_a_structured_one_accepted() {
    assert_eq!(
        SessionKind::Terminal.check(AiCli::Antigravity),
        Err(KindRefusal::TerminalNotSupported(AiCli::Antigravity))
    );
    assert_eq!(SessionKind::Structured.check(AiCli::Antigravity), Ok(()));
    // Every other CLI keeps running terminal sessions.
    for cli in AiCli::ALL.into_iter().filter(|c| *c != AiCli::Antigravity) {
        assert_eq!(SessionKind::Terminal.check(cli), Ok(()), "{cli:?}");
    }
    let sentence = KindRefusal::TerminalNotSupported(AiCli::Antigravity).to_string();
    assert!(sentence.contains("Antigravity"), "{sentence}");
    assert!(sentence.contains("terminal"), "{sentence}");
}

#[test]
fn new_kind_resolution_routes_an_explicit_terminal_request_through_the_check() {
    let agy = Some(AiCli::Antigravity);
    assert_eq!(resolve_new_kind(agy, None), Ok(SessionKind::Structured));
    assert_eq!(
        resolve_new_kind(agy, Some(true)),
        Ok(SessionKind::Structured)
    );
    assert_eq!(
        resolve_new_kind(agy, Some(false)),
        Err(KindRefusal::TerminalNotSupported(AiCli::Antigravity))
    );
    // Unchanged for the others: an explicit `false` is a terminal session.
    assert_eq!(
        resolve_new_kind(Some(AiCli::Copilot), Some(false)),
        Ok(SessionKind::Terminal)
    );
    assert_eq!(
        resolve_new_kind(Some(AiCli::ClaudeCode), None),
        Ok(SessionKind::Structured)
    );
}

#[test]
fn the_not_supported_refusal_names_every_cli_that_can_be_structured() {
    let sentence = KindRefusal::NotSupported(AiCli::Copilot).to_string();
    assert!(sentence.contains("Claude Code"), "{sentence}");
    assert!(sentence.contains("Antigravity"), "{sentence}");
}

#[test]
fn the_provider_runs_acp_with_a_fixed_home_and_no_tool_server_yet() {
    let provider = AiCli::Antigravity.provider();
    assert_eq!(provider.id(), AiCli::Antigravity);
    assert_eq!(provider.command(), "agy");
    assert_eq!(provider.display_name(), "Antigravity");
    assert_eq!(AiCli::Antigravity.tool_name(), "antigravity");
    assert_eq!(provider.structured_args(), Some(&["acp"][..]));
    let env = provider.structured_env();
    assert_eq!(env.len(), 1);
    assert_eq!(env[0].0, "GEMINI_HOME");
    assert!(env[0].1.starts_with('/'), "a fixed absolute in-pod path");
    assert!(matches!(
        provider.tool_server_support(),
        ToolServerSupport::Unsupported { .. }
    ));
}

#[test]
fn the_picker_listing_omits_antigravity_even_when_agy_is_installed() {
    let bin = tempfile::tempdir().unwrap();
    for cli in [AiCli::Antigravity, AiCli::Pi] {
        std::fs::write(bin.path().join(cli.provider().command()), "#!/bin/sh\n").unwrap();
    }
    let path = std::env::join_paths([bin.path()]).unwrap();
    assert_eq!(available_in(&path), vec![AiCli::Pi]);
}
