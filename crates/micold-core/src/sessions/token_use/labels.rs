//! The only strings that leave the analysis: names, paths, origins and commands without their
//! arguments (contracts/analysis.md §6).

use crate::sessions::secret_mask::SecretMask;

const LABEL_BYTES: usize = 64;
const PATH_BYTES: usize = 96;
const MARK: &str = "…";
const OTHER_COMMAND: &str = "other command";
/// Words before the program that are not it.
const WRAPPERS: [&str; 3] = ["sudo", "env", "time"];
/// Programs whose subcommand tells more than their name.
const WITH_SUBCOMMAND: [&str; 12] = [
    "git", "gh", "cargo", "npm", "pnpm", "yarn", "mise", "kubectl", "helm", "docker", "podman",
    "go",
];

/// What labels are made against.
#[derive(Debug, Clone, Copy)]
pub struct Labels<'a> {
    pub mask: &'a SecretMask,
    /// The repository, or a coordinator's state area.
    pub root: &'a str,
    pub home: &'a str,
}

impl Labels<'_> {
    /// A tool, server, skill, agent, hook, model or effort name.
    pub fn name(&self, name: &str) -> String {
        todo!()
    }

    /// A shell call: `program` or `program subcommand`, never an argument.
    pub fn command(&self, command: &str) -> String {
        todo!()
    }

    /// A web page: its origin, without user name or password.
    pub fn web(&self, url: &str) -> String {
        todo!()
    }

    /// A file: relative to the root, else with the home as `~`.
    pub fn path(&self, path: &str) -> String {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::scoped_credential::SecretToken;

    fn run<T>(f: impl FnOnce(Labels<'_>) -> T) -> T {
        let mut mask = SecretMask::default();
        mask.add(&SecretToken::new("ghp_secret_value"));
        f(Labels {
            mask: &mask,
            root: "/work/repo",
            home: "/home/u",
        })
    }

    fn command(c: &str) -> String {
        run(|l| l.command(c))
    }

    #[test]
    fn what_stands_before_the_program_is_skipped() {
        for c in [
            "ls -la",
            "A=1 B=2 ls",
            "A=\"two words\" ls",
            "A=$(cat secret file) ls",
            "cd /work/repo && ls",
            "cd 'a && b' && ls",
            "cd x&&ls",
            "sudo ls",
            "env X=y ls",
            "time ls",
            "/usr/bin/ls /etc",
        ] {
            assert_eq!(command(c), "ls", "{c}");
        }
    }

    #[test]
    fn the_listed_programs_keep_their_subcommand() {
        for p in WITH_SUBCOMMAND {
            assert_eq!(command(&format!("{p} build --all x")), format!("{p} build"));
        }
        assert_eq!(command("make build"), "make build");
        assert_eq!(command("git -C /secret log"), "git");
        assert_eq!(command("git"), "git");
        assert_eq!(command("cargo test;echo"), "cargo test");
        assert_eq!(command("python3 build"), "python3");
    }

    #[test]
    fn what_is_no_program_name_is_other_command() {
        for c in [
            "",
            "$TOOL run",
            "\"my tool\" x",
            "sudo -u someone ls",
            "(cd x; ls)",
            &"a".repeat(41),
        ] {
            assert_eq!(command(c), "other command", "{c}");
        }
    }

    #[test]
    fn no_argument_comes_out() {
        for c in [
            "git commit -m 'marker text'",
            "A=\"x marker\" git log marker/path",
            "git log\nmarker",
            "npm marker=1",
            "cd marker && git status marker",
        ] {
            assert!(!command(c).contains("marker"), "{c}");
        }
    }

    #[test]
    fn a_web_page_keeps_its_origin() {
        run(|l| {
            assert_eq!(l.web("https://u:pw@example.com:8443/a?b#c"), "https://example.com:8443");
            assert_eq!(l.web("http://example.com"), "http://example.com");
            assert_eq!(l.web("example.com/x"), "example.com");
        });
    }

    #[test]
    fn a_path_is_shown_from_the_repository_or_the_home() {
        run(|l| {
            assert_eq!(l.path("/work/repo/src/a.rs"), "src/a.rs");
            assert_eq!(l.path("/work/repo-two/a"), "/work/repo-two/a");
            assert_eq!(l.path("/home/u/.claude/CLAUDE.md"), "~/.claude/CLAUDE.md");
            assert_eq!(l.path("/etc/hosts"), "/etc/hosts");
            assert_eq!(l.path("src/a.rs"), "src/a.rs");
        });
    }

    #[test]
    fn a_long_label_is_cut_in_the_middle_at_a_character() {
        run(|l| {
            let name = format!("a{}z", "ą".repeat(60));
            let cut = l.name(&name);
            assert!(cut.len() <= 64, "{}", cut.len());
            assert!(cut.starts_with("aą") && cut.ends_with("ąz") && cut.contains('…'));
            let path = format!("/opt/{}/end.rs", "ż".repeat(90));
            let cut = l.path(&path);
            assert!(cut.len() <= 96, "{}", cut.len());
            assert!(cut.starts_with("/opt/") && cut.ends_with("/end.rs"));
            assert_eq!(l.name(&"a".repeat(64)), "a".repeat(64));
        });
    }

    #[test]
    fn a_credential_is_masked_and_odd_characters_are_replaced() {
        run(|l| {
            assert!(!l.name("x ghp_secret_value").contains("secret"));
            assert!(!l.path("/work/repo/ghp_secret_value").contains("secret"));
            assert_eq!(l.name("a*b\"c\\d\ne"), "a_b_c_d_e");
        });
    }
}
