//! The orchestrator's metrics (#1742, FR-002, FR-009, FR-010): gauges for linked daemons and
//! connected clients, byte counters per channel and direction, refusal counters per reason, and
//! the shutting-down flag. Atomics only, no lock, so a scrape never waits on traffic. `render`
//! writes Prometheus text exposition (contracts/metrics.md). Every label set is a closed enum:
//! no label carries a client, session, user or daemon identifier.

use std::fmt::Write as _;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::Arc;

/// Which connections bytes moved over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    /// A daemon link.
    Link,
    /// A client API connection.
    Client,
}

/// Which way bytes moved, as seen from the orchestrator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Received by the orchestrator.
    In,
    /// Sent by the orchestrator.
    Out,
}

/// Why a request was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefusalKind {
    /// A client session went over its request limit.
    SessionRate,
    /// A connection upgrade went over its limit.
    UpgradeRate,
    /// A sign-in went over the `[auth] rate_limit_per_minute` limit.
    SignInRate,
    /// The orchestrator is shutting down.
    ShuttingDown,
}

/// A connection gauge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gauge {
    /// Daemon links currently welcomed.
    LinkedDaemons,
    /// Authenticated client API connections.
    ConnectedClients,
}

impl Channel {
    const ALL: [Self; 2] = [Self::Link, Self::Client];

    /// The `channel` label value.
    pub fn label(self) -> &'static str {
        match self {
            Self::Link => "link",
            Self::Client => "client",
        }
    }
}

impl Direction {
    const ALL: [Self; 2] = [Self::In, Self::Out];

    /// The `direction` label value.
    pub fn label(self) -> &'static str {
        match self {
            Self::In => "in",
            Self::Out => "out",
        }
    }
}

impl RefusalKind {
    const ALL: [Self; 4] = [
        Self::SessionRate,
        Self::UpgradeRate,
        Self::SignInRate,
        Self::ShuttingDown,
    ];

    /// The `reason` label value.
    pub fn label(self) -> &'static str {
        match self {
            Self::SessionRate => "session_rate",
            Self::UpgradeRate => "upgrade_rate",
            Self::SignInRate => "sign_in_rate",
            Self::ShuttingDown => "shutting_down",
        }
    }
}

/// The orchestrator's figures, shared as one `Arc` by every listener.
#[derive(Debug, Default)]
pub struct Metrics {
    linked_daemons: AtomicI64,
    connected_clients: AtomicI64,
    bytes: [AtomicU64; 4],
    refusals: [AtomicU64; 4],
    shutting_down: AtomicI64,
}

/// Holds one count on a gauge until dropped, so an early return or a panic cannot leak it.
#[derive(Debug)]
#[must_use = "the count is dropped with the guard"]
pub struct ConnectedGuard {
    metrics: Arc<Metrics>,
    gauge: Gauge,
}

impl Drop for ConnectedGuard {
    fn drop(&mut self) {
        self.metrics
            .gauge(self.gauge)
            .fetch_sub(1, Ordering::Relaxed);
    }
}

impl Metrics {
    fn gauge(&self, gauge: Gauge) -> &AtomicI64 {
        match gauge {
            Gauge::LinkedDaemons => &self.linked_daemons,
            Gauge::ConnectedClients => &self.connected_clients,
        }
    }

    fn bytes_index(channel: Channel, direction: Direction) -> usize {
        let channel = match channel {
            Channel::Link => 0,
            Channel::Client => 2,
        };
        let direction = match direction {
            Direction::In => 0,
            Direction::Out => 1,
        };
        channel + direction
    }

    fn refusal_index(kind: RefusalKind) -> usize {
        match kind {
            RefusalKind::SessionRate => 0,
            RefusalKind::UpgradeRate => 1,
            RefusalKind::SignInRate => 2,
            RefusalKind::ShuttingDown => 3,
        }
    }

    /// Count one connection on `gauge` until the guard is dropped.
    pub fn connected(self: &Arc<Self>, gauge: Gauge) -> ConnectedGuard {
        self.gauge(gauge).fetch_add(1, Ordering::Relaxed);
        ConnectedGuard {
            metrics: Arc::clone(self),
            gauge,
        }
    }

    /// The current value of `gauge`.
    pub fn current(&self, gauge: Gauge) -> i64 {
        self.gauge(gauge).load(Ordering::Relaxed)
    }

    /// Count `n` payload bytes moved over `channel` in `direction`.
    pub fn add_bytes(&self, channel: Channel, direction: Direction, n: u64) {
        self.bytes[Self::bytes_index(channel, direction)].fetch_add(n, Ordering::Relaxed);
    }

    /// The bytes counted over `channel` in `direction`.
    pub fn bytes(&self, channel: Channel, direction: Direction) -> u64 {
        self.bytes[Self::bytes_index(channel, direction)].load(Ordering::Relaxed)
    }

    /// Count one refusal for `kind`.
    pub fn refused(&self, kind: RefusalKind) {
        self.refusals[Self::refusal_index(kind)].fetch_add(1, Ordering::Relaxed);
    }

    /// The refusals counted for `kind`.
    pub fn refusals(&self, kind: RefusalKind) -> u64 {
        self.refusals[Self::refusal_index(kind)].load(Ordering::Relaxed)
    }

    /// The orchestrator is draining: the gauge reads 1 until exit.
    pub fn set_shutting_down(&self) {
        self.shutting_down.store(1, Ordering::Relaxed);
    }

    /// Prometheus text exposition (version 0.0.4) of every family.
    pub fn render(&self) -> String {
        let mut out = String::with_capacity(1536);
        family(
            &mut out,
            "linked_daemons",
            "Daemon links currently welcomed.",
            "gauge",
        );
        let _ = writeln!(
            out,
            "micold_orchestrator_linked_daemons {}",
            self.current(Gauge::LinkedDaemons)
        );
        family(
            &mut out,
            "connected_clients",
            "Authenticated client API connections.",
            "gauge",
        );
        let _ = writeln!(
            out,
            "micold_orchestrator_connected_clients {}",
            self.current(Gauge::ConnectedClients)
        );
        family(
            &mut out,
            "bytes_total",
            "Bytes moved, as seen from the orchestrator.",
            "counter",
        );
        for channel in Channel::ALL {
            for direction in Direction::ALL {
                let _ = writeln!(
                    out,
                    "micold_orchestrator_bytes_total{{channel=\"{}\",direction=\"{}\"}} {}",
                    channel.label(),
                    direction.label(),
                    self.bytes(channel, direction)
                );
            }
        }
        family(
            &mut out,
            "refusals_total",
            "Requests refused, by reason.",
            "counter",
        );
        for kind in RefusalKind::ALL {
            let _ = writeln!(
                out,
                "micold_orchestrator_refusals_total{{reason=\"{}\"}} {}",
                kind.label(),
                self.refusals(kind)
            );
        }
        family(
            &mut out,
            "shutting_down",
            "1 from SIGTERM until exit.",
            "gauge",
        );
        let _ = writeln!(
            out,
            "micold_orchestrator_shutting_down {}",
            self.shutting_down.load(Ordering::Relaxed)
        );
        out
    }
}

/// The `# HELP` and `# TYPE` lines of `micold_orchestrator_<name>`.
fn family(out: &mut String, name: &str, help: &str, kind: &str) {
    let _ = writeln!(out, "# HELP micold_orchestrator_{name} {help}");
    let _ = writeln!(out, "# TYPE micold_orchestrator_{name} {kind}");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// contracts/metrics.md, with a fresh `Metrics`' values.
    const GOLDEN: &str = "\
# HELP micold_orchestrator_linked_daemons Daemon links currently welcomed.
# TYPE micold_orchestrator_linked_daemons gauge
micold_orchestrator_linked_daemons 0
# HELP micold_orchestrator_connected_clients Authenticated client API connections.
# TYPE micold_orchestrator_connected_clients gauge
micold_orchestrator_connected_clients 0
# HELP micold_orchestrator_bytes_total Bytes moved, as seen from the orchestrator.
# TYPE micold_orchestrator_bytes_total counter
micold_orchestrator_bytes_total{channel=\"link\",direction=\"in\"} 0
micold_orchestrator_bytes_total{channel=\"link\",direction=\"out\"} 0
micold_orchestrator_bytes_total{channel=\"client\",direction=\"in\"} 0
micold_orchestrator_bytes_total{channel=\"client\",direction=\"out\"} 0
# HELP micold_orchestrator_refusals_total Requests refused, by reason.
# TYPE micold_orchestrator_refusals_total counter
micold_orchestrator_refusals_total{reason=\"session_rate\"} 0
micold_orchestrator_refusals_total{reason=\"upgrade_rate\"} 0
micold_orchestrator_refusals_total{reason=\"sign_in_rate\"} 0
micold_orchestrator_refusals_total{reason=\"shutting_down\"} 0
# HELP micold_orchestrator_shutting_down 1 from SIGTERM until exit.
# TYPE micold_orchestrator_shutting_down gauge
micold_orchestrator_shutting_down 0
";

    #[test]
    fn a_fresh_render_is_the_contract_text() {
        assert_eq!(Metrics::default().render(), GOLDEN);
    }

    /// Each (channel, direction) pair has its own counter slot, in render order.
    #[test]
    fn each_byte_counter_has_its_own_slot() {
        let pairs = [
            (Channel::Link, Direction::In, 0),
            (Channel::Link, Direction::Out, 1),
            (Channel::Client, Direction::In, 2),
            (Channel::Client, Direction::Out, 3),
        ];
        for (channel, direction, index) in pairs {
            assert_eq!(
                Metrics::bytes_index(channel, direction),
                index,
                "{channel:?}/{direction:?}"
            );
        }
    }

    /// FR-010: every label value comes from a closed enum; adding a variant breaks this match.
    #[test]
    fn every_label_value_is_rendered() {
        let metrics = Metrics::default();
        let text = metrics.render();
        for channel in [Channel::Link, Channel::Client] {
            let label = match channel {
                Channel::Link => "channel=\"link\"",
                Channel::Client => "channel=\"client\"",
            };
            assert!(text.contains(label), "{label}");
        }
        for direction in [Direction::In, Direction::Out] {
            let label = match direction {
                Direction::In => "direction=\"in\"",
                Direction::Out => "direction=\"out\"",
            };
            assert!(text.contains(label), "{label}");
        }
        for kind in [
            RefusalKind::SessionRate,
            RefusalKind::UpgradeRate,
            RefusalKind::SignInRate,
            RefusalKind::ShuttingDown,
        ] {
            let label = match kind {
                RefusalKind::SessionRate => "reason=\"session_rate\"",
                RefusalKind::UpgradeRate => "reason=\"upgrade_rate\"",
                RefusalKind::SignInRate => "reason=\"sign_in_rate\"",
                RefusalKind::ShuttingDown => "reason=\"shutting_down\"",
            };
            assert!(text.contains(label), "{label}");
        }
    }

    #[test]
    fn counted_values_are_rendered_in_their_series() {
        let metrics = Arc::new(Metrics::default());
        let _link = metrics.connected(Gauge::LinkedDaemons);
        let _a = metrics.connected(Gauge::ConnectedClients);
        let _b = metrics.connected(Gauge::ConnectedClients);
        metrics.add_bytes(Channel::Client, Direction::Out, 7);
        metrics.refused(RefusalKind::SignInRate);
        metrics.set_shutting_down();
        let text = metrics.render();
        for line in [
            "micold_orchestrator_linked_daemons 1\n",
            "micold_orchestrator_connected_clients 2\n",
            "micold_orchestrator_bytes_total{channel=\"client\",direction=\"out\"} 7\n",
            "micold_orchestrator_bytes_total{channel=\"client\",direction=\"in\"} 0\n",
            "micold_orchestrator_refusals_total{reason=\"sign_in_rate\"} 1\n",
            "micold_orchestrator_refusals_total{reason=\"session_rate\"} 0\n",
            "micold_orchestrator_shutting_down 1\n",
        ] {
            assert!(text.contains(line), "{line} in\n{text}");
        }
    }

    #[test]
    fn a_guard_counts_until_dropped_even_through_a_panic() {
        let metrics = Arc::new(Metrics::default());
        let guard = metrics.connected(Gauge::LinkedDaemons);
        assert_eq!(metrics.current(Gauge::LinkedDaemons), 1);
        drop(guard);
        assert_eq!(metrics.current(Gauge::LinkedDaemons), 0);
        let inside = Arc::clone(&metrics);
        let unwound = std::panic::catch_unwind(move || {
            let _guard = inside.connected(Gauge::ConnectedClients);
            assert_eq!(inside.current(Gauge::ConnectedClients), 1);
            panic!("the connection task panicked");
        });
        assert!(unwound.is_err());
        assert_eq!(metrics.current(Gauge::ConnectedClients), 0);
    }

    /// Scraped while connections open and close: exact totals from 8 threads, no panic.
    #[test]
    fn concurrent_counts_are_exact() {
        const THREADS: u64 = 8;
        const ROUNDS: u64 = 1000;
        let metrics = Arc::new(Metrics::default());
        std::thread::scope(|s| {
            for _ in 0..THREADS {
                let metrics = Arc::clone(&metrics);
                s.spawn(move || {
                    for _ in 0..ROUNDS {
                        let _guard = metrics.connected(Gauge::ConnectedClients);
                        metrics.add_bytes(Channel::Link, Direction::In, 3);
                        metrics.refused(RefusalKind::SessionRate);
                        let _ = metrics.render();
                    }
                });
            }
        });
        assert_eq!(
            metrics.bytes(Channel::Link, Direction::In),
            THREADS * ROUNDS * 3
        );
        assert_eq!(metrics.refusals(RefusalKind::SessionRate), THREADS * ROUNDS);
        assert_eq!(metrics.current(Gauge::ConnectedClients), 0);
    }
}
