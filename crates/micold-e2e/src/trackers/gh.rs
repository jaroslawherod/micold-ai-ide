//! `gh` on a daemon reaches the fake GitHub (#2816, research R11). It calls
//! `https://api.github.com` for a github.com origin, which no test may answer for; its own
//! `http_unix_socket` setting sends every request to a socket in plain HTTP instead, and
//! `gh_forward.py` (the daemon image has python3) forwards that socket to the fake. The token, the
//! host and the shim are the session's own: only the network under `gh` is replaced.

use crate::fleet::cluster::Cluster;
use crate::platform::mcp_tools::on_daemon;

const FORWARD: &str = include_str!("gh_forward.py");
const START: &str = include_str!("gh_forward.sh");

/// Points `gh` of `daemon` at the fake and starts the forwarder. Safe to call again. What names the
/// socket, and the forwarder's files, are in `$HOME` and outlast the pod; a new pod of `daemon` has
/// no forwarder until `sh "$HOME/gh_forward.sh"` ran in it.
pub fn reaches_the_fake(cluster: &Cluster, daemon: &str) {
    let script = format!(
        "cat >\"$HOME/gh_forward.py\" <<'PY'\n{FORWARD}\nPY\n\
         cat >\"$HOME/gh_forward.sh\" <<'SH'\n{START}\nSH\n\
         mkdir -p \"$HOME/.config/gh\"\n\
         printf 'http_unix_socket: /tmp/gh.sock\\n' >\"$HOME/.config/gh/config.yml\"\n\
         chmod 600 \"$HOME/.config/gh/config.yml\"\n\
         sh \"$HOME/gh_forward.sh\"\n\
         GH_TOKEN=fake-good-probe GH_HOST=github.com gh api repos/octo/repo --jq .full_name 2>&1"
    );
    let answered = on_daemon(cluster, daemon, &script);
    assert_eq!(
        answered.trim(),
        "octo/repo",
        "gh in {daemon} does not reach the fake GitHub"
    );
}
