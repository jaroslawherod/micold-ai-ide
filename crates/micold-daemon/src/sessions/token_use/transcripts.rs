//! The files of one conversation, read as far as they grew (#3141): the conversation's and its
//! subagents'. Whole lines only; a half line waits for its end.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use micold_core::sessions::token_use::{Context, Input, SubagentMeta};
use serde_json::Value;

/// How far a file is read.
#[derive(Debug, Default)]
struct Tail {
    offset: u64,
}

impl Tail {
    fn read(&mut self, path: &Path) -> Vec<String> {
        let mut bytes = Vec::new();
        let read = std::fs::File::open(path).and_then(|mut file| {
            file.seek(SeekFrom::Start(self.offset))?;
            file.read_to_end(&mut bytes)
        });
        if read.is_err() {
            return Vec::new();
        }
        let whole = bytes
            .iter()
            .rposition(|b| *b == b'\n')
            .map_or(0, |at| at + 1);
        self.offset += whole as u64;
        let text = String::from_utf8_lossy(&bytes[..whole]);
        text.lines()
            .filter(|l| !l.trim().is_empty())
            .map(str::to_owned)
            .collect()
    }
}

#[derive(Debug, Default)]
struct Sub {
    tail: Tail,
    given: bool,
    ended: bool,
}

/// What one reading of the files found, of one file.
#[derive(Debug)]
pub struct Found {
    /// None for the conversation.
    pub agent: Option<String>,
    pub meta: Option<SubagentMeta>,
    pub lines: Vec<String>,
    pub finished: bool,
}

/// The `subagents/` of a conversation: in the directory named after it, as the CLI lays them out,
/// else beside it.
#[must_use]
pub fn subagents_dir(main: &Path) -> PathBuf {
    let own = main.with_extension("").join("subagents");
    if own.is_dir() {
        return own;
    }
    main.parent().unwrap_or(Path::new("")).join("subagents")
}

/// The request ids that stand in `lines`.
pub fn request_ids(lines: &[String], into: &mut BTreeSet<String>) {
    for line in lines.iter().filter(|l| l.contains("\"assistant\"")) {
        let record: Value = serde_json::from_str(line).unwrap_or_default();
        if record["type"] != "assistant" {
            continue;
        }
        let id = record["message"]["id"].as_str();
        if let Some(id) = id.or_else(|| record["requestId"].as_str()) {
            into.insert(id.to_owned());
        }
    }
}

/// The files of one conversation.
#[derive(Debug)]
pub struct Files {
    main: PathBuf,
    /// Only the CLI's own layout: a directory named after the conversation.
    subagents: PathBuf,
    tail: Tail,
    subs: BTreeMap<String, Sub>,
}

impl Files {
    #[must_use]
    pub fn new(main: PathBuf) -> Self {
        let subagents = main.with_extension("").join("subagents");
        Self::with(main, subagents)
    }

    #[must_use]
    pub fn with(main: PathBuf, subagents: PathBuf) -> Self {
        Self {
            main,
            subagents,
            tail: Tail::default(),
            subs: BTreeMap::new(),
        }
    }

    /// What is new since the last reading.
    pub fn read(&mut self) -> Vec<Found> {
        let mut all = vec![Found {
            agent: None,
            meta: None,
            lines: self.tail.read(&self.main),
            finished: false,
        }];
        let entries = std::fs::read_dir(&self.subagents);
        let mut names: Vec<String> = entries
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter_map(|n| n.strip_suffix(".jsonl").map(str::to_owned))
            .collect();
        names.sort();
        for agent in names {
            let meta = std::fs::read(self.subagents.join(format!("{agent}.meta.json")));
            let meta: Option<Value> = meta.ok().and_then(|b| serde_json::from_slice(&b).ok());
            // Its type and call are needed before its first line.
            let Some(meta) = meta else {
                continue;
            };
            let sub = self.subs.entry(agent.clone()).or_default();
            let text = |key: &str| meta[key].as_str().unwrap_or_default().to_owned();
            let first = (!std::mem::replace(&mut sub.given, true)).then(|| SubagentMeta {
                agent_type: text("agentType"),
                tool_use: text("toolUseId"),
            });
            let lines = sub
                .tail
                .read(&self.subagents.join(format!("{agent}.jsonl")));
            let finished = meta["finished"] == true && !std::mem::replace(&mut sub.ended, true);
            // `ended` stays only when it was finished.
            sub.ended = meta["finished"] == true;
            all.push(Found {
                agent: Some(agent),
                meta: first,
                lines,
                finished,
            });
        }
        all
    }
}

/// The inputs that `found` gives, its lines borrowed from it through `lines`.
pub fn inputs<'a>(found: &'a [Found], lines: &'a [Vec<&'a str>]) -> Vec<Input<'a>> {
    let mut all = Vec::new();
    for (one, lines) in found.iter().zip(lines) {
        let context = one
            .agent
            .as_deref()
            .map_or(Context::Main, Context::Subagent);
        if let (Some(agent), Some(meta)) = (&one.agent, &one.meta) {
            all.push(Input::Subagent {
                agent,
                meta: meta.clone(),
            });
        }
        all.push(Input::Lines { context, lines });
        if let (Some(agent), true) = (&one.agent, one.finished) {
            all.push(Input::SubagentEnd { agent });
        }
    }
    all
}

/// The lines of `found`, to be borrowed by [`inputs`].
#[must_use]
pub fn borrowed(found: &[Found]) -> Vec<Vec<&str>> {
    let lines = found
        .iter()
        .map(|f| f.lines.iter().map(String::as_str).collect());
    lines.collect()
}
