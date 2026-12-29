//! The rootless package prefix of a session (#2597): the `micold-apt` helper (`micold-apt.sh`,
//! which unpacks Debian packages into `~/.local/apt`) and the paths that make what it unpacked run.
//! No privilege is involved: it is all the session user's own files on the daemon's data volume.

use std::ffi::OsStr;
use std::path::Path;

/// Write `micold-apt` into `bin_dir` and put the prefix on `vars`' `PATH` and `LD_LIBRARY_PATH`.
/// Nothing where the daemon has no `apt-get` and `dpkg-deb` to unpack with, or where the helper
/// cannot be written.
///
/// Both lists are appended to, so a command or library of the system (and the `gh` shim) comes
/// first. The directories are named before they exist, so a session finds what it unpacks itself
/// without starting again.
pub fn add_to(
    vars: &mut Vec<(String, String)>,
    bin_dir: &Path,
    daemon_path: &OsStr,
    daemon_home: Option<&Path>,
) {
    let has = |tool: &str| std::env::split_paths(daemon_path).any(|dir| dir.join(tool).is_file());
    if !cfg!(target_os = "linux") || !has("apt-get") || !has("dpkg-deb") {
        return;
    }
    let home = value(vars, "HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| daemon_home.map(Path::to_path_buf));
    let Some(home) = home.filter(|home| home.is_absolute()) else {
        return;
    };
    let written =
        crate::platform::script_file::write(bin_dir, "micold-apt", include_str!("micold-apt.sh"));
    if let Err(error) = written {
        tracing::warn!(%error, "could not write micold-apt");
        return;
    }
    let prefix = home.join(".local/apt").to_string_lossy().into_owned();
    append(vars, "PATH", &prefix, &["usr/bin", "bin", "usr/sbin"]);
    let multiarch = format!("{}-linux-gnu", std::env::consts::ARCH);
    let libraries = [
        format!("usr/lib/{multiarch}"),
        format!("lib/{multiarch}"),
        "usr/lib".to_owned(),
        "lib".to_owned(),
    ];
    append(vars, "LD_LIBRARY_PATH", &prefix, &libraries);
}

fn value<'a>(vars: &'a [(String, String)], name: &str) -> Option<&'a str> {
    let found = vars.iter().find(|(key, _)| key == name);
    found.map(|(_, value)| value.as_str())
}

/// Add `prefix/dir` for each of `dirs` after what `name` already holds. An empty entry would mean
/// the current directory, so none is made.
fn append<D: AsRef<str>>(vars: &mut Vec<(String, String)>, name: &str, prefix: &str, dirs: &[D]) {
    let ours = dirs.iter().map(|dir| format!("{prefix}/{}", dir.as_ref()));
    let before = value(vars, name).filter(|before| !before.is_empty());
    let joined: Vec<String> = before.map(str::to_owned).into_iter().chain(ours).collect();
    let joined = joined.join(":");
    match vars.iter_mut().find(|(key, _)| key == name) {
        Some((_, value)) => *value = joined,
        None => vars.push((name.to_owned(), joined)),
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    /// A directory standing for the daemon's `PATH`, holding `tools`.
    fn path_with(tools: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for tool in tools {
            std::fs::write(dir.path().join(tool), "").unwrap();
        }
        dir
    }

    fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
        let owned = |(k, v): &(&str, &str)| ((*k).to_owned(), (*v).to_owned());
        items.iter().map(owned).collect()
    }

    #[test]
    fn a_session_gets_the_helper_and_the_prefix_after_the_system() {
        let tools = path_with(&["apt-get", "dpkg-deb"]);
        let bin = tempfile::tempdir().unwrap();
        let mut vars = pairs(&[("PATH", "/shim:/usr/bin")]);

        add_to(
            &mut vars,
            bin.path(),
            tools.path().as_os_str(),
            Some(Path::new("/h")),
        );

        assert_eq!(
            value(&vars, "PATH"),
            Some("/shim:/usr/bin:/h/.local/apt/usr/bin:/h/.local/apt/bin:/h/.local/apt/usr/sbin")
        );
        let arch = std::env::consts::ARCH;
        assert_eq!(
            value(&vars, "LD_LIBRARY_PATH").unwrap(),
            format!(
                "/h/.local/apt/usr/lib/{arch}-linux-gnu:/h/.local/apt/lib/{arch}-linux-gnu:\
                 /h/.local/apt/usr/lib:/h/.local/apt/lib"
            )
        );
        let helper = bin.path().join("micold-apt");
        assert_eq!(
            std::fs::read_to_string(&helper).unwrap(),
            include_str!("micold-apt.sh")
        );
        let mode = std::os::unix::fs::PermissionsExt::mode(
            &std::fs::metadata(helper).unwrap().permissions(),
        );
        assert_eq!(mode & 0o111, 0o111);
    }

    #[test]
    fn the_environment_s_own_home_and_library_path_are_kept() {
        let tools = path_with(&["apt-get", "dpkg-deb"]);
        let bin = tempfile::tempdir().unwrap();
        let mut vars = pairs(&[("HOME", "/other"), ("LD_LIBRARY_PATH", "/opt/lib")]);

        add_to(
            &mut vars,
            bin.path(),
            tools.path().as_os_str(),
            Some(Path::new("/h")),
        );

        let libraries = value(&vars, "LD_LIBRARY_PATH").unwrap();
        assert!(
            libraries.starts_with("/opt/lib:/other/.local/apt/usr/lib/"),
            "{libraries}"
        );
    }

    #[test]
    fn nothing_changes_without_the_tools_or_a_home() {
        let bin = tempfile::tempdir().unwrap();
        let both = path_with(&["apt-get", "dpkg-deb"]);
        let one = path_with(&["apt-get"]);
        for (tools, home) in [(&one, Some(Path::new("/h"))), (&both, None)] {
            let mut vars = pairs(&[("PATH", "/usr/bin")]);

            add_to(&mut vars, bin.path(), tools.path().as_os_str(), home);

            assert_eq!(vars, pairs(&[("PATH", "/usr/bin")]));
            assert!(!bin.path().join("micold-apt").exists());
        }
    }
}
