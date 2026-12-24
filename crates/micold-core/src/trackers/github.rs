//! Creating a worktree from a GitHub issue (feature 034): which GitHub repository a project's
//! remotes name, where `gh` is, and reading open issues through it.
//!
//! Everything that decides something is a pure function here, tested in `micold-core`; the
//! [`IssueSource`] implementation only runs `gh` and returns its bytes. Contracts:
//! `specs/034-github-issue-worktree/contracts/github-issue-source.md` and `remote-list-rpc.md`.

use std::fmt;
use std::ops::Range;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::workspaces::git::GitRemote;

/// Why [`GithubRepo::parse_entry`] refused a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepoEntryProblem {
    /// A URL on a host other than github.com (the host).
    OtherHost(String),
    /// Not `owner/name` and not a GitHub URL.
    NotARepository,
}

/// A repository on github.com, as `owner/name` (data-model §1).
///
/// Constructed only by [`GithubRepo::from_remote_url`], so an Enterprise or non-GitHub repository
/// is unrepresentable and a token in a remote URL can never reach the display (FR-022). It also
/// crosses the wire (#1002), where a receiver trusts nothing it did not derive itself.
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(try_from = "RepoParts")]
pub struct GithubRepo {
    owner: String,
    name: String,
}

impl GithubRepo {
    /// The repository a remote URL names, when it is on github.com (FR-002, research R5).
    ///
    /// Accepts `http(s)://[userinfo@]github.com/o/r`, `git://github.com/o/r`,
    /// `ssh://[user@]github.com[:port]/o/r`, `ssh://git@ssh.github.com:443/o/r` and the scp form
    /// `[user@]github.com:o/r`, each with an optional `.git` and trailing `/`; the host is compared
    /// ignoring case. Userinfo is discarded. Anything else — another host, a local path, an alias
    /// a global `insteadOf` would expand — is not a GitHub remote. An SSH host alias is resolved
    /// before this runs, by [`resolve_ssh_aliases_with`] (#1475); this parser stays pure.
    pub fn from_remote_url(url: &str) -> Option<GithubRepo> {
        let (host, path, over_ssh) = split_remote(url)?;
        let on_github = host.eq_ignore_ascii_case("github.com")
            || (over_ssh && host.eq_ignore_ascii_case("ssh.github.com"));
        if !on_github {
            return None;
        }
        let path = path.trim_start_matches('/').trim_end_matches('/');
        let path = path.strip_suffix(".git").unwrap_or(path);
        let (owner, name) = path.split_once('/')?;
        Self::checked(owner, name)
    }

    /// The repository a user typed: `owner/name`, or an HTTPS or SSH URL, each with an optional
    /// `.git` (research R7). The result is always on github.com (the type cannot hold another
    /// host), so whether it matches the project remote's host is [`ProjectTracker::check`]'s job.
    ///
    /// [`ProjectTracker::check`]: crate::workspaces::project_registry::ProjectTracker::check
    pub fn parse_entry(entry: &str) -> Result<GithubRepo, RepoEntryProblem> {
        let entry = entry.trim();
        if let Some(repo) = Self::from_remote_url(entry) {
            return Ok(repo);
        }
        if let Some((host, _, _)) = split_remote(entry) {
            return Err(if host.eq_ignore_ascii_case("github.com") {
                RepoEntryProblem::NotARepository
            } else {
                RepoEntryProblem::OtherHost(host.to_owned())
            });
        }
        let short = entry.strip_suffix(".git").unwrap_or(entry);
        short
            .split_once('/')
            .and_then(|(owner, name)| Self::checked(owner, name))
            .ok_or(RepoEntryProblem::NotARepository)
    }

    /// The repository `owner/name` when both are plain names (never empty, `.` or `..`).
    fn checked(owner: &str, name: &str) -> Option<GithubRepo> {
        let owner_ok = !owner.is_empty()
            && owner
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
        let name_ok = !name.is_empty()
            && name != "."
            && name != ".."
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
        (owner_ok && name_ok).then(|| GithubRepo {
            owner: owner.to_string(),
            name: name.to_string(),
        })
    }

    /// The same repository with lower-case names: GitHub ignores case, so this is the key to
    /// share one credential (and one file) between `Foo/Bar` and `foo/bar`.
    pub fn lowercased(&self) -> GithubRepo {
        GithubRepo {
            owner: self.owner.to_ascii_lowercase(),
            name: self.name.to_ascii_lowercase(),
        }
    }

    /// The owning user or organization.
    pub fn owner(&self) -> &str {
        &self.owner
    }

    /// The repository's name, without `.git`.
    pub fn name(&self) -> &str {
        &self.name
    }
}

#[derive(Deserialize, schemars::JsonSchema)]
struct RepoParts {
    owner: String,
    name: String,
}

impl TryFrom<RepoParts> for GithubRepo {
    type Error = String;

    /// Off the wire a repository is validated like one read from a remote URL, so a peer cannot
    /// name a path.
    fn try_from(parts: RepoParts) -> Result<Self, String> {
        GithubRepo::checked(&parts.owner, &parts.name)
            .ok_or_else(|| format!("{}/{} is not a GitHub repository", parts.owner, parts.name))
    }
}

impl fmt::Display for GithubRepo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.owner, self.name)
    }
}

/// The `(host, path, over_ssh)` of a remote URL in a form git accepts (`http(s)`, `git`, `ssh`
/// or scp), `None` for anything else — a local path, another scheme, a non-numeric port. Public so
/// a caller that is not limited to github.com (the `gh-token` resolver, #1531: a token's forge may
/// be a GitHub Enterprise host) can reuse the same parsing [`GithubRepo::from_remote_url`] does.
pub fn split_remote(url: &str) -> Option<(&str, &str, bool)> {
    let url = url.trim();
    let (host, path, over_ssh) = match url.split_once("://") {
        Some((scheme, rest)) => {
            let over_ssh = match scheme.to_ascii_lowercase().as_str() {
                "https" | "http" | "git" => false,
                "ssh" => true,
                _ => return None,
            };
            let (authority, path) = rest.split_once('/')?;
            let host_port = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
            let host = match host_port.split_once(':') {
                Some((host, port)) if port.bytes().all(|b| b.is_ascii_digit()) => host,
                Some(_) => return None,
                None => host_port,
            };
            (host, path, over_ssh)
        }
        None => {
            // scp form: `[user@]host:path`, with no `/` before the colon.
            let (user_host, path) = url.split_once(':')?;
            if user_host.contains('/') {
                return None;
            }
            let host = user_host.rsplit_once('@').map_or(user_host, |(_, h)| h);
            (host, path, true)
        }
    };
    Some((host, path, over_ssh))
}

/// How long `ssh -G` may take. It makes no connection, but a `Match exec` or `CanonicalizeHostname`
/// line in the user's configuration can run a command or a DNS lookup, so it is bounded.
const SSH_G_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// The `HostName` line of `ssh -G` output (`hostname <name>`), lower-cased.
pub fn hostname_from_ssh_g(output: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let (key, value) = line.split_once(' ')?;
        key.eq_ignore_ascii_case("hostname")
            .then(|| value.trim().to_ascii_lowercase())
            .filter(|v| !v.is_empty())
    })
}

/// The real host behind SSH alias `host`, as `ssh -G <host>` reports it on this machine; `None`
/// when `ssh` is missing, fails or takes longer than 5 seconds. Blocking. Only the user's machine
/// has the `~/.ssh/config` that defines an alias, so only the client and a host-process daemon
/// call this (#1475); a container daemon is told the answer instead.
pub fn ssh_resolved_hostname(host: &str) -> Option<String> {
    let mut cmd = std::process::Command::new("ssh");
    crate::platform::process::no_window(&mut cmd)
        .arg("-G")
        .arg("--")
        .arg(host);
    match crate::platform::process::run_bounded(cmd, SSH_G_TIMEOUT) {
        crate::platform::process::RunOutcome::Exited {
            code: 0, stdout, ..
        } => hostname_from_ssh_g(&String::from_utf8_lossy(&stdout)),
        _ => None,
    }
}

/// Whether `host` is github.com's own SSH host, which needs no resolving.
fn is_github_ssh_host(host: &str) -> bool {
    host.eq_ignore_ascii_case("github.com") || host.eq_ignore_ascii_case("ssh.github.com")
}

/// The SSH host of `url` that may be an alias of github.com, lower-cased: an SSH (or scp-form)
/// remote whose host is not GitHub's and is a plain host name. Anything that could be read as an
/// option or holds a shell or `ssh` token (`-oProxyCommand=…`, a space, `;`, `%`) is never one, so
/// it never reaches `ssh -G`.
pub fn ssh_alias_candidate(url: &str) -> Option<String> {
    let (host, _, over_ssh) = split_remote(url)?;
    let plain = !host.is_empty()
        && !host.starts_with('-')
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
    (over_ssh && plain && !is_github_ssh_host(host)).then(|| host.to_ascii_lowercase())
}

/// `remotes` with each SSH host alias that `resolve` maps to github.com (or ssh.github.com)
/// rewritten to the equivalent `ssh://git@github.com/<path>` URL, so the pure parser and every
/// consumer of the remote list recognise it (#1475). `resolve` is asked about each
/// [`ssh_alias_candidate`] host once per call, whatever the number of remotes naming it; any other
/// remote is untouched, and so is one whose alias resolves elsewhere or not at all.
pub fn resolve_ssh_aliases_with(
    remotes: Vec<GitRemote>,
    resolve: &dyn Fn(&str) -> Option<String>,
) -> Vec<GitRemote> {
    let mut seen = std::collections::HashMap::new();
    remotes
        .into_iter()
        .map(|mut r| {
            if let Some(url) = alias_to_github(&r.url, &mut seen, resolve) {
                r.url = url;
            }
            r
        })
        .collect()
}

/// [`resolve_ssh_aliases_with`] for one URL (`git remote get-url`): the URL itself when it is no
/// alias of github.com.
pub fn resolve_ssh_alias_url_with(url: &str, resolve: &dyn Fn(&str) -> Option<String>) -> String {
    alias_to_github(url, &mut std::collections::HashMap::new(), resolve)
        .unwrap_or_else(|| url.to_string())
}

/// What resolves an SSH host to its real host name, as `ssh -G` does.
pub type HostResolver<'a> = &'a dyn Fn(&str) -> Option<String>;

/// A resolver for [`resolve_ssh_aliases_with`] that knows `github_aliases` (lower-cased hosts the
/// user's machine resolved to github.com, #1475) and asks `fallback`, when there is one, about any
/// other host.
pub fn known_github_aliases<'a>(
    github_aliases: &'a std::collections::BTreeSet<String>,
    fallback: Option<HostResolver<'a>>,
) -> impl Fn(&str) -> Option<String> + 'a {
    move |host: &str| {
        if github_aliases.contains(host) {
            Some("github.com".to_string())
        } else {
            fallback.and_then(|f| f(host))
        }
    }
}

fn alias_to_github(
    url: &str,
    seen: &mut std::collections::HashMap<String, Option<String>>,
    resolve: &dyn Fn(&str) -> Option<String>,
) -> Option<String> {
    let host = ssh_alias_candidate(url)?;
    let real = seen
        .entry(host)
        .or_insert_with_key(|h| resolve(h))
        .clone()?;
    if !is_github_ssh_host(&real) {
        return None;
    }
    let (_, path, _) = split_remote(url)?;
    let rewritten = format!("ssh://git@github.com/{}", path.trim_start_matches('/'));
    GithubRepo::from_remote_url(&rewritten).map(|_| rewritten)
}

/// Which remote the issue source reads (contracts/remote-list-rpc.md §4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteChoice {
    /// `origin` if it is on GitHub, else the first GitHub remote in config order.
    Github {
        /// The remote's name.
        remote: String,
        /// The repository it names.
        repo: GithubRepo,
    },
    /// No remote, or none on github.com (FR-002).
    NoGithubRemote,
}

/// Choose the remote whose issues are offered (spec Edge Cases, "several remotes").
pub fn choose_remote(remotes: &[GitRemote]) -> RemoteChoice {
    let on_github = |r: &GitRemote| {
        GithubRepo::from_remote_url(&r.url).map(|repo| RemoteChoice::Github {
            remote: r.name.clone(),
            repo,
        })
    };
    remotes
        .iter()
        .filter(|r| r.name == "origin")
        .find_map(on_github)
        .or_else(|| remotes.iter().find_map(on_github))
        .unwrap_or(RemoteChoice::NoGithubRemote)
}

/// The OS whose conventions [`locate_gh`] follows. Passed in rather than read from the host, so
/// every OS's table, separator and file name is tested on every CI host (research R3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostOs {
    /// Linux and other Unix desktops.
    Linux,
    /// macOS.
    MacOs,
    /// Windows.
    Windows,
}

impl HostOs {
    /// The OS this build runs on — the one `cfg` in the lookup.
    pub fn current() -> HostOs {
        HostOs::Linux
    }

    /// The GitHub CLI's file name on this OS.
    pub fn exe_name(self) -> &'static str {
        match self {
            HostOs::Windows => "gh.exe",
            HostOs::Linux | HostOs::MacOs => "gh",
        }
    }

    /// The separator between `PATH` entries on this OS.
    pub fn path_separator(self) -> char {
        match self {
            HostOs::Windows => ';',
            HostOs::Linux | HostOs::MacOs => ':',
        }
    }

    /// Whether `dir` is absolute on this OS, judged by text so every OS's rule is testable on
    /// any host: `/…` on Unix; `X:\…`, `X:/…` or a `\\server\share` UNC path on Windows. `gh`
    /// runs in the user's home, so a relative candidate would resolve somewhere else.
    fn is_absolute(self, dir: &str) -> bool {
        match self {
            HostOs::Linux | HostOs::MacOs => dir.starts_with('/'),
            HostOs::Windows => {
                let bytes = dir.as_bytes();
                dir.starts_with("\\\\")
                    || (bytes.len() >= 3
                        && bytes[0].is_ascii_alphabetic()
                        && bytes[1] == b':'
                        && matches!(bytes[2], b'\\' | b'/'))
            }
        }
    }

    /// Where `gh`'s installers put it, for a launch whose `PATH` does not say (research R3).
    fn well_known_dirs(
        self,
        home: Option<&Path>,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Vec<PathBuf> {
        let under_home = |parts: &[&str]| {
            home.map(|h| {
                parts
                    .iter()
                    .fold(h.to_path_buf(), |dir, part| dir.join(part))
            })
        };
        match self {
            HostOs::MacOs => [
                Some(PathBuf::from("/opt/homebrew/bin")),
                Some(PathBuf::from("/usr/local/bin")),
                Some(PathBuf::from("/opt/local/bin")),
                under_home(&[".local", "bin"]),
                under_home(&[".local", "share", "mise", "shims"]),
            ]
            .into_iter()
            .flatten()
            .collect(),
            HostOs::Linux => [
                Some(PathBuf::from("/usr/local/bin")),
                Some(PathBuf::from("/usr/bin")),
                Some(PathBuf::from("/snap/bin")),
                Some(PathBuf::from("/home/linuxbrew/.linuxbrew/bin")),
                under_home(&[".linuxbrew", "bin"]),
                under_home(&[".local", "bin"]),
                under_home(&["bin"]),
                under_home(&[".local", "share", "mise", "shims"]),
            ]
            .into_iter()
            .flatten()
            .collect(),
            // Built as text with `\`, not with `Path::join`, so the Windows table is the same
            // strings on every host.
            HostOs::Windows => [
                ("ProgramFiles", r"\GitHub CLI"),
                ("ProgramFiles(x86)", r"\GitHub CLI"),
                ("LOCALAPPDATA", r"\Microsoft\WinGet\Links"),
                ("USERPROFILE", r"\scoop\shims"),
                ("ProgramData", r"\chocolatey\bin"),
            ]
            .into_iter()
            .filter_map(|(var, tail)| {
                env(var)
                    .filter(|base| !base.is_empty())
                    .map(|base| PathBuf::from(format!("{}{tail}", base.trim_end_matches('\\'))))
            })
            .collect(),
        }
    }
}

/// Everything [`locate_gh`] reads, injected so the walk is a pure function (research R3).
pub struct LocateInputs<'a> {
    /// Whose conventions to follow.
    pub os: HostOs,
    /// The `PATH` the environment-include snapshot contributes, if any ([`env_include_path`]).
    pub env_include_path: Option<&'a str>,
    /// This process's own `PATH`.
    pub process_path: &'a str,
    /// The user's home directory.
    pub home: Option<&'a Path>,
    /// Reads an environment variable (`ProgramFiles`, `LOCALAPPDATA`, …).
    pub env: &'a dyn Fn(&str) -> Option<String>,
    /// Whether a file exists: `Path::is_file` in production, a fake set in tests.
    pub exists: &'a dyn Fn(&Path) -> bool,
}

/// The `PATH` an environment-include snapshot contributes, its key matched ignoring case
/// (Windows spells it `Path`).
pub fn env_include_path(vars: &[(String, String)]) -> Option<&str> {
    vars.iter()
        .find(|(key, _)| key.eq_ignore_ascii_case("PATH"))
        .map(|(_, value)| value.as_str())
}

/// The directories searched for `gh`, in order, each once (contracts/github-issue-source.md §1).
///
/// Env-include `PATH`, then process `PATH`, then the OS's well-known directories. Split on
/// [`HostOs::path_separator`], never the host's `split_paths`; duplicates keep their first position
/// and empty components are dropped.
pub fn candidate_dirs(inputs: &LocateInputs) -> Vec<PathBuf> {
    let separator = inputs.os.path_separator();
    let from_paths = [inputs.env_include_path, Some(inputs.process_path)]
        .into_iter()
        .flatten()
        .flat_map(|path| path.split(separator))
        // Windows allows a quoted entry; on Unix `"` is an ordinary file-name character.
        .map(|entry| match inputs.os {
            HostOs::Windows => entry.trim_matches('"'),
            HostOs::Linux | HostOs::MacOs => entry,
        })
        .filter(|entry| inputs.os.is_absolute(entry))
        .map(PathBuf::from);
    let well_known = inputs
        .os
        .well_known_dirs(inputs.home, inputs.env)
        .into_iter()
        .filter(|dir| inputs.os.is_absolute(&dir.to_string_lossy()));
    let mut dirs: Vec<PathBuf> = Vec::new();
    for dir in from_paths.chain(well_known) {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

/// The first candidate directory holding `gh`, as an absolute path to spawn.
///
/// The file name is [`HostOs::exe_name`], never the host's `PATHEXT`.
pub fn locate_gh(inputs: &LocateInputs) -> Option<PathBuf> {
    candidate_dirs(inputs)
        .into_iter()
        .map(|dir| dir.join(inputs.os.exe_name()))
        .find(|candidate| (inputs.exists)(candidate))
}

/// [`locate_gh`] on this machine: its OS, its home directory, its environment and its files,
/// with `process_path` standing for this process's `PATH` — the client passes its own, and the
/// tests pass the one a launcher would hand it.
pub fn locate_gh_on_host(env_include_path: Option<&str>, process_path: &str) -> Option<PathBuf> {
    let home = directories::BaseDirs::new().map(|dirs| dirs.home_dir().to_path_buf());
    locate_gh(&LocateInputs {
        os: HostOs::current(),
        env_include_path,
        process_path,
        home: home.as_deref(),
        env: &|name| std::env::var(name).ok(),
        exists: &|path| path.is_file(),
    })
}

/// The login GitHub shows for an issue whose author's account is gone (038 FR-002).
pub const GHOST_LOGIN: &str = "ghost";

/// What stands between the parts of a row's line and of its match text.
const PART_SEPARATOR: &str = "  ·  ";

/// One open issue, as the picker shows and ranks it (034 data-model §2, 038 data-model §1).
///
/// Held only in the open form (034 FR-023). No `Serialize`, so no code path can persist it
/// (SC-006), and a hand-written `Debug` that redacts the reporter and the description, so no log
/// can print them (038 FR-025).
#[derive(Clone, PartialEq, Eq)]
pub struct Issue {
    number: u64,
    title: String,
    labels: Vec<String>,
    updated_at: String,
    /// The author's login; [`GHOST_LOGIN`] when GitHub reports none. Never empty.
    reporter: String,
    /// The start of the body as plain text ([`description_from`]); empty when there is none.
    description: String,
    /// The whole body as plain text ([`Issue::described`]), for a prompt template's
    /// `{issue_body}` (feature 1161). Never persisted or serialised; `Debug` leaves it out.
    body: String,
    row_text: String,
    /// The Jira key (`ABC-123`) of an issue read from Jira; `None` for a GitHub issue.
    key: Option<String>,
    /// The Jira issue type's name (`Bug`); `None` for a GitHub issue and for one without a type.
    type_name: Option<String>,
    /// The Jira ticket's current status; `None` for a GitHub issue and for a ticket Jira reported
    /// none for. Takes no part in matching or ordering (1101 FR-011).
    status: Option<crate::trackers::jira_status::TicketStatus>,
    /// The issue is closed: only a filtered GitHub search lists one (feature 1400 data-model §8).
    /// `false` for every default-listed and every Jira issue. Takes no part in matching or ordering.
    closed: bool,
}

/// Where a match's emphasis lands on a row's two lines (038 data-model §3): byte ranges of
/// [`Issue::title_line`] and of [`Issue::details_line`], each list sorted, non-overlapping and on
/// character boundaries.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RowEmphasis {
    /// Ranges of the title line.
    pub title: Vec<Range<usize>>,
    /// Ranges of the details line.
    pub details: Vec<Range<usize>>,
}

/// One of a row's two lines.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Line {
    Title,
    Details,
}

/// A stretch of the match text that is also shown on a line: `len` bytes, at `in_row` of
/// [`Issue::row_text`] and at `in_line` of `line`.
struct Part {
    line: Line,
    in_row: usize,
    in_line: usize,
    len: usize,
}

impl Issue {
    /// An issue reported by [`GHOST_LOGIN`], without a description, with its match text derived
    /// once, here. The reporter is set with [`Issue::reported_by`], the description with
    /// [`Issue::described`].
    pub fn new(number: u64, title: String, labels: Vec<String>, updated_at: String) -> Issue {
        let mut issue = Issue {
            number,
            title,
            labels,
            updated_at,
            reporter: GHOST_LOGIN.to_string(),
            description: String::new(),
            body: String::new(),
            row_text: String::new(),
            key: None,
            type_name: None,
            status: None,
            closed: false,
        };
        issue.row_text = issue.match_text();
        issue
    }

    /// A Jira issue: shown and ticketed by `key` (`ABC-123`) where a GitHub issue has `#number`.
    /// `number` is the key's numeric part, what picks and merges identify the issue by.
    pub fn jira(
        key: &str,
        number: u64,
        summary: String,
        labels: Vec<String>,
        updated_at: String,
    ) -> Issue {
        let mut issue = Issue::new(number, summary, labels, updated_at);
        issue.key = Some(key.to_string());
        issue.row_text = issue.match_text();
        issue
    }

    /// The same issue with its Jira issue type's name, which joins the labels when a type is chosen.
    pub fn with_type_name(mut self, name: &str) -> Issue {
        self.type_name = Some(name.to_string());
        self
    }

    /// The same issue with its Jira status.
    pub fn with_status(
        mut self,
        status: Option<crate::trackers::jira_status::TicketStatus>,
    ) -> Issue {
        self.status = status;
        self
    }

    /// The same issue, closed or not (feature 1400: a search node's `state == "CLOSED"`).
    pub fn closed(mut self, closed: bool) -> Issue {
        self.closed = closed;
        self
    }

    /// Whether the issue is closed; only a filtered GitHub search lists a closed issue.
    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// The Jira ticket's status, when Jira reported a usable one.
    pub fn status(&self) -> Option<&crate::trackers::jira_status::TicketStatus> {
        self.status.as_ref()
    }

    /// The Jira key, when the issue comes from Jira.
    pub fn key(&self) -> Option<&str> {
        self.key.as_deref()
    }

    /// The Jira issue type's name, when there is one.
    pub fn type_name(&self) -> Option<&str> {
        self.type_name.as_deref()
    }

    /// The ticket a worktree for this issue carries: the Jira key, else the decimal number.
    pub fn ticket(&self) -> String {
        self.key.clone().unwrap_or_else(|| self.number.to_string())
    }

    /// The same issue, reported by `login`. An empty login is no author: [`GHOST_LOGIN`].
    pub fn reported_by(mut self, login: &str) -> Issue {
        self.reporter = if login.is_empty() { GHOST_LOGIN } else { login }.to_string();
        self.row_text = self.match_text();
        self
    }

    /// The match text from the fields: the title line, then the details line after the separator.
    fn match_text(&self) -> String {
        format!(
            "{}{PART_SEPARATOR}{}",
            self.title_line(),
            self.details_line()
        )
    }

    /// The same issue, described by `body_text`: GitHub's plain-text rendering of its body, held as
    /// [`description_from`] gives it. The match text is unchanged (038 FR-014).
    pub fn described(mut self, body_text: &str) -> Issue {
        self.description = description_from(body_text);
        self.body = body_text.to_string();
        self
    }

    /// The issue's whole body as plain text; empty when there is none (feature 1161, FR-003).
    pub fn body(&self) -> &str {
        &self.body
    }

    /// The start of the issue's body as one plain paragraph, at most [`DESCRIPTION_MAX_CHARS`]
    /// characters and a `…`; empty when the body holds no text (038 FR-020, FR-022). Shown in the
    /// row's tooltip, never ranked.
    pub fn description(&self) -> &str {
        &self.description
    }

    /// The issue number; the ticket is its decimal text (FR-009).
    pub fn number(&self) -> u64 {
        self.number
    }

    /// The title as GitHub returns it.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Label names, at most 20 (research R2).
    pub fn labels(&self) -> &[String] {
        &self.labels
    }

    /// RFC 3339 last update, as GitHub returns it.
    pub fn updated_at(&self) -> &str {
        &self.updated_at
    }

    /// The login of the issue's author as GitHub reports it, or [`GHOST_LOGIN`] (038 FR-002).
    pub fn reporter(&self) -> &str {
        &self.reporter
    }

    /// The match text, what the picker ranks: `#<number> <title>  ·  <reporter>`, plus
    /// `  ·  <l1>, <l2>` when labelled (034 research R12, 038 FR-009). A row shows
    /// [`Issue::title_line`] and [`Issue::details_line`] instead (038 data-model §4). The
    /// description is never in it (038 FR-014).
    pub fn row_text(&self) -> &str {
        &self.row_text
    }

    /// A row's first line: `#<number> <title>` (038 FR-001), `<key> <summary>` for a Jira issue.
    pub fn title_line(&self) -> String {
        match &self.key {
            Some(key) => format!("{key} {}", self.title),
            None => format!("#{} {}", self.number, self.title),
        }
    }

    /// A row's second line: the reporter, then `  ·  <l1>, <l2>` when labelled (038 FR-002,
    /// FR-003).
    pub fn details_line(&self) -> String {
        let mut line = self.reporter.clone();
        if !self.labels.is_empty() {
            line.push_str(PART_SEPARATOR);
            line.push_str(&self.labels.join(", "));
        }
        line
    }

    /// The parts of the match text, in its order: the title line, then the details line. The
    /// separators between them belong to no part, nor does the one inside the details line.
    fn parts(&self) -> Vec<Part> {
        let title_len = self.title_line().len();
        let details_at = title_len + PART_SEPARATOR.len();
        let mut parts = vec![
            Part {
                line: Line::Title,
                in_row: 0,
                in_line: 0,
                len: title_len,
            },
            Part {
                line: Line::Details,
                in_row: details_at,
                in_line: 0,
                len: self.reporter.len(),
            },
        ];
        if !self.labels.is_empty() {
            let labels_in_line = self.reporter.len() + PART_SEPARATOR.len();
            parts.push(Part {
                line: Line::Details,
                in_row: details_at + labels_in_line,
                in_line: labels_in_line,
                len: self.row_text.len() - details_at - labels_in_line,
            });
        }
        parts
    }

    /// Where `spans` — byte ranges of [`Issue::row_text`], as a match reports them — fall on the
    /// two lines (038 data-model §4).
    ///
    /// Total: a span is cut to the parts it covers, so a separator is never emphasised and a span
    /// outside the match text is dropped; one that cuts through a character is widened to it.
    pub fn emphasis(&self, spans: &[Range<usize>]) -> RowEmphasis {
        let row = self.row_text.as_str();
        let mut emphasis = RowEmphasis::default();
        let parts = self.parts();
        for span in spans {
            let start = floor_char_boundary(row, span.start);
            let end = ceil_char_boundary(row, span.end);
            for part in &parts {
                let from = start.max(part.in_row);
                let to = end.min(part.in_row + part.len);
                if from < to {
                    let rebased =
                        from - part.in_row + part.in_line..to - part.in_row + part.in_line;
                    match part.line {
                        Line::Title => emphasis.title.push(rebased),
                        Line::Details => emphasis.details.push(rebased),
                    }
                }
            }
        }
        emphasis.title = merged(emphasis.title);
        emphasis.details = merged(emphasis.details);
        emphasis
    }
}

/// The last character boundary of `text` at or before `at`.
fn floor_char_boundary(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// The first character boundary of `text` at or after `at`.
fn ceil_char_boundary(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at += 1;
    }
    at
}

/// `ranges` sorted, with overlapping and touching ranges made one.
fn merged(mut ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
    ranges.sort_by_key(|range| range.start);
    let mut merged: Vec<Range<usize>> = Vec::with_capacity(ranges.len());
    for range in ranges {
        match merged.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => merged.push(range),
        }
    }
    merged
}

/// The most characters of a body an issue holds as its description (038 data-model §2). Three
/// tooltip lines show far fewer; the bound keeps a body of GitHub's maximum length (65,536
/// characters) from being held, and from being shaped when the tooltip measures its lines.
pub const DESCRIPTION_MAX_CHARS: usize = 600;

/// What a description cut at [`DESCRIPTION_MAX_CHARS`] ends in.
const DESCRIPTION_CUT_MARK: char = '…';

/// An issue's description from its `bodyText`, GitHub's plain-text rendering of the body (038
/// data-model §2): every run of Unicode whitespace becomes one space and both ends are trimmed;
/// more than [`DESCRIPTION_MAX_CHARS`] characters are cut there, on a character boundary, and end
/// in `…`. Characters that show nothing are dropped: control characters, zero-width marks and the
/// marks that override the direction of text, so a body cannot reorder what the tooltip shows or
/// open an empty one. The two joiners that shape the letters beside them are kept where they have
/// a visible character on each side. A body with no text gives the empty string.
///
/// It reads no more of `body_text` than it keeps, so a very long body costs what a short one does.
pub fn description_from(body_text: &str) -> String {
    /// Ends `description` at the limit: no space or joiner is left before the mark.
    fn cut(mut description: String) -> String {
        let end = description
            .trim_end_matches(|c: char| c.is_whitespace() || is_joiner(c))
            .len();
        description.truncate(end);
        description.push(DESCRIPTION_CUT_MARK);
        description
    }

    let mut description = String::new();
    let mut kept = 0usize;
    for word in visible_words(body_text) {
        if !description.is_empty() {
            if kept == DESCRIPTION_MAX_CHARS {
                // More text follows the limit: cut before the space.
                return cut(description);
            }
            description.push(' ');
            kept += 1;
        }
        for c in word {
            if kept == DESCRIPTION_MAX_CHARS {
                return cut(description);
            }
            description.push(c);
            kept += 1;
        }
    }
    description
}

/// The words of `text` as they are shown: split on Unicode whitespace, each word's characters
/// without the invisible ones ([`is_invisible`]) and with a joiner only between two visible
/// characters ([`is_joiner`]); a word with nothing visible is left out. The one rule the 038
/// description ([`description_from`]) and 837's `PlainText` follow. Lazy, so a caller reads no more
/// of a word than it keeps.
pub(crate) fn visible_words(text: &str) -> impl Iterator<Item = VisibleChars<'_>> {
    text.split_whitespace()
        .filter(|word| word.chars().any(|c| !is_invisible(c) && !is_joiner(c)))
        .map(|word| VisibleChars {
            rest: word.chars(),
            seen_visible: false,
            joiners: Vec::new(),
            ready: std::collections::VecDeque::new(),
        })
}

/// One word's visible characters ([`visible_words`]).
pub(crate) struct VisibleChars<'a> {
    rest: std::str::Chars<'a>,
    seen_visible: bool,
    /// Joiners met since the word's last visible character: kept only once another follows.
    joiners: Vec<char>,
    /// Joiners and the visible character after them, still to be yielded.
    ready: std::collections::VecDeque<char>,
}

impl Iterator for VisibleChars<'_> {
    type Item = char;

    fn next(&mut self) -> Option<char> {
        loop {
            if let Some(c) = self.ready.pop_front() {
                return Some(c);
            }
            let c = self.rest.next()?;
            if is_invisible(c) {
                continue;
            }
            if is_joiner(c) {
                if self.seen_visible {
                    self.joiners.push(c);
                }
                continue;
            }
            self.seen_visible = true;
            if self.joiners.is_empty() {
                return Some(c);
            }
            self.ready.extend(self.joiners.drain(..));
            self.ready.push_back(c);
        }
    }
}

/// Whether `c` is drawn as nothing and shapes nothing: a control character, or one of Unicode's
/// format characters that hide or direct the text around them. The standard library knows no
/// general category, so the format characters are named by their ranges. The joiners are not
/// among them ([`is_joiner`]).
pub(crate) fn is_invisible(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{00AD}'
                | '\u{061C}'
                | '\u{180E}'
                | '\u{200B}'
                | '\u{200E}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2060}'..='\u{2064}'
                | '\u{2066}'..='\u{206F}'
                | '\u{FEFF}'
                | '\u{FFF9}'..='\u{FFFB}'
        )
}

/// Whether `c` is the zero-width non-joiner or joiner. Neither is drawn, but between two visible
/// characters they are part of the text: Persian spelling needs the first, and an emoji sequence
/// and the conjuncts of Indic scripts the second.
fn is_joiner(c: char) -> bool {
    matches!(c, '\u{200C}' | '\u{200D}')
}

/// What `Debug` prints in place of a reporter or a description.
const REDACTED: &str = "<redacted>";

/// Hand-written, so that the reporter and the description are never printed: a `{:?}` in a log line
/// or a panic message shows which issue, not who reported it or what its body says (038 FR-025). The match text is left out for the same
/// reason: from 038 M3 it holds the reporter too.
impl fmt::Debug for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Issue")
            .field("number", &self.number)
            .field("key", &self.key)
            .field("title", &self.title)
            .field("labels", &self.labels)
            .field("updated_at", &self.updated_at)
            .field("closed", &self.closed)
            .field("reporter", &REDACTED)
            .field("description", &REDACTED)
            .finish_non_exhaustive()
    }
}

/// One page of the open-issue connection (data-model §2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssuePage {
    /// This page's issues, most recently updated first.
    pub issues: Vec<Issue>,
    /// GitHub's `totalCount` of open issues.
    pub total_open: u64,
    /// Where the next page starts; `None` on the last page.
    pub next_cursor: Option<String>,
}

/// Why issues could not be read (FR-007, research R8). Every variant offers a retry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IssueLoadError {
    /// `gh` was not found (research R3).
    ToolMissing,
    /// Not signed in to GitHub, or the sign-in is no longer valid.
    NotSignedIn,
    /// The sign-in cannot see the repository, or the account cannot see the Jira project.
    NoAccess,
    /// GitHub could not be reached.
    Offline,
    /// Jira could not be reached: the transport's reason, at most 80 characters.
    Unreachable(String),
    /// Jira refused the email and API token (401, 403).
    CredentialsRefused,
    /// The site did not answer like Jira Cloud (a redirect, Data Center, another body).
    NotJiraCloud,
    /// GitHub's rate limit was reached.
    RateLimited,
    /// No answer within 10 seconds; `gh` was killed (research R6).
    TimedOut,
    /// Anything else: the first non-empty line `gh` printed.
    Other(String),
}

/// The fields read from an issue node, wherever the node comes from. A macro, so `concat!` can
/// put the one text into each query (038 contracts/issue-fields.md §1).
///
/// The body is not among them: with `bodyText` here a list of 1,000 issues took 1.88 times as long
/// to arrive (038 SC-008, research R14). The searches add it to their own nodes, and the listed
/// issues' descriptions follow in a second pass ([`DESCRIPTIONS_QUERY`]).
macro_rules! issue_node_selection {
    () => {
        "number title updatedAt labels(first: 20) { nodes { name } } author { login }"
    };
}
/// For `crate::trackers::github_filter`'s search queries (feature 1400), which select the same node.
pub(crate) use issue_node_selection;

/// The opening of the open-issue connection, shared by [`LIST_QUERY`] and [`DESCRIPTIONS_QUERY`]
/// so the second pass reads the pages the first read: same states, order and page size.
macro_rules! open_issues_connection {
    () => {
        concat!(
            "query($owner: String!, $name: String!, $cursor: String) { ",
            "repository(owner: $owner, name: $name) { ",
            "issues(states: OPEN, first: 100, after: $cursor, ",
            "orderBy: {field: UPDATED_AT, direction: DESC}) { "
        )
    };
}

/// The selection [`LIST_QUERY`], [`SEARCH_QUERY`] and [`SEARCH_WITH_NUMBER_QUERY`] share for an
/// issue node, so a node from any of them parses alike (038 FR-006).
pub const ISSUE_NODE_SELECTION: &str = issue_node_selection!();

/// The GraphQL document for one page of open issues (contracts/github-issue-source.md §3). One
/// line, so every argument `gh` receives is one line.
pub const LIST_QUERY: &str = concat!(
    open_issues_connection!(),
    "totalCount pageInfo { hasNextPage endCursor } ",
    "nodes { ",
    issue_node_selection!(),
    " } } } }"
);

/// Parse `gh api graphql` stdout for [`LIST_QUERY`] into a page.
///
/// A GraphQL `errors[]` entry of type `NOT_FOUND` is [`IssueLoadError::NoAccess`] (GitHub answers
/// a repository the sign-in cannot see exactly as one that does not exist); `RATE_LIMITED` is
/// [`IssueLoadError::RateLimited`]; any other error, or JSON that is not the expected shape, is
/// [`IssueLoadError::Other`].
pub fn parse_list_page(stdout: &[u8]) -> Result<IssuePage, IssueLoadError> {
    let json: serde_json::Value = serde_json::from_slice(stdout)
        .map_err(|e| IssueLoadError::Other(format!("GitHub's answer could not be read: {e}")))?;
    if let Some(error) = graphql_error(&json) {
        return Err(error);
    }
    let issues = &json["data"]["repository"]["issues"];
    let unexpected = || IssueLoadError::Other("GitHub's answer had no issue list".into());
    let total_open = issues["totalCount"].as_u64().ok_or_else(unexpected)?;
    let nodes = issues["nodes"].as_array().ok_or_else(unexpected)?;
    let next_cursor = next_cursor_of(issues);
    let issues = nodes
        .iter()
        .map(|node| issue_from_node(node).ok_or_else(unexpected))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(IssuePage {
        issues,
        total_open,
        next_cursor,
    })
}

/// Labels held per issue; the query asks for no more (research R2).
const LABELS_PER_ISSUE: usize = 20;

/// One `Issue` node, as [`ISSUE_NODE_SELECTION`] reads it: `number`, `title`, `updatedAt`,
/// `labels.nodes[].name`, `author.login`, and the `bodyText` a search node carries after it. A node
/// without an author — a deleted account — is still an issue, reported by [`GHOST_LOGIN`]; a node
/// without a body — every listed node, and a searched issue with none — is still an issue, without
/// a description.
pub(crate) fn issue_from_node(node: &serde_json::Value) -> Option<Issue> {
    let labels = node["labels"]["nodes"]
        .as_array()
        .map(|labels| {
            labels
                .iter()
                .filter_map(|label| label["name"].as_str().map(str::to_string))
                .take(LABELS_PER_ISSUE)
                .collect()
        })
        .unwrap_or_default();
    let issue = Issue::new(
        node["number"].as_u64()?,
        node["title"].as_str()?.to_string(),
        labels,
        node["updatedAt"].as_str().unwrap_or_default().to_string(),
    );
    Some(
        issue
            .reported_by(node["author"]["login"].as_str().unwrap_or_default())
            .described(node["bodyText"].as_str().unwrap_or_default()),
    )
}

/// The error a GraphQL `errors[]` array reports, if it has one.
pub(crate) fn graphql_error(json: &serde_json::Value) -> Option<IssueLoadError> {
    json["errors"].as_array()?.first().map(graphql_error_of)
}

/// The GraphQL error for the field at `path`, or else the first one.
pub(crate) fn graphql_error_at(json: &serde_json::Value, path: &[&str]) -> Option<IssueLoadError> {
    let errors = json["errors"].as_array()?;
    let at_path = |error: &&serde_json::Value| {
        error["path"]
            .as_array()
            .is_some_and(|p| p.len() == path.len() && p.iter().zip(path).all(|(a, b)| a == b))
    };
    errors
        .iter()
        .find(at_path)
        .or_else(|| errors.first())
        .map(graphql_error_of)
}

/// What one GraphQL `errors[]` entry means for the user.
pub(crate) fn graphql_error_of(error: &serde_json::Value) -> IssueLoadError {
    match error["type"].as_str() {
        Some("NOT_FOUND") => IssueLoadError::NoAccess,
        Some("RATE_LIMITED") => IssueLoadError::RateLimited,
        _ => IssueLoadError::Other(
            error["message"]
                .as_str()
                .unwrap_or("GitHub reported an error")
                .to_string(),
        ),
    }
}

/// The arguments after `gh` for one page: only the repository and the cursor leave the machine
/// (FR-025).
///
/// Every variable is a raw string (`-f`): `-F` would turn a repository named `1` or `true` into a
/// number or a boolean (contracts/github-issue-source.md §3).
pub fn list_args(repo: &GithubRepo, cursor: Option<&str>) -> Vec<String> {
    page_args(LIST_QUERY, repo, cursor)
}

/// The arguments after `gh` every GraphQL request starts with: github.com, then `query` as a raw
/// string. Each caller appends its own variables, every string one `-f`.
pub(crate) fn graphql_args(query: &str) -> Vec<String> {
    [
        "api",
        "graphql",
        "--hostname",
        "github.com",
        "-f",
        &format!("query={query}"),
    ]
    .map(str::to_string)
    .to_vec()
}

/// The arguments after `gh` for one page of the open-issue connection read with `query`.
fn page_args(query: &str, repo: &GithubRepo, cursor: Option<&str>) -> Vec<String> {
    let mut args = graphql_args(query);
    args.extend([
        "-f".to_string(),
        format!("owner={}", repo.owner),
        "-f".to_string(),
        format!("name={}", repo.name),
    ]);
    if let Some(cursor) = cursor {
        args.push("-f".into());
        args.push(format!("cursor={cursor}"));
    }
    args
}

/// The GraphQL document for a search beyond the loaded issues (contracts/github-issue-source.md
/// §3). One line, like [`LIST_QUERY`].
pub const SEARCH_QUERY: &str = concat!(
    "query($q: String!) { search(type: ISSUE, query: $q, first: 50) { ",
    "nodes { ... on Issue { ",
    issue_node_selection!(),
    " bodyText state } } } }"
);

/// [`SEARCH_QUERY`] plus the issue whose number was typed: GitHub's search does not match an issue
/// by its number (research R2). A second document, because GraphQL rejects a declared variable the
/// query does not use.
pub const SEARCH_WITH_NUMBER_QUERY: &str = concat!(
    "query($q: String!, $owner: String!, $name: String!, ",
    "$n: Int!) { search(type: ISSUE, query: $q, first: 50) { nodes { ... on Issue { ",
    issue_node_selection!(),
    " bodyText state } } } repository(owner: $owner, name: $name) ",
    "{ issue(number: $n) { ",
    issue_node_selection!(),
    " bodyText state } } }"
);

/// The arguments after `gh` for a search beyond the loaded issues: only the typed text and — for a
/// typed number — the repository and that number leave the machine (FR-025).
///
/// `N` or `#N` with `N` fitting GraphQL's `Int` also looks the number up, because search never
/// matches an issue by its number. The number is the only `-F` (typed) variable; every string stays
/// `-f` (contracts/github-issue-source.md §3).
pub fn search_args(repo: &GithubRepo, text: &str) -> Vec<String> {
    let number = typed_issue_number(text);
    let query = if number.is_some() {
        SEARCH_WITH_NUMBER_QUERY
    } else {
        SEARCH_QUERY
    };
    let mut args = graphql_args(query);
    args.extend([
        "-f".to_string(),
        format!("q=repo:{repo} is:issue is:open {text}"),
    ]);
    if let Some(n) = number {
        args.extend([
            "-f".to_string(),
            format!("owner={}", repo.owner),
            "-f".to_string(),
            format!("name={}", repo.name),
            "-F".to_string(),
            format!("n={n}"),
        ]);
    }
    args
}

/// The issue number `text` names, when it is nothing but `N` or `#N` and `N` fits GraphQL's `Int`.
fn typed_issue_number(text: &str) -> Option<i32> {
    let digits = text.trim();
    let digits = digits.strip_prefix('#').unwrap_or(digits);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// Parse `gh api graphql` stdout for [`SEARCH_QUERY`] or [`SEARCH_WITH_NUMBER_QUERY`].
///
/// The result is the search hits followed by the looked-up issue, open only, each number once. A
/// number that is a pull request's or does not exist answers `NOT_FOUND` at
/// `["repository","issue"]`; that alone is "no such open issue", not a failure. Any other GraphQL
/// error is classified as [`parse_list_page`] classifies it.
pub fn parse_search(stdout: &[u8]) -> Result<Vec<Issue>, IssueLoadError> {
    let json: serde_json::Value = serde_json::from_slice(stdout)
        .map_err(|e| IssueLoadError::Other(format!("GitHub's answer could not be read: {e}")))?;
    let lookup_not_found = |error: &serde_json::Value| {
        error["type"] == "NOT_FOUND" && error["path"] == serde_json::json!(["repository", "issue"])
    };
    if let Some(errors) = json["errors"].as_array() {
        if let Some(other) = errors.iter().find(|e| !lookup_not_found(e)) {
            return Err(graphql_error_of(other));
        }
    }
    let data = &json["data"];
    let hits = data["search"]["nodes"]
        .as_array()
        .ok_or_else(|| IssueLoadError::Other("GitHub's answer had no search results".into()))?;
    let mut found: Vec<Issue> = Vec::new();
    let lookup = &data["repository"]["issue"];
    for node in hits.iter().chain(lookup.is_object().then_some(lookup)) {
        // A pull request is an empty node under `... on Issue`; a closed issue is not open.
        if node["state"] != "OPEN" {
            continue;
        }
        if let Some(issue) = issue_from_node(node) {
            if !found.iter().any(|held| held.number == issue.number) {
                found.push(issue);
            }
        }
    }
    Ok(found)
}

/// The searched issues the loaded list does not already hold, in GitHub's order (FR-005a
/// "without duplicates").
pub fn merge_searched(loaded: &[Issue], searched: Vec<Issue>) -> Vec<Issue> {
    searched
        .into_iter()
        .filter(|issue| !loaded.iter().any(|held| held.number == issue.number))
        .collect()
}

/// Open issues the form holds at most (FR-004).
pub const ISSUE_LOAD_CAP: usize = 1_000;

/// The open issues a load produced (data-model §2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueListing {
    /// Most recently updated first, at most [`ISSUE_LOAD_CAP`].
    pub issues: Vec<Issue>,
    /// GitHub's count of open issues.
    pub total_open: u64,
    /// Every open issue is held, so search never needs to reach GitHub (FR-005a).
    pub complete: bool,
}

/// Where open issues come from (research R7): [`GhCli`] in production, [`FakeIssueSource`] in
/// tests. The paging, cap and classification around it are pure functions in this module.
pub trait IssueSource: IssueLookup {
    /// One page of open issues, most recently updated first.
    fn list_open(
        &self,
        repo: &GithubRepo,
        cursor: Option<&str>,
    ) -> Result<IssuePage, IssueLoadError>;

    /// Open issues matching `text` on GitHub's side (FR-005a), unfiltered: the caller holds them
    /// to FR-005's rule.
    fn search_open(&self, repo: &GithubRepo, text: &str) -> Result<Vec<Issue>, IssueLoadError>;

    /// One page of the open issues' descriptions, in the order [`IssueSource::list_open`] lists
    /// them (038 FR-024): the second pass, read after the list has arrived.
    fn describe_open(
        &self,
        repo: &GithubRepo,
        cursor: Option<&str>,
    ) -> Result<DescriptionPage, IssueLoadError>;

    /// One page of the issues `search` selects, in its order, with their bodies; issues of
    /// another repository and pull requests already dropped (feature 1400
    /// contracts/source-and-storage.md §1).
    fn search_page(
        &self,
        _repo: &GithubRepo,
        _search: &crate::trackers::github_filter::ScopedSearch,
        _cursor: Option<&str>,
    ) -> Result<IssuePage, crate::trackers::github_filter::FilterFailure> {
        Err(not_supported().into())
    }

    /// The first issues a search beyond a filtered list selects (feature 1400 FR-016), no cursor.
    fn search_filtered(
        &self,
        _repo: &GithubRepo,
        _search: &crate::trackers::github_filter::ScopedSearch,
    ) -> Result<Vec<Issue>, crate::trackers::github_filter::FilterFailure> {
        Err(not_supported().into())
    }

    /// One page of the repository's label names (feature 1400 research R10).
    fn labels_page(
        &self,
        _repo: &GithubRepo,
        _cursor: Option<&str>,
    ) -> Result<NamePage, IssueLoadError> {
        Err(not_supported())
    }

    /// One page of the repository's open milestones' titles (feature 1400 US6, research R10).
    fn milestones_page(
        &self,
        _repo: &GithubRepo,
        _cursor: Option<&str>,
    ) -> Result<NamePage, IssueLoadError> {
        Err(not_supported())
    }

    /// The repository's assignable users whose login or name matches `text` (feature 1400 US6).
    fn assignable_users(
        &self,
        _repo: &GithubRepo,
        _text: &str,
    ) -> Result<Vec<crate::trackers::github_filter::Person>, IssueLoadError> {
        Err(not_supported())
    }
}

/// What an [`IssueSource`] without filtered requests answers them with.
fn not_supported() -> IssueLoadError {
    IssueLoadError::Other("not supported".into())
}

/// One page of names (labels, milestone titles) read from a repository connection (feature 1400).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NamePage {
    /// The names, as GitHub spells them, in its order.
    pub names: Vec<String>,
    /// Where the next page starts; `None` on the last page.
    pub next_cursor: Option<String>,
}

/// Load open issues page by page, up to [`ISSUE_LOAD_CAP`] (contracts/github-issue-source.md §4).
///
/// Pages until there is no next cursor or the cap is held, truncating the page that crosses it.
/// The first error aborts the whole load: a partial list is never shown as the list.
pub fn load_listing(
    source: &dyn IssueSource,
    repo: &GithubRepo,
) -> Result<IssueListing, IssueLoadError> {
    let paged = load_pages(|cursor| source.list_open(repo, cursor))?;
    Ok(IssueListing {
        complete: paged.issues.len() as u64 >= paged.total_open,
        issues: paged.issues,
        total_open: paged.total_open,
    })
}

/// What [`load_pages`] gathered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PagedIssues {
    /// The issues, in the order the pages came, at most [`ISSUE_LOAD_CAP`].
    pub issues: Vec<Issue>,
    /// The last page's `total_open`.
    pub total_open: u64,
    /// The last page held no cursor and nothing was cut: the source has nothing more to give.
    pub exhausted: bool,
}

/// The paging and cap rule both providers share: ask `fetch` for pages (with the previous page's
/// cursor) until there is no next cursor or [`ISSUE_LOAD_CAP`] issues are held, truncating the page
/// that crosses the cap. The first error aborts the load: a partial list is never shown as the list.
/// Generic over the error, so a JQL run (feature 1186) pages through the same rule.
pub fn load_pages<E>(
    mut fetch: impl FnMut(Option<&str>) -> Result<IssuePage, E>,
) -> Result<PagedIssues, E> {
    let mut issues: Vec<Issue> = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let page = fetch(cursor.as_deref())?;
        // A page that adds nothing, or hands back the cursor it was asked with, would be asked
        // for again forever: end the load with what is held.
        let stalled = page.issues.is_empty() || page.next_cursor == cursor;
        issues.extend(page.issues);
        if stalled || issues.len() >= ISSUE_LOAD_CAP || page.next_cursor.is_none() {
            let cut = issues.len() > ISSUE_LOAD_CAP;
            issues.truncate(ISSUE_LOAD_CAP);
            return Ok(PagedIssues {
                exhausted: page.next_cursor.is_none() && !cut,
                total_open: page.total_open,
                issues,
            });
        }
        cursor = page.next_cursor;
    }
}

/// The GraphQL document for one page of the description pass (038 contracts/issue-fields.md §6):
/// the connection [`LIST_QUERY`] reads, in its order and page size, selecting only each issue's
/// number and its body as text. One line, like every query.
pub const DESCRIPTIONS_QUERY: &str = concat!(
    open_issues_connection!(),
    "pageInfo { hasNextPage endCursor } nodes { number bodyText } } } }"
);

/// The arguments after `gh` for one page of descriptions: what [`list_args`] sends, but for the
/// query (038 FR-026).
pub fn descriptions_args(repo: &GithubRepo, cursor: Option<&str>) -> Vec<String> {
    page_args(DESCRIPTIONS_QUERY, repo, cursor)
}

/// The GraphQL document for one page of the repository's labels (feature 1400 research R10). One
/// line, like every query.
pub const LABELS_QUERY: &str = concat!(
    "query($owner: String!, $name: String!, $cursor: String) { ",
    "repository(owner: $owner, name: $name) { ",
    "labels(first: 100, after: $cursor, orderBy: {field: NAME, direction: ASC}) { ",
    "pageInfo { hasNextPage endCursor } nodes { name } } } }"
);

/// The arguments after `gh` for one page of labels: only the repository and the cursor leave the
/// machine (feature 1400 contracts/source-and-storage.md §2).
pub fn labels_args(repo: &GithubRepo, cursor: Option<&str>) -> Vec<String> {
    page_args(LABELS_QUERY, repo, cursor)
}

/// The GraphQL document for one page of the repository's open milestones (feature 1400 US6,
/// research R10); sorted by title locally. One line, like every query.
pub const MILESTONES_QUERY: &str = concat!(
    "query($owner: String!, $name: String!, $cursor: String) { ",
    "repository(owner: $owner, name: $name) { ",
    "milestones(first: 100, after: $cursor, states: OPEN) { ",
    "pageInfo { hasNextPage endCursor } nodes { title } } } }"
);

/// The arguments after `gh` for one page of open milestones: only the repository and the cursor
/// leave the machine (feature 1400 contracts/source-and-storage.md §2).
pub fn milestones_args(repo: &GithubRepo, cursor: Option<&str>) -> Vec<String> {
    page_args(MILESTONES_QUERY, repo, cursor)
}

/// The GraphQL document for the repository's assignable users matching `$q`, the first 50
/// (feature 1400 US6, research R10). One line, like every query.
pub const ASSIGNABLE_USERS_QUERY: &str = concat!(
    "query($owner: String!, $name: String!, $q: String!) { ",
    "repository(owner: $owner, name: $name) { ",
    "assignableUsers(query: $q, first: 50) { nodes { login name } } } }"
);

/// The arguments after `gh` for a people search: the repository and the typed text, as `-f`
/// raw strings (feature 1400 contracts/source-and-storage.md §2).
pub fn assignable_users_args(repo: &GithubRepo, text: &str) -> Vec<String> {
    let mut args = page_args(ASSIGNABLE_USERS_QUERY, repo, None);
    args.push("-f".into());
    args.push(format!("q={text}"));
    args
}

/// Pages the description pass reads at most: as many as hold [`ISSUE_LOAD_CAP`] issues, so a load
/// makes at most that many requests again (038 FR-026).
pub const DESCRIPTION_PAGE_CAP: usize = ISSUE_LOAD_CAP / 100;

/// One page of the description pass (038 FR-024).
#[derive(Clone, PartialEq, Eq)]
pub struct DescriptionPage {
    /// Each issue's number and its description ([`description_from`] of its `bodyText`), in the
    /// list's order.
    pub descriptions: Vec<(u64, String)>,
    /// Each issue's whole plain-text body, for the default prompt's `{issue_body}` (feature 1161).
    pub bodies: Vec<(u64, String)>,
    /// Where the next page starts; `None` on the last page.
    pub next_cursor: Option<String>,
}

/// Descriptions stay out of every log line and panic message (038 FR-025): `Debug` says how many
/// the page holds.
impl fmt::Debug for DescriptionPage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DescriptionPage")
            .field("descriptions", &self.descriptions.len())
            .field("bodies", &self.bodies.len())
            .field("next_cursor", &self.next_cursor)
            .finish()
    }
}

/// Parse `gh api graphql` stdout for [`DESCRIPTIONS_QUERY`] into a page.
///
/// Errors are classified as [`parse_list_page`] classifies them. A node without a body has an
/// empty description; a node without a number is skipped, since nothing held can take its text.
pub fn parse_descriptions_page(stdout: &[u8]) -> Result<DescriptionPage, IssueLoadError> {
    let json: serde_json::Value = serde_json::from_slice(stdout)
        .map_err(|e| IssueLoadError::Other(format!("GitHub's answer could not be read: {e}")))?;
    if let Some(error) = graphql_error(&json) {
        return Err(error);
    }
    let issues = &json["data"]["repository"]["issues"];
    let nodes = issues["nodes"]
        .as_array()
        .ok_or_else(|| IssueLoadError::Other("GitHub's answer had no issue list".into()))?;
    let mut descriptions = Vec::new();
    let mut bodies = Vec::new();
    for node in nodes {
        let Some(number) = node["number"].as_u64() else {
            continue;
        };
        let body_text = node["bodyText"].as_str().unwrap_or_default();
        descriptions.push((number, description_from(body_text)));
        bodies.push((number, body_text.to_string()));
    }
    Ok(DescriptionPage {
        descriptions,
        bodies,
        next_cursor: next_cursor_of(issues),
    })
}

/// Where the page after this one starts, from a connection's `pageInfo`; `None` on the last page.
pub(crate) fn next_cursor_of(connection: &serde_json::Value) -> Option<String> {
    let page_info = &connection["pageInfo"];
    if page_info["hasNextPage"].as_bool() == Some(true) {
        page_info["endCursor"].as_str().map(str::to_string)
    } else {
        None
    }
}

/// Put each of `page`'s descriptions on the held issue with that number. An issue the page does
/// not name keeps what it has, and a number that is not held is ignored: an issue can change
/// pages between the two passes.
pub fn describe_listed(issues: &mut [Issue], page: &DescriptionPage) {
    for (number, description) in &page.descriptions {
        if let Some(issue) = issues.iter_mut().find(|issue| issue.number == *number) {
            issue.description.clone_from(description);
        }
    }
    for (number, body) in &page.bodies {
        if let Some(issue) = issues.iter_mut().find(|issue| issue.number == *number) {
            issue.body.clone_from(body);
        }
    }
}

/// Where the description pass goes after `page`, which was asked for with `asked` and is the
/// `pages_read`-th page read: the next page's cursor, or `None` when the pass is over.
///
/// It ends where [`load_listing`] ends: on the last page, on a page that adds nothing or hands
/// back the cursor it was asked with, and once [`DESCRIPTION_PAGE_CAP`] pages are read.
pub fn next_description_cursor(
    asked: Option<&str>,
    page: &DescriptionPage,
    pages_read: usize,
) -> Option<String> {
    let next = page.next_cursor.as_deref()?;
    let stalled = page.descriptions.is_empty() || Some(next) == asked;
    if stalled || pages_read >= DESCRIPTION_PAGE_CAP {
        return None;
    }
    Some(next.to_string())
}

/// One issue known to be open (550 contracts/issue-lookup.md).
#[derive(Clone, PartialEq, Eq)]
pub struct IssueSnapshot {
    pub number: u64,
    pub title: String,
    pub labels: Vec<String>,
    /// The whole body as plain text, for the default prompt template (1161 FR-014). Never printed
    /// by `Debug`, persisted or serialised.
    pub body_text: String,
}

impl fmt::Debug for IssueSnapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IssueSnapshot")
            .field("number", &self.number)
            .field("title", &self.title)
            .field("labels", &self.labels)
            .field("body_text", &"<redacted>")
            .finish()
    }
}

impl IssueSnapshot {
    /// The same issue as the form's listing holds it, so the form and the tool derive names from
    /// one type (FR-016).
    pub fn into_issue(self) -> Issue {
        Issue::new(self.number, self.title, self.labels, String::new())
    }
}

/// An answer that is not an open issue: closed, or a pull request or a number that does not exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotOpen {
    pub closed: bool,
}

/// Why one issue could not be read for a worktree (550 FR-007).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IssueLookupError {
    /// The number is not an open issue of the repository.
    NotOpenIssue { closed: bool },
    /// The lookup itself failed.
    Load(IssueLoadError),
}

impl IssueLookupError {
    /// The plain-language reason: the form's text for a load failure, and the not-open reasons.
    pub fn message(&self, repo: &GithubRepo, number: u32) -> String {
        match self {
            Self::NotOpenIssue { closed: true } => format!("issue #{number} in {repo} is closed"),
            Self::NotOpenIssue { closed: false } => format!(
                "#{number} is not an open issue in {repo}: it may be a pull request or not exist"
            ),
            Self::Load(error) => error.message(repo),
        }
    }
}

/// Reading one issue by number (550 contracts/issue-lookup.md).
pub trait IssueLookup: crate::trackers::issue_details::IssueDetailsSource {
    fn read_issue(&self, repo: &GithubRepo, number: u32)
        -> Result<IssueSnapshot, IssueLookupError>;

    /// The title of issue `number` in any state, for the Overview (813 FR-015, BUG-1488): `None`
    /// when the number is no issue. The default goes through [`IssueLookup::read_issue`], so it
    /// knows only an open issue's title; [`GhCli`] reads a closed one's too.
    fn read_title(
        &self,
        repo: &GithubRepo,
        number: u32,
    ) -> Result<Option<String>, IssueLookupError> {
        open_title(self.read_issue(repo, number))
    }
}

/// An open-only lookup's answer as a title read: the title, `None` for anything not open.
fn open_title(
    read: Result<IssueSnapshot, IssueLookupError>,
) -> Result<Option<String>, IssueLookupError> {
    match read {
        Ok(issue) => Ok(Some(issue.title)),
        Err(IssueLookupError::NotOpenIssue { .. }) => Ok(None),
        Err(error) => Err(error),
    }
}

/// The GraphQL document for one issue by number. One line, like [`LIST_QUERY`].
pub const ISSUE_QUERY: &str = "query($owner: String!, $name: String!, $n: Int!) { \
repository(owner: $owner, name: $name) { issue(number: $n) { number title state \
labels(first: 20) { nodes { name } } bodyText } } }";

/// The arguments after `gh` for one issue: only the owner, the name and the number leave the
/// machine (FR-008). The number is the only typed (`-F`) variable.
pub fn lookup_args(repo: &GithubRepo, number: u32) -> Vec<String> {
    numbered_args(ISSUE_QUERY, repo, number)
}

/// The arguments after `gh` for `query` about issue `number`: the owner, the name and the number,
/// the only typed (`-F`) variable. The lookup's shape, shared by 837's details read.
pub(crate) fn numbered_args(query: &str, repo: &GithubRepo, number: u32) -> Vec<String> {
    [
        "api".to_string(),
        "graphql".to_string(),
        "--hostname".to_string(),
        "github.com".to_string(),
        "-f".to_string(),
        format!("query={query}"),
        "-f".to_string(),
        format!("owner={}", repo.owner),
        "-f".to_string(),
        format!("name={}", repo.name),
        "-F".to_string(),
        format!("n={number}"),
    ]
    .to_vec()
}

/// Parse `gh api graphql` stdout for [`ISSUE_QUERY`]. `data.repository` and its `issue` decide;
/// `errors[]` decide only when there is no `data` to read, or beside a found repository when they
/// are not the NOT_FOUND that an absent issue always comes with.
pub fn parse_lookup(stdout: &[u8]) -> Result<Result<IssueSnapshot, NotOpen>, IssueLoadError> {
    let json = lookup_json(stdout)?;
    let Some(node) = issue_node(&json)? else {
        return Ok(Err(NotOpen { closed: false }));
    };
    if node["state"] != "OPEN" {
        return Ok(Err(NotOpen { closed: true }));
    }
    let issue = issue_from_node(node).ok_or_else(no_issue)?;
    Ok(Ok(IssueSnapshot {
        number: issue.number(),
        title: issue.title().to_string(),
        labels: issue.labels().to_vec(),
        body_text: issue.body().to_string(),
    }))
}

/// Parse `gh api graphql` stdout for [`ISSUE_QUERY`] as a title read (BUG-1488): the title of an
/// issue in any state, `None` where [`parse_lookup`] finds no issue, and its errors otherwise.
pub fn parse_title(stdout: &[u8]) -> Result<Option<String>, IssueLoadError> {
    let json = lookup_json(stdout)?;
    issue_node(&json)?
        .map(|node| {
            node["title"]
                .as_str()
                .map(str::to_string)
                .ok_or_else(no_issue)
        })
        .transpose()
}

fn lookup_json(stdout: &[u8]) -> Result<serde_json::Value, IssueLoadError> {
    serde_json::from_slice(stdout)
        .map_err(|e| IssueLoadError::Other(format!("GitHub's answer could not be read: {e}")))
}

fn no_issue() -> IssueLoadError {
    IssueLoadError::Other("GitHub's answer had no issue".into())
}

/// The answer's issue node, `None` for a missing issue or a pull request number. `data.repository`
/// and its `issue` decide; `errors[]` decide only when there is no `data` to read, or beside a
/// found repository when they are not the NOT_FOUND that an absent issue always comes with.
fn issue_node(json: &serde_json::Value) -> Result<Option<&serde_json::Value>, IssueLoadError> {
    let data = &json["data"];
    if !data.is_object() {
        return Err(graphql_error(json).unwrap_or_else(no_issue));
    }
    let repository = &data["repository"];
    if repository.is_null() {
        return Err(graphql_error(json).unwrap_or(IssueLoadError::NoAccess));
    }
    let node = &repository["issue"];
    if !node.is_null() {
        return Ok(Some(node));
    }
    let other = json["errors"]
        .as_array()
        .and_then(|errors| errors.iter().find(|e| e["type"] != "NOT_FOUND"));
    match other {
        Some(error) => Err(graphql_error_of(error)),
        None => Ok(None),
    }
}

/// A scripted [`IssueSource`] for tests: answers each call with the next scripted page, search
/// result or error, and records every call. Public (not `#[cfg(test)]`) so every crate's tests can use it, like
/// [`crate::workspaces::git::FakeGit`].
#[derive(Debug, Default)]
pub struct FakeIssueSource {
    script: std::sync::Mutex<std::collections::VecDeque<Result<IssuePage, IssueLoadError>>>,
    calls: std::sync::Mutex<Vec<(String, Option<String>)>>,
    searches: std::sync::Mutex<std::collections::VecDeque<Result<Vec<Issue>, IssueLoadError>>>,
    search_calls: std::sync::Mutex<Vec<(String, String)>>,
    descriptions:
        std::sync::Mutex<std::collections::VecDeque<Result<DescriptionPage, IssueLoadError>>>,
    description_calls: std::sync::Mutex<Vec<(String, Option<String>)>>,
    lookups: std::sync::Mutex<std::collections::VecDeque<Result<IssueSnapshot, IssueLookupError>>>,
    titles: std::sync::Mutex<std::collections::VecDeque<Result<Option<String>, IssueLookupError>>>,
    lookup_calls: std::sync::Mutex<Vec<(String, u32)>>,
    details: std::sync::Mutex<
        std::collections::VecDeque<
            Result<crate::trackers::issue_details::IssueDetails, IssueLoadError>,
        >,
    >,
    details_delay: std::time::Duration,
    details_calls: std::sync::Mutex<Vec<(String, u32)>>,
    details_deadlines: std::sync::Mutex<Vec<std::time::Instant>>,
    search_pages: std::sync::Mutex<
        std::collections::VecDeque<
            Result<IssuePage, crate::trackers::github_filter::FilterFailure>,
        >,
    >,
    filtered_searches: std::sync::Mutex<
        std::collections::VecDeque<
            Result<Vec<Issue>, crate::trackers::github_filter::FilterFailure>,
        >,
    >,
    asked_searches: std::sync::Mutex<Vec<String>>,
    labels: std::sync::Mutex<std::collections::VecDeque<Result<NamePage, IssueLoadError>>>,
    label_calls: std::sync::Mutex<Vec<Option<String>>>,
    milestones: std::sync::Mutex<std::collections::VecDeque<Result<NamePage, IssueLoadError>>>,
    milestone_calls: std::sync::Mutex<Vec<Option<String>>>,
    people: std::sync::Mutex<
        std::collections::VecDeque<
            Result<Vec<crate::trackers::github_filter::Person>, IssueLoadError>,
        >,
    >,
    people_calls: std::sync::Mutex<Vec<String>>,
}

impl FakeIssueSource {
    /// A source with nothing scripted.
    pub fn new() -> Self {
        Self::default()
    }

    /// Answer the next unanswered call with `page`.
    pub fn with_page(self, page: IssuePage) -> Self {
        self.lock_script().push_back(Ok(page));
        self
    }

    /// Answer the next unanswered call with `error`.
    pub fn with_error(self, error: IssueLoadError) -> Self {
        self.lock_script().push_back(Err(error));
        self
    }

    /// Answer the next unanswered `search_open` call with `result`.
    pub fn with_search(self, result: Result<Vec<Issue>, IssueLoadError>) -> Self {
        self.searches
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push_back(result);
        self
    }

    /// Answer the next unanswered `describe_open` call with `result`.
    pub fn with_descriptions(self, result: Result<DescriptionPage, IssueLoadError>) -> Self {
        self.descriptions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push_back(result);
        self
    }

    /// Answer the next unanswered `read_issue` call with `result`.
    pub fn with_lookup(self, result: Result<IssueSnapshot, IssueLookupError>) -> Self {
        self.lookups
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push_back(result);
        self
    }

    /// Answer the next unanswered `read_title` call with `result`, as `GhCli` answers it for an
    /// issue in any state. With none scripted, `read_title` goes through `read_issue`.
    pub fn with_title(self, result: Result<Option<String>, IssueLookupError>) -> Self {
        self.titles
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push_back(result);
        self
    }

    /// Answer the next unanswered `read_details` call with `result` (837 details-read §1).
    pub fn with_details(
        self,
        result: Result<crate::trackers::issue_details::IssueDetails, IssueLoadError>,
    ) -> Self {
        self.details
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push_back(result);
        self
    }

    /// Answer every `read_details` call only after `delay`.
    pub fn with_details_delay(self, delay: std::time::Duration) -> Self {
        Self {
            details_delay: delay,
            ..self
        }
    }

    /// Every `read_details` call so far, as (`owner/name`, number).
    pub fn details_calls(&self) -> Vec<(String, u32)> {
        self.details_calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// The deadline each `read_details` call was given, in call order.
    pub fn details_deadlines(&self) -> Vec<std::time::Instant> {
        self.details_deadlines
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Every `read_issue` call so far, as (`owner/name`, number).
    pub fn lookup_calls(&self) -> Vec<(String, u32)> {
        self.lookup_calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Every `describe_open` call so far, as (`owner/name`, cursor).
    pub fn description_calls(&self) -> Vec<(String, Option<String>)> {
        self.description_calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Every `search_open` call so far, as (`owner/name`, text).
    pub fn search_calls(&self) -> Vec<(String, String)> {
        self.search_calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Every `list_open` call so far, as (`owner/name`, cursor).
    pub fn calls(&self) -> Vec<(String, Option<String>)> {
        self.calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Answer the next unanswered `search_page` calls with `pages`, in order (feature 1400).
    pub fn with_search_pages(
        self,
        pages: Vec<Result<IssuePage, crate::trackers::github_filter::FilterFailure>>,
    ) -> Self {
        locked(&self.search_pages).extend(pages);
        self
    }

    /// Answer the next unanswered `search_filtered` call with `result` (feature 1400).
    pub fn with_search_filtered(
        self,
        result: Result<Vec<Issue>, crate::trackers::github_filter::FilterFailure>,
    ) -> Self {
        locked(&self.filtered_searches).push_back(result);
        self
    }

    /// Answer the next unanswered `labels_page` calls with `pages`, in order (feature 1400).
    pub fn with_labels(self, pages: Vec<Result<NamePage, IssueLoadError>>) -> Self {
        locked(&self.labels).extend(pages);
        self
    }

    /// The scoped search text of every `search_page` and `search_filtered` call so far, in call
    /// order: what a filtered request sent (feature 1400).
    pub fn asked_searches(&self) -> Vec<String> {
        locked(&self.asked_searches).clone()
    }

    /// The cursor of every `labels_page` call so far.
    pub fn label_calls(&self) -> Vec<Option<String>> {
        locked(&self.label_calls).clone()
    }

    /// Answer the next unanswered `milestones_page` calls with `pages`, in order (1400 US6).
    pub fn with_milestones(self, pages: Vec<Result<NamePage, IssueLoadError>>) -> Self {
        locked(&self.milestones).extend(pages);
        self
    }

    /// The cursor of every `milestones_page` call so far.
    pub fn milestone_calls(&self) -> Vec<Option<String>> {
        locked(&self.milestone_calls).clone()
    }

    /// Answer the next unanswered `assignable_users` call with `result` (1400 US6).
    pub fn with_people(
        self,
        result: Result<Vec<crate::trackers::github_filter::Person>, IssueLoadError>,
    ) -> Self {
        locked(&self.people).push_back(result);
        self
    }

    /// The text of every `assignable_users` call so far: what a people search sent.
    pub fn people_calls(&self) -> Vec<String> {
        locked(&self.people_calls).clone()
    }

    fn lock_script(
        &self,
    ) -> std::sync::MutexGuard<'_, std::collections::VecDeque<Result<IssuePage, IssueLoadError>>>
    {
        self.script
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl IssueSource for FakeIssueSource {
    fn list_open(
        &self,
        repo: &GithubRepo,
        cursor: Option<&str>,
    ) -> Result<IssuePage, IssueLoadError> {
        self.calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push((repo.to_string(), cursor.map(str::to_string)));
        self.lock_script().pop_front().unwrap_or_else(|| {
            Err(IssueLoadError::Other(
                "FakeIssueSource: no page scripted for this call".into(),
            ))
        })
    }

    fn search_open(&self, repo: &GithubRepo, text: &str) -> Result<Vec<Issue>, IssueLoadError> {
        self.search_calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push((repo.to_string(), text.to_string()));
        self.searches
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .pop_front()
            .unwrap_or_else(|| {
                Err(IssueLoadError::Other(
                    "FakeIssueSource: no search scripted for this call".into(),
                ))
            })
    }

    fn describe_open(
        &self,
        repo: &GithubRepo,
        cursor: Option<&str>,
    ) -> Result<DescriptionPage, IssueLoadError> {
        self.description_calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push((repo.to_string(), cursor.map(str::to_string)));
        self.descriptions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .pop_front()
            .unwrap_or_else(|| {
                Err(IssueLoadError::Other(
                    "FakeIssueSource: no descriptions scripted for this call".into(),
                ))
            })
    }

    fn search_page(
        &self,
        _repo: &GithubRepo,
        search: &crate::trackers::github_filter::ScopedSearch,
        _cursor: Option<&str>,
    ) -> Result<IssuePage, crate::trackers::github_filter::FilterFailure> {
        locked(&self.asked_searches).push(search.as_str().to_string());
        locked(&self.search_pages)
            .pop_front()
            .unwrap_or_else(|| Err(unscripted("search page").into()))
    }

    fn search_filtered(
        &self,
        _repo: &GithubRepo,
        search: &crate::trackers::github_filter::ScopedSearch,
    ) -> Result<Vec<Issue>, crate::trackers::github_filter::FilterFailure> {
        locked(&self.asked_searches).push(search.as_str().to_string());
        locked(&self.filtered_searches)
            .pop_front()
            .unwrap_or_else(|| Err(unscripted("filtered search").into()))
    }

    fn labels_page(
        &self,
        _repo: &GithubRepo,
        cursor: Option<&str>,
    ) -> Result<NamePage, IssueLoadError> {
        locked(&self.label_calls).push(cursor.map(str::to_string));
        locked(&self.labels)
            .pop_front()
            .unwrap_or_else(|| Err(unscripted("label page")))
    }

    fn milestones_page(
        &self,
        _repo: &GithubRepo,
        cursor: Option<&str>,
    ) -> Result<NamePage, IssueLoadError> {
        locked(&self.milestone_calls).push(cursor.map(str::to_string));
        locked(&self.milestones)
            .pop_front()
            .unwrap_or_else(|| Err(unscripted("milestone page")))
    }

    fn assignable_users(
        &self,
        _repo: &GithubRepo,
        text: &str,
    ) -> Result<Vec<crate::trackers::github_filter::Person>, IssueLoadError> {
        locked(&self.people_calls).push(text.to_string());
        locked(&self.people)
            .pop_front()
            .unwrap_or_else(|| Err(unscripted("people search")))
    }
}

/// `mutex`'s value, whether or not a panicking test poisoned it.
fn locked<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// What [`FakeIssueSource`] answers a call nothing was scripted for.
fn unscripted(what: &str) -> IssueLoadError {
    IssueLoadError::Other(format!("FakeIssueSource: no {what} scripted for this call"))
}

/// With nothing scripted it answers "no details scripted", so a test that does not care still runs.
impl crate::trackers::issue_details::IssueDetailsSource for FakeIssueSource {
    fn read_details(
        &self,
        repo: &GithubRepo,
        number: u32,
        deadline: std::time::Instant,
    ) -> Result<crate::trackers::issue_details::IssueDetails, IssueLoadError> {
        self.details_deadlines
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(deadline);
        self.details_calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push((repo.to_string(), number));
        std::thread::sleep(self.details_delay);
        self.details
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .pop_front()
            .unwrap_or_else(|| Err(IssueLoadError::Other("no details scripted".into())))
    }
}

impl IssueLookup for FakeIssueSource {
    fn read_issue(
        &self,
        repo: &GithubRepo,
        number: u32,
    ) -> Result<IssueSnapshot, IssueLookupError> {
        self.lookup_calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push((repo.to_string(), number));
        self.lookups
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .pop_front()
            .unwrap_or_else(|| {
                Err(IssueLookupError::Load(IssueLoadError::Other(
                    "FakeIssueSource: no lookup scripted for this call".into(),
                )))
            })
    }

    fn read_title(
        &self,
        repo: &GithubRepo,
        number: u32,
    ) -> Result<Option<String>, IssueLookupError> {
        let scripted = self
            .titles
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .pop_front();
        scripted.unwrap_or_else(|| open_title(self.read_issue(repo, number)))
    }
}

/// Whose voice a notice is written in: the GitHub repository, or the Jira site and project.
#[derive(Debug, Clone, Copy)]
pub enum NoticeSource<'a> {
    /// Issues of a GitHub repository.
    Github(&'a GithubRepo),
    /// Issues of a Jira project on a site.
    Jira {
        /// The site's host, e.g. `acme.atlassian.net`.
        host: &'a str,
        /// The project key.
        key: &'a str,
    },
}

impl<'a> From<&'a GithubRepo> for NoticeSource<'a> {
    fn from(repo: &'a GithubRepo) -> Self {
        NoticeSource::Github(repo)
    }
}

impl IssueLoadError {
    /// The plain-language text the form shows: the cause, and what to do (FR-007,
    /// contracts/github-issue-source.md §5, 533 contracts/jira-cloud-source.md §6). A variant
    /// that belongs to the other provider gets a generic text.
    pub fn message<'a>(&self, source: impl Into<NoticeSource<'a>>) -> String {
        match source.into() {
            NoticeSource::Github(repo) => self.github_message(repo),
            NoticeSource::Jira { host, key } => self.jira_message(host, key),
        }
    }

    fn github_message(&self, repo: &GithubRepo) -> String {
        let (opening, cause) = self.github_parts(repo);
        format!("{}{cause}", opening.unwrap_or_default())
    }

    /// The GitHub notice's cause alone, without 034's "Couldn't read issues" opening, for a load
    /// that is not the issue list (feature 1400's labels, under "Couldn't load the labels.").
    pub fn github_cause(&self, repo: &GithubRepo) -> String {
        let (opening, cause) = self.github_parts(repo);
        if opening.is_none() {
            return cause;
        }
        let mut chars = cause.chars();
        chars.next().map_or_else(String::new, |first| {
            first.to_uppercase().chain(chars).collect()
        })
    }

    /// The GitHub notice as 034's opening, when it has one, and the cause after it.
    fn github_parts(&self, repo: &GithubRepo) -> (Option<&'static str>, String) {
        const READ: Option<&str> = Some("Couldn't read issues: ");
        match self {
            Self::ToolMissing => (
                READ,
                "the GitHub CLI (`gh`) isn't installed. \
                 Install it from cli.github.com, then sign in with `gh auth login`."
                    .to_owned(),
            ),
            Self::NotSignedIn => (
                READ,
                "you're not signed in to GitHub. Run `gh auth login` in a terminal, then retry."
                    .to_owned(),
            ),
            Self::NoAccess => (READ, format!("your GitHub sign-in can't access {repo}.")),
            Self::Offline => (
                None,
                "Couldn't reach GitHub. Check your connection, then retry.".to_owned(),
            ),
            Self::RateLimited => (
                None,
                "GitHub's rate limit was reached. Wait a minute, then retry.".to_owned(),
            ),
            Self::TimedOut => (None, "GitHub didn't answer within 10 seconds.".to_owned()),
            Self::Other(detail) => (READ, detail.clone()),
            Self::Unreachable(_) | Self::CredentialsRefused | Self::NotJiraCloud => (
                Some("Couldn't read issues. "),
                "Check your connection and settings, then retry.".to_owned(),
            ),
        }
    }

    fn jira_message(&self, host: &str, key: &str) -> String {
        match self {
            Self::Unreachable(reason) => format!("Couldn't reach {host}: {reason}."),
            Self::TimedOut => format!("{host} did not answer within 10 seconds."),
            Self::CredentialsRefused => format!(
                "{host} refused the credentials. Check the email and API token in Settings > Jira."
            ),
            Self::NoAccess => format!(
                "{host} does not show project {key} to this account. Check the project key and your access in Settings > Jira."
            ),
            Self::RateLimited => format!("{host} is limiting requests. Try again in a minute."),
            Self::NotJiraCloud => format!(
                "{host} did not answer like Jira Cloud. Jira Data Center and Server are not supported."
            ),
            Self::Other(detail) => detail.clone(),
            Self::Offline => format!("Couldn't reach {host}. Check your connection, then retry."),
            Self::ToolMissing | Self::NotSignedIn => {
                format!("Couldn't read issues from {host}. Check Settings > Jira, then retry.")
            }
        }
    }
}

/// The reason a failed `gh` run gives (research R8), read from its exit status and stderr.
///
/// Order matters: a rate limit can arrive as HTTP 403, so it is checked before the
/// access failures that HTTP 403 otherwise means.
pub fn classify(outcome: &crate::platform::process::RunOutcome) -> IssueLoadError {
    use crate::platform::process::RunOutcome;
    let (code, stderr) = match outcome {
        RunOutcome::TimedOut { .. } => return IssueLoadError::TimedOut,
        RunOutcome::SpawnFailed(reason) => {
            let lower = reason.to_ascii_lowercase();
            return if lower.contains("os error 2") || lower.contains("not found") {
                IssueLoadError::ToolMissing
            } else {
                IssueLoadError::Other(reason.clone())
            };
        }
        RunOutcome::Exited { code, stderr, .. } => (*code, stderr),
    };
    let lower = stderr.to_ascii_lowercase();
    let says = |needles: &[&str]| needles.iter().any(|n| lower.contains(n));
    if code == GH_EXIT_AUTH
        || says(&[
            "gh auth login",
            "not logged in",
            "http 401",
            "bad credentials",
        ])
    {
        IssueLoadError::NotSignedIn
    } else if says(&["rate limit", "rate_limited", "http 429"]) {
        IssueLoadError::RateLimited
    } else if says(&[
        "could not resolve to a repository",
        "http 404",
        "http 403",
        "saml",
        "resource not accessible",
        "required scopes",
        "not_found",
    ]) {
        IssueLoadError::NoAccess
    } else if says(&[
        "error connecting to",
        "dial tcp",
        "no such host",
        "could not resolve host",
        "connection refused",
        "network is unreachable",
        "tls handshake timeout",
        "i/o timeout",
    ]) {
        IssueLoadError::Offline
    } else {
        IssueLoadError::Other(
            stderr
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .map_or_else(|| format!("gh exited with status {code}"), str::to_owned),
        )
    }
}

/// `gh`'s documented exit status for "authentication required".
const GH_EXIT_AUTH: i32 = 4;

/// The production [`IssueSource`]: the user's own `gh`, run non-interactively
/// (contracts/github-issue-source.md §3, research R6).
#[derive(Debug, Clone)]
pub struct GhCli {
    gh: PathBuf,
    timeout: std::time::Duration,
    /// What runs each request instead of spawning `gh` (#2126).
    runner: Option<std::sync::Arc<dyn GhRunner>>,
}

/// What runs one `gh` request in place of the `gh` binary (#2126, FR-018): the arguments after
/// `gh` and the bound on the run, to what `gh` would have printed and exited with. The
/// orchestrator's runner sends the same request over HTTP with a project's token, so the queries
/// and the readers of their answers stay the ones `gh` uses.
pub trait GhRunner: Send + Sync + fmt::Debug {
    /// Run `args` within `timeout`.
    fn run(
        &self,
        args: Vec<String>,
        timeout: std::time::Duration,
    ) -> crate::platform::process::RunOutcome;
}

impl GhCli {
    /// A source running the `gh` at `gh` (from [`locate_gh`]).
    pub fn new(gh: PathBuf) -> Self {
        Self {
            gh,
            timeout: GH_TIMEOUT,
            runner: None,
        }
    }

    /// A source whose requests `runner` runs; no `gh` is spawned.
    pub fn over(runner: std::sync::Arc<dyn GhRunner>) -> Self {
        Self {
            gh: PathBuf::from("gh"),
            timeout: GH_TIMEOUT,
            runner: Some(runner),
        }
    }

    /// The same source with a different bound on each `gh` run. Tests only; production keeps
    /// the default.
    pub fn with_timeout(self, timeout: std::time::Duration) -> Self {
        Self { timeout, ..self }
    }
}

impl GhCli {
    /// Run `gh` with `args`, bounded and non-interactive, from the user's home.
    fn outcome(&self, args: Vec<String>) -> crate::platform::process::RunOutcome {
        self.outcome_within(args, self.timeout)
    }

    /// [`Self::outcome`], bounded by `left` when that is shorter than this source's bound (837's
    /// details read runs every page within one deadline).
    pub(crate) fn outcome_within(
        &self,
        args: Vec<String>,
        left: std::time::Duration,
    ) -> crate::platform::process::RunOutcome {
        if let Some(runner) = &self.runner {
            return runner.run(args, left.min(self.timeout));
        }
        let mut cmd = std::process::Command::new(&self.gh);
        crate::platform::process::no_window(&mut cmd)
            .args(args)
            .env("GH_PROMPT_DISABLED", "1")
            .env("GH_NO_UPDATE_NOTIFIER", "1")
            .env("NO_COLOR", "1")
            .env("CLICOLOR", "0")
            .env("GH_PAGER", "")
            // Debug traces would reach the stderr `classify` reads.
            .env_remove("GH_DEBUG")
            .stdin(std::process::Stdio::null());
        // The user's home, never a project: a repository's local config must not steer `gh`.
        if let Some(dirs) = directories::BaseDirs::new() {
            cmd.current_dir(dirs.home_dir());
        }
        crate::platform::process::run_bounded(cmd, left.min(self.timeout))
    }

    /// Run `gh` with `args` and read its answer with `parse` ([`answer_of`]).
    fn run<T>(
        &self,
        args: Vec<String>,
        parse: fn(&[u8]) -> Result<T, IssueLoadError>,
    ) -> Result<T, IssueLoadError> {
        answer_of(&self.outcome(args), parse)
    }
}

/// The answer of one `gh` run, read with `parse`.
///
/// `gh` exits non-zero on any GraphQL error, including the numbered lookup's NOT_FOUND beside
/// good search hits, so an answer `parse` accepts is used whatever the exit status
/// (contracts/github-issue-source.md §3), and so is an error it types exactly. An answer it
/// cannot type is classified from the exit status and stderr, which name what GraphQL's error
/// types do not (SAML, missing scopes).
pub(crate) fn answer_of<T>(
    outcome: &crate::platform::process::RunOutcome,
    parse: impl Fn(&[u8]) -> Result<T, IssueLoadError>,
) -> Result<T, IssueLoadError> {
    match outcome {
        crate::platform::process::RunOutcome::Exited {
            code: 0, stdout, ..
        } => parse(stdout),
        // An error the answer types exactly (NOT_FOUND, RATE_LIMITED) stands; one it only
        // names (`Other`) is classified from stderr, which knows SAML and scope refusals, and
        // keeps GitHub's own words when stderr adds nothing better.
        crate::platform::process::RunOutcome::Exited { stdout, .. } => match parse(stdout) {
            Err(named @ IssueLoadError::Other(_)) => match classify(outcome) {
                IssueLoadError::Other(_) if !stdout.is_empty() => Err(named),
                typed => Err(typed),
            },
            answer => answer,
        },
        _ => Err(classify(outcome)),
    }
}

impl IssueSource for GhCli {
    fn list_open(
        &self,
        repo: &GithubRepo,
        cursor: Option<&str>,
    ) -> Result<IssuePage, IssueLoadError> {
        self.run(list_args(repo, cursor), parse_list_page)
    }

    fn search_open(&self, repo: &GithubRepo, text: &str) -> Result<Vec<Issue>, IssueLoadError> {
        self.run(search_args(repo, text), parse_search)
    }

    fn describe_open(
        &self,
        repo: &GithubRepo,
        cursor: Option<&str>,
    ) -> Result<DescriptionPage, IssueLoadError> {
        self.run(descriptions_args(repo, cursor), parse_descriptions_page)
    }

    fn search_page(
        &self,
        repo: &GithubRepo,
        search: &crate::trackers::github_filter::ScopedSearch,
        cursor: Option<&str>,
    ) -> Result<IssuePage, crate::trackers::github_filter::FilterFailure> {
        use crate::trackers::github_filter::{
            filtered_answer_of, parse_search_page, search_page_args,
        };
        filtered_answer_of(&self.outcome(search_page_args(search, cursor)), |stdout| {
            parse_search_page(stdout, repo)
        })
    }

    fn search_filtered(
        &self,
        repo: &GithubRepo,
        search: &crate::trackers::github_filter::ScopedSearch,
    ) -> Result<Vec<Issue>, crate::trackers::github_filter::FilterFailure> {
        use crate::trackers::github_filter::{
            filtered_answer_of, parse_search_page, search_filtered_args,
        };
        filtered_answer_of(&self.outcome(search_filtered_args(search)), |stdout| {
            parse_search_page(stdout, repo).map(|page| page.issues)
        })
    }

    fn labels_page(
        &self,
        repo: &GithubRepo,
        cursor: Option<&str>,
    ) -> Result<NamePage, IssueLoadError> {
        self.run(
            labels_args(repo, cursor),
            crate::trackers::github_filter::parse_labels_page,
        )
    }

    fn milestones_page(
        &self,
        repo: &GithubRepo,
        cursor: Option<&str>,
    ) -> Result<NamePage, IssueLoadError> {
        self.run(
            milestones_args(repo, cursor),
            crate::trackers::github_filter::parse_milestones_page,
        )
    }

    fn assignable_users(
        &self,
        repo: &GithubRepo,
        text: &str,
    ) -> Result<Vec<crate::trackers::github_filter::Person>, IssueLoadError> {
        self.run(
            assignable_users_args(repo, text),
            crate::trackers::github_filter::parse_people,
        )
    }
}

impl IssueLookup for GhCli {
    fn read_issue(
        &self,
        repo: &GithubRepo,
        number: u32,
    ) -> Result<IssueSnapshot, IssueLookupError> {
        match self.run(lookup_args(repo, number), parse_lookup) {
            Ok(Ok(issue)) => Ok(issue),
            Ok(Err(NotOpen { closed })) => Err(IssueLookupError::NotOpenIssue { closed }),
            Err(error) => Err(IssueLookupError::Load(error)),
        }
    }

    fn read_title(
        &self,
        repo: &GithubRepo,
        number: u32,
    ) -> Result<Option<String>, IssueLookupError> {
        self.run(lookup_args(repo, number), parse_title)
            .map_err(IssueLookupError::Load)
    }
}

/// Pull requests through the same runner as issues (feature 040,
/// contracts/pull-request-source.md §1): one `gh` run per chunk of branches, each bounded on its
/// own (FR-021), and no retry inside a reading.
impl crate::review::pull_request::PullRequestSource for GhCli {
    fn read(
        &self,
        repo: &GithubRepo,
        branches: &[String],
        now: u64,
    ) -> Result<
        crate::review::pull_request::StatusReading,
        crate::review::pull_request::ReadingFailure,
    > {
        // `now` is when the reading began; a later chunk's `Retry-After` counts from its own answer.
        let began = std::time::Instant::now();
        crate::review::pull_request::read_in_chunks(branches, |chunk| {
            let outcome = self.outcome(crate::review::pull_request::status_args(repo, chunk));
            let now = now.saturating_add(began.elapsed().as_secs());
            crate::review::pull_request::read_outcome(&outcome, chunk, now)
        })
    }

    fn list_branches(
        &self,
        repo: &GithubRepo,
        branches: &[String],
        now: u64,
    ) -> Result<
        Vec<crate::review::pull_request::BranchPullRequest>,
        crate::review::pull_request::ReadingFailure,
    > {
        let began = std::time::Instant::now();
        crate::review::pull_request::list_in_chunks(branches, |chunk| {
            let outcome = self.outcome(crate::review::pull_request::list_args(repo, chunk));
            let now = now.saturating_add(began.elapsed().as_secs());
            crate::review::pull_request::read_list_outcome(&outcome, chunk, now)
        })
    }

    fn diff(
        &self,
        repo: &GithubRepo,
        number: u64,
        now: u64,
    ) -> Result<String, crate::review::pull_request::DiffReadFailure> {
        let outcome = self.outcome(crate::review::pull_request::diff_args(repo, number));
        crate::review::pull_request::diff_outcome(&outcome, now)
    }

    fn file_at(
        &self,
        repo: &GithubRepo,
        commit: &str,
        path: &crate::review::RelPath,
        _now: u64,
    ) -> Result<Vec<u8>, crate::review::browse::FileReadFailure> {
        let outcome = self.outcome(crate::review::pull_request::file_args(repo, commit, path));
        crate::review::pull_request::file_outcome(&outcome)
    }

    fn tree_at(
        &self,
        repo: &GithubRepo,
        commit: &str,
        _now: u64,
    ) -> Result<crate::review::pull_request::TreeListing, crate::review::browse::FileReadFailure>
    {
        let outcome = self.outcome(crate::review::pull_request::tree_args(repo, commit));
        crate::review::pull_request::tree_outcome(&outcome)
    }
}

/// The bound on one `gh` run (FR-007's "didn't answer within 10 seconds").
const GH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
