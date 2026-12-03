//! Player token signing and verification: HMAC-SHA256 with hex-encoded signatures.
//! Token format: "{player}.{nickname_hex}.{world_id}.{expires_unix}.{signature_hex}".
//! The signature covers all claims. Hex keeps UTF-8 nicknames safe in the WebSocket URL.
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

#[derive(Clone)]
pub struct PlayerIdentity {
    pub id: String,
    pub nickname: String,
    pub expires: u64,
}

pub fn sign(
    key: &str,
    player: &str,
    nickname: &str,
    world_id: &str,
    expires: u64,
) -> Result<String, String> {
    if player.is_empty() || player.contains('.') {
        return Err("player id must be non-empty and not contain '.'".into());
    }
    if nickname.is_empty() {
        return Err("player nickname must be non-empty".into());
    }
    if world_id.is_empty() || world_id.contains('.') {
        return Err("invalid world id".into());
    }
    let claims = format!(
        "{player}.{}.{world_id}.{expires}",
        to_hex(nickname.as_bytes())
    );
    let sig = hmac_sha256(key.as_bytes(), claims.as_bytes());
    Ok(format!("{claims}.{}", to_hex(&sig)))
}

/// Verify the signature over the exact claims before trusting the identity.
pub fn verify(key: &str, token: &str, world_id: &str, now: u64) -> Option<PlayerIdentity> {
    let (claims, sig_hex) = token.rsplit_once('.')?;
    let (identity, expires) = claims.rsplit_once('.')?;
    let (identity, town) = identity.rsplit_once('.')?;
    if town.is_empty() || town != world_id {
        return None;
    }
    let (id, nickname_hex) = identity.split_once('.')?;
    let expires = expires.parse::<u64>().ok()?;
    if id.is_empty() || sig_hex.len() != 64 {
        return None;
    }
    let provided = from_hex(sig_hex)?;
    let expected = hmac_sha256(key.as_bytes(), claims.as_bytes());
    let diff = provided
        .iter()
        .zip(expected)
        .fold(0u8, |diff, (a, b)| diff | (a ^ b));
    if diff != 0 || now > expires {
        return None;
    }
    let nickname = String::from_utf8(from_hex(nickname_hex)?).ok()?;
    (!nickname.is_empty()).then(|| PlayerIdentity {
        id: id.to_owned(),
        nickname,
        expires,
    })
}

fn from_hex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 {
        return None;
    }
    text.as_bytes()
        .chunks_exact(2)
        .map(|pair| Some((hex_digit(pair[0])? << 4) | hex_digit(pair[1])?))
        .collect()
}

fn hex_digit(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "test-key-32-bytes-long-!!!!!!";

    #[test]
    fn sign_and_verify_roundtrip() {
        let token = sign(KEY, "player1", "玩家_甲", "test-town", 9999999999).unwrap();
        let player = verify(KEY, &token, "test-town", 100).unwrap();
        assert_eq!(player.id, "player1");
        assert_eq!(player.nickname, "玩家_甲");
    }

    #[test]
    fn expired_token_is_rejected() {
        let token = sign(KEY, "player1", "Alpha", "test-town", 100).unwrap();
        assert!(verify(KEY, &token, "test-town", 101).is_none());
    }

    #[test]
    fn tampered_signature_is_rejected() {
        let token = sign(KEY, "player1", "Alpha", "test-town", 9999999999).unwrap();
        // Change last character of signature
        let mut chars: Vec<char> = token.chars().collect();
        let last = chars.len() - 1;
        chars[last] = if chars[last] == 'a' { 'b' } else { 'a' };
        let tampered: String = chars.into_iter().collect();
        assert!(verify(KEY, &tampered, "test-town", 100).is_none());
    }

    #[test]
    fn wrong_key_is_rejected() {
        let token = sign(KEY, "player1", "Alpha", "test-town", 9999999999).unwrap();
        assert!(verify("different-key", &token, "test-town", 100).is_none());
    }

    #[test]
    fn malformed_token_is_rejected() {
        assert!(verify(KEY, "not-a-token", "test-town", 100).is_none());
        assert!(verify(KEY, "a.b", "test-town", 100).is_none());
        assert!(verify(KEY, "a.b.nothex", "test-town", 100).is_none());
        assert!(verify(KEY, "", "test-town", 100).is_none());
        assert!(verify(KEY, ".100.sig", "test-town", 100).is_none());
    }

    #[test]
    fn player_id_with_dot_is_rejected_on_sign() {
        assert!(sign(KEY, "bad.id", "Alpha", "test-town", 9999999999).is_err());
    }
}
