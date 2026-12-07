//! The orchestrator's own access token (#1733, FR-006): a compact JWS signed with EdDSA
//! (Ed25519). The header carries the key id, the claims `{iss, sub, iat, exp, jti}`; the role is
//! not in the token (FR-003: it is read at message time). A [`KeySet`] signs with its first key
//! and verifies with every key, so adding a key beside the old one keeps old tokens valid until
//! they expire. No I/O: the keys come in as bytes, the time is passed in.

use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine as _;
use ring::rand::SystemRandom;
use ring::signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// How far a clock may be off: a token is valid this long after its `exp` and from this long
/// before its `iat`.
pub const LEEWAY_SECS: u64 = 30;

/// The `iss` claim.
pub const ISSUER: &str = "micold-orchestrator";

const PEM_LABEL: &str = "PRIVATE KEY";

/// What a token states.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Claims {
    /// The issuer.
    pub iss: String,
    /// The user id.
    pub sub: String,
    /// Issued at, Unix seconds.
    pub iat: u64,
    /// Expires at, Unix seconds.
    pub exp: u64,
    /// A random id of this token.
    pub jti: String,
}

impl Claims {
    /// Claims for `user`, issued at `now`, living `ttl_secs`.
    pub fn new(user: &str, now: u64, ttl_secs: u64) -> Self {
        Self {
            iss: ISSUER.to_owned(),
            sub: user.to_owned(),
            iat: now,
            exp: now.saturating_add(ttl_secs),
            jti: uuid::Uuid::new_v4().to_string(),
        }
    }
}

/// Why a token or a key was refused. None of the texts carries token or key material.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenError {
    /// Not a three-part JWS with the expected header and claims.
    Malformed,
    /// Its `kid` names no key of the set.
    UnknownKey,
    /// The signature does not verify.
    BadSignature,
    /// Past `exp` plus the leeway.
    Expired,
    /// `iat` is later than now plus the leeway.
    NotYetValid,
}

impl std::fmt::Display for TokenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Malformed => "malformed token",
            Self::UnknownKey => "unknown key id",
            Self::BadSignature => "bad signature",
            Self::Expired => "expired token",
            Self::NotYetValid => "token issued in the future",
        })
    }
}

impl std::error::Error for TokenError {}

#[derive(Serialize, Deserialize)]
struct Header {
    alg: String,
    typ: String,
    kid: String,
}

struct Entry {
    kid: String,
    pair: Ed25519KeyPair,
}

/// Ed25519 keys: the first signs, all verify.
pub struct KeySet {
    keys: Vec<Entry>,
}

impl std::fmt::Debug for KeySet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.key_ids()).finish()
    }
}

fn key_id(public: &[u8]) -> String {
    Sha256::digest(public)
        .iter()
        .take(6)
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn encode(value: &impl Serialize) -> String {
    URL_SAFE_NO_PAD.encode(serde_json::to_vec(value).unwrap_or_default())
}

impl KeySet {
    /// A set from PKCS#8 documents, the first one signing; refused when empty or unparsable.
    pub fn from_pkcs8(documents: &[Vec<u8>]) -> Result<Self, String> {
        if documents.is_empty() {
            return Err("no signing key".to_owned());
        }
        let mut keys = Vec::new();
        for document in documents {
            let pair = Ed25519KeyPair::from_pkcs8(document)
                .map_err(|_| "a signing key is not a valid Ed25519 PKCS#8 key".to_owned())?;
            let kid = key_id(pair.public_key().as_ref());
            keys.push(Entry { kid, pair });
        }
        Ok(Self { keys })
    }

    /// A set from the PEM text of a key file: every `PRIVATE KEY` block, in order.
    pub fn from_pem(text: &str) -> Result<Self, String> {
        Self::from_pkcs8(&pem_documents(text)?)
    }

    /// A fresh key: its PEM text, and the set holding it.
    pub fn generate() -> Result<(String, Self), String> {
        let document = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new())
            .map_err(|_| "no random bytes for a signing key".to_owned())?;
        let pem = to_pem(document.as_ref());
        Ok((pem, Self::from_pkcs8(&[document.as_ref().to_vec()])?))
    }

    /// The key ids, the signing key first.
    pub fn key_ids(&self) -> Vec<&str> {
        self.keys.iter().map(|entry| entry.kid.as_str()).collect()
    }

    /// Sign `claims` with the first key.
    pub fn sign(&self, claims: &Claims) -> String {
        let signer = &self.keys[0];
        let header = Header {
            alg: "EdDSA".to_owned(),
            typ: "JWT".to_owned(),
            kid: signer.kid.clone(),
        };
        let signing_input = format!("{}.{}", encode(&header), encode(claims));
        let signature = signer.pair.sign(signing_input.as_bytes());
        format!(
            "{signing_input}.{}",
            URL_SAFE_NO_PAD.encode(signature.as_ref())
        )
    }

    /// The claims of `token` when it is signed by a key of the set and valid at `now`.
    pub fn verify(&self, token: &str, now: u64) -> Result<Claims, TokenError> {
        let mut parts = token.split('.');
        let (Some(head), Some(body), Some(sig), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(TokenError::Malformed);
        };
        let header: Header = decode(head)?;
        if header.alg != "EdDSA" {
            return Err(TokenError::Malformed);
        }
        let entry = self
            .keys
            .iter()
            .find(|entry| entry.kid == header.kid)
            .ok_or(TokenError::UnknownKey)?;
        let signature = URL_SAFE_NO_PAD
            .decode(sig)
            .map_err(|_| TokenError::Malformed)?;
        let signed = &token[..head.len() + 1 + body.len()];
        UnparsedPublicKey::new(&ED25519, entry.pair.public_key().as_ref())
            .verify(signed.as_bytes(), &signature)
            .map_err(|_| TokenError::BadSignature)?;
        let claims: Claims = decode(body)?;
        if claims.iss != ISSUER {
            return Err(TokenError::Malformed);
        }
        if now >= claims.exp.saturating_add(LEEWAY_SECS) {
            return Err(TokenError::Expired);
        }
        if claims.iat > now.saturating_add(LEEWAY_SECS) {
            return Err(TokenError::NotYetValid);
        }
        Ok(claims)
    }
}

fn decode<T: for<'de> Deserialize<'de>>(part: &str) -> Result<T, TokenError> {
    let bytes = URL_SAFE_NO_PAD
        .decode(part)
        .map_err(|_| TokenError::Malformed)?;
    serde_json::from_slice(&bytes).map_err(|_| TokenError::Malformed)
}

/// `document` as one PEM block.
pub fn to_pem(document: &[u8]) -> String {
    let body = STANDARD.encode(document);
    let mut pem = format!("-----BEGIN {PEM_LABEL}-----\n");
    for line in body.as_bytes().chunks(64) {
        pem.push_str(&String::from_utf8_lossy(line));
        pem.push('\n');
    }
    pem.push_str(&format!("-----END {PEM_LABEL}-----\n"));
    pem
}

/// The DER of every `PRIVATE KEY` block of `text`, in order.
pub fn pem_documents(text: &str) -> Result<Vec<Vec<u8>>, String> {
    let begin = format!("-----BEGIN {PEM_LABEL}-----");
    let end = format!("-----END {PEM_LABEL}-----");
    let mut documents = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(&begin) {
        let after = &rest[start + begin.len()..];
        let stop = after
            .find(&end)
            .ok_or_else(|| "a signing key block has no END line".to_owned())?;
        let body: String = after[..stop].split_whitespace().collect();
        documents.push(
            STANDARD
                .decode(body)
                .map_err(|_| "a signing key block is not base64".to_owned())?,
        );
        rest = &after[stop + end.len()..];
    }
    if documents.is_empty() {
        return Err("no PRIVATE KEY block".to_owned());
    }
    Ok(documents)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys() -> KeySet {
        KeySet::generate().unwrap().1
    }

    #[test]
    fn a_signed_token_verifies_to_its_claims() {
        let keys = keys();
        let claims = Claims::new("u1", 1000, 900);
        let token = keys.sign(&claims);
        assert_eq!(keys.verify(&token, 1001).unwrap(), claims);
    }

    #[test]
    fn expiry_has_a_leeway_of_30_seconds() {
        let keys = keys();
        let token = keys.sign(&Claims::new("u1", 1000, 900));
        assert!(keys.verify(&token, 1900 + 29).is_ok());
        assert_eq!(keys.verify(&token, 1900 + 30), Err(TokenError::Expired));
    }

    #[test]
    fn a_token_from_the_future_is_refused_beyond_the_leeway() {
        let keys = keys();
        let token = keys.sign(&Claims::new("u1", 1000, 900));
        assert!(keys.verify(&token, 1000 - 30).is_ok());
        assert_eq!(keys.verify(&token, 1000 - 31), Err(TokenError::NotYetValid));
    }

    #[test]
    fn a_token_of_an_unknown_key_is_refused() {
        let token = keys().sign(&Claims::new("u1", 1000, 900));
        assert_eq!(keys().verify(&token, 1001), Err(TokenError::UnknownKey));
    }

    #[test]
    fn a_tampered_payload_or_signature_is_refused() {
        let keys = keys();
        let token = keys.sign(&Claims::new("u1", 1000, 900));
        let other = keys.sign(&Claims::new("u2", 1000, 900));
        let parts: Vec<_> = token.split('.').collect();
        let other_parts: Vec<_> = other.split('.').collect();
        let forged = format!("{}.{}.{}", parts[0], other_parts[1], parts[2]);
        assert_eq!(keys.verify(&forged, 1001), Err(TokenError::BadSignature));
    }

    #[test]
    fn garbage_is_malformed() {
        let keys = keys();
        for text in ["", "a", "a.b", "a.b.c.d", "!!.!!.!!", "e30.e30.e30"] {
            assert_eq!(keys.verify(text, 0), Err(TokenError::Malformed), "{text}");
        }
    }

    #[test]
    fn an_alg_none_token_is_refused() {
        let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"none","typ":"JWT","kid":"x"}"#);
        let body = encode(&Claims::new("u1", 1000, 900));
        assert_eq!(
            keys().verify(&format!("{header}.{body}."), 1001),
            Err(TokenError::Malformed)
        );
    }

    #[test]
    fn a_new_key_added_beside_the_old_keeps_old_tokens_valid() {
        let (old_pem, old) = KeySet::generate().unwrap();
        let old_token = old.sign(&Claims::new("u1", 1000, 900));
        let (new_pem, _) = KeySet::generate().unwrap();
        // The new key is first (it signs); the old one stays (it still verifies).
        let rotated = KeySet::from_pem(&format!("{new_pem}{old_pem}")).unwrap();
        assert_eq!(rotated.key_ids().len(), 2);
        assert!(rotated.verify(&old_token, 1001).is_ok());
        let fresh = rotated.sign(&Claims::new("u1", 1000, 900));
        assert!(rotated.verify(&fresh, 1001).is_ok());
        assert_eq!(old.verify(&fresh, 1001), Err(TokenError::UnknownKey));
    }

    #[test]
    fn a_pem_round_trips_and_garbage_pem_is_refused() {
        let (pem, keys) = KeySet::generate().unwrap();
        assert_eq!(KeySet::from_pem(&pem).unwrap().key_ids(), keys.key_ids());
        assert!(KeySet::from_pem("").is_err());
        assert!(
            KeySet::from_pem("-----BEGIN PRIVATE KEY-----\n!!\n-----END PRIVATE KEY-----").is_err()
        );
    }

    #[test]
    fn debug_shows_key_ids_only() {
        let text = format!("{:?}", keys());
        assert!(text.starts_with('[') && text.len() < 40);
    }
}
