//! What a credential looks like, and which variables a project may not set for its workers (#2996,
//! FR-022, FR-024). A coordinator proposes texts that are stored and shown, so one that holds a
//! credential is refused before anything keeps it. Pure; no refusal repeats what it refuses.

use super::redact::is_token;
use crate::sessions::session_env::{is_basic, is_reserved_env_name, WINDOWS_BASICS};

/// Why a variable or a text is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// The name is one that credentials have.
    SecretName,
    /// The value or the text holds what looks like a credential.
    SecretValue,
    /// The product sets the variable, or it changes sign-in, permissions or where requests go.
    Reserved,
}

impl Shape {
    /// It in plain words.
    #[must_use]
    pub fn message(self) -> &'static str {
        match self {
            Self::SecretName => {
                "the name looks like that of a credential; a value that is stored and shown must \
                 hold none"
            }
            Self::SecretValue => {
                "it holds what looks like a credential; a value that is stored and shown must hold \
                 none"
            }
            Self::Reserved => {
                "the product sets this variable, or it changes sign-in, permissions or where the \
                 worker sends its requests"
            }
        }
    }
}

/// How the last word of a credential's name ends, also with another word before it (`DBPASSWORD`).
const SECRET_WORDS: [&str; 11] = [
    "TOKEN",
    "SECRET",
    "SECRETS",
    "PASSWORD",
    "PASSWD",
    "PASSPHRASE",
    "CREDENTIAL",
    "CREDENTIALS",
    "APIKEY",
    "AUTHORIZATION",
    "BEARER",
];

/// Words that name a credential only when they stand alone (`GH_PAT`, not `COMPAT`).
const SECRET_WHOLE_WORDS: [&str; 5] = ["PAT", "PASS", "AUTH", "PWD", "COOKIE"];

/// Variables by which a program finds its servers, its trust in them, or code to load first.
const REDIRECTING: [&str; 17] = [
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "ALL_PROXY",
    "NO_PROXY",
    "FTP_PROXY",
    "NODE_OPTIONS",
    "NODE_EXTRA_CA_CERTS",
    "NODE_TLS_REJECT_UNAUTHORIZED",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "REQUESTS_CA_BUNDLE",
    "CURL_CA_BUNDLE",
    "BASH_ENV",
    "ENV",
    "SSH_AUTH_SOCK",
    "XDG_CONFIG_HOME",
    "IS_SANDBOX",
];

/// The families of variables that the product, an AI CLI, a model provider, git or the loader reads.
const RESERVED_FAMILIES: [&str; 20] = [
    "ANTHROPIC_",
    "CLAUDE_",
    "CLAUDECODE",
    "OPENAI_",
    "CODEX_",
    "COPILOT_",
    "OPENCODE_",
    "PI_",
    "GEMINI_",
    "GOOGLE_",
    "CLOUD_ML_",
    "VERTEX_",
    "AWS_",
    "AZURE_",
    "GIT_",
    "LD_",
    "DYLD_",
    "GH_",
    "GITHUB_",
    "MICOLD_",
];

/// Beginnings of tokens that [`is_token`] does not know, each with letters and digits after it.
const MORE_PREFIXES: [&str; 11] = [
    "AKIA", "ASIA", "AIza", "ghr_", "npm_", "pypi-", "hf_", "xoxp-", "xoxa-", "xapp-", "sk_live_",
];

/// The fewest characters after one of [`MORE_PREFIXES`].
const MIN_AFTER_PREFIX: usize = 16;
/// The fewest characters of a value without a known form that counts as random.
const MIN_RANDOM: usize = 32;
/// The fewest characters of a literal given to a credential's name in a text.
const MIN_LITERAL: usize = 6;

/// Whether `name` is one that a credential has.
#[must_use]
pub fn is_credential_name(name: &str) -> bool {
    let name = name.to_ascii_uppercase().replace(['-', '.'], "_");
    let mut words = name.split('_').filter(|word| !word.is_empty());
    let last = name.trim_end_matches('_').rsplit('_').next();
    last == Some("KEY")
        || words.any(|word| {
            SECRET_WHOLE_WORDS.contains(&word) || SECRET_WORDS.iter().any(|s| word.ends_with(s))
        })
}

/// Whether the product, a sign-in, a permission or a request's target hangs on the variable `name`.
#[must_use]
pub fn is_reserved_variable(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    let is = |known: &str| known.eq_ignore_ascii_case(name);
    let family = |known: &&str| upper.starts_with(known);
    is_reserved_env_name(&upper)
        || is_basic(&upper)
        || WINDOWS_BASICS.iter().any(|known| is(known))
        || REDIRECTING.contains(&upper.as_str())
        || upper.ends_with("_BASE_URL")
        || RESERVED_FAMILIES.iter().any(family)
}

/// Whether `text` holds what looks like a credential: a private key, a token of a known form, a
/// password in an address, or a literal given to a credential's name.
#[must_use]
pub fn holds_credential(text: &str) -> bool {
    let private_key = text.split("-----BEGIN ").skip(1).any(|after| {
        after
            .split("-----")
            .next()
            .is_some_and(|l| l.contains("PRIVATE KEY"))
    });
    private_key || text.lines().any(line_holds_credential)
}

/// The refusal of the variable `name` with `value`, if it has one: the name first.
#[must_use]
pub fn of_variable(name: &str, value: &str) -> Option<Shape> {
    if is_reserved_variable(name) {
        Some(Shape::Reserved)
    } else if is_credential_name(name) {
        Some(Shape::SecretName)
    } else if holds_credential(value) || is_random(value.trim()) {
        Some(Shape::SecretValue)
    } else {
        None
    }
}

fn line_holds_credential(line: &str) -> bool {
    let is_edge = |c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '"' | '\'' | '`' | ',' | ';' | '(' | ')' | '<' | '>' | '|' | '&'
            )
    };
    let mut before: &str = "";
    for word in line.split(is_edge).filter(|word| !word.is_empty()) {
        let parts = word.split(['=', ':', '/', '@']);
        if parts.clone().any(is_known_token) || has_password(word) {
            return true;
        }
        let after_bearer = before.eq_ignore_ascii_case("bearer");
        if after_bearer {
            // `<` ends a word, so a mark with it is looked at with what is written on after it.
            let at = word.as_ptr() as usize - line.as_ptr() as usize;
            let (given, rest) = if line[..at].ends_with('<') {
                let rest = &line[at - 1..];
                let ends = |c: char| is_edge(c) && !matches!(c, '<' | '>');
                (rest.split(ends).next().unwrap_or_default(), rest)
            } else {
                (word, &line[at..])
            };
            if is_literal(given, None) && looks_made_up(given) && !begins_with_placeholder(rest) {
                return true;
            }
        }
        before = word;
    }
    given_to_a_name(line)
}

/// `NAME=literal`, `NAME: literal` and the same with quotes, where `NAME` is a credential's.
fn given_to_a_name(line: &str) -> bool {
    let is_name = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.');
    line.char_indices()
        .filter(|(_, c)| matches!(c, '=' | ':'))
        .any(|(at, _)| {
            let before = line[..at].trim_end_matches(['"', '\'', ' ']);
            let start = before
                .char_indices()
                .rev()
                .take_while(|(_, c)| is_name(*c))
                .last()
                .map_or(before.len(), |(start, _)| start);
            let name = before[start..].trim_start_matches('-');
            let value = line[at + 1..].trim_start_matches([' ', '=']);
            let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''));
            let value = match quote {
                Some(quote) => value[1..].split(quote).next().unwrap_or_default(),
                _ => value,
            };
            if name.to_ascii_lowercase().ends_with("authorization") {
                if let Some(rest) = after_scheme(value) {
                    let end = rest.find([' ', '\t', '"', '\'', ',', ';']);
                    let given = &rest[..end.unwrap_or(rest.len())];
                    return is_literal(given, quote)
                        && looks_encoded(given)
                        && !begins_with_placeholder(rest);
                }
            }
            let ends = [' ', '\t', ';', ',', '&', ')'];
            let (value, after) = match quote {
                Some(_) => (value, ""),
                _ => value.split_at(value.find(ends).unwrap_or(value.len())),
            };
            // Prose has a colon after a word too ("the tests pass: linking fails"); a key of a file
            // stands at the begin of its line, with one value and maybe a comment.
            let is_colon = line[at..].starts_with(':');
            let is_inside = before[..start].contains(char::is_alphanumeric)
                && !(quote.is_some() && line[..at].trim_end().ends_with(['"', '\'']));
            let goes_on = after.starts_with([' ', '\t'])
                && after
                    .split('#')
                    .next()
                    .is_some_and(|more| more.contains(char::is_alphanumeric));
            let is_heading = line.starts_with("##");
            let said = is_colon && (is_inside || goes_on || is_heading);
            is_credential_name(name) && is_literal(value, quote) && (!said || looks_made_up(value))
        })
}

/// The schemes of an `Authorization` header that are known, in small letters.
const SCHEMES: [&str; 9] = [
    "basic", "bearer", "token", "digest", "apikey", "api-key", "ssws", "splunk", "oauth",
];

/// What stands after the scheme of an `Authorization` header, when `value` begins with a known one.
fn after_scheme(value: &str) -> Option<&str> {
    let (scheme, rest) = value.split_once(' ')?;
    let is_known = SCHEMES.contains(&scheme.to_ascii_lowercase().as_str());
    is_known.then(|| rest.trim_start())
}

/// Whether `text` begins with a mark for what is to be filled in: `<…>`, `{…}` or `{{…}}` with a
/// name or a few words in it, and nothing written on right after it: what follows is the end, a
/// space, a quote, or punctuation before one of these.
fn begins_with_placeholder(text: &str) -> bool {
    let marks = [("<", ">"), ("{{", "}}"), ("{", "}")];
    let inside = marks.iter().find_map(|(open, close)| {
        let (inside, after) = text.strip_prefix(open)?.split_once(close)?;
        let is_closing = |c: char| matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '}');
        let after = after.trim_start_matches(is_closing);
        // A quote within a quoted text has a mark before it.
        let after = after.trim_start_matches('\\');
        let is_end = |c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '`');
        (after.is_empty() || after.starts_with(is_end)).then_some(inside.trim())
    });
    inside.is_some_and(|name| {
        let is_name = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ' ');
        name.chars().all(is_name) && !name.split(' ').any(|w| is_random(w) || is_known_token(w))
    })
}

/// Whether `value` is itself what it stands for, not a reference to it: an expansion, a path or an
/// address. `quote` is the one around it.
fn is_literal(value: &str, quote: Option<char>) -> bool {
    if value.contains(char::is_whitespace) || !value.contains(char::is_alphanumeric) {
        return false;
    }
    if is_random(value.trim_start_matches('/')) {
        return true;
    }
    let is_place = ["/", "./", "../", "~/"]
        .iter()
        .any(|p| value.starts_with(p));
    if is_place || value.contains("://") {
        return false;
    }
    if let Some(path) = after_directory(value, quote) {
        // `$HOME/.ssh/id_ed25519` is a path too.
        return is_random(without_expansions(path).trim_start_matches('/'));
    }
    let own = without_expansions(value);
    // `pre-$NAME` has a part of its own that is none of the credential.
    let is_whole = own.len() == value.len() || looks_made_up(&own);
    own.len() >= MIN_LITERAL && is_whole
}

/// The path after the directory that `value` begins with: `$NAME/…`, `${NAME}/…` or `$(…)/…`, with
/// no text to fall back to. A shell puts nothing for a name between single quotes, so there only
/// one in capitals, which another program may read, is a name.
fn after_directory(value: &str, quote: Option<char>) -> Option<&str> {
    let rest = value.strip_prefix('$')?;
    let is_name = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let (name, path) = if let Some(rest) = rest.strip_prefix('{') {
        rest.split_once('}')?
    } else if let Some(rest) = rest.strip_prefix('(') {
        let (_, path) = rest.split_once(')')?;
        ("", path)
    } else {
        rest.split_at(rest.find(|c| !is_name(c))?)
    };
    let is_plain = name.chars().all(is_name)
        && !(quote == Some('\'') && name.contains(|c: char| c.is_ascii_lowercase()));
    let falls_back = |part: &str| fallback(part.split('}').next().unwrap_or_default()).is_some();
    let is_path = path.starts_with('/') && !path.split("${").skip(1).any(falls_back);
    (is_plain && is_path).then_some(path)
}

/// Whether `value`, which stands after a scheme, is no word of a sentence: base64 has capitals in
/// the middle of it also where it has no digit.
fn looks_encoded(value: &str) -> bool {
    let is_mixed = value.chars().skip(1).any(|c| c.is_ascii_uppercase())
        && value.contains(|c: char| c.is_ascii_lowercase());
    is_mixed || looks_made_up(value)
}

/// Whether `value` is no word of a language: it has a digit, or capitals in the middle of a long one.
fn looks_made_up(value: &str) -> bool {
    let capitals = value.chars().filter(char::is_ascii_uppercase).count();
    let small = value.chars().any(|c| c.is_ascii_lowercase());
    value.contains(|c: char| c.is_ascii_digit()) || (value.len() >= 16 && capitals >= 3 && small)
}

/// The text that `inside`, what stands in a `${…}`, puts for a name: `NAME:-text`, `NAME-text` and
/// the same with `=` or `+`. The name may have a `!` before it and a subscript after it.
fn fallback(inside: &str) -> Option<&str> {
    let rest = inside.strip_prefix('!').unwrap_or(inside);
    let rest = rest.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '_');
    let subscript = rest.strip_prefix('[').and_then(|r| r.split_once(']'));
    let rest = subscript.map_or(rest, |(_, rest)| rest);
    let rest = rest.strip_prefix(':').unwrap_or(rest);
    rest.strip_prefix(['-', '=', '+'])
}

/// `value` without what a shell puts something else for: `$NAME`, `${…}`, `$(…)` and `` `…` ``.
fn without_expansions(value: &str) -> String {
    let mut own = String::new();
    let mut rest = value;
    while let Some(at) = rest.find(['$', '`']) {
        own.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let end_of = |close: char| after[1..].find(close).map_or("", |end| &after[end + 2..]);
        rest = match after.chars().next() {
            _ if rest[at..].starts_with('`') => after.split_once('`').map_or("", |(_, r)| r),
            Some('{') => {
                // What it falls back to is written there.
                let inside = after[1..].split('}').next().unwrap_or_default();
                own.push_str(fallback(inside).unwrap_or_default());
                end_of('}')
            }
            Some('(') => end_of(')'),
            Some(c) if c.is_ascii_alphabetic() || c == '_' => {
                after.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '_')
            }
            Some(c) if c.is_ascii_digit() => &after[1..],
            next => {
                // No expansion; the second of two is not the begin of one.
                let len = 1 + usize::from(next == Some('$'));
                own.push_str(&rest[at..at + len]);
                &rest[at + len..]
            }
        };
    }
    own.push_str(rest);
    own
}

/// `scheme://user:password@host`, with a password that is there and no reference.
fn has_password(word: &str) -> bool {
    word.match_indices("://").any(|(at, sep)| {
        let authority = word[at + sep.len()..].split(['/', '?', '#']).next();
        let user = authority
            .and_then(|a| a.rsplit_once('@'))
            .map(|(user, _)| user);
        user.is_some_and(|user| match user.split_once(':') {
            Some((_, password)) => !without_expansions(password).is_empty(),
            None => is_known_token(user),
        })
    })
}

fn is_known_token(word: &str) -> bool {
    let known = MORE_PREFIXES.iter().any(|prefix| {
        word.strip_prefix(prefix).is_some_and(|rest| {
            let long = rest.chars().take_while(char::is_ascii_alphanumeric).count();
            long >= MIN_AFTER_PREFIX
        })
    });
    // `is_token` is made to hide what may be one; here a name like `sk-learn-tools` has to pass.
    let digits = word.chars().any(|c| c.is_ascii_digit());
    known || (is_token(word) && digits) || is_jwt(word)
}

fn is_jwt(word: &str) -> bool {
    let mut parts = word.split('.');
    let head = parts
        .next()
        .is_some_and(|p| p.starts_with("eyJ") && p.len() > 10);
    head && parts.next().is_some_and(|p| p.starts_with("eyJ")) && parts.next().is_some()
}

/// Whether `value` is one long run of capitals, small letters and digits, as generated keys are.
/// A path, a version, a digest in hex and a list have none of that form.
fn is_random(value: &str) -> bool {
    let run = |c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=' | '_' | '-');
    let has = |is: fn(&char) -> bool| value.chars().filter(is).count() >= 3;
    value.len() >= MIN_RANDOM
        && value.chars().all(run)
        && value.matches('/').count() <= value.len() / 20
        && !value.starts_with('/')
        && has(char::is_ascii_digit)
        && has(char::is_ascii_uppercase)
        && has(char::is_ascii_lowercase)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_of_a_credential_is_known_in_every_spelling() {
        for name in [
            "NPM_TOKEN",
            "npm_token",
            "DB_PASSWORD",
            "DBPASSWORD",
            "MY_SECRET",
            "API_KEY",
            "apikey",
            "SIGNING_KEY",
            "GH_PAT",
            "REGISTRY_AUTH",
            "SERVICE_CREDENTIALS",
            "TOKEN_FOR_X",
            "KEY",
            "CLIENT-SECRET",
        ] {
            assert!(is_credential_name(name), "{name}");
        }
        for name in [
            "CARGO_HOME",
            "MAX_TOKENS",
            "TOKENIZERS_PARALLELISM",
            "COMPAT_MODE",
            "KEYBOARD",
            "AUTHOR",
            "CI",
            "SCCACHE_DIR",
            "PASSES",
        ] {
            assert!(!is_credential_name(name), "{name}");
        }
    }

    #[test]
    fn a_variable_that_the_product_sets_or_that_redirects_is_reserved() {
        for name in [
            "PATH",
            "HOME",
            "LANG",
            "LC_ALL",
            "MICOLD_X",
            "GH_HOST",
            "GIT_AUTHOR_NAME",
            "GIT_SSL_NO_VERIFY",
            "CLAUDE_CONFIG_DIR",
            "ANTHROPIC_BASE_URL",
            "ANTHROPIC_MODEL",
            "CLAUDE_CODE_USE_BEDROCK",
            "OPENAI_BASE_URL",
            "https_proxy",
            "NO_PROXY",
            "NODE_OPTIONS",
            "SSL_CERT_FILE",
            "LD_PRELOAD",
            "BASH_ENV",
            "path",
            "SOME_BASE_URL",
            "IS_SANDBOX",
        ] {
            assert_eq!(of_variable(name, "x"), Some(Shape::Reserved), "{name}");
        }
    }

    #[test]
    fn a_plain_variable_passes() {
        for (name, value) in [
            ("CARGO_HOME", "/var/cache/cargo"),
            (
                "SCCACHE_DIR",
                "/var/lib/micold-daemon/repos/.cache/Sccache2/ABC123/def456",
            ),
            ("RUST_LOG", "info,hyper=warn"),
            (
                "BUILD_REV",
                "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
            ),
            ("CI", "1"),
            ("JAVA_OPTS", "-Xmx2g -Dfile.encoding=UTF-8"),
            ("MIRROR", "https://mirror.example.com/simple"),
            ("EMPTY", ""),
        ] {
            assert_eq!(of_variable(name, value), None, "{name}");
        }
    }

    #[test]
    fn a_value_with_the_form_of_a_credential_is_refused() {
        for value in [
            "ghp_0123456789abcdefghij",
            "sk-ant-api03-abcdefghijk",
            "AKIAIOSFODNN7EXAMPLE",
            "npm_0123456789abcdefABCDEF",
            "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2ln",
            "postgres://app:hunter2@db/app",
            "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLE12KEY",
            "Bearer abcdef123456",
        ] {
            assert_eq!(
                of_variable("SOME_VALUE", value),
                Some(Shape::SecretValue),
                "{value}"
            );
        }
    }

    #[test]
    fn a_text_is_refused_for_what_it_holds_and_not_for_what_it_refers_to() {
        for text in [
            "set -e\nexport NPM_TOKEN=abcdef123\nnpm ci",
            "curl -H 'Authorization: Bearer abcdef123456' https://x.test",
            "echo \"password: hunter22\" > f",
            "git clone https://x:ghs_0123456789abcdefgh@github.com/a/b",
            "cat > k <<X\n-----BEGIN OPENSSH PRIVATE KEY-----\nabc\n-----END OPENSSH PRIVATE KEY-----\nX",
            "{\"api_key\": \"abcdef123\"}",
            "tool --token=abcdef123",
            "DB_PASSWORD=hunter/22",
            "DB_PASSWORD='hunter22$x'",
            "DB_PASSWORD='$x-hunter22'",
            "DB_PASSWORD='pa$$w0rd22'",
            "DB_PASSWORD=hunter*22",
            "DB_PASSWORD='hunter{22'",
            "DB_PASSWORD='hunter<22'",
            "DB_PASSWORD=correcthorse",
            "DB_PASSWORD: correcthorse",
            "services:\n  - password: correcthorsebattery",
            "SIGNING_KEY=$HOME/wJalrXUtnFEMIzK7MDENGzbPxRfiCYEXAMPLE12KEY",
            "SIGNING_KEY=${OTHER:-hunter22}/x",
            "\"password\": \"correcthorse\"",
            "DB_PASSWORD=${OTHER:-hunter22}",
            "DB_PASSWORD=${DB_PASSWORD:-hunter22}",
            "SIGNING_KEY=wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLE12KEY",
            "SIGNING_KEY=/JalrXUtnFEMIzK7MDENG/bPxRfiCYEXAMPLE12KEY",
            "postgres://app:pa$$w0rd@db/app",
            "curl -H 'Authorization: Basic dXNlcjpwYXNz' https://x.test",
            "Authorization: Basic dXNlcjpwYXNz",
            "curl -H \"authorization: token abcdef123\" https://x.test",
            "Proxy-Authorization: Digest abcdef123",
            "{\"Authorization\": \"Basic dXNlcjpwYXNz\"}",
            "AUTHORIZATION=\"Basic dXNlcjpwYXNz\"",
            "Authorization: abcdef123",
            "DB_PASSWORD: correcthorse # of the test",
            "{password: correcthorse, user: app}",
            "DB_PASSWORD: hunter22 of the test",
            "DB_PASSWORD=correcthorse npm start",
            "SIGNING_KEY=${X:-/hunter22x}",
            "SIGNING_KEY=$HOME/${X:-hunter22}",
            "SIGNING_KEY='$ecret/hunter22'",
            "SIGNING_KEY=$HOME/${X-hunter22}",
            "SIGNING_KEY=$HOME/${DIR}/wJalrXUtnFEMIzK7MDENGzbPxRfiCYEXAMPLE12KEY",
            "Authorization: ApiKey a1b2c3d4e5",
            "curl -H 'Authorization: SSWS a1b2c3d4e5' https://x.test",
            "authorization: splunk a1b2c3d4e5",
            "Authorization: Token {wJalrXUtnFEMIzK7MDENGzbPxRfiCYEXAMPLE12KEY}",
            "Authorization: Bearer <id>a1b2c3d4e5",
            "use Bearer {id}a1b2c3d4e5",
            "use Bearer <id>a1b2c3d4e5",
            "use Bearer {id}_a1b2c3d4e5f6",
            "use Bearer <id>-a1b2c3d4e5f6",
            "Authorization: Bearer {id}_a1b2c3d4e5f6",
            "Authorization: Bearer <id>-a1b2c3d4e5f6",
            "Authorization: Bearer {id}.wJalrXUtnFEMIzK7MDENG",
            "Authorization: Basic {user}:hunter22pass",
            "Authorization: Token {{id}}/a1b2c3d4e5f6",
            "SIGNING_KEY=${KEYS[0]:-hunter22x}",
            "SIGNING_KEY=${KEYS[$i]-hunter22x}",
            "SIGNING_KEY=${!NAME:-hunter22x}",
            "SIGNING_KEY=${NAME:+hunter22x}",
            "SIGNING_KEY=$HOME/${!X:-hunter22}",
            "SIGNING_KEY=$HOME/${X[1]:=hunter22}",
        ] {
            assert!(holds_credential(text), "{text}");
        }
        for text in [
            "#!/bin/sh\nset -eu\napt-get install -y jq\ncurl -fsSL https://sh.rustup.rs | sh -s -- -y",
            "export NPM_TOKEN=\"$OTHER\"\nTOKEN=$(cat /run/token)\nKEY=/etc/key.pem",
            "pip install sk-learn-contrib-tools",
            "if [ \"$PASSWORD\" = \"\" ]; then echo none; fi",
            "git clone https://github.com/a/b\nssh git@github.com",
            "-----BEGIN CERTIFICATE-----\nabc\n-----END CERTIFICATE-----",
            "DATABASE=postgres://app:$PW@db/app",
            "unit tests pass: linking runs out of memory",
            "the worker has no password: signing in is refused",
            "it uses bearer authentication",
            "A_TOKEN=${OTHER}\nB_TOKEN=\"pre-$X\"\nC_TOKEN=`cat x1`\nD_TOKEN=$OTHER_2",
            "A_KEY=./keys/id_ed25519\nB_KEY=~/.ssh/id_ed25519\nC_KEY=../key1.pem",
            "SSH_KEY=$HOME/.ssh/id_ed25519\nA_KEY=\"${HOME}/.ssh/id_ed25519\"\nB_KEY='$HOME/.ssh/id_ed25519'",
            "TOKEN_URL=https://auth.example.com/v2/token",
            "password=********",
            "Authorization: Bearer ${TOKEN}",
            "curl -H \"Authorization: Bearer ${TOKEN}\" https://x.test",
            "curl -H \"Authorization: Basic $(cat /run/basic1)\" https://x.test",
            "Send Authorization: Basic authentication is not used",
            "- Auth: handled by the gateway",
            "# Token: rotated weekly",
            "## Secrets: handling",
            "- token: expires after an hour",
            "Authorization: Bearer <yourApiToken2>",
            "`Authorization: Token <your API token2>`",
            "curl -H \"Authorization: Bearer {apiToken2}\" https://x.test",
            "Authorization: Basic {{apiToken2}}",
            "Authorization: ApiKey {{ secrets.apiToken2 }}",
            "it sends Bearer <token-v2-é> or Bearer {apiToken2}",
            "Authorization: ApiKey authentication is not used",
            "it sends Bearer {apiToken2}, or Bearer <apiToken2>. (Or Bearer {apiToken2}.)",
            "{\"args\": [\"-H \\\"Authorization: Bearer {apiToken2}\\\"\"]}",
            "`Authorization: Bearer {{apiToken2}}`: the header",
            "A_KEY=${KEYS[0]}\nB_KEY=${!NAME}\nC_KEY=$HOME/${DIRS[1]}/id_ed25519",
            "SIGNING_KEY=$HOME/${PROFILE}/id_ed25519",
            "SIGNING_KEY=$dir/id_ed25519\nA_KEY=\"$(pwd)/keys/id_ed25519\"",
        ] {
            assert!(!holds_credential(text), "{text}");
        }
    }
}
