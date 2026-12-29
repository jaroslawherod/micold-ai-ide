//! `<data_dir>/token-use/<session>.json` (#3141, data-model.md *State of the daemon*): sizes and
//! ids only, written whole and renamed. A file that is gone or damaged is an empty one.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use micold_core::sessions::token_use::{Excess, LaunchNote};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Conversation {
    pub id: String,
    pub cwd: PathBuf,
    pub config_dir: PathBuf,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionFile {
    pub terminal: bool,
    /// The project's identity, as the daemon lists it.
    pub project: Option<String>,
    /// The session runs another CLI: nothing is read, and this is said once.
    pub other_cli: bool,
    pub launches: Vec<LaunchNote>,
    /// Also those that `/clear` left.
    pub conversations: Vec<Conversation>,
    pub excess: BTreeMap<String, Excess>,
    /// The ids of the requests the orchestrator has confirmed.
    pub stored: BTreeSet<String>,
}

impl SessionFile {
    pub fn load(dir: &Path, session: &str) -> Self {
        std::fs::read(path(dir, session))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &Path, session: &str) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let bytes = serde_json::to_vec(self)?;
        let new = dir.join(format!("{session}.new"));
        std::fs::write(&new, bytes)?;
        std::fs::rename(new, path(dir, session))
    }

    /// The sessions that have a file in `dir`.
    pub fn sessions(dir: &Path) -> Vec<String> {
        let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
        let mut all: Vec<String> = entries
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                Some(name.strip_suffix(".json")?.to_owned())
            })
            .collect();
        all.sort();
        all
    }
}

fn path(dir: &Path, session: &str) -> PathBuf {
    dir.join(format!("{session}.json"))
}
