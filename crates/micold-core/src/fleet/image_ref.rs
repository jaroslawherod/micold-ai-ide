//! Image references: parsing and writing (#2492: moved out of the removed `sandbox`).

/// A parsed image reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageRef {
    /// The registry host, if the reference named one.
    pub registry: Option<String>,
    /// The repository path, e.g. `jaroslawherod/micold-daemon`.
    pub repository: String,
    /// The tag, if the reference is tagged rather than digest-pinned.
    pub tag: Option<String>,
    /// The digest, if the reference is pinned. A pinned reference cannot move.
    pub digest: Option<String>,
}

/// Why a reference could not be parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageRefError {
    /// Nothing but whitespace.
    Empty,
    /// A tag or digest with no name in front of it.
    MissingRepository,
    /// A component the runtimes will not accept.
    InvalidCharacter(char),
}

impl ImageRefError {
    /// The message the view shows.
    pub fn message(&self) -> String {
        match self {
            ImageRefError::Empty => "An image reference is required.".to_string(),
            ImageRefError::MissingRepository => {
                "This reference has a tag but no image name.".to_string()
            }
            ImageRefError::InvalidCharacter(c) => {
                format!("`{c}` is not valid in an image reference.")
            }
        }
    }
}

impl ImageRef {
    /// Parse a reference of the form `[registry/]repository[:tag|@digest]`.
    ///
    /// Hand-written rather than pulled in as a dependency: the grammar is small, and this is the
    /// same trade the constitution's dependency constraint asks for elsewhere in the crate.
    pub fn parse(input: &str) -> Result<Self, ImageRefError> {
        let s = input.trim();
        if s.is_empty() {
            return Err(ImageRefError::Empty);
        }
        if let Some(c) = s
            .chars()
            .find(|c| c.is_whitespace() || matches!(c, '\\' | '"' | '\'' | ' '))
        {
            return Err(ImageRefError::InvalidCharacter(c));
        }

        // A digest binds tighter than a tag, and `@` cannot appear in either.
        let (name, digest) = match s.split_once('@') {
            Some((n, d)) => (n, Some(d.to_string())),
            None => (s, None),
        };

        // The colon that introduces a tag is the last one *after* the final slash — a registry may
        // carry a port (`localhost:5000/img`), and that colon is not a tag separator.
        let last_slash = name.rfind('/');
        let tag_sep = name.rfind(':').filter(|i| match last_slash {
            Some(sl) => *i > sl,
            None => true,
        });
        let (name, tag) = match tag_sep {
            Some(i) => (&name[..i], Some(name[i + 1..].to_string())),
            None => (name, None),
        };
        if name.is_empty() {
            return Err(ImageRefError::MissingRepository);
        }

        // A first component is a registry only if it looks like a host: it carries a dot, a colon,
        // or is exactly `localhost`. Otherwise it is the first path segment of the repository.
        let (registry, repository) = match name.split_once('/') {
            Some((head, rest))
                if head.contains('.') || head.contains(':') || head == "localhost" =>
            {
                (Some(head.to_string()), rest.to_string())
            }
            _ => (None, name.to_string()),
        };
        if repository.is_empty() {
            return Err(ImageRefError::MissingRepository);
        }

        Ok(ImageRef {
            registry,
            repository,
            tag,
            digest,
        })
    }

    /// The reference as the runtime spells it.
    pub fn to_reference(&self) -> String {
        let mut out = String::new();
        if let Some(r) = &self.registry {
            out.push_str(r);
            out.push('/');
        }
        out.push_str(&self.repository);
        if let Some(d) = &self.digest {
            out.push('@');
            out.push_str(d);
        } else if let Some(t) = &self.tag {
            out.push(':');
            out.push_str(t);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_registry_reference_round_trips() {
        let r = ImageRef::parse("ghcr.io/jaroslawherod/micold-daemon:0.11.0").unwrap();
        assert_eq!(r.registry.as_deref(), Some("ghcr.io"));
        assert_eq!(r.repository, "jaroslawherod/micold-daemon");
        assert_eq!(r.tag.as_deref(), Some("0.11.0"));
        assert_eq!(
            r.to_reference(),
            "ghcr.io/jaroslawherod/micold-daemon:0.11.0"
        );
    }

    #[test]
    fn a_registry_port_is_not_mistaken_for_a_tag() {
        // The colon in `localhost:5000` introduces a port, not a tag. Getting this wrong would
        // silently pull `localhost` at tag `5000/img`.
        let r = ImageRef::parse("localhost:5000/micold-daemon:dev").unwrap();
        assert_eq!(r.registry.as_deref(), Some("localhost:5000"));
        assert_eq!(r.repository, "micold-daemon");
        assert_eq!(r.tag.as_deref(), Some("dev"));
    }

    #[test]
    fn a_bare_name_has_no_registry() {
        let r = ImageRef::parse("micold-daemon:dev").unwrap();
        assert_eq!(r.registry, None);
        assert_eq!(r.repository, "micold-daemon");
    }

    #[test]
    fn a_first_segment_without_a_dot_is_part_of_the_repository() {
        let r = ImageRef::parse("jaroslawherod/micold-daemon:0.1.0").unwrap();
        assert_eq!(r.registry, None);
        assert_eq!(r.repository, "jaroslawherod/micold-daemon");
    }

    #[test]
    fn a_digest_pins_the_reference() {
        let r = ImageRef::parse("micold-daemon@sha256:abc123").unwrap();
        assert_eq!(r.digest.as_deref(), Some("sha256:abc123"));
        assert_eq!(r.tag, None);
    }

    #[test]
    fn unparseable_references_are_classified_not_panicked() {
        assert_eq!(ImageRef::parse("   "), Err(ImageRefError::Empty));
        assert_eq!(
            ImageRef::parse(":dev"),
            Err(ImageRefError::MissingRepository)
        );
        assert!(matches!(
            ImageRef::parse("micold daemon:dev"),
            Err(ImageRefError::InvalidCharacter(_))
        ));
    }
}
