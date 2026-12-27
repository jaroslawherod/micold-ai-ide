//! A minimal HTTP/1.1 request reader and reply writer (#1733 T005), extracted from
//! `enroll_http.rs` and shared with `auth_http.rs`: hand-written, no web framework, hard limits on
//! the head and the body, one request per connection (`Connection: close`).

use std::io;

use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};

/// The longest request head read.
pub const MAX_HEAD: usize = 8 * 1024;

/// Why a request was not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// Not a request this parser accepts: no head end, a missing or invalid `Content-Length`, a
    /// body that stops short, or a head over [`MAX_HEAD`].
    Malformed,
    /// The body is over the limit.
    TooLarge,
}

/// A request head, and the body bytes that arrived with it.
#[derive(Debug)]
pub struct Head {
    /// `GET`, `POST`, ...
    pub method: String,
    /// The request target, query included.
    pub target: String,
    headers: Vec<(String, String)>,
    early: Vec<u8>,
}

impl Head {
    /// The target without its query.
    pub fn path(&self) -> &str {
        self.target.split_once('?').map_or(&self.target, |(p, _)| p)
    }

    /// The query string, empty when none.
    pub fn query(&self) -> &str {
        self.target.split_once('?').map_or("", |(_, q)| q)
    }

    /// The first header called `name` (case-insensitive).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// The last header called `name` (case-insensitive): what the nearest proxy added when a
    /// header may appear more than once (`X-Forwarded-For`).
    pub fn last_header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .rev()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// The value of cookie `name` in the `Cookie` header.
    pub fn cookie(&self, name: &str) -> Option<&str> {
        self.header("cookie")?.split(';').find_map(|pair| {
            let (n, v) = pair.trim().split_once('=')?;
            (n == name).then_some(v)
        })
    }

    /// The body bytes that arrived with the head (a streaming reader starts from them).
    pub fn early(&self) -> &[u8] {
        &self.early
    }

    /// The declared body length; none when absent or not a number.
    pub fn content_length(&self) -> Option<usize> {
        self.header("content-length")?.trim().parse().ok()
    }
}

/// Read one request head. The body bytes read past it are kept for [`read_body`].
pub async fn read_head<S: AsyncRead + Unpin>(stream: &mut S) -> io::Result<Result<Head, Refused>> {
    let mut buffer = Vec::with_capacity(1024);
    let head_end = loop {
        if let Some(at) = find(&buffer, b"\r\n\r\n") {
            break at;
        }
        if buffer.len() > MAX_HEAD {
            return Ok(Err(Refused::Malformed));
        }
        let mut chunk = [0_u8; 2048];
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            return Ok(Err(Refused::Malformed));
        }
        buffer.extend_from_slice(&chunk[..read]);
    };
    let text = String::from_utf8_lossy(&buffer[..head_end]).into_owned();
    let mut lines = text.split("\r\n");
    let mut parts = lines.next().unwrap_or_default().split(' ');
    let (method, target) = (
        parts.next().unwrap_or_default().to_owned(),
        parts.next().unwrap_or_default().to_owned(),
    );
    let headers = lines
        .filter_map(|line| {
            let (name, value) = line.split_once(':')?;
            Some((name.trim().to_owned(), value.trim().to_owned()))
        })
        .collect();
    Ok(Ok(Head {
        method,
        target,
        headers,
        early: buffer[head_end + 4..].to_vec(),
    }))
}

/// Read the body `head` declares, at most `max` bytes. A request without `Content-Length` is
/// malformed.
pub async fn read_body<S: AsyncRead + Unpin>(
    stream: &mut S,
    head: &Head,
    max: usize,
) -> io::Result<Result<Vec<u8>, Refused>> {
    let Some(length) = head.content_length() else {
        return Ok(Err(Refused::Malformed));
    };
    if length > max {
        return Ok(Err(Refused::TooLarge));
    }
    let mut body = head.early.clone();
    while body.len() < length {
        let mut chunk = [0_u8; 2048];
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            return Ok(Err(Refused::Malformed));
        }
        body.extend_from_slice(&chunk[..read]);
    }
    body.truncate(length);
    Ok(Ok(body))
}

/// The reason phrase of `status`.
pub fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        204 => "No Content",
        302 => "Found",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        408 => "Request Timeout",
        409 => "Conflict",
        413 => "Payload Too Large",
        429 => "Too Many Requests",
        _ => "Internal Server Error",
    }
}

/// `{"error":"<error>"}`.
pub fn error_body(error: &str) -> String {
    serde_json::json!({ "error": error }).to_string()
}

/// A reply: status, JSON body and extra header lines (`Name: value`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    /// The status code.
    pub status: u16,
    /// The body, JSON or empty.
    pub body: String,
    /// Extra header lines, without the line end.
    pub headers: Vec<String>,
}

impl Reply {
    /// A reply with a JSON `body`.
    pub fn json(status: u16, body: String) -> Self {
        Self {
            status,
            body,
            headers: Vec::new(),
        }
    }

    /// `{"error": error}` with `status`.
    pub fn error(status: u16, error: &str) -> Self {
        Self::json(status, error_body(error))
    }

    /// With one more header line.
    pub fn with(mut self, line: impl Into<String>) -> Self {
        self.headers.push(line.into());
        self
    }

    /// The reply as HTTP/1.1 text, `Cache-Control: no-store`, `Connection: close`.
    pub fn render(&self) -> String {
        let mut text = format!("HTTP/1.1 {} {}\r\n", self.status, reason(self.status));
        if self.status != 204 && self.status != 302 {
            text.push_str("Content-Type: application/json\r\n");
        }
        text.push_str(&format!(
            "Content-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n",
            self.body.len()
        ));
        for line in &self.headers {
            text.push_str(line);
            text.push_str("\r\n");
        }
        text.push_str("\r\n");
        text.push_str(&self.body);
        text
    }
}

/// Write `reply` and shut the stream down.
pub async fn write_reply<S: AsyncWrite + Unpin>(stream: &mut S, reply: &Reply) -> io::Result<()> {
    stream.write_all(reply.render().as_bytes()).await?;
    stream.shutdown().await
}

/// The `Set-Cookie` header line of cookie `name`. `secure` adds the `Secure` attribute; it is
/// dropped only for a plain-http loopback origin (see `AuthHttp::secure_cookie`).
pub fn set_cookie(name: &str, value: &str, path: &str, max_age: u64, secure: bool) -> String {
    let secure = if secure { " Secure;" } else { "" };
    format!("Set-Cookie: {name}={value}; HttpOnly;{secure} SameSite=Strict; Path={path}; Max-Age={max_age}")
}

/// `text` with every byte outside the unreserved set percent-encoded: one query value.
pub fn percent_encode(text: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// `name=value&...` with each value percent-encoded (a query or a form body).
pub fn form(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(name, value)| format!("{name}={}", percent_encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

/// The decoded value of `name` in the query or form `text` (`+` is a space); none when absent
/// or not valid percent-encoded UTF-8.
pub fn query_param(text: &str, name: &str) -> Option<String> {
    let raw = text
        .split('&')
        .filter_map(|pair| pair.split_once('=').or(Some((pair, ""))))
        .find(|(key, _)| *key == name)?
        .1
        .replace('+', " ");
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = raw.get(i + 1..i + 3)?;
            if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_form_round_trips_through_query_param() {
        let text = form(&[("a", "x y&z=1"), ("b", "é/")]);
        assert_eq!(text, "a=x%20y%26z%3D1&b=%C3%A9%2F");
        assert_eq!(query_param(&text, "a").as_deref(), Some("x y&z=1"));
        assert_eq!(query_param(&text, "b").as_deref(), Some("é/"));
        assert_eq!(query_param("c=1+2", "c").as_deref(), Some("1 2"));
        assert_eq!(query_param("c=%zz", "c"), None);
        assert_eq!(query_param("flag", "flag").as_deref(), Some(""));
        assert_eq!(query_param("a=1", "b"), None);
    }

    async fn head_of(text: &str) -> Result<Head, Refused> {
        read_head(&mut text.as_bytes()).await.unwrap()
    }

    #[tokio::test]
    async fn a_head_gives_method_path_query_headers_and_cookie() {
        let head = head_of(
            "POST /auth/refresh?x=1 HTTP/1.1\r\nHost: h\r\nCookie: a=1; micold_refresh=tok\r\nOrigin: http://o\r\n\r\n",
        )
        .await
        .unwrap();
        assert_eq!(
            (head.method.as_str(), head.path(), head.query()),
            ("POST", "/auth/refresh", "x=1")
        );
        assert_eq!(head.header("origin"), Some("http://o"));
        assert_eq!(head.cookie("micold_refresh"), Some("tok"));
        assert_eq!(head.cookie("missing"), None);
    }

    #[tokio::test]
    async fn a_head_over_the_limit_or_cut_short_is_malformed() {
        let long = format!("GET / HTTP/1.1\r\nX: {}", "a".repeat(MAX_HEAD + 10));
        assert_eq!(head_of(&long).await.unwrap_err(), Refused::Malformed);
        assert_eq!(
            head_of("GET / HTTP/1.1\r\n").await.unwrap_err(),
            Refused::Malformed
        );
    }

    #[tokio::test]
    async fn a_body_needs_a_length_within_the_limit_and_all_its_bytes() {
        let mut stream = "POST / HTTP/1.1\r\nContent-Length: 4\r\n\r\nabcdEXTRA".as_bytes();
        let head = read_head(&mut stream).await.unwrap().unwrap();
        assert_eq!(
            read_body(&mut stream, &head, 10).await.unwrap().unwrap(),
            b"abcd"
        );
        let head = head_of("POST / HTTP/1.1\r\nContent-Length: 50\r\n\r\n")
            .await
            .unwrap();
        assert_eq!(
            read_body(&mut &b""[..], &head, 10).await.unwrap(),
            Err(Refused::TooLarge)
        );
        let head = head_of("POST / HTTP/1.1\r\n\r\n").await.unwrap();
        assert_eq!(
            read_body(&mut &b""[..], &head, 10).await.unwrap(),
            Err(Refused::Malformed)
        );
        let head = head_of("POST / HTTP/1.1\r\nContent-Length: 9\r\n\r\nab")
            .await
            .unwrap();
        assert_eq!(
            read_body(&mut &b""[..], &head, 10).await.unwrap(),
            Err(Refused::Malformed)
        );
    }

    #[test]
    fn a_reply_renders_status_headers_and_the_cookie_attributes() {
        let reply = Reply::json(200, "{}".to_owned()).with(set_cookie(
            "micold_refresh",
            "t",
            "/auth",
            60,
            true,
        ));
        let text = reply.render();
        assert!(text.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(text.contains("Cache-Control: no-store\r\n"));
        assert!(text.contains(
            "Set-Cookie: micold_refresh=t; HttpOnly; Secure; SameSite=Strict; Path=/auth; Max-Age=60\r\n"
        ));
        assert!(text.ends_with("\r\n\r\n{}"));
        assert_eq!(
            set_cookie("c", "v", "/auth", 0, false),
            "Set-Cookie: c=v; HttpOnly; SameSite=Strict; Path=/auth; Max-Age=0"
        );
        assert!(!Reply::json(204, String::new())
            .render()
            .contains("Content-Type"));
    }
}
