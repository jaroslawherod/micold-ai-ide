//! What a test's thread logged.

use std::sync::{Arc, Mutex};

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
        let log = self.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(move || log.clone())
            .finish();
        tracing::subscriber::set_default(subscriber)
    }

    /// How many lines are left to take.
    pub(crate) fn lines(&self) -> usize {
        String::from_utf8_lossy(&self.0.lock().unwrap())
            .lines()
            .count()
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
