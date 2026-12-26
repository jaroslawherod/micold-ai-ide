//! The basic image: an SSH server and the tools a session needs, and no daemon or AI CLI (feature
//! 806, FR-002).
//!
//! The client copies its own daemon build into a container started from this image over SSH and
//! installs the AI CLIs the user selected, so the image no longer has to match the app's version.
//! It is built from `packaging/basic/` and published by `.github/workflows/basic-image.yml` under
//! the content hash of that directory, independently of any release.
//!
//! [`BASIC_IMAGE_CONTENT_HASH`] is the hash of the tree the client expects; `scripts/basic-image-hash.sh
//! --check` compares it with `packaging/basic/` (`CURRENT` or `DRIFT <pinned> <tree>`). The digest
//! pin the client pulls by is [`BASIC_IMAGE`]. See `specs/806-container-daemon-ssh-provisioning/contracts/basic-image.md`.

/// Where `basic-image.yml` publishes the basic image.
pub const BASIC_IMAGE_REPOSITORY: &str = "ghcr.io/jaroslawherod/micold-basic";

/// The content hash of `packaging/basic/` this client was built against: the first 16 hex of
/// `scripts/basic-image-hash.sh`. It is also the tag the publish workflow pushes the image under.
///
/// Change it in the same commit as any file under `packaging/basic/`;
/// `scripts/tests/basic-image-hash.test.sh` fails while it disagrees with the tree.
pub const BASIC_IMAGE_CONTENT_HASH: &str = "ec755a5006aeff88";

/// The basic image the client starts a new container daemon from: the tag the publish workflow
/// pushed for [`BASIC_IMAGE_CONTENT_HASH`], pinned by the digest of its multi-architecture index
/// (the image `basic-image.yml` published for the run on `main` at `c5ad5973`). Always carries a
/// digest, so what a container runs cannot change under the tag (FR-002).
///
/// `scripts/basic-image-hash.sh --check` and CI's pin check (`docker manifest inspect` of this
/// reference) keep it honest.
pub const BASIC_IMAGE: &str = "ghcr.io/jaroslawherod/micold-basic:97e0b963519fe8d8@sha256:b2b9bebdd16ed8fac286e6f8260199985fcf9bfcc10d933cd6aabcfaad6b7756";

/// The tag a local build of `packaging/basic/` carries (`docker build -t micold-basic:dev`), and the
/// one the real-runtime suite starts from by default.
pub const DEV_BASIC_IMAGE: &str = "micold-basic:dev";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_content_hash_is_sixteen_lowercase_hex() {
        assert_eq!(
            BASIC_IMAGE_CONTENT_HASH.len(),
            16,
            "{BASIC_IMAGE_CONTENT_HASH:?}"
        );
        assert!(
            BASIC_IMAGE_CONTENT_HASH
                .chars()
                .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)),
            "{BASIC_IMAGE_CONTENT_HASH:?}"
        );
    }
}
