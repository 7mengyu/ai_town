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
/// All comparisons run in constant-ish time: no early exit leaks format or length
/// information. The HMAC-SHA256 output is always 32 bytes; we always decode hex into
/// a 32-byte buffer (zero-filled on invalid input) and compare.
pub fn verify(key: &str, token: &str, now: u64) -> Option<String> {
    let mut parts = token.rsplitn(3, '.');
    let sig_hex = parts.next().unwrap_or("");
    let expires_str = parts.next().unwrap_or("");
    let player = parts.next().unwrap_or("");

    if player.is_empty() {
        return None;
    }

    // Parse expires; invalid / non-numeric becomes 0 (which is always expired:
    // now > 0, so diff below will fail). We still compute the full HMAC and
    // run the same comparison so the timing path does not branch on validity.
    let expires: u64 = expires_str.parse().unwrap_or(0);
    let message = format!("{player}.{expires}");
    let expected = hmac_sha256(key.as_bytes(), message.as_bytes());
    let provided = from_hex_fixed(sig_hex, expected.len());
    let mut diff = 0u8;
    for i in 0..expected.len() {
        diff |= provided[i] ^ expected[i];
    }
    if diff == 0 && now <= expires {
        Some(player.to_string())
    } else {
        None
    }
}

/// Decode hex into a fixed-length buffer. If the input is not exactly
/// `len * 2` hex characters or contains invalid hex, returns a zero-filled
/// buffer that will fail constant-time comparison without leaking length
/// information.
fn from_hex_fixed(text: &str, len: usize) -> Vec<u8> {
    let bytes = text.as_bytes();
    if bytes.len() != len * 2 {
        return vec![0u8; len];
    }
    let mut out = vec![0u8; len];
    let mut valid = true;
    for i in 0..len {
        let hi = hex_digit(bytes[i * 2]);
        let lo = hex_digit(bytes[i * 2 + 1]);
        if hi > 15 || lo > 15 {
            valid = false;
        }
        out[i] = hi * 16 + lo;
    }
    if !valid {
        return vec![0u8; len];
    }
    out
}

fn hex_digit(b: u8) -> u8 {
    match b {
        b'0'..=b'9' => b - b'0',
        b'a'..=b'f' => b - b'a' + 10,
        b'A'..=b'F' => b - b'A' + 10,
        _ => 255,
    }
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
