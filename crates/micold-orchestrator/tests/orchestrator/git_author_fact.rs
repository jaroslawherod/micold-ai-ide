//! #2816 T007 (FR-022): a daemon tells its orchestrator whether its own configuration names a git
//! author, both keys non-empty, and nothing else about it. The machine user's git configuration does
//! not count, and a changed file is reported at once.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use micold_daemon::fleet::facts_readings::facts;
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::config_watch::ConfigRuntime;
use micold_daemon::platform::state::DaemonState;

const COMPLETE: &str = "[user]\n\tname = Ada\n\temail = ada@example.org\n";

/// A daemon whose `[git] config_file` holds `author`, and that file.
fn daemon(dir: &Path, author: Option<&str>) -> (DaemonState, PathBuf) {
    let copy = dir.join("gitconfig");
    if let Some(author) = author {
        std::fs::write(&copy, author).unwrap();
    }
    let git = author.map_or(String::new(), |_| {
        format!("[git]\nconfig_file = '{}'\n", copy.display())
    });
    let file = dir.join("daemon.toml");
    std::fs::write(
        &file,
        format!(
            "schema = 1\n[daemon]\nname = \"t\"\nkind = \"kubernetes\"\ndata_dir = '{}'\n{git}",
            dir.join("data").display()
        ),
    )
    .unwrap();
    let state = DaemonState::new(Catalog::ephemeral());
    state.set_config(Arc::new(ConfigRuntime::open(&file).unwrap()));
    (state, copy)
}

fn reported(author: Option<&str>) -> bool {
    let dir = tempfile::tempdir().unwrap();
    facts(&daemon(dir.path(), author).0).git_author
}

#[test]
fn only_a_complete_author_of_the_daemons_own_configuration_is_reported() {
    assert!(reported(Some(COMPLETE)));
    assert!(!reported(None), "no [git] config_file");
    for partial in [
        "",
        "[user]\n\tname = Ada\n",
        "[user]\n\temail = ada@example.org\n",
        "[user]\n\tname =\n\temail = ada@example.org\n",
        "[user]\n\tname = Ada\n\temail = \"  \"\n",
    ] {
        assert!(!reported(Some(partial)), "{partial:?}");
    }
}

/// The report's structural key moves with the file, which is what sends it at once.
#[test]
fn a_changed_file_changes_the_report_with_no_restart() {
    let dir = tempfile::tempdir().unwrap();
    let (state, copy) = daemon(dir.path(), Some(""));
    let before = facts(&state);
    assert!(!before.git_author);
    std::fs::write(&copy, COMPLETE).unwrap();
    let after = facts(&state);
    assert!(after.git_author);
    assert_ne!(before.structural_key(), after.structural_key());
    std::fs::remove_file(&copy).unwrap();
    assert!(!facts(&state).git_author);
    // What goes over the link is the answer, not the author.
    assert!(!serde_json::to_string(&after).unwrap().contains("ada"));
}
