//! Whether the cluster has room for a larger size now (#3079, research R5), from what the
//! instances' status says alone. Pure.

use crate::fleet::daemon_instance::room::{lacked_everywhere, Lacked};
use crate::fleet::daemon_instance::spec::{DaemonInstanceStatus, Reason};
use crate::platform::client_api::messages::RoomAnswer;

use super::worker_resize::{Counted, Size};

/// A pod that no node takes, and a resource that each open node lacks for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lack {
    /// What is lacked.
    pub resource: Lacked,
    /// What the pod asks of it: MiB, or thousandths of a core.
    pub request: u64,
}

/// What the pod of an instance with `status` shows to be lacked, while it waits for a node.
#[must_use]
pub fn lacks(status: &DaemonInstanceStatus) -> Vec<Lack> {
    // A quota's refusal can be older than the answer may be (research R5), and a pod that has a
    // node has nothing that the next one waits for.
    if status.reason != Some(Reason::Unschedulable) {
        return Vec::new();
    }
    let Some(wanted) = status.wanted.as_ref().and_then(Size::of) else {
        return Vec::new();
    };
    let message = status.message.as_deref().unwrap_or_default();
    lacked_everywhere(message)
        .into_iter()
        .map(|resource| Lack {
            resource,
            request: request_of(wanted, resource),
        })
        .collect()
}

fn request_of(size: Size, resource: Lacked) -> u64 {
    match resource {
        Lacked::Memory => size.request_mib,
        Lacked::Cpu => size.cpu_request_milli,
    }
}

/// Whether pods of the size `next` ask for more than those of `now`, in any of the four sizes.
#[must_use]
pub fn is_larger(now: Size, next: Size) -> bool {
    let all = Counted {
        memory: true,
        cpu: true,
    };
    next.asks_more_than(now, all)
}

/// Whether there is room for pods of the size `next` instead of `now`. `given_back` has the old
/// size of each worker that would start again, `None` for one that is not known; empty, the answer
/// is about one more worker. `None`: `next` is not larger than `now` in any size.
///
/// `room` is never answered: the free size of the nodes and the quotas cannot be read (FR-021).
#[must_use]
pub fn answer(
    now: Size,
    next: Size,
    given_back: &[Option<Size>],
    lacks: &[Lack],
) -> Option<RoomAnswer> {
    if !is_larger(now, next) {
        return None;
    }
    let old: Option<Vec<Size>> = given_back.iter().copied().collect();
    let Some(old) = old else {
        return Some(RoomAnswer::Unknown);
    };
    // Each open node has less than `r` free and gets back at most `b` for each old pod on it, so
    // not all of the new pods fit once each asks at least `r + b` (research R5).
    let no_room = lacks.iter().any(|lack| {
        let back = old.iter().map(|&size| request_of(size, lack.resource));
        let back = back.max().unwrap_or_default();
        request_of(next, lack.resource) >= lack.request.saturating_add(back)
    });
    Some(if no_room {
        RoomAnswer::NoRoom
    } else {
        RoomAnswer::Unknown
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::daemon_instance::spec::{AppliedSettings, Phase};

    const fn size(memory_mib: u64, cpu_milli: u64) -> Size {
        Size {
            memory_mib,
            request_mib: memory_mib,
            cpu_milli,
            cpu_request_milli: cpu_milli,
        }
    }

    const NOW: Size = size(4096, 1000);
    const NEXT: Size = size(8192, 1000);

    fn lack(resource: Lacked, request: u64) -> Lack {
        Lack { resource, request }
    }

    fn pending(reason: Reason, message: &str) -> DaemonInstanceStatus {
        let wanted = AppliedSettings {
            settings_hash: "h".into(),
            memory: "8Gi".into(),
            memory_request: Some("6Gi".into()),
            cpu: "2".into(),
            cpu_request: Some("500m".into()),
        };
        let phase = serde_json::json!({ "phase": Phase::Pending });
        let mut status: DaemonInstanceStatus = serde_json::from_value(phase).unwrap();
        status.reason = Some(reason);
        status.message = Some(message.to_owned());
        status.wanted = Some(wanted);
        status
    }

    #[test]
    fn a_waiting_pod_lacks_what_it_asks_for() {
        let status = pending(
            Reason::Unschedulable,
            "0/1 nodes are available: 1 Insufficient cpu, 1 Insufficient memory.",
        );
        assert_eq!(
            lacks(&status),
            [lack(Lacked::Memory, 6144), lack(Lacked::Cpu, 500)]
        );
    }

    #[test]
    fn a_quota_a_placed_pod_and_an_unknown_request_show_nothing() {
        let quota = pending(
            Reason::QuotaExceeded,
            "exceeded quota: 1 Insufficient memory.",
        );
        let mut placed = pending(
            Reason::Unschedulable,
            "0/1 nodes are available: 1 Insufficient memory.",
        );
        placed.wanted = None;
        for status in [quota, placed] {
            assert_eq!(lacks(&status), [], "{status:?}");
        }
    }

    #[test]
    fn no_room_is_said_only_when_the_new_size_cannot_fit() {
        use Lacked::{Cpu, Memory};
        let no_room = Some(RoomAnswer::NoRoom);
        let unknown = Some(RoomAnswer::Unknown);
        let old = Some(NOW);
        for (next, given_back, lacks, want) in [
            // One more worker: a pod of 6Gi found no node, so none of 8Gi does.
            (NEXT, &[][..], &[lack(Memory, 6144)][..], no_room),
            (NEXT, &[], &[lack(Memory, 8192)], no_room),
            (NEXT, &[], &[lack(Memory, 8193)], unknown),
            // No pod waits.
            (NEXT, &[], &[], unknown),
            // What the old pods give back counts as free, the largest of them.
            (NEXT, &[old], &[lack(Memory, 4096)], no_room),
            (NEXT, &[old], &[lack(Memory, 4097)], unknown),
            (
                NEXT,
                &[old, Some(size(6144, 1000))],
                &[lack(Memory, 4096)],
                unknown,
            ),
            // A worker whose old size is not known.
            (NEXT, &[old, None], &[lack(Memory, 1)], unknown),
            // Any resource that is lacked settles it, also one that is not raised.
            (NEXT, &[], &[lack(Memory, 9000), lack(Cpu, 1000)], no_room),
            (size(4096, 2000), &[old], &[lack(Cpu, 1000)], no_room),
        ] {
            let got = answer(NOW, next, given_back, lacks);
            assert_eq!(got, want, "{next:?} {given_back:?} {lacks:?}");
        }
    }

    #[test]
    fn only_a_larger_size_has_an_answer() {
        let lacks = [lack(Lacked::Memory, 1)];
        for same_or_less in [NOW, size(2048, 1000), size(4096, 500)] {
            assert_eq!(
                answer(NOW, same_or_less, &[], &lacks),
                None,
                "{same_or_less:?}"
            );
        }
        for larger in [
            Size {
                memory_mib: 4097,
                ..NOW
            },
            Size {
                request_mib: 4097,
                ..NOW
            },
            Size {
                cpu_milli: 1001,
                ..NOW
            },
            Size {
                cpu_request_milli: 1001,
                ..NOW
            },
        ] {
            assert!(answer(NOW, larger, &[], &[]).is_some(), "{larger:?}");
        }
    }
}
