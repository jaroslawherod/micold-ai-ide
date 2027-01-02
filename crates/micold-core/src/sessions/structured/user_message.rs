//! A user message to a structured session (research R7, FR-008): why one is refused, and the
//! stream-json line that carries it to the CLI.

use std::fmt;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde::Serialize;
use uuid::Uuid;

use super::attachment::ImageAttachment;

/// Why a user message was not delivered (data-model *UserMessageRefusal*).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UserMessageRefusal {
    /// The text is empty or only whitespace.
    Blank,
    /// The session's CLI is not running.
    NotRunning,
    /// The CLI has not finished answering the previous message.
    TurnInProgress,
    /// The session is a terminal session: type into its terminal instead.
    NotStructured,
    /// The message carries pictures and the session's CLI takes text only (#3520): sending it would
    /// drop them without a word.
    NoPictures,
    /// `/model`, with or without a name: the app's model picker handles it, never the CLI
    /// (#943 FR-018).
    ModelIsTheApps,
    /// `/effort`, with or without an argument: the app's effort picker and `/effort` handling
    /// act on it, never the CLI (#1554 FR-007, FR-008).
    EffortIsTheApps,
    /// `/shortcuts`: the app's shortcut sheet shows it, never the CLI (#1464 FR-010).
    ShortcutsIsTheApps,
    /// A terminal-only command, by the name sent (`settings`, `mcp`, …): it runs only in the
    /// terminal (#943 FR-010).
    NeedsTerminal(String),
}

impl UserMessageRefusal {
    /// The refusal's name on the wire (`OperationError.detail`, BUG-2216): a client words it
    /// itself rather than show the daemon's sentence.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Blank => "blank",
            Self::NotRunning => "not_running",
            Self::TurnInProgress => "turn_in_progress",
            Self::NotStructured => "not_structured",
            Self::NoPictures => "no_pictures",
            Self::ModelIsTheApps | Self::EffortIsTheApps | Self::ShortcutsIsTheApps => {
                "app_handled"
            }
            Self::NeedsTerminal(_) => "needs_terminal",
        }
    }
}

impl fmt::Display for UserMessageRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Blank => "The message is empty: write something to send",
            Self::NotRunning => "The session is not running: start it to send a message",
            Self::TurnInProgress => {
                "Claude Code is still answering the previous message: send this one when it is done"
            }
            Self::NotStructured => {
                "This is a terminal session: type into its terminal to send it a message"
            }
            Self::NoPictures => {
                "This agent takes no pictures: remove them to send the message"
            }
            Self::ModelIsTheApps => {
                "/model is handled by the app, not sent to Claude Code: choose the model in the session's view"
            }
            Self::EffortIsTheApps => {
                "/effort is handled by the app, not sent to Claude Code: choose the effort in the session's view"
            }
            Self::ShortcutsIsTheApps => {
                "/shortcuts is handled by the app, not sent to Claude Code: it opens the shortcut sheet in the session's view"
            }
            Self::NeedsTerminal(name) => {
                return write!(
                    f,
                    "/{name} needs the terminal: open the session in the terminal to run it"
                )
            }
        })
    }
}

/// Whether the agent takes `text` only between turns (#3218 FR-008, research R6): its first character
/// after white space is `/`, with pictures or not. The CLI holds such a message back until the turn
/// ends, or, with a picture, takes it as plain text.
pub fn is_slash_command(text: &str) -> bool {
    text.trim_start().starts_with('/')
}

/// The stream-json line that delivers `text` and `images` as one user message, newline included
/// (contracts/claude-input.md): a text block when the text is not blank, then each picture as a
/// base64 image block, in order. `uuid` names the message in the CLI's receipts, and the CLI drops a
/// line whose `uuid` it has seen, so every write needs a new one (#3218, S-1, S-13). The text goes through `serde_json` escaping, so lines, quotes and non-ASCII text arrive unchanged.
pub fn encode_user_message(text: &str, images: &[ImageAttachment], uuid: Uuid) -> String {
    // Typed rather than `json!`, so the keys keep the contract's order (a `serde_json::Map` sorts).
    #[derive(Serialize)]
    struct Line<'a> {
        r#type: &'static str,
        message: Message<'a>,
        uuid: Uuid,
    }
    #[derive(Serialize)]
    struct Message<'a> {
        role: &'static str,
        content: Vec<Block<'a>>,
    }
    #[derive(Serialize)]
    #[serde(tag = "type", rename_all = "lowercase")]
    enum Block<'a> {
        Text { text: &'a str },
        Image { source: Source },
    }
    #[derive(Serialize)]
    struct Source {
        r#type: &'static str,
        media_type: &'static str,
        data: String,
    }
    let mut content = Vec::with_capacity(images.len() + 1);
    if images.is_empty() || !text.trim().is_empty() {
        content.push(Block::Text { text });
    }
    content.extend(images.iter().map(|image| Block::Image {
        source: Source {
            r#type: "base64",
            media_type: image.media().mime(),
            data: STANDARD.encode(image.bytes()),
        },
    }));
    let line = Line {
        r#type: "user",
        message: Message {
            role: "user",
            content,
        },
        uuid,
    };
    // Serializing plain strings into JSON cannot fail.
    let mut line = serde_json::to_string(&line).unwrap_or_default();
    line.push('\n');
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sessions::structured::attachment::admit;

    const ID: Uuid = Uuid::from_u128(0x4000_8000_0000_0000_0001);

    #[test]
    fn every_refusal_has_a_user_sentence() {
        for refusal in [
            UserMessageRefusal::Blank,
            UserMessageRefusal::NotRunning,
            UserMessageRefusal::TurnInProgress,
            UserMessageRefusal::NotStructured,
        ] {
            let sentence = refusal.to_string();
            assert!(
                sentence.len() > 10 && sentence.chars().next().is_some_and(char::is_uppercase),
                "{refusal:?} has no sentence: {sentence:?}"
            );
        }
    }

    #[test]
    fn a_message_is_exactly_one_stream_json_user_line() {
        assert_eq!(
            encode_user_message("hi", &[], ID),
            "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":[{\"type\":\"text\",\"text\":\"hi\"}]},\"uuid\":\"00000000-0000-4000-8000-000000000001\"}\n"
        );
    }

    #[test]
    fn multi_line_quoted_and_non_ascii_text_decodes_back_unchanged() {
        for text in [
            "two\nlines\r\nand a tab\t",
            "say \"hi\" \\ back",
            "zażółć 🦀 日本",
        ] {
            let line = encode_user_message(text, &[], ID);
            assert!(line.ends_with('\n'));
            assert_eq!(line.matches('\n').count(), 1, "one line: {line:?}");
            let value: serde_json::Value = serde_json::from_str(&line).expect("json");
            assert_eq!(value["message"]["content"][0]["text"], text);
        }
    }

    fn picture(name: &str, bytes: &[u8]) -> ImageAttachment {
        admit(&[], name, bytes.to_vec()).expect("a picture")
    }

    #[test]
    fn pictures_follow_the_text_in_attach_order_as_base64_image_blocks() {
        let png = picture("a.png", b"\x89PNG\r\n\x1a\nIHDR");
        let gif = picture("b.gif", b"GIF89a!");
        let line = encode_user_message("look", &[png, gif], ID);
        assert_eq!(
            line,
            "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":[\
             {\"type\":\"text\",\"text\":\"look\"},\
             {\"type\":\"image\",\"source\":{\"type\":\"base64\",\"media_type\":\"image/png\",\"data\":\"iVBORw0KGgpJSERS\"}},\
             {\"type\":\"image\",\"source\":{\"type\":\"base64\",\"media_type\":\"image/gif\",\"data\":\"R0lGODlhIQ==\"}}]},\"uuid\":\"00000000-0000-4000-8000-000000000001\"}\n"
        );
    }

    #[test]
    fn blank_text_with_pictures_has_no_text_block() {
        let png = picture("a.png", b"\x89PNG\r\n\x1a\n");
        for text in ["", " \n\t"] {
            let line = encode_user_message(text, std::slice::from_ref(&png), ID);
            let value: serde_json::Value = serde_json::from_str(&line).expect("json");
            let content = value["message"]["content"].as_array().expect("content");
            assert_eq!(content.len(), 1, "{line}");
            assert_eq!(content[0]["type"], "image");
            assert!(
                line.ends_with("}]},\"uuid\":\"00000000-0000-4000-8000-000000000001\"}\n")
                    && line.matches('\n').count() == 1
            );
        }
    }
}
