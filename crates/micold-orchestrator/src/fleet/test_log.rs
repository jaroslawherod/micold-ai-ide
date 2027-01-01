//! What a test's thread logged.

use std::sync::{Arc, Mutex, Once};

/// The lines logged on this thread while the guard of [`Log::capture`] lives.
#[derive(Clone, Default)]
pub(crate) struct Log(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Log {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Log {
    /// Capture this thread's log lines.
    pub(crate) fn capture(&self) -> tracing::subscriber::DefaultGuard {
        self.capture_at(tracing::Level::INFO)
    }

    /// [`Log::capture`], down to `level`.
    ///
    /// Every capture of a test process goes through here (#3426): `tracing` caches for the whole
    /// process whether a call site is wanted, and while a capture is the only subscriber, a thread
    /// without one that reaches the call site first has it cached as never wanted. The global
    /// default, which writes nothing, leaves no thread without one.
    pub(crate) fn capture_at(&self, level: tracing::Level) -> tracing::subscriber::DefaultGuard {
        static GLOBAL: Once = Once::new();
        GLOBAL.call_once(|| {
            tracing::subscriber::set_global_default(tracing_subscriber::registry())
                .expect("no other global subscriber in a test process");
        });
        let log = self.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(level)
            .with_writer(move || log.clone())
            .finish();
        tracing::subscriber::set_default(subscriber)
    }

    /// All that was logged and not yet taken.
    pub(crate) fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
    }

    /// How many lines are left to take.
    pub(crate) fn lines(&self) -> usize {
        self.text().lines().count()
    }

    /// The first line with `text`, taken out with all before and after it.
    pub(crate) fn take(&self, text: &str) -> String {
        let mut bytes = self.0.lock().unwrap();
        let all = String::from_utf8_lossy(&bytes).into_owned();
        bytes.clear();
        all.lines()
            .find(|line| line.contains(text))
            .unwrap_or_else(|| panic!("no '{text}' in: {all}"))
            .to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::Log;

    fn warn_once() {
        tracing::warn!("first hit elsewhere");
    }

    /// #3426: a log line another test's thread reaches first is still captured.
    #[test]
    fn a_line_first_logged_by_a_thread_without_a_capture_is_still_captured() {
        let log = Log::default();
        let _guard = log.capture();
        std::thread::spawn(warn_once).join().unwrap();
        warn_once();
        log.take("first hit elsewhere");
    }
}
