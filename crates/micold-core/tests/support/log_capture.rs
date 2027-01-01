//! Log capture for the current thread, for the tests of the daemon and the orchestrator (#3471). Every
//! binary that reads back log lines includes this file and captures through it.
//!
//! `tracing` caches for the whole process whether a call site is wanted. While a capture is the only
//! subscriber, it asks the thread that reaches the call site first; one without a capture gets it cached
//! as never wanted, and the capturing test sees nothing. A second subscriber, which is nobody's default
//! and so receives nothing, makes `tracing` ask every subscriber instead. Unlike a global default, it
//! leaves the binaries that set their own free to do so.

#![allow(dead_code)]

use std::sync::OnceLock;

use tracing::subscriber::DefaultGuard;
use tracing::{Dispatch, Subscriber};

fn keep_call_sites_open() {
    static SECOND: OnceLock<Dispatch> = OnceLock::new();
    SECOND.get_or_init(|| Dispatch::new(tracing_subscriber::registry()));
}

/// `tracing::subscriber::set_default`, losing no line to another test's thread.
pub fn set_default<S>(subscriber: S) -> DefaultGuard
where
    S: Subscriber + Send + Sync + 'static,
{
    keep_call_sites_open();
    tracing::subscriber::set_default(subscriber)
}

/// `tracing::subscriber::with_default`, losing no line to another test's thread.
pub fn with_default<S, T>(subscriber: S, body: impl FnOnce() -> T) -> T
where
    S: Subscriber + Send + Sync + 'static,
{
    keep_call_sites_open();
    tracing::subscriber::with_default(subscriber, body)
}
