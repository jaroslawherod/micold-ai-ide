//! Pictures sent with a prompt over `/api/ws` (#2061 M3d): decoded and checked against the daemon's
//! limits (`structured::attachment`) before the prompt leaves the orchestrator.

use base64::engine::general_purpose::STANDARD;
use base64::Engine;

use super::messages::PromptImage;
use crate::sessions::structured::attachment::{admit, ImageAttachment, MAX_IMAGE_BYTES};

/// `image` as a client takes it back into its prompt (#3001).
pub fn prompt_image(image: &ImageAttachment) -> PromptImage {
    PromptImage {
        name: image.name.clone(),
        data: STANDARD.encode(&image.bytes),
    }
}

/// The pictures of `images`, in order, or the sentence saying why the first that fails was not
/// attached: base64 that does not decode, a file that is not a picture, or a limit passed.
pub fn prompt_images(images: &[PromptImage]) -> Result<Vec<ImageAttachment>, String> {
    let mut out = Vec::with_capacity(images.len());
    for image in images {
        // Base64 is 4 bytes per 3 (plus padding): refuse before decoding what could not fit.
        if image.data.len() > MAX_IMAGE_BYTES * 4 / 3 + 4 {
            return Err(format!(
                "{} was not attached: a picture is at most {MAX_IMAGE_BYTES} bytes",
                image.name
            ));
        }
        let bytes = STANDARD
            .decode(&image.data)
            .map_err(|_| format!("{} was not attached: its data is not base64", image.name))?;
        out.push(admit(&out, &image.name, bytes).map_err(|refusal| refusal.to_string())?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sessions::structured::attachment::{ImageMedia, MAX_IMAGES_PER_MESSAGE};

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n0000";

    fn image(name: &str, bytes: &[u8]) -> PromptImage {
        PromptImage {
            name: name.into(),
            data: STANDARD.encode(bytes),
        }
    }

    #[test]
    fn pictures_decode_in_order_with_their_sniffed_format() {
        let got = prompt_images(&[image("a.png", PNG), image("b.jpg", b"\xFF\xD8\xFF00")]).unwrap();
        let got: Vec<_> = got
            .iter()
            .map(|i| (i.name().to_owned(), i.media()))
            .collect();
        assert_eq!(
            got,
            [
                ("a.png".to_owned(), ImageMedia::Png),
                ("b.jpg".to_owned(), ImageMedia::Jpeg)
            ]
        );
    }

    #[test]
    fn a_file_that_is_not_a_picture_is_refused_by_name() {
        let err = prompt_images(&[image("notes.txt", b"hello")]).unwrap_err();
        assert!(err.starts_with("notes.txt was not attached"), "{err}");
    }

    #[test]
    fn undecodable_data_is_refused_by_name() {
        let bad = PromptImage {
            name: "x.png".into(),
            data: "%%%".into(),
        };
        assert!(prompt_images(&[bad]).unwrap_err().starts_with("x.png"));
    }

    #[test]
    fn more_pictures_than_a_message_carries_are_refused() {
        let many: Vec<_> = (0..=MAX_IMAGES_PER_MESSAGE)
            .map(|i| image(&format!("{i}.png"), PNG))
            .collect();
        let err = prompt_images(&many).unwrap_err();
        assert!(err.contains("at most"), "{err}");
    }

    #[test]
    fn oversized_data_is_refused_before_decoding() {
        let huge = PromptImage {
            name: "big.png".into(),
            data: "%".repeat(MAX_IMAGE_BYTES * 4 / 3 + 5),
        };
        let err = prompt_images(&[huge]).unwrap_err();
        assert!(err.starts_with("big.png was not attached"), "{err}");
        assert!(err.contains("at most"), "{err}");
    }
}
