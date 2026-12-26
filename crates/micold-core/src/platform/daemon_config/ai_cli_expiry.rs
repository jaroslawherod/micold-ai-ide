//! When an AI CLI's delivered sign-in runs out (FR-040), read from the sign-in file.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;

use super::CliId;

/// When a delivered sign-in's access token runs out, in unix seconds, read from the sign-in
/// file's `text` (FR-040): Claude's `claudeAiOauth.expiresAt` (milliseconds) and the `exp` claim of
/// Codex's `tokens.access_token`, decoded for its hint only and never verified. `None` for a CLI or
/// a file with no such hint.
pub fn sign_in_expires_at_secs(cli: CliId, text: &str) -> Option<u64> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    match cli {
        CliId::ClaudeCode => Some(value.get("claudeAiOauth")?.get("expiresAt")?.as_u64()? / 1000),
        CliId::Codex => {
            let token = value.get("tokens")?.get("access_token")?.as_str()?;
            let bytes = URL_SAFE_NO_PAD.decode(token.split('.').nth(1)?).ok()?;
            serde_json::from_slice::<serde_json::Value>(&bytes)
                .ok()?
                .get("exp")?
                .as_u64()
        }
        CliId::Opencode | CliId::Copilot | CliId::Pi => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T100: `expiresAt` of each delivered sign-in.
    #[test]
    fn a_sign_ins_expiry_is_read_per_cli() {
        let claude = r#"{"claudeAiOauth":{"expiresAt":1700000000000}}"#;
        assert_eq!(
            sign_in_expires_at_secs(CliId::ClaudeCode, claude),
            Some(1_700_000_000)
        );
        let payload = URL_SAFE_NO_PAD.encode(r#"{"exp":1800000000}"#);
        let codex = format!(r#"{{"tokens":{{"access_token":"h.{payload}.s"}}}}"#);
        assert_eq!(
            sign_in_expires_at_secs(CliId::Codex, &codex),
            Some(1_800_000_000)
        );
        assert_eq!(sign_in_expires_at_secs(CliId::Opencode, claude), None);
        assert_eq!(sign_in_expires_at_secs(CliId::ClaudeCode, "{}"), None);
    }
}
