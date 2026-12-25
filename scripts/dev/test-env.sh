#!/usr/bin/env bash
#
# Cargo runner for test executables (.cargo/config.toml): removes the daemon, task and git credential
# variables a Micold session hands its programs, so a test run inside a session behaves as in CI and
# never sees a live token (#2395). `cargo run` programs keep their environment. Also sourced by
# run-unprivileged.sh, which replaces this runner. Suite: scripts/tests/test-env.test.sh.

scrub_session_env() {
	unset GH_TOKEN GITHUB_TOKEN GH_HOST GH_ENTERPRISE_TOKEN GITHUB_ENTERPRISE_TOKEN
	unset GIT_ASKPASS GIT_SSH_COMMAND GIT_TERMINAL_PROMPT
	unset "${!GIT_CONFIG@}" "${!GIT_AUTHOR_@}" "${!GIT_COMMITTER_@}" "${!MICOLD_TASK_@}"
	unset MICOLD_DAEMON_CONFIG MICOLD_GIT_FALLBACK_HELPERS MICOLD_GIT_CREDENTIAL_ROOT
	unset MICOLD_GIT_IDENTITY_MISSING MICOLD_SESSION_CWD MICOLD_STATUS_RELAY
	unset MICOLD_ORCHESTRATOR_SOCKET MICOLD_KUBERNETES_POD
}

if [ "${BASH_SOURCE[0]}" != "$0" ]; then
	scrub_session_env
	return 0
fi

# Cargo names a test or bench executable `<name>-<16 hex digits>`; a program it runs has no suffix.
[[ $1 =~ -[0-9a-f]{16}$ ]] && scrub_session_env
exec "$@"
