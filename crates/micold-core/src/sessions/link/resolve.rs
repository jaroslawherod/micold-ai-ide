//! What a link opens on this machine (research R8, R10; contract link-recognition §4).

use super::{
    address::{classify, Address},
    Link,
};

/// What resolution may consult, all known without I/O.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkContext {
    /// This machine's hostname and its first DNS label.
    pub host_names: Vec<String>,
    /// The client runs on Windows: a parameter, not a `cfg`.
    pub windows_host: bool,
}

/// What the hint displays and what an activation carries (FR-008, SC-006).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedLink {
    pub link: Link,
    /// Exactly what the hint shows.
    pub display: String,
    pub target: Target,
}

/// Where an activation goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// A web or mail address, handed to the operating system as is.
    Url(String),
    /// A file or folder on this machine, not yet checked to exist.
    HostPath(String),
}

/// The names this machine answers to in a `file://` address (FR-012).
///
/// The hostname as reported, plus its first DNS label when that is shorter: `ls --hyperlink=always`
/// prints whichever of the two the machine calls itself, and both mean this machine. An empty name
/// gives none, so a link naming a host opens nothing rather than the wrong thing.
pub fn host_names_from(raw: &str) -> Vec<String> {
    if raw.is_empty() {
        return Vec::new();
    }
    let mut names = vec![raw.to_string()];
    let label = raw.split('.').next().unwrap_or(raw);
    if label != raw && !label.is_empty() {
        names.push(label.to_string());
    }
    names
}

/// What `link` opens on this machine, or `None` when it is not followable here (FR-008, FR-012,
/// FR-018).
pub fn resolve(link: Link, ctx: &LinkContext) -> Option<ResolvedLink> {
    match classify(&link.address) {
        Address::Web(address) | Address::Mail(address) => Some(ResolvedLink {
            link,
            display: address.clone(),
            target: Target::Url(address),
        }),
        Address::File { host, path } => file(link, &host, &path, ctx),
        Address::NotFollowable => None,
    }
}

/// What a `file://host/path` link opens here (C4–C12).
///
/// The host decides *whose* file it is, and only this machine's own names pass — an unknown name is another machine, decided without any lookup (C18, FR-019).
fn file(link: Link, host: &str, path: &str, ctx: &LinkContext) -> Option<ResolvedLink> {
    let known = |names: &[String]| names.iter().any(|n| n.eq_ignore_ascii_case(host));
    if !(host.is_empty() || host.eq_ignore_ascii_case("localhost") || known(&ctx.host_names)) {
        return None;
    }
    let path = if ctx.windows_host {
        windows_path(path)?
    } else {
        path.to_string()
    };
    Some(ResolvedLink {
        link,
        display: path.clone(),
        target: Target::HostPath(path),
    })
}

/// `/C:/Users/u/a.txt` as `C:\Users\u\a.txt`, or `None` when the path names no drive (C7, C8).
///
/// A bare `/C:` becomes `C:\`, the drive's root: Windows reads `C:` on its own against that drive's
/// current directory, which is not what the hint showed.
fn windows_path(path: &str) -> Option<String> {
    let drive = path.strip_prefix('/')?;
    let (letter, rest) = drive.split_at_checked(1)?;
    if !letter.chars().all(|c| c.is_ascii_alphabetic()) || !rest.starts_with(':') {
        return None;
    }
    if rest == ":" {
        return Some(format!("{drive}\\"));
    }
    if !(rest.starts_with(":/") || rest.starts_with(":\\")) {
        // `C:x` is read against that drive's current directory, so it names no fixed file.
        return None;
    }
    Some(drive.replace('/', "\\"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sessions::link::LinkOrigin;

    /// A session on this machine, not on Windows.
    fn local() -> LinkContext {
        LinkContext {
            host_names: vec!["devbox".to_string()],
            windows_host: false,
        }
    }

    fn detected(address: &str) -> Link {
        Link {
            address: address.to_string(),
            origin: LinkOrigin::Detected,
            cells: Vec::new(),
        }
    }

    #[test]
    fn a_web_or_mail_link_opens_its_address_as_shown() {
        for address in ["https://a.example/x?y=1", "mailto:team@example.com"] {
            let link = detected(address);
            assert_eq!(
                resolve(link.clone(), &local()),
                Some(ResolvedLink {
                    link,
                    display: address.to_string(),
                    target: Target::Url(address.to_string()),
                }),
                "{address} opens as written, the hint shows it as written, and nothing asks first"
            );
        }
    }

    #[test]
    fn a_declared_uri_that_is_not_followable_resolves_to_nothing() {
        for address in [
            "vscode://file/home/u/a.rs",
            "javascript:alert(1)",
            "gopher://a.example/",
        ] {
            let link = Link {
                address: address.to_string(),
                origin: LinkOrigin::Declared,
                cells: Vec::new(),
            };
            assert_eq!(
                resolve(link, &local()),
                None,
                "a program may declare {address}, but it is never offered as a link"
            );
        }
    }

    /// What `address` resolves to in `ctx`, as the pane would ask.
    fn target(address: &str, ctx: &LinkContext) -> Option<Target> {
        resolve(detected(address), ctx).map(|r| r.target)
    }

    /// U35: C4, C5 — a file on this machine, however it named this machine.
    #[test]
    fn a_file_link_to_this_machine_is_a_path_on_it() {
        for address in [
            "file:///home/u/a.txt",
            "file://localhost/home/u/a.txt",
            "file://LocalHost/home/u/a.txt",
            "file://devbox/home/u/a.txt",
            "file://DevBox/home/u/a.txt",
        ] {
            assert_eq!(
                resolve(detected(address), &local()),
                Some(ResolvedLink {
                    link: detected(address),
                    display: "/home/u/a.txt".to_string(),
                    target: Target::HostPath("/home/u/a.txt".to_string()),
                }),
                "{address} names this machine, so it opens its path and nothing asks first (C4, C5)"
            );
        }
    }

    /// U36: C6, C18 — a guard. Its red is the mutant in tdd/test-list.md: a `File` branch that
    /// accepts any host.
    #[test]
    fn a_file_link_naming_another_machine_is_no_link() {
        for address in [
            "file://otherhost/x",
            "file://server/share/report.docx",
            "file://build-host.invalid/home/u/a.txt",
        ] {
            assert_eq!(
                target(address, &local()),
                None,
                "{address} is a file on another machine, which this one cannot open (C6, C18) — \
                 and no name is looked up to decide it (FR-019)"
            );
        }
    }

    /// U37: C7, C8 — a Windows host reads the drive out of the path.
    #[test]
    fn on_a_windows_host_a_file_path_needs_a_drive() {
        let windows = LinkContext {
            windows_host: true,
            ..local()
        };
        assert_eq!(
            target("file:///C:/Users/u/a.txt", &windows),
            Some(Target::HostPath(r"C:\Users\u\a.txt".to_string())),
            "the drive letter is what makes it a Windows path, and the separators are its own (C7)"
        );
        assert_eq!(
            target("file:///home/u/a.txt", &windows),
            None,
            "a path with no drive names nothing on a Windows machine (C8)"
        );
        assert_eq!(
            target("file:///C:", &windows),
            Some(Target::HostPath(r"C:\".to_string())),
            "a bare drive is that drive's root — `C:` alone is read against the current directory \
             instead (review A finding 3)"
        );
        assert_eq!(
            target("file:///CD:/x", &windows),
            None,
            "a drive is one letter"
        );
        assert_eq!(
            target("file:///C:x", &windows),
            None,
            "`C:x` is read against that drive's current directory, so it names no fixed file"
        );
    }

    /// U140: the names a `file://` host is compared against, from this machine's hostname.
    #[test]
    fn this_machines_names_are_its_hostname_and_its_first_dns_label() {
        assert_eq!(
            host_names_from("build.example.com"),
            vec!["build.example.com".to_string(), "build".to_string()],
            "a qualified name answers to itself and to its first label (FR-012)"
        );
        assert_eq!(
            host_names_from("devbox"),
            vec!["devbox".to_string()],
            "a dotless name is listed once, not twice"
        );
        assert_eq!(
            host_names_from(""),
            Vec::<String>::new(),
            "no hostname is no name: a file link naming any host then opens nothing"
        );
    }

    #[test]
    fn what_the_hint_shows_is_exactly_what_opens() {
        let addresses = [
            "https://a.example/x?y=1#z",
            "HTTP://LOCALHOST:8080/",
            "mailto:team@example.com?subject=Hi%20there",
            "vscode://file/home/u/a.rs",
            "file:///tmp/x",
            "file:///work/proj/a.md",
            "file://devbox/p/My%20Doc.pdf",
            "file://otherhost/x",
        ];
        let mut followable = 0;
        for address in addresses {
            let Some(resolved) = resolve(detected(address), &local()) else {
                continue;
            };
            let opens = match &resolved.target {
                Target::Url(opens) | Target::HostPath(opens) => opens,
            };
            followable += 1;
            assert_eq!(
                &resolved.display, opens,
                "{address}: the hint shows exactly the string handed to the opener (SC-006)"
            );
        }
        assert_eq!(
            followable, 6,
            "the sample holds three web or mail links and three host paths on this machine"
        );
    }
}
