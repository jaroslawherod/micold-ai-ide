//! The executable scripts the daemon writes into `<data_dir>/bin` for its sessions (`gh`, `micold`,
//! `micold-apt`).

use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

/// Write `content` as `dir/name`, mode `0755` (`dir` created if missing). Write-if-changed, so a
/// session spawn that finds the content already right touches nothing; replaced by rename, so a
/// session running the script never reads half of it.
pub fn write(dir: &Path, name: &str, content: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let file = dir.join(name);
    if std::fs::read_to_string(&file).ok().as_deref() == Some(content) {
        return Ok(());
    }
    // Of this write alone: two sessions may start at the same time.
    static WRITES: AtomicU64 = AtomicU64::new(0);
    let write = WRITES.fetch_add(1, Ordering::Relaxed);
    let temporary = dir.join(format!(".{name}.{}.{write}.tmp", std::process::id()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o755);
    options.open(&temporary)?.write_all(content.as_bytes())?;
    std::fs::rename(&temporary, &file)
}

/// `path` quoted for a POSIX shell: single-quoted, with an embedded `'` escaped the way git's own
/// `write_grant`/`helper_command` do elsewhere in this crate.
pub fn shell_quote(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', r"'\''"))
}
