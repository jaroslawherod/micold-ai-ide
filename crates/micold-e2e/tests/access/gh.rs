//! `gh` on a daemon reaches the fake GitHub (research R11). It calls
//! `https://api.github.com` for a github.com origin, which no test may answer for; its own
//! `http_unix_socket` setting sends every request to a socket in plain HTTP instead, and
//! `gh_forward.py` (the daemon image has python3) forwards that socket to the fake. The token, the
//! host and the shim are the session's own: only the network under `gh` is replaced.

use micold_e2e::fleet::cluster::Cluster;
use micold_e2e::platform::mcp_tools::on_daemon;

use crate::support::DAEMONS;

const FORWARD: &str = include_str!("gh_forward.py");

/// Points `gh` of both daemons at the fake. Safe to call again: after a daemon's restart the
/// forwarder is gone, its socket is still in the pod's `/tmp`, and it is started anew.
pub(crate) fn reaches_the_fake(cluster: &Cluster) {
    for daemon in *DAEMONS {
        let script = format!(
            "cat >/tmp/gh_forward.py <<'PY'\n{FORWARD}\nPY\n\
             mkdir -p \"$HOME/.config/gh\"\n\
             printf 'http_unix_socket: /tmp/gh.sock\\n' >\"$HOME/.config/gh/config.yml\"\n\
             chmod 600 \"$HOME/.config/gh/config.yml\"\n\
             pgrep -f '^python3 /tmp/gh_forward' >/dev/null || {{ rm -f /tmp/gh.sock; \
             setsid python3 /tmp/gh_forward.py /tmp/gh.sock fake-github 8080 >/tmp/gh_forward.log 2>&1 </dev/null & }}\n\
             for _ in 1 2 3 4 5 6 7 8 9 10; do [ -S /tmp/gh.sock ] && break; sleep 1; done\n\
             GH_TOKEN=fake-good-probe GH_HOST=github.com gh api repos/octo/repo --jq .full_name 2>&1"
        );
        let answered = on_daemon(cluster, daemon, &script);
        assert_eq!(
            answered.trim(),
            "octo/repo",
            "gh in {daemon} does not reach the fake GitHub"
        );
    }
}
