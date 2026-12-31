//! The files a project's flow is made of, as they stand on the default branch of its harness repository
//! (#3060, `specs/3060-project-flows/research.md` R4): read over GitHub's REST API with the project's
//! token, all from one commit. What they say is for the check (`flow_program.rs`); here they are bytes.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Mutex;

use base64::Engine as _;
use micold_core::platform::client_api::flow_refusal::FlowUnread;
use micold_core::trackers::github::GithubRepo;
use micold_daemon::trackers::github_http::{GhRest, NoAnswer};
use serde_json::Value;

use crate::coordination::flow_program::FlowProgram;
use crate::trackers::github_writes::words;

/// The most requests at once.
const AT_ONCE: usize = 8;
/// A file above this is a mistake of the project's, so its content is not loaded.
const FILE_LIMIT: u64 = 256 * 1024;

/// How many bytes of trees and files are kept between starts.
const KEPT_LIMIT: usize = 8 * 1024 * 1024;

/// The files beside the flow's own folder that a start reads.
const WORKER_PROMPT: &str = ".micold/prompts/worker.md";
const MCP_SERVERS: &str = ".mcp.json";
const FLOW: &str = ".micold/flow";
const SKILLS: &str = ".claude/skills";

/// Something a start needs that could not be read, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unread {
    /// The kind of cause.
    pub reason: FlowUnread,
    /// What was asked for and what the answer was.
    pub detail: String,
}

/// What stands at a path of the repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// A file with its content.
    File {
        /// Its bytes.
        content: Vec<u8>,
        /// Whether it can be executed.
        executable: bool,
    },
    /// A file over the limit: its size alone.
    TooLarge(u64),
    /// A link or a submodule: what it leads to is not in the commit.
    Link,
}

/// The files of one commit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Files {
    /// The commit.
    pub commit: String,
    /// What stands at each path, from the root of the repository.
    pub entries: BTreeMap<String, Entry>,
}

impl Files {
    /// Whether the project has flow files of its own: the flow file or a step folder. Its `worker.md`
    /// and MCP servers are none.
    pub fn has_flow_files(&self) -> bool {
        let below = |path: &String| path.strip_prefix(FLOW).is_some();
        self.entries.keys().any(below)
    }
}

/// GitHub, for one repository with the token that reads it.
pub struct Repository<'a> {
    /// The repository.
    pub repo: &'a GithubRepo,
    /// GitHub.
    pub gh: &'a (dyn GhRest + Sync),
}

/// Trees and blobs that GitHub has answered, by their path, which names the repository and the
/// object's id: what stands under an id never changes, so a later start does not ask for it again
/// (#3228). Held up to a limit, the oldest dropped first.
#[derive(Debug, Default)]
pub struct KeptObjects(Mutex<Kept>);

#[derive(Debug, Default)]
struct Kept {
    answers: BTreeMap<String, (Value, usize)>,
    order: VecDeque<String>,
    bytes: usize,
}

impl KeptObjects {
    fn held(&self) -> std::sync::MutexGuard<'_, Kept> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn keep(&self, path: &str, answer: &Value) {
        let size = answer.to_string().len();
        let mut kept = self.held();
        if size > KEPT_LIMIT || kept.answers.contains_key(path) {
            return;
        }
        while kept.bytes + size > KEPT_LIMIT {
            let Some(oldest) = kept.order.pop_front() else {
                break;
            };
            let dropped = kept.answers.remove(&oldest).map_or(0, |(_, size)| size);
            kept.bytes -= dropped;
        }
        kept.bytes += size;
        kept.order.push_back(path.to_owned());
        kept.answers.insert(path.to_owned(), (answer.clone(), size));
    }
}

/// `gh`, which is not asked for a tree or a blob that `kept` has. A [`Repository`] reads the branch
/// first, with the token of `gh`, so only who may read the repository comes to its objects.
pub struct Keeping<'a> {
    /// GitHub.
    pub gh: &'a (dyn GhRest + Sync),
    /// What it has answered.
    pub kept: &'a KeptObjects,
}

impl GhRest for Keeping<'_> {
    fn send(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
    ) -> Result<(u16, Value), NoAnswer> {
        let tree = path.contains("/git/trees/");
        if method != "GET" || !(tree || path.contains("/git/blobs/")) {
            return self.gh.send(method, path, body);
        }
        if let Some((answer, _)) = self.kept.held().answers.get(path) {
            return Ok((200, answer.clone()));
        }
        let (status, answer) = self.gh.send(method, path, body)?;
        // Only a whole answer: any other is asked for again.
        let whole = if tree {
            answer["tree"].is_array() && answer["truncated"].as_bool() != Some(true)
        } else {
            answer["content"].is_string()
        };
        if status == 200 && whole {
            self.kept.keep(path, &answer);
        }
        Ok((status, answer))
    }
}

/// A file or folder of a tree of the commit.
struct Node {
    path: String,
    sha: String,
    kind: Kind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Folder,
    File { size: u64, executable: bool },
    Link,
}

/// `each` of `all`, at most [`AT_ONCE`] at a time, in the order of `all`. After the first that fails no
/// more are begun.
pub(super) fn at_once<T: Sync, R: Send, E: Send>(
    all: &[T],
    each: impl Fn(&T) -> Result<R, E> + Sync,
) -> Result<Vec<R>, E> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done: Mutex<(Vec<Option<R>>, Option<E>)> =
        Mutex::new((all.iter().map(|_| None).collect(), None));
    let held = || done.lock().unwrap_or_else(|e| e.into_inner());
    std::thread::scope(|scope| {
        for _ in 0..AT_ONCE.min(all.len()) {
            scope.spawn(|| loop {
                let at = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(one) = all.get(at).filter(|_| held().1.is_none()) else {
                    return;
                };
                match each(one) {
                    Ok(answer) => held().0[at] = Some(answer),
                    Err(error) => {
                        held().1.get_or_insert(error);
                    }
                }
            });
        }
    });
    let (answers, failed) = done.into_inner().unwrap_or_else(|e| e.into_inner());
    failed.map_or_else(|| Ok(answers.into_iter().flatten().collect()), Err)
}

impl Repository<'_> {
    fn unread(&self, reason: FlowUnread, what: &str, answer: &str) -> Unread {
        let (owner, name) = (self.repo.owner(), self.repo.name());
        Unread {
            reason,
            detail: format!("{what} of github.com/{owner}/{name}: {answer}"),
        }
    }

    /// GitHub's answer to a GET of `path` below the repository; `what` names it to a person.
    fn get(&self, path: &str, what: &str) -> Result<Value, Unread> {
        let path = format!("repos/{}/{}{path}", self.repo.owner(), self.repo.name());
        let (status, body) = match self.gh.send("GET", &path, None) {
            Ok((200, body)) if body.is_object() => return Ok(body),
            Ok((200, _)) => (200, Value::Null),
            Ok(answer) => answer,
            Err(NoAnswer) => {
                return Err(self.unread(
                    FlowUnread::NoAnswer,
                    what,
                    "GitHub did not answer in time",
                ))
            }
        };
        let reason = match status {
            // 409: the repository has no commit yet.
            404 | 409 | 410 => FlowUnread::NotFound,
            401 | 403 | 429 => FlowUnread::Refused,
            // It is at another address, and a read does not find it from this one.
            300..=399 => FlowUnread::NotFound,
            _ => FlowUnread::NoAnswer,
        };
        let said = body["message"].as_str().unwrap_or_default();
        let answer = format!("GitHub answered {status}: {}", words(status, said));
        Err(self.unread(reason, what, &answer))
    }

    /// The field at `pointer` of an `answer`, a text.
    fn text(&self, answer: &Value, pointer: &str, what: &str) -> Result<String, Unread> {
        let text = answer.pointer(pointer).and_then(Value::as_str);
        text.map(str::to_owned)
            .ok_or_else(|| self.unread(FlowUnread::NoAnswer, what, "GitHub's answer has none"))
    }

    /// The name of the default branch on GitHub.
    pub fn default_branch(&self) -> Result<String, Unread> {
        let what = "the default branch";
        self.text(&self.get("", what)?, "/default_branch", what)
    }

    /// The issue `number`'s labels.
    pub fn labels(&self, number: u64) -> Result<Vec<String>, Unread> {
        let what = format!("the labels of issue #{number}");
        let issue = self.get(&format!("/issues/{number}"), &what)?;
        let labels = issue["labels"]
            .as_array()
            .ok_or_else(|| self.unread(FlowUnread::NoAnswer, &what, "GitHub's answer has none"))?;
        let name = |label: &Value| label["name"].as_str().or(label.as_str()).map(str::to_owned);
        Ok(labels.iter().filter_map(name).collect())
    }

    /// The entries of the tree `sha`, which stands at `at` (empty: the root); with `deep` those of the
    /// folders in it too.
    fn tree(&self, sha: &str, at: &str, deep: bool) -> Result<Vec<Node>, Unread> {
        let folder = if at.is_empty() { "the files" } else { at };
        let recursive = if deep { "?recursive=1" } else { "" };
        let answer = self.get(&format!("/git/trees/{sha}{recursive}"), folder)?;
        let broken = || self.unread(FlowUnread::NoAnswer, folder, "GitHub's answer has no list");
        // A part of the list would be checked as if it were all.
        if answer["truncated"].as_bool() == Some(true) {
            let too_many = "GitHub lists only a part of so many files";
            return Err(self.unread(FlowUnread::NoAnswer, folder, too_many));
        }
        let entries = answer["tree"].as_array().ok_or_else(broken)?;
        let node = |entry: &Value| {
            let path = entry["path"].as_str()?;
            let sha = entry["sha"].as_str()?.to_owned();
            // Git has no such names. The path is one of this machine's a moment later.
            let inside = |part: &str| !matches!(part, "" | "." | "..") && !part.contains('\0');
            if !path.split('/').all(inside) {
                return None;
            }
            let kind = match (entry["type"].as_str()?, entry["mode"].as_str()?) {
                (_, "120000") | ("commit", _) => Kind::Link,
                ("tree", _) => Kind::Folder,
                (_, mode) => Kind::File {
                    size: entry["size"].as_u64().unwrap_or(0),
                    executable: mode == "100755",
                },
            };
            let path = if at.is_empty() {
                path.to_owned()
            } else {
                format!("{at}/{path}")
            };
            Some(Node { path, sha, kind })
        };
        entries
            .iter()
            .map(|entry| node(entry).ok_or_else(broken))
            .collect()
    }

    fn blob(&self, sha: &str, path: &str) -> Result<Vec<u8>, Unread> {
        let answer = self.get(&format!("/git/blobs/{sha}"), path)?;
        let mut content = self.text(&answer, "/content", path)?;
        content.retain(|c| !c.is_ascii_whitespace());
        base64::engine::general_purpose::STANDARD
            .decode(content)
            .map_err(|_| self.unread(FlowUnread::NoAnswer, path, "GitHub's answer is not base64"))
    }

    /// The content of `nodes`, folders left out.
    fn load(&self, nodes: Vec<Node>, into: &mut Files) -> Result<(), Unread> {
        let (mut wanted, mut paths) = (Vec::new(), Vec::new());
        for node in nodes {
            match node.kind {
                Kind::Folder => {}
                Kind::Link => {
                    into.entries.insert(node.path, Entry::Link);
                }
                Kind::File { size, .. } if size > FILE_LIMIT => {
                    into.entries.insert(node.path, Entry::TooLarge(size));
                }
                Kind::File { executable, .. } => {
                    paths.push((node.path.clone(), executable));
                    wanted.push(node);
                }
            }
        }
        let contents = at_once(&wanted, |node| self.blob(&node.sha, &node.path))?;
        for ((path, executable), content) in paths.into_iter().zip(contents) {
            let file = Entry::File {
                content,
                executable,
            };
            into.entries.insert(path, file);
        }
        Ok(())
    }

    /// The files of a start as they stand on `branch` now.
    pub fn files(&self, branch: &str) -> Result<Files, Unread> {
        let what = format!("the branch {branch}");
        let head = self.get(&format!("/git/ref/heads/{}", in_path(branch)), &what)?;
        let mut files = Files {
            commit: self.text(&head, "/object/sha", &what)?,
            entries: BTreeMap::new(),
        };
        let root = self.tree(&files.commit, "", false)?;
        let mut flat = Vec::new();
        let mut skills = Vec::new();
        for node in root {
            match (&*node.path, node.kind) {
                (MCP_SERVERS, _) | (".micold" | ".claude", Kind::Link | Kind::File { .. }) => {
                    flat.push(node);
                }
                (".micold", Kind::Folder) => {
                    for node in self.tree(&node.sha, &node.path, false)? {
                        match (&*node.path, node.kind) {
                            (FLOW, Kind::Folder) => flat.extend(self.tree(&node.sha, FLOW, true)?),
                            (".micold/prompts", Kind::Folder) => {
                                let prompts = self.tree(&node.sha, &node.path, false)?;
                                flat.extend(
                                    prompts.into_iter().filter(|n| n.path == WORKER_PROMPT),
                                );
                            }
                            (FLOW | ".micold/prompts", _) => flat.push(node),
                            _ => {}
                        }
                    }
                }
                (".claude", Kind::Folder) => {
                    for node in self.tree(&node.sha, &node.path, false)? {
                        match (&*node.path, node.kind) {
                            (SKILLS, Kind::Folder) => {
                                skills = self.tree(&node.sha, SKILLS, false)?
                            }
                            (SKILLS, _) => flat.push(node),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
        self.load(flat, &mut files)?;
        let mut named = names_in_steps(&files);
        named.extend(FlowProgram::installed().preset_needs(&files));
        skills.retain(|skill| {
            let name = skill.path.rsplit('/').next().unwrap_or_default();
            named.contains(name)
        });
        let (folders, others): (Vec<Node>, Vec<Node>) =
            skills.into_iter().partition(|n| n.kind == Kind::Folder);
        let below = at_once(&folders, |skill| self.tree(&skill.sha, &skill.path, true))?;
        self.load(
            below.into_iter().flatten().chain(others).collect(),
            &mut files,
        )?;
        Ok(files)
    }
}

/// A branch's name in a path: its slashes stay, what a URL gives another meaning does not.
fn in_path(branch: &str) -> String {
    let mut out = String::new();
    for byte in branch.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Every text that a `step.toml` states: a skill that a step uses is among them. A file that is no TOML
/// states none, and the check says so.
fn names_in_steps(files: &Files) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for (path, entry) in &files.entries {
        let Entry::File { content, .. } = entry else {
            continue;
        };
        if !path.ends_with("/step.toml") {
            continue;
        }
        let text = std::str::from_utf8(content).unwrap_or_default();
        if let Ok(document) = text.parse::<toml_edit::DocumentMut>() {
            texts_of(document.as_item(), &mut names);
        }
    }
    names
}

fn texts_of(item: &toml_edit::Item, names: &mut BTreeSet<String>) {
    match item {
        toml_edit::Item::None => {}
        toml_edit::Item::Value(value) => texts_of_value(value, names),
        toml_edit::Item::Table(table) => table.iter().for_each(|(_, item)| texts_of(item, names)),
        toml_edit::Item::ArrayOfTables(tables) => {
            let items = tables.iter().flat_map(|table| table.iter());
            items.for_each(|(_, item)| texts_of(item, names));
        }
    }
}

fn texts_of_value(value: &toml_edit::Value, names: &mut BTreeSet<String>) {
    match value {
        toml_edit::Value::String(text) => {
            names.insert(text.value().clone());
        }
        toml_edit::Value::Array(all) => all.iter().for_each(|one| texts_of_value(one, names)),
        toml_edit::Value::InlineTable(table) => {
            table.iter().for_each(|(_, one)| texts_of_value(one, names));
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_kept_stays_under_the_limit_and_the_oldest_goes_first() {
        let kept = KeptObjects::default();
        let third = Value::from("x".repeat(KEPT_LIMIT / 3));
        for path in ["a", "b", "c"] {
            kept.keep(path, &third);
        }
        let held = kept.held();
        assert!(held.bytes <= KEPT_LIMIT);
        assert_eq!(held.answers.keys().collect::<Vec<_>>(), ["b", "c"]);
    }
}
