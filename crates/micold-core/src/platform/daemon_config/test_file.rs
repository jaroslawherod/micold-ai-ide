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

    /// For a daemon a client spawns, which gets no `--config` and reads `<data dir>/daemon.toml`:
    /// writes a kubernetes file with the default idle window there (a kubernetes daemon otherwise
    /// never stops, so a leaked one would stay) and returns its path.
    ///
    /// # Panics
    /// When the resolved data directory is not inside `isolated_root`: the test has not pointed
    /// `XDG_DATA_HOME` (or `HOME` on macOS) into its tempdir, and writing would replace the user's
    /// own `daemon.toml`. On Windows the data directory is a known folder, so this always refuses.
    #[must_use]
    pub fn write_for_client_spawn(isolated_root: &Path) -> PathBuf {
        let data_dir = crate::platform::paths::data_dir().unwrap_or_default();
        assert!(
            !data_dir.as_os_str().is_empty() && data_dir.starts_with(isolated_root),
            "refusing to write daemon.toml to {:?}, outside the test's {}",
            data_dir,
            isolated_root.display()
        );
        std::fs::create_dir_all(&data_dir).expect("create the test data directory");
        Self {
            idle_stop: Some(IdleStopSetting::Default),
            ..Self::default()
        }
        .write(&data_dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::daemon_config::{diagnose, Kind, Severity};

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

    /// A test that did not isolate its data directory must not replace the user's `daemon.toml`.
    #[test]
    #[should_panic(expected = "refusing to write daemon.toml")]
    fn a_client_spawn_file_is_never_written_outside_the_test_root() {
        let _ = KubernetesTestConfig::write_for_client_spawn(Path::new("/no/such/test/root"));
    }
}
