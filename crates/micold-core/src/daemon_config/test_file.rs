//! A `daemon.toml` for tests that spawn the daemon (#2492 T025a).
//!
//! Kubernetes is the only runtime the daemon keeps, so every test that starts `micold-daemon`
//! passes `--config <file>` with `daemon.kind = "kubernetes"`, written here, instead of relying on
//! "no file means a host process".

use std::path::{Path, PathBuf};

use super::IdleStopSetting;

/// The file a spawning test hands the daemon.
#[derive(Debug, Default, Clone)]
pub struct KubernetesTestConfig {
    /// `daemon.data_dir`.
    pub data_dir: Option<PathBuf>,
    /// `daemon.idle_stop`; unset, a kubernetes daemon never stops on idle.
    pub idle_stop: Option<IdleStopSetting>,
}

impl KubernetesTestConfig {
    /// The file's text.
    #[must_use]
    pub fn toml(&self) -> String {
        let mut text =
            "schema = 1\n\n[daemon]\nname = \"test\"\nkind = \"kubernetes\"\n".to_string();
        if let Some(dir) = &self.data_dir {
            let value = toml::Value::String(dir.to_string_lossy().into_owned());
            text.push_str(&format!("data_dir = {value}\n"));
        }
        if let Some(idle_stop) = self.idle_stop {
            let value = toml::Value::try_from(idle_stop).expect("idle_stop serialises");
            text.push_str(&format!("idle_stop = {value}\n"));
        }
        text
    }

    /// Writes [`Self::toml`] to `dir/daemon.toml` and returns its path.
    ///
    /// # Panics
    /// When the file cannot be written: a test fixture, so a failure ends the test.
    #[must_use]
    pub fn write(&self, dir: &Path) -> PathBuf {
        let path = dir.join("daemon.toml");
        std::fs::write(&path, self.toml()).expect("write the test daemon.toml");
        path
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::daemon_config::{diagnose, Kind, Severity};

    #[test]
    fn the_default_file_is_a_valid_kubernetes_daemon() {
        let (config, findings) = diagnose(&KubernetesTestConfig::default().toml(), "test");

        let errors: Vec<_> = findings
            .iter()
            .filter(|f| f.severity == Severity::Error)
            .collect();
        assert!(errors.is_empty(), "{errors:#?}");
        assert_eq!(config.expect("parsed").daemon.kind, Kind::Kubernetes);
    }

    /// A kubernetes file turns idle stop off and the daemon then ignores `MICOLD_IDLE_STOP`, so a
    /// test that needs a window or its own data directory says so in the file.
    #[test]
    fn the_file_carries_the_data_dir_and_idle_stop_a_test_asks_for() {
        const DATA_DIR: &str = "/tmp/a dir \"quoted\"";
        const WINDOW_SECS: u32 = 2;
        let file = KubernetesTestConfig {
            data_dir: Some(PathBuf::from(DATA_DIR)),
            idle_stop: Some(IdleStopSetting::Secs(WINDOW_SECS)),
        };

        let (config, _) = diagnose(&file.toml(), "test");

        let daemon = config.expect("parsed").daemon;
        assert_eq!(daemon.data_dir, Some(PathBuf::from(DATA_DIR)));
        assert_eq!(daemon.idle_stop, Some(IdleStopSetting::Secs(WINDOW_SECS)));
    }
}
