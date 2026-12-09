//! The web client bundle on the client API listener (#1951, FR-004, FR-007): in local mode the
//! orchestrator serves the exported client from a directory, on the same origin as `/api/ws` and
//! `/auth/*`. `GET`/`HEAD` of a path outside `/api/` and `/auth/` gets the file under the
//! directory, else `index.html` (client-side routes load directly); any other method gets 405.
//! The decoded path never leaves the directory, and nothing here needs credentials: the bundle
//! holds no application data. Hand-written HTTP of `http_min.rs`, one request per connection.

use std::io;
use std::path::{Path, PathBuf};

use tokio::io::{AsyncWrite, AsyncWriteExt as _};

use super::http_min;

/// Whether `path` belongs to the bundle: anything but the API and the auth endpoints, which are
/// never served from disk.
pub fn is_bundle_path(path: &str) -> bool {
    !(path == "/api" || path.starts_with("/api/") || super::auth_http::is_auth_path(path))
}

/// A reply with a binary body: the bundle's files are not JSON.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    /// The status code.
    pub status: u16,
    /// Header lines, without the line end.
    pub headers: Vec<String>,
    /// The body; empty for `HEAD`.
    pub body: Vec<u8>,
    /// The `Content-Length` to send: the body's length, also for `HEAD`.
    pub length: usize,
}

impl Response {
    /// The head of the reply as HTTP/1.1 text, `Connection: close`.
    fn head(&self) -> String {
        let mut text = format!(
            "HTTP/1.1 {} {}\r\nContent-Length: {}\r\nConnection: close\r\n\
             X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n",
            self.status,
            http_min::reason(self.status),
            self.length
        );
        for line in &self.headers {
            text.push_str(line);
            text.push_str("\r\n");
        }
        text.push_str("\r\n");
        text
    }

    fn plain(status: u16) -> Self {
        let body = http_min::error_body(match status {
            405 => "method_not_allowed",
            _ => "not_found",
        })
        .into_bytes();
        let mut headers = vec!["Content-Type: application/json".to_owned()];
        if status == 405 {
            headers.push("Allow: GET, HEAD".to_owned());
        }
        Self {
            status,
            headers,
            length: body.len(),
            body,
        }
    }

    /// Write the reply and shut the stream down.
    pub async fn write<S: AsyncWrite + Unpin>(&self, stream: &mut S) -> io::Result<()> {
        stream.write_all(self.head().as_bytes()).await?;
        stream.write_all(&self.body).await?;
        stream.shutdown().await
    }
}

/// The web client bundle's directory.
#[derive(Debug, Clone)]
pub struct WebRoot {
    root: PathBuf,
}

impl WebRoot {
    /// The bundle in `dir`, which must hold a readable `index.html` (FR-006).
    pub fn open(dir: &Path) -> io::Result<Self> {
        let root = dir.canonicalize()?;
        std::fs::File::open(root.join("index.html")).map_err(|e| {
            io::Error::new(
                e.kind(),
                format!("cannot read {}: {e}", root.join("index.html").display()),
            )
        })?;
        Ok(Self { root })
    }

    /// Answer one request.
    pub async fn respond(&self, method: &str, path: &str) -> Response {
        let head_only = match method {
            "GET" => false,
            "HEAD" => true,
            _ => return Response::plain(405),
        };
        let Some(segments) = decode(path) else {
            return Response::plain(404);
        };
        let candidate = segments
            .iter()
            .fold(self.root.clone(), |dir, segment| dir.join(segment));
        let hashed = segments.first().map(String::as_str) == Some("_expo")
            && segments.get(1).map(String::as_str) == Some("static");
        let (file, name, found) = match self.within(&candidate).await {
            Some(file) => {
                let name = file.file_name().map(|n| n.to_string_lossy().into_owned());
                (file, name.unwrap_or_default(), true)
            }
            // A missing hashed asset is a 404, never the client shell.
            None if hashed => return Response::plain(404),
            None => (self.root.join("index.html"), "index.html".to_owned(), false),
        };
        let Ok(body) = tokio::fs::read(&file).await else {
            return Response::plain(404);
        };
        let cache = if found && hashed {
            "public, max-age=31536000, immutable"
        } else {
            "no-cache"
        };
        let length = body.len();
        Response {
            status: 200,
            headers: vec![
                format!("Content-Type: {}", content_type(&name)),
                format!("Cache-Control: {cache}"),
            ],
            body: if head_only { Vec::new() } else { body },
            length,
        }
    }

    /// `candidate` when it is a regular file inside the bundle (symlinks resolved), else none.
    async fn within(&self, candidate: &Path) -> Option<PathBuf> {
        let real = tokio::fs::canonicalize(candidate).await.ok()?;
        let meta = tokio::fs::metadata(&real).await.ok()?;
        (real.starts_with(&self.root) && meta.is_file()).then_some(real)
    }
}

/// The segments of the percent-decoded `path`; none when it would leave the directory (`..`),
/// holds a NUL or a backslash, or is not UTF-8.
fn decode(path: &str) -> Option<Vec<String>> {
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let hex = std::str::from_utf8(bytes.get(at + 1..at + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    let text = String::from_utf8(out).ok()?;
    if text.contains(['\0', '\\']) {
        return None;
    }
    let mut segments = Vec::new();
    for segment in text.split('/') {
        match segment {
            "" | "." => {}
            ".." => return None,
            other => segments.push(other.to_owned()),
        }
    }
    Some(segments)
}

/// The `Content-Type` of a file by its extension.
fn content_type(name: &str) -> &'static str {
    match name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
    {
        Some(ext) => match ext.as_str() {
            "html" | "htm" => "text/html; charset=utf-8",
            "js" | "mjs" => "text/javascript; charset=utf-8",
            "css" => "text/css; charset=utf-8",
            "json" | "map" => "application/json",
            "svg" => "image/svg+xml",
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "gif" => "image/gif",
            "webp" => "image/webp",
            "ico" => "image/x-icon",
            "woff" => "font/woff",
            "woff2" => "font/woff2",
            "ttf" => "font/ttf",
            "otf" => "font/otf",
            "wasm" => "application/wasm",
            "txt" => "text/plain; charset=utf-8",
            _ => "application/octet-stream",
        },
        None => "application/octet-stream",
    }
}

/// Serve the one request waiting on `stream` from `root`.
pub async fn serve(root: &WebRoot, mut stream: tokio::net::TcpStream) {
    let Ok(Ok(head)) = http_min::read_head(&mut stream).await else {
        let _ =
            http_min::write_reply(&mut stream, &http_min::Reply::error(400, "bad_request")).await;
        return;
    };
    let _ = root
        .respond(&head.method, head.path())
        .await
        .write(&mut stream)
        .await;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundle() -> (tempfile::TempDir, WebRoot) {
        let dir = tempfile::tempdir().unwrap();
        let web = dir.path().join("web");
        std::fs::create_dir_all(web.join("_expo/static/js")).unwrap();
        std::fs::write(web.join("index.html"), "<html>home</html>").unwrap();
        std::fs::write(web.join("app.css"), "body{}").unwrap();
        std::fs::write(web.join("_expo/static/js/app-1.js"), "console.log(1)").unwrap();
        std::fs::write(dir.path().join("secret.txt"), "TOP SECRET").unwrap();
        let root = WebRoot::open(&web).unwrap();
        (dir, root)
    }

    fn header<'a>(response: &'a Response, name: &str) -> Option<&'a str> {
        response.headers.iter().find_map(|line| {
            let (n, v) = line.split_once(": ")?;
            n.eq_ignore_ascii_case(name).then_some(v)
        })
    }

    #[tokio::test]
    async fn a_file_is_served_with_its_content_type() {
        let (_dir, root) = bundle();
        let css = root.respond("GET", "/app.css").await;
        assert_eq!((css.status, css.body.as_slice()), (200, &b"body{}"[..]));
        assert_eq!(
            header(&css, "content-type"),
            Some("text/css; charset=utf-8")
        );
        let js = root.respond("GET", "/_expo/static/js/app-1.js").await;
        assert_eq!(
            header(&js, "content-type"),
            Some("text/javascript; charset=utf-8")
        );
        assert_eq!(
            header(&js, "cache-control"),
            Some("public, max-age=31536000, immutable")
        );
        let index = root.respond("GET", "/").await;
        assert_eq!(header(&index, "cache-control"), Some("no-cache"));
        assert_eq!(index.body, b"<html>home</html>");
    }

    #[tokio::test]
    async fn a_missing_hashed_asset_is_a_404_not_the_cached_shell() {
        let (_dir, root) = bundle();
        let missing = root.respond("GET", "/_expo/static/js/old-hash.js").await;
        assert_eq!(missing.status, 404);
        let route = root.respond("GET", "/projects/x").await;
        assert_eq!(header(&route, "cache-control"), Some("no-cache"));
    }

    #[tokio::test]
    async fn no_path_leaves_the_web_dir() {
        let (_dir, root) = bundle();
        for path in [
            "/../secret.txt",
            "/%2e%2e/secret.txt",
            "/%2E%2E%2Fsecret.txt",
            "/a/../../secret.txt",
            "/..%5Csecret.txt",
            "//etc/passwd",
            "/etc/passwd",
            "/%00",
        ] {
            let response = root.respond("GET", path).await;
            assert!(
                !String::from_utf8_lossy(&response.body).contains("TOP SECRET")
                    && !String::from_utf8_lossy(&response.body).contains("root:"),
                "{path} leaked"
            );
            assert!(
                matches!(response.status, 404) || response.body == b"<html>home</html>",
                "{path}: {}",
                response.status
            );
        }
        // An absolute path is read as relative to the dir: it finds nothing and gets the entry page.
        assert_eq!(
            root.respond("GET", "/etc/passwd").await.body,
            b"<html>home</html>"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_symlink_out_of_the_web_dir_is_not_followed() {
        let (dir, root) = bundle();
        std::os::unix::fs::symlink(
            dir.path().join("secret.txt"),
            dir.path().join("web/link.txt"),
        )
        .unwrap();
        let response = root.respond("GET", "/link.txt").await;
        assert_eq!(response.body, b"<html>home</html>");
    }

    #[tokio::test]
    async fn an_unknown_client_route_gets_the_entry_page() {
        let (_dir, root) = bundle();
        let response = root.respond("GET", "/projects/x").await;
        assert_eq!(response.status, 200);
        assert_eq!(response.body, b"<html>home</html>");
        assert_eq!(
            header(&response, "content-type"),
            Some("text/html; charset=utf-8")
        );
    }

    #[test]
    fn api_and_auth_paths_are_never_bundle_paths() {
        for path in ["/api", "/api/ws", "/api/nope", "/auth", "/auth/local"] {
            assert!(!is_bundle_path(path), "{path}");
        }
        for path in ["/", "/projects/x", "/apix", "/authors"] {
            assert!(is_bundle_path(path), "{path}");
        }
    }

    #[tokio::test]
    async fn head_sends_headers_without_a_body_and_other_methods_are_405() {
        let (_dir, root) = bundle();
        let head = root.respond("HEAD", "/app.css").await;
        assert_eq!((head.status, head.body.len(), head.length), (200, 0, 6));
        assert!(head.head().contains("Content-Length: 6\r\n"));
        for method in ["POST", "PUT", "DELETE", "OPTIONS", "PATCH"] {
            let response = root.respond(method, "/").await;
            assert_eq!(response.status, 405, "{method}");
            assert_eq!(header(&response, "allow"), Some("GET, HEAD"));
        }
    }

    #[tokio::test]
    async fn every_reply_carries_the_hardening_headers() {
        let (_dir, root) = bundle();
        for (method, path) in [
            ("GET", "/"),
            ("HEAD", "/app.css"),
            ("POST", "/"),
            ("GET", "/../x"),
        ] {
            let head = root.respond(method, path).await.head();
            assert!(
                head.contains("X-Content-Type-Options: nosniff\r\n"),
                "{head}"
            );
            assert!(head.contains("Referrer-Policy: no-referrer\r\n"), "{head}");
        }
    }

    #[test]
    fn a_missing_index_is_refused_naming_the_path() {
        let dir = tempfile::tempdir().unwrap();
        let error = WebRoot::open(dir.path()).unwrap_err();
        assert!(error.to_string().contains("index.html"), "{error}");
    }
}
