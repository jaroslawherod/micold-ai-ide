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
const WITH_SUBCOMMAND: [&str; 13] = [
    "git", "gh", "cargo", "npm", "pnpm", "yarn", "mise", "kubectl", "helm", "docker", "podman",
    "go", "make",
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
        self.label(name, LABEL_BYTES)
    }

    /// A shell call: `program` or `program subcommand`, never an argument.
    pub fn command(&self, command: &str) -> String {
        let words = words(command);
        let mut rest = words.iter().map(String::as_str);
        let mut program = None;
        while let Some(word) = rest.next() {
            if word == "cd" {
                // Up to the `&&` that leads on; a `cd` with nothing after it has no program.
                rest.find(|w| *w == "&&");
            } else if !is_assignment(word) && !WRAPPERS.contains(&word) {
                program = Some(word);
                break;
            }
        }
        let Some(program) = program
            .filter(|w| !w.starts_with('-'))
            .map(|w| w.rsplit('/').next().unwrap_or(w))
            .filter(|w| is_command_word(w))
        else {
            return OTHER_COMMAND.into();
        };
        let subcommand = WITH_SUBCOMMAND
            .contains(&program)
            .then(|| rest.next())
            .flatten()
            .filter(|w| is_command_word(w) && !w.starts_with('-'));
        match subcommand {
            Some(sub) => self.name(&format!("{program} {sub}")),
            None => self.name(program),
        }
    }

    /// A web page: its origin, without user name or password.
    pub fn web(&self, url: &str) -> String {
        let (scheme, rest) = match url.split_once("://") {
            Some((scheme, rest)) => (format!("{scheme}://"), rest),
            None => (String::new(), url),
        };
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        let host = authority.rsplit('@').next().unwrap_or_default();
        self.name(&format!("{scheme}{host}"))
    }

    /// A file: relative to the root, else with the home as `~`.
    pub fn path(&self, path: &str) -> String {
        let under = |base: &str| {
            let base = base.trim_end_matches('/');
            (!base.is_empty())
                .then(|| path.strip_prefix(base))
                .flatten()
                .filter(|rest| rest.is_empty() || rest.starts_with('/'))
                .map(|rest| rest.trim_start_matches('/'))
        };
        let shown = match (under(self.root), under(self.home)) {
            (Some(""), _) => ".".to_string(),
            (Some(rest), _) => rest.to_string(),
            (None, Some("")) => "~".to_string(),
            (None, Some(rest)) => format!("~/{rest}"),
            (None, None) => path.to_string(),
        };
        self.label(&shown, PATH_BYTES)
    }

    /// Masked, without the characters a label may not have, and cut in the middle to `max` bytes.
    fn label(&self, text: &str, max: usize) -> String {
        let clean: String = self
            .mask
            .apply(text)
            .chars()
            .map(|c| match c {
                '*' | '"' | '\\' => '_',
                c if c.is_control() => '_',
                c => c,
            })
            .collect();
        if clean.len() <= max {
            return clean;
        }
        let kept = max - MARK.len();
        let head = clean.floor_char_boundary(kept - kept / 2);
        let tail = clean.ceil_char_boundary(clean.len() - kept / 2);
        format!("{}{MARK}{}", &clean[..head], &clean[tail..])
    }
}

fn is_command_word(word: &str) -> bool {
    (1..=40).contains(&word.len())
        && word
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b))
}

/// Whether a word sets a variable: `NAME=…`.
fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    })
}

/// A command line as words and operators. Quotes and `$( … )` keep a word together.
fn words(command: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let (mut quote, mut depth, mut escaped) = (None, 0u32, false);
    let mut chars = command.chars().peekable();
    while let Some(c) = chars.next() {
        if escaped {
            escaped = false;
        } else if c == '\\' && quote != Some('\'') {
            escaped = true;
        } else if quote.is_some() {
            if quote == Some(c) {
                quote = None;
            }
        } else if c == '"' || c == '\'' {
            quote = Some(c);
        } else if c == '(' && (depth > 0 || word.ends_with('$')) {
            depth += 1;
        } else if c == ')' && depth > 0 {
            depth -= 1;
        } else if depth == 0 && (c.is_whitespace() || "&|;".contains(c)) {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
            if c == '\n' {
                words.push(";".into());
            } else if "&|;".contains(c) {
                let mut operator = c.to_string();
                while let Some(next) = chars.next_if(|n| "&|;".contains(*n)) {
                    operator.push(next);
                }
                words.push(operator);
            }
            continue;
        }
        word.push(c);
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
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
            assert_eq!(
                l.web("https://u:pw@example.com:8443/a?b#c"),
                "https://example.com:8443"
            );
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
