//! The sign-in link an agent's login command prints.

/// The first `https://` address in `line`, or `None`.
pub fn login_link(line: &str) -> Option<String> {
    let start = line.find("https://")?;
    let link = line[start..]
        .split(char::is_whitespace)
        .next()
        .unwrap_or_default();
    (link.len() > "https://".len()).then(|| link.to_string())
}
