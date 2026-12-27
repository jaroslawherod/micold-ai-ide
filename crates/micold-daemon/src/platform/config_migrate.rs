//! `micold-daemon config --migrate [--dry-run] [<settings.json>]` (#2492, FR-018, research R10):
//! removes the settings keys the Kubernetes-only runtime retired. Explicit, never automatic: it is
//! the way out of the "unsupported config" start-up error a later milestone adds.
//!
//! Exit 0: migrated, or nothing to migrate. Exit 1: the file cannot be read or written. Exit 2:
//! usage. With no file it takes `settings.json` in the data directory. Like `config check` it runs before any runtime, log or singleton.

use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;

const USAGE: &str = "usage: micold-daemon config --migrate [--dry-run] [<settings.json>]";

/// Runs `config --migrate <args>` (the arguments after `--migrate`) and returns the exit status.
pub fn run(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let mut dry_run = false;
    let mut file: Option<PathBuf> = None;
    for arg in args {
        match arg.as_str() {
            "--dry-run" => dry_run = true,
            other if other.starts_with("--") || file.is_some() => {
                let _ = writeln!(err, "micold-daemon: unexpected argument {other}\n{USAGE}");
                return 2;
            }
            other => file = Some(PathBuf::from(OsString::from(other))),
        }
    }
    let file = file
        .or_else(|| micold_core::platform::paths::data_subdir("settings.json"))
        .unwrap_or_else(|| PathBuf::from("settings.json"));
    let report = match micold_core::platform::settings::migrate_retired_settings(&file, dry_run) {
        Ok(report) => report,
        Err(e) => {
            let _ = writeln!(err, "micold-daemon: {}: {e}", file.display());
            return 1;
        }
    };
    if report.removed.is_empty() {
        let _ = writeln!(out, "{}: nothing to migrate", file.display());
        return 0;
    }
    let verb = if dry_run { "would remove" } else { "removed" };
    for key in &report.removed {
        let _ = writeln!(out, "{verb} {key}");
    }
    if let Some(backup) = &report.backup {
        let _ = writeln!(out, "backup written to {}", backup.display());
    }
    0
}
