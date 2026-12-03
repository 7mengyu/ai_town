//! Player token handshake integration tests: host started with --player-token-key
//! validates ?player=<token> at WebSocket upgrade.
use crate::support::*;
use host::player_token;
use serde_json::json;
use std::net::TcpStream;
use std::time::{SystemTime, UNIX_EPOCH};

const KEY: &str = "test-key-for-player-token-tests";

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

/// Connect to the same host with a player token query parameter.
fn connect_with_player(
    ws: &tungstenite::WebSocket<TcpStream>,
    player: &str,
) -> Result<tungstenite::WebSocket<TcpStream>, String> {
    let addr = ws.get_ref().peer_addr().unwrap();
    let stream = TcpStream::connect(addr).map_err(|_| "connect failed".to_string())?;
    stream
        .set_read_timeout(Some(WAIT))
        .map_err(|_| "set timeout failed".to_string())?;
    tungstenite::client(&format!("ws://{addr}/?player={player}"), stream)
        .map(|(ws, _)| ws)
        .map_err(|_| "handshake failed".to_string())
}

/// Connect to the same host with both player and session params.
fn connect_with_both(
    ws: &tungstenite::WebSocket<TcpStream>,
    player: &str,
    session: &str,
) -> Result<tungstenite::WebSocket<TcpStream>, String> {
    let addr = ws.get_ref().peer_addr().unwrap();
    let stream = TcpStream::connect(addr).map_err(|_| "connect failed".to_string())?;
    stream
        .set_read_timeout(Some(WAIT))
        .map_err(|_| "set timeout failed".to_string())?;
    tungstenite::client(
        &format!("ws://{addr}/?player={player}&session={session}"),
        stream,
    )
    .map(|(ws, _)| ws)
    .map_err(|_| "handshake failed".to_string())
}

/// When --player-token-key is set (without --connection-token),
/// anonymous connections still work (existing observer/single-player paths).
#[test]
fn anonymous_connection_works_with_player_token_key() {
    let mut town = Town::new();
    town.persistent = false;
    town.setup = false;
    town.args = vec!["--player-token-key".into(), KEY.into()];
    let ws = town.start();
    // Second anonymous connection also works
    let mut ws2 = connect_again(&ws);
    let _settings = reply(
        &mut ws2,
        json!({"type":"get_world_settings"}),
        "world_settings",
    );
}

/// A valid player token connects and the connection can receive data.
#[test]
fn valid_player_token_connects() {
    let mut town = Town::new();
    town.persistent = false;
    town.setup = false;
    town.args = vec!["--player-token-key".into(), KEY.into()];
    let ws = town.start();

    let token = player_token::sign(KEY, "test-player-1", unix_now() + 3600).unwrap();
    let mut ws2 = connect_with_player(&ws, &token).expect("valid player token should connect");

    // Should be able to ask for world settings
    let settings = reply(
        &mut ws2,
        json!({"type":"get_world_settings"}),
        "world_settings",
    );
    assert!(settings["state"]["world_id"].is_string());
}

/// An invalid signature (tampered) should be rejected with 403.
#[test]
fn bad_signature_is_rejected() {
    let mut town = Town::new();
    town.persistent = false;
    town.setup = false;
    town.args = vec!["--player-token-key".into(), KEY.into()];
    let ws = town.start();

    let token = player_token::sign(KEY, "test-player-1", unix_now() + 3600).unwrap();
    // Corrupt the signature by flipping the last hex char
    let mut chars: Vec<char> = token.chars().collect();
    let last = chars.len() - 1;
    chars[last] = if chars[last] == 'a' { 'b' } else { 'a' };
    let bad_token: String = chars.into_iter().collect();

    let result = connect_with_player(&ws, &bad_token);
    assert!(result.is_err(), "bad signature should be rejected");
}

/// An expired token should be rejected with 403.
#[test]
fn expired_token_is_rejected() {
    let mut town = Town::new();
    town.persistent = false;
    town.setup = false;
    town.args = vec!["--player-token-key".into(), KEY.into()];
    let ws = town.start();

    // Token that expired 1 hour ago
    let token = player_token::sign(KEY, "test-player-1", unix_now().saturating_sub(3600)).unwrap();
    let result = connect_with_player(&ws, &token);
    assert!(result.is_err(), "expired token should be rejected");
}

/// A malformed player token should be rejected.
#[test]
fn malformed_player_token_is_rejected() {
    let mut town = Town::new();
    town.persistent = false;
    town.setup = false;
    town.args = vec!["--player-token-key".into(), KEY.into()];
    let ws = town.start();

    let result = connect_with_player(&ws, "garbage");
    assert!(result.is_err(), "malformed token should be rejected");
}

/// When both player and session params are present, player takes precedence.
/// A valid player token with a wrong session should still connect.
#[test]
fn player_token_takes_precedence_over_session() {
    let mut town = Town::new();
    town.persistent = false;
    town.setup = false;
    town.args = vec!["--player-token-key".into(), KEY.into()];
    let ws = town.start();

    let token = player_token::sign(KEY, "test-player-precedence", unix_now() + 3600).unwrap();
    // Both params present; player should win even with wrong session
    let mut ws2 = connect_with_both(&ws, &token, "wrong-session")
        .expect("player token should take precedence");

    let settings = reply(
        &mut ws2,
        json!({"type":"get_world_settings"}),
        "world_settings",
    );
    assert!(settings["state"]["world_id"].is_string());
}

/// Without --player-token-key: anonymous connections work (backward compat).
#[test]
fn old_anonymous_path_unchanged_without_player_key() {
    let mut town = Town::new();
    town.persistent = false;
    town.setup = false;
    let ws = town.start();
    let mut ws2 = connect_again(&ws);
    let _settings = reply(
        &mut ws2,
        json!({"type":"get_world_settings"}),
        "world_settings",
    );
}
