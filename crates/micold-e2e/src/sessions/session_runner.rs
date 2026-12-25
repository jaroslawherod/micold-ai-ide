//! Shell lines run inside a session of a daemon (#2816), as the session's AI CLI would run them: in
//! its directory, with its environment, and below it. CI has no Claude sign-in, so no model runs
//! them. `session_runner.py` says how.

use crate::fleet::cluster::Cluster;
use crate::platform::mcp_tools::on_daemon;

const RUNNER: &str = include_str!("session_runner.py");
const AT: &str = "/tmp/session_runner.py";

/// Which session of a daemon a line is run in.
#[derive(Clone, Copy)]
pub enum In<'a> {
    /// The one whose AI CLI was given this MCP binding file.
    Binding(&'a str),
    /// The one whose directory matches this shell pattern.
    Directory(&'a str),
}

/// Sessions `daemon` starts from now on can be asked to run a line. Safe to call again.
pub fn install(cluster: &Cluster, daemon: &str) {
    let script = format!("cat >{AT} <<'PY'\n{RUNNER}\nPY\npython3 {AT} install 2>&1");
    let printed = on_daemon(cluster, daemon, &script);
    assert_eq!(
        printed.trim(),
        "installed",
        "the session runner on {daemon}"
    );
}

/// What `line` printed in the session, and whether it succeeded. Panics, naming the caller, when the
/// line did not run.
#[track_caller]
pub fn run(cluster: &Cluster, daemon: &str, session: In<'_>, line: &str) -> (bool, String) {
    match try_run(cluster, daemon, session, line) {
        Ok(ran) => ran,
        Err(printed) => panic!("`{line}` did not run in {daemon}: {printed}"),
    }
}

/// [`run`] for a caller that is still looking for its session: `Err` says why the line did not run,
/// which is no failure for a session that ended or never got a runner.
pub fn try_run(
    cluster: &Cluster,
    daemon: &str,
    session: In<'_>,
    line: &str,
) -> Result<(bool, String), String> {
    let quoted = |text: &str| format!("'{}'", text.replace('\'', r"'\''"));
    let (kind, which) = match session {
        In::Binding(file) => ("binding", file),
        In::Directory(pattern) => ("directory", pattern),
    };
    let script = format!(
        "python3 {AT} run {kind} {} {} 2>&1",
        quoted(which),
        quoted(line)
    );
    let printed = on_daemon(cluster, daemon, &script);
    let printed = printed.trim_end();
    let (text, code) = printed
        .rsplit_once("\nrc=")
        .ok_or_else(|| printed.to_owned())?;
    Ok((code == "0", text.trim().to_owned()))
}
