//! The user's view of an area's files (#3160): list, read and the one kind of write, which is
//! refused when the file is not the version it was made from. No symlink is followed.

use std::io;
use std::path::{Path, PathBuf};

use micold_core::coordination::area_files::{
    editable, served, version, AreaFile, AreaFilesAnswer, AreaFilesAsk, MAX_BYTES, MAX_FILES,
};

use super::{git, subject_naming, StateArea, COMMITTING};

/// The reason a read names when the area has no such file.
pub const FILE_MISSING: &str = "file_missing";

impl StateArea {
    /// Answer `ask`. `NotFound` for an absent area or file, `InvalidInput` for a path that may not
    /// be served or written and for a text over [`MAX_BYTES`]. **Blocking**.
    pub fn files(&self, ask: AreaFilesAsk) -> io::Result<AreaFilesAnswer> {
        if !self.exists() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("no state area for {}", self.coordinator),
            ));
        }
        match ask {
            AreaFilesAsk::List => self.list_files().map(AreaFilesAnswer::Listed),
            AreaFilesAsk::Read { path } => self.read_file(&path),
            AreaFilesAsk::Write {
                path,
                content,
                base,
            } => self.write_file(&path, &content, base.as_deref()),
        }
    }

    fn list_files(&self) -> io::Result<Vec<AreaFile>> {
        let root = self.worktree();
        let mut files = Vec::new();
        let mut left = vec![String::new()];
        while let Some(dir) = left.pop() {
            for entry in std::fs::read_dir(root.join(&dir))? {
                let entry = entry?;
                let Ok(name) = entry.file_name().into_string() else {
                    continue;
                };
                let path = if dir.is_empty() {
                    name
                } else {
                    format!("{dir}/{name}")
                };
                if !served(&path) {
                    continue;
                }
                // The entry's own metadata: a symlink is neither a directory nor a file.
                let metadata = entry.metadata()?;
                if metadata.is_dir() {
                    left.push(path);
                } else if metadata.is_file() {
                    files.push(AreaFile {
                        editable: editable(&path),
                        size: metadata.len(),
                        path,
                    });
                }
            }
        }
        files.sort_by(|a, b| a.path.cmp(&b.path));
        files.truncate(MAX_FILES);
        Ok(files)
    }

    /// Where `path` is on disk, refused when it may not be served or a part of it is no plain
    /// directory or file.
    fn resolve(&self, path: &str) -> io::Result<PathBuf> {
        if !served(path) {
            return Err(refused(path));
        }
        let mut at = self.worktree();
        let mut parts = path.split('/').peekable();
        while let Some(part) = parts.next() {
            at.push(part);
            match std::fs::symlink_metadata(&at) {
                Ok(metadata) => {
                    let plain = if parts.peek().is_some() {
                        metadata.is_dir()
                    } else {
                        metadata.is_file()
                    };
                    if !plain {
                        return Err(refused(path));
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        Ok(at)
    }

    fn read_file(&self, path: &str) -> io::Result<AreaFilesAnswer> {
        let at = self.resolve(path)?;
        let (content, version) = read(&at)?
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, FILE_MISSING))?;
        Ok(AreaFilesAnswer::File {
            content,
            version,
            editable: editable(path),
        })
    }

    /// Replace `path` with `content` if it is still the version `base`, as a commit of its own.
    /// What the coordinator changed before is committed first, so history keeps both.
    fn write_file(
        &self,
        path: &str,
        content: &str,
        base: Option<&str>,
    ) -> io::Result<AreaFilesAnswer> {
        if !editable(path) || content.len() > MAX_BYTES {
            return Err(refused(path));
        }
        let _one = COMMITTING.lock().unwrap_or_else(|e| e.into_inner());
        self.commit_locked(subject_naming)?;
        let at = self.resolve(path)?;
        let now = read(&at)?;
        if now.as_ref().map(|(_, version)| version.as_str()) != base {
            let (content, version) =
                now.map_or((None, None), |(content, version)| (content, Some(version)));
            return Ok(AreaFilesAnswer::Conflict { content, version });
        }
        if let Some(parent) = at.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // Written aside, outside the worktree, and renamed: a reader sees one text or the other.
        let aside = self.repo.join(".git/user-write");
        std::fs::write(&aside, content)?;
        std::fs::rename(&aside, &at)?;
        let worktree = self.worktree();
        // Forced: a note that an ignore rule of the area matches is still the user's.
        git(&worktree, &["add", "-f", "--", path])?;
        let staged = git(&worktree, &["diff", "--cached", "--name-only"])?;
        if !staged.trim().is_empty() {
            let subject = format!("User edits {path}");
            git(&worktree, &["commit", "-q", "-m", &subject])?;
        }
        Ok(AreaFilesAnswer::Written {
            version: version(content.as_bytes()),
        })
    }
}

fn refused(path: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        format!("{path:?} is not a file of the state area that can be used so"),
    )
}

/// The text and version of the file at `at`; `None` when there is none. The text is `None` when it
/// is over [`MAX_BYTES`] or not UTF-8, and the version of a file over it is that of its length.
fn read(at: &Path) -> io::Result<Option<(Option<String>, String)>> {
    let length = match std::fs::symlink_metadata(at) {
        Ok(metadata) => metadata.len(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    if length > MAX_BYTES as u64 {
        return Ok(Some((None, format!("size-{length}"))));
    }
    let bytes = std::fs::read(at)?;
    let version = version(&bytes);
    Ok(Some((String::from_utf8(bytes).ok(), version)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area() -> (tempfile::TempDir, StateArea) {
        let data = tempfile::tempdir().unwrap();
        let area = StateArea::at(data.path(), "c1").unwrap();
        area.ensure("Ada").unwrap();
        (data, area)
    }

    fn write(area: &StateArea, path: &str, content: &str, base: Option<&str>) -> AreaFilesAnswer {
        area.files(AreaFilesAsk::Write {
            path: path.into(),
            content: content.into(),
            base: base.map(str::to_owned),
        })
        .unwrap()
    }

    fn log(area: &StateArea) -> Vec<String> {
        let log = git(&area.worktree(), &["log", "--format=%s"]).unwrap();
        log.lines().map(str::to_owned).collect()
    }

    #[test]
    fn the_listing_names_the_areas_files_and_which_may_be_written() {
        let (_data, area) = area();
        std::fs::write(area.worktree().join("notes/a.md"), "x").unwrap();
        std::os::unix::fs::symlink("/etc/hostname", area.worktree().join("notes/link")).unwrap();
        let AreaFilesAnswer::Listed(files) = area.files(AreaFilesAsk::List).unwrap() else {
            panic!("not a listing");
        };
        let seen: Vec<_> = files
            .iter()
            .map(|f| (f.path.as_str(), f.editable))
            .collect();
        assert_eq!(
            seen,
            [
                ("coordinator.toml", false),
                ("decisions.md", true),
                ("ledger.md", false),
                ("memory.md", true),
                ("notes/a.md", true),
            ]
        );
    }

    #[test]
    fn a_write_made_from_the_current_version_is_committed_as_the_users() {
        let (_data, area) = area();
        let answer = write(&area, "memory.md", "mine", Some(&version(b"")));
        assert_eq!(
            answer,
            AreaFilesAnswer::Written {
                version: version(b"mine")
            }
        );
        assert_eq!(log(&area)[0], "User edits memory.md");
    }

    #[test]
    fn a_write_over_a_change_the_user_did_not_see_writes_nothing() {
        let (_data, area) = area();
        let file = area.worktree().join("memory.md");
        std::fs::write(&file, "the coordinator's").unwrap();
        let answer = write(&area, "memory.md", "mine", Some(&version(b"")));
        assert_eq!(
            answer,
            AreaFilesAnswer::Conflict {
                content: Some("the coordinator's".into()),
                version: Some(version(b"the coordinator's")),
            }
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "the coordinator's");
        // The coordinator's change is committed on its own, so history has it.
        assert_eq!(log(&area)[0], "Update memory.md");
    }

    #[test]
    fn a_new_note_is_written_once() {
        let (_data, area) = area();
        let first = write(&area, "notes/new/a.md", "one", None);
        assert!(matches!(first, AreaFilesAnswer::Written { .. }));
        let second = write(&area, "notes/new/a.md", "two", None);
        assert!(matches!(second, AreaFilesAnswer::Conflict { .. }));
    }

    #[test]
    fn the_ledger_and_paths_out_of_the_area_are_refused() {
        let (data, area) = area();
        let outside = data.path().join("outside");
        std::fs::create_dir(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, area.worktree().join("notes/out")).unwrap();
        for path in ["ledger.md", "../x", "notes/out/x"] {
            let refused = area.files(AreaFilesAsk::Write {
                path: path.into(),
                content: "x".into(),
                base: None,
            });
            assert_eq!(
                refused.unwrap_err().kind(),
                io::ErrorKind::InvalidInput,
                "{path}"
            );
        }
        assert!(std::fs::read_dir(&outside).unwrap().next().is_none());
    }
}
