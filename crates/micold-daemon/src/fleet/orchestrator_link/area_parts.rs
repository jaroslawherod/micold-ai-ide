//! Joining the parts of a coordinator's state-area bundle, as they come off a link (#2460 M4): the
//! orchestrator joins a daemon's backups, and a daemon joins the bundle it is given to restore.

use crate::coordination::state_area::BUNDLE_CAP;

/// One `CoordinatorAreaBundle` frame as it came off a link: a part of a bundle, or the over-cap
/// notice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    /// The coordinator whose area it is.
    pub coordinator: String,
    /// The `state` commit.
    pub head: String,
    /// The whole bundle's size in bytes, as the daemon says.
    pub size: u64,
    /// Where this part starts in the bundle.
    pub offset: u64,
    /// The part's bytes; `None` for an over-cap notice.
    pub bundle: Option<Vec<u8>>,
}

/// One link's bundle being joined from its parts. A daemon sends one area's parts back to back,
/// so a link joins one bundle at a time: a first part (offset 0) starts a new one and drops any
/// unfinished, and memory holds at most `cap` bytes per link.
#[derive(Debug)]
pub struct Joining {
    cap: u64,
    current: Option<Part>,
}

impl Default for Joining {
    fn default() -> Self {
        Self::new(BUNDLE_CAP)
    }
}

impl Joining {
    /// A link's joining, for bundles of at most `cap` bytes.
    #[must_use]
    pub fn new(cap: u64) -> Self {
        Self { cap, current: None }
    }

    /// `part` from `daemon`, arrived at `received_at`: the frame to store when it ends a bundle or
    /// is an over-cap notice (a bundle's `size` is then the length of its bytes). `None` while
    /// parts are missing, and for a part that does not fit: a size over the cap, an offset other
    /// than the bytes joined so far, a head or size not the bundle's, bytes past the size, or a
    /// notice of a size within the cap. A part that does not fit drops the bundle joined so far.
    pub fn part(&mut self, daemon: &str, part: Part, received_at: i64) -> Option<Received> {
        let received = |whole: Part| Received {
            daemon: daemon.to_owned(),
            coordinator: whole.coordinator,
            head: whole.head,
            size: whole.bundle.as_ref().map_or(whole.size, |b| b.len() as u64),
            bundle: whole.bundle,
            received_at,
        };
        let Some(bytes) = &part.bundle else {
            return (part.offset == 0 && part.size > self.cap).then(|| received(part));
        };
        let fits = part.size <= self.cap
            && if part.offset == 0 {
                true
            } else {
                self.current.as_ref().is_some_and(|joined| {
                    (
                        &joined.coordinator,
                        &joined.head,
                        joined.size,
                        joined.joined(),
                    ) == (&part.coordinator, &part.head, part.size, part.offset)
                })
            };
        if !fits {
            self.current = None;
            return None;
        }
        let joined = match self.current.take() {
            Some(mut joined) if part.offset != 0 => {
                joined
                    .bundle
                    .get_or_insert_with(Vec::new)
                    .extend_from_slice(bytes);
                joined
            }
            _ => part,
        };
        match joined.joined().cmp(&joined.size) {
            std::cmp::Ordering::Less => {
                self.current = Some(joined);
                None
            }
            std::cmp::Ordering::Equal => Some(received(joined)),
            std::cmp::Ordering::Greater => None,
        }
    }

    /// Whether a bundle is part way joined: after a [`Self::part`] that gave `None`, the part
    /// was taken and more are awaited; else it did not fit and was dropped (#2460 M5).
    #[must_use]
    pub fn is_joining(&self) -> bool {
        self.current.is_some()
    }
}

impl Part {
    /// The bytes held: of a bundle being joined, how many are in.
    fn joined(&self) -> u64 {
        self.bundle.as_ref().map_or(0, |b| b.len() as u64)
    }
}

/// One frame as the link received it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Received {
    /// The sender's daemon id.
    pub daemon: String,
    /// The coordinator whose area it is.
    pub coordinator: String,
    /// The `state` commit.
    pub head: String,
    /// The bundle's size in bytes.
    pub size: u64,
    /// The bundle; `None` for an over-cap notice.
    pub bundle: Option<Vec<u8>>,
    /// When it arrived, unix seconds.
    pub received_at: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(head: &str, size: u64, offset: u64, bytes: Option<&[u8]>) -> Part {
        Part {
            coordinator: "c1".into(),
            head: head.into(),
            size,
            offset,
            bundle: bytes.map(<[u8]>::to_vec),
        }
    }

    /// Review A M4 F1: the parts of a bundle, in order, are stored as the one bundle.
    #[test]
    fn a_bundles_parts_are_joined_into_one_frame() {
        let mut joining = Joining::new(8);
        assert_eq!(joining.part("d1", part("h", 5, 0, Some(&[1, 2])), 7), None);
        assert_eq!(joining.part("d1", part("h", 5, 2, Some(&[3, 4])), 7), None);
        let whole = joining.part("d1", part("h", 5, 4, Some(&[5])), 9).unwrap();
        assert_eq!(
            whole,
            Received {
                daemon: "d1".into(),
                coordinator: "c1".into(),
                head: "h".into(),
                size: 5,
                bundle: Some(vec![1, 2, 3, 4, 5]),
                received_at: 9,
            }
        );
    }

    /// Review A M4 F3: a size over the cap is never stored, nor held while its parts come.
    #[test]
    fn a_bundle_over_the_cap_is_dropped() {
        let mut joining = Joining::new(4);
        assert_eq!(
            joining.part("d1", part("h", 5, 0, Some(&[1, 2, 3, 4, 5])), 1),
            None
        );
        assert_eq!(joining.part("d1", part("h", 5, 0, Some(&[1])), 1), None);
        assert_eq!(
            joining.part("d1", part("h", 5, 1, Some(&[2, 3, 4, 5])), 1),
            None
        );
    }

    /// Review A M4 F3: the stored size is the length of the bytes, never only what the daemon
    /// claims: bytes past the claimed size, or a part out of place, drop the bundle.
    #[test]
    fn a_part_that_does_not_fit_drops_the_bundle() {
        let mut joining = Joining::new(8);
        assert_eq!(
            joining.part("d1", part("h", 2, 0, Some(&[1, 2, 3])), 1),
            None,
            "past its size"
        );
        assert_eq!(joining.part("d1", part("h", 4, 0, Some(&[1, 2])), 1), None);
        assert_eq!(
            joining.part("d1", part("h", 4, 3, Some(&[4])), 1),
            None,
            "a gap"
        );
        assert_eq!(
            joining.part("d1", part("h", 4, 2, Some(&[3, 4])), 1),
            None,
            "dropped"
        );
        assert_eq!(joining.part("d1", part("h", 4, 0, Some(&[1, 2])), 1), None);
        assert_eq!(
            joining.part("d1", part("other", 4, 2, Some(&[3, 4])), 1),
            None,
            "another head"
        );
    }

    /// Review A M4 F3: an over-cap notice is stored only for a size over the cap.
    #[test]
    fn a_notice_is_kept_only_for_a_size_over_the_cap() {
        let mut joining = Joining::new(4);
        assert!(matches!(
            joining.part("d1", part("h", 5, 0, None), 1),
            Some(Received {
                size: 5,
                bundle: None,
                ..
            })
        ));
        assert_eq!(joining.part("d1", part("h", 3, 0, None), 1), None);
    }
}
