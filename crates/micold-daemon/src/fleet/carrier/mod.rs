//! Link carriers (#1730): byte streams the link protocol runs over unchanged (FR-005).

pub mod tls_files;
pub mod ws_stream;

pub use ws_stream::WsStream;

/// The host of an `https://` URL, without port, path or IPv6 brackets.
pub fn url_host(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let authority = authority.rsplit('@').next()?;
    let host = match authority.strip_prefix('[') {
        Some(v6) => v6.split(']').next()?,
        None => authority.split(':').next()?,
    };
    (!host.is_empty()).then(|| host.to_owned())
}
