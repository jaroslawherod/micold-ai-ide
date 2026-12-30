//! The `.queue` file payload (feature 941, research R9, data-model *SavedQueue*): a structured
//! session's queued messages, pictures included, saved under **Save terminal history** so they
//! survive a daemon restart. Framed as a saved terminal history is, with its own magic and version.

use serde::{Deserialize, Serialize};

use super::attachment::{check_images, ImageAttachment};
use super::input::Message;
use crate::sessions::terminal_history::format::{frame, unframe};
use crate::sessions::terminal_history::DamageReason;

/// The version of a `.queue` file with no message that may have been received: what a daemon from
/// before #3218 reads too.
pub const QUEUE_FORMAT_VERSION: u32 = 1;

/// The version that marks those messages (#3218 R7). A file of any other version is damaged.
pub const QUEUE_FORMAT_VERSION_UNSURE: u32 = 2;

/// The largest `.queue` file a read accepts, checked from the file's length before it is read.
pub const MAX_QUEUE_FILE_BYTES: u64 = 1024 * 1024 * 1024;

const MAGIC: [u8; 8] = *b"MICOLDSQ";

/// A message as it is saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedMessage {
    pub message: Message,
    /// It was sent now and the agent may have received it (#3218 FR-017).
    pub unsure: bool,
}

impl From<Message> for SavedMessage {
    fn from(message: Message) -> Self {
        Self {
            message,
            unsure: false,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct SavedQueue {
    entries: Vec<(String, Vec<ImageAttachment>)>,
}

#[derive(Serialize, Deserialize)]
struct SavedQueueUnsure {
    entries: Vec<(String, Vec<ImageAttachment>, bool)>,
}

/// The `.queue` file bytes for `entries`, in delivery order.
pub fn encode_queue(entries: &[SavedMessage]) -> Vec<u8> {
    let parts = |m: &SavedMessage| (m.message.text.clone(), m.message.images.clone());
    // Writing strings and bytes into a `Vec` has no failure of its own.
    let (version, payload) = if entries.iter().any(|m| m.unsure) {
        let marked = entries.iter().map(|m| {
            let (text, images) = parts(m);
            (text, images, m.unsure)
        });
        let saved = SavedQueueUnsure {
            entries: marked.collect(),
        };
        (QUEUE_FORMAT_VERSION_UNSURE, postcard::to_allocvec(&saved))
    } else {
        let saved = SavedQueue {
            entries: entries.iter().map(parts).collect(),
        };
        (QUEUE_FORMAT_VERSION, postcard::to_allocvec(&saved))
    };
    let payload = payload.expect("a saved queue serialises into memory");
    frame(&MAGIC, version, &payload)
}

/// The queued messages `bytes` hold, or why they are not restored. A picture over the limits or
/// not of the format it names makes the file damaged, as a file edited by hand would be.
pub fn decode_queue(bytes: &[u8]) -> Result<Vec<SavedMessage>, DamageReason> {
    let read = |version| unframe(bytes, &MAGIC, version, MAX_QUEUE_FILE_BYTES);
    let entries = match read(QUEUE_FORMAT_VERSION) {
        Err(DamageReason::OtherVersion(QUEUE_FORMAT_VERSION_UNSURE)) => {
            whole::<SavedQueueUnsure>(read(QUEUE_FORMAT_VERSION_UNSURE)?)?.entries
        }
        first => whole::<SavedQueue>(first?)?
            .entries
            .into_iter()
            .map(|(text, images)| (text, images, false))
            .collect(),
    };
    entries
        .into_iter()
        .map(|(text, images, unsure)| {
            check_images(&images).map_err(|_| DamageReason::Malformed)?;
            Ok(SavedMessage {
                message: Message { text, images },
                unsure,
            })
        })
        .collect()
}

/// `payload` as one `T` and nothing after it.
fn whole<T: serde::de::DeserializeOwned>(payload: &[u8]) -> Result<T, DamageReason> {
    match postcard::take_from_bytes::<T>(payload) {
        Ok((saved, [])) => Ok(saved),
        _ => Err(DamageReason::Malformed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(text: &str, unsure: bool) -> SavedMessage {
        SavedMessage {
            message: Message {
                text: text.to_owned(),
                images: Vec::new(),
            },
            unsure,
        }
    }

    fn version(bytes: &[u8]) -> u32 {
        match unframe(bytes, &MAGIC, u32::MAX, MAX_QUEUE_FILE_BYTES) {
            Err(DamageReason::OtherVersion(version)) => version,
            other => panic!("no version: {other:?}"),
        }
    }

    /// #3218 R7: version 2 only when a message is marked, so an older daemon reads the rest.
    #[test]
    fn a_marked_message_makes_the_file_version_two_and_both_are_read() {
        for (entries, expected) in [
            (vec![saved("a", false), saved("b", false)], 1),
            (vec![saved("a", true), saved("b", false)], 2),
        ] {
            let bytes = encode_queue(&entries);
            assert_eq!(version(&bytes), expected);
            assert_eq!(decode_queue(&bytes), Ok(entries));
        }
    }

    #[test]
    fn a_later_version_is_damaged() {
        let bytes = frame(&MAGIC, 3, b"");
        assert_eq!(decode_queue(&bytes), Err(DamageReason::OtherVersion(3)));
    }
}
