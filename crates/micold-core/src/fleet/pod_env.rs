//! What a pod's daemon and the client agree on about the pod's own layout (feature 686, T065).
//! Moved out of `kube::credentials` (feature 2492, K2) so it outlives `kube`; the old path
//! re-exports it.

use crate::sessions::session::AiCli;

/// Where one CLI's sign-in Secret is mounted (T065, research D13): a directory of its own under
/// `/run/micold/secrets`, read-only — never a single-file mount with a `subPath`, so
/// the CLI's own refresh never has to write through a bind mount. The pod's daemon relinks the
/// CLI's live sign-in path to the delivered file in here at every session start, the same relink
/// the container kind runs (`ai_cli_sign_in::relink_ai_cli_sign_ins`, parameterised by this base).
pub fn sign_in_dir(cli: AiCli) -> String {
    format!("/run/micold/secrets/sign-in/{}", cli.tool_name())
}

/// The variable that told a pod's daemon it runs in a pod, so it holds credential files (#1522).
/// The pod's `daemon.toml` says it now (`daemon.kind = "kubernetes"`); only a daemon without a file
/// still reads this (issue 15 retires it).
pub const POD_ENV: &str = "MICOLD_KUBERNETES_POD";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_cli_has_its_own_read_only_sign_in_directory() {
        assert_eq!(
            sign_in_dir(AiCli::ClaudeCode),
            format!(
                "/run/micold/secrets/sign-in/{}",
                AiCli::ClaudeCode.tool_name()
            )
        );
        assert_ne!(sign_in_dir(AiCli::ClaudeCode), sign_in_dir(AiCli::Copilot));
    }

    #[test]
    fn the_pod_marker_variable_keeps_its_name() {
        assert_eq!(POD_ENV, "MICOLD_KUBERNETES_POD");
    }
}
