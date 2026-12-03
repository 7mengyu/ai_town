//! Player token signing and verification: HMAC-SHA256 with hex-encoded signatures.
//! Token format: "{player}.{expires_unix}.{signature_hex}"
//! The signature covers "{player}.{expires_unix}".
use sha2::{Digest, Sha256};

const IPAD: u8 = 0x36;
const OPAD: u8 = 0x5c;
const BLOCK_SIZE: usize = 64;

fn hmac_sha256(key: &[u8], message: &[u8]) -> Vec<u8> {
    let key = if key.len() > BLOCK_SIZE {
        let mut hashed = [0u8; 32];
        hashed.copy_from_slice(&Sha256::digest(key));
        let mut padded = vec![0u8; BLOCK_SIZE];
        padded[..32].copy_from_slice(&hashed);
        padded
    } else {
        let mut padded = vec![0u8; BLOCK_SIZE];
        padded[..key.len()].copy_from_slice(key);
        padded
    };

    let inner: Vec<u8> = key.iter().map(|b| b ^ IPAD).collect();
    let outer: Vec<u8> = key.iter().map(|b| b ^ OPAD).collect();

    let inner_hash = Sha256::digest([&inner[..], message].concat());
    Sha256::digest([&outer[..], &inner_hash[..]].concat()).to_vec()
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn from_hex(text: &str) -> Option<Vec<u8>> {
    let value = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let bytes = text.as_bytes();
    if bytes.len() % 2 != 0 {
        return None;
    }
    (0..bytes.len())
        .step_by(2)
        .map(|i| Some(value(bytes[i])? * 16 + value(bytes[i + 1])?))
        .collect()
}

/// Sign a player token: HMAC-SHA256(key, "{player}.{expires}").
/// Returns "{player}.{expires}.{signature_hex}".
pub fn sign(key: &str, player: &str, expires: u64) -> Result<String, String> {
    if player.contains('.') {
        return Err("player id must not contain '.'".into());
    }
    let message = format!("{player}.{expires}");
    let sig = hmac_sha256(key.as_bytes(), message.as_bytes());
    Ok(format!("{player}.{expires}.{}", to_hex(&sig)))
}

/// Verify a player token. Returns Some(player_id) if valid, None otherwise.
/// Uses constant-time comparison for the signature.
pub fn verify(key: &str, token: &str, now: u64) -> Option<String> {
    let mut parts = token.rsplitn(3, '.');
    let sig_hex = parts.next()?;
    let expires_str = parts.next()?;
    let player = parts.next()?;

    if player.is_empty() {
        return None;
    }

    let expires: u64 = expires_str.parse().ok()?;
    if now > expires {
        return None;
    }

    let expected_sig = from_hex(sig_hex)?;
    let message = format!("{player}.{expires}");
    let actual_sig = hmac_sha256(key.as_bytes(), message.as_bytes());

    if expected_sig.len() != actual_sig.len() {
        return None;
    }
    let diff = expected_sig
        .iter()
        .zip(actual_sig.iter())
        .fold(0u8, |d, (a, b)| d | (a ^ b));
    if diff != 0 {
        return None;
    }

    Some(player.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "test-key-32-bytes-long-!!!!!!";

    #[test]
    fn sign_and_verify_roundtrip() {
        let token = sign(KEY, "player1", 9999999999).unwrap();
        let player = verify(KEY, &token, 100).unwrap();
        assert_eq!(player, "player1");
    }

    #[test]
    fn expired_token_is_rejected() {
        let token = sign(KEY, "player1", 100).unwrap();
        assert!(verify(KEY, &token, 101).is_none());
    }

    #[test]
    fn tampered_signature_is_rejected() {
        let token = sign(KEY, "player1", 9999999999).unwrap();
        // Change last character of signature
        let mut chars: Vec<char> = token.chars().collect();
        let last = chars.len() - 1;
        chars[last] = if chars[last] == 'a' { 'b' } else { 'a' };
        let tampered: String = chars.into_iter().collect();
        assert!(verify(KEY, &tampered, 100).is_none());
    }

    #[test]
    fn wrong_key_is_rejected() {
        let token = sign(KEY, "player1", 9999999999).unwrap();
        assert!(verify("different-key", &token, 100).is_none());
    }

    #[test]
    fn malformed_token_is_rejected() {
        assert!(verify(KEY, "not-a-token", 100).is_none());
        assert!(verify(KEY, "a.b", 100).is_none());
        assert!(verify(KEY, "a.b.nothex", 100).is_none());
        assert!(verify(KEY, "", 100).is_none());
        assert!(verify(KEY, ".100.sig", 100).is_none());
    }

    #[test]
    fn player_id_with_dot_is_rejected_on_sign() {
        assert!(sign(KEY, "bad.id", 9999999999).is_err());
    }
}
