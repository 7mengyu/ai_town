//! Player token handshake integration tests: host started with --player-token-key
//! validates ?player=<token> at WebSocket upgrade.
use crate::avatar::{command, state};
use crate::support::*;
use host::player_token;
use serde_json::json;
use std::net::TcpStream;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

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

/// 附身归属写的是 token 里的玩家 id，不是 host 内部的连接编号。
#[test]
fn player_token_binds_possession_ownership_to_player_identity() {
    let mut town = Town::new();
    town.args = map_args(MAP_2D);
    town.args.extend(["--player-token-key".into(), KEY.into()]);
    let mut host_ws = town.start();
    let resident = join_id(&mut host_ws, "tpl_a");

    let token = player_token::sign(KEY, "player-alpha", unix_now() + 3600).unwrap();
    let mut player_ws = connect_with_player(&host_ws, &token).expect("有效 player token 应能连接");
    let base = state(&mut player_ws);
    let possessed = command(
        &mut player_ws,
        &base,
        1,
        json!({"kind":"possess","resident":resident}),
    );
    assert_eq!(possessed["ok"], true, "{possessed}");

    // 名册广播给所有连接：被附身居民的控制归属应是玩家 id。
    let roster = until(&mut host_ws, |m| {
        m["type"] == "roster"
            && members(m)
                .iter()
                .any(|member| member["id"] == resident && member.get("controlled_by").is_some())
    });
    let member = members(&roster)
        .into_iter()
        .find(|member| member["id"] == resident)
        .expect("名册里应有被附身的居民");
    assert_eq!(
        member["controlled_by"], "player-alpha",
        "控制归属应为 token 里的玩家 id：{member}"
    );
    town.shutdown();
}

/// 玩家 A 的恢复凭据被玩家 B 的连接使用时应被拒绝；A 自己重连仍可接回。
#[test]
fn resume_token_belongs_to_the_player_who_held_the_control() {
    let mut town = Town::new();
    town.args = map_args(MAP_2D);
    town.args.extend(["--player-token-key".into(), KEY.into()]);
    let mut host_ws = town.start();
    let resident = join_id(&mut host_ws, "tpl_a");

    let alpha = player_token::sign(KEY, "player-alpha", unix_now() + 3600).unwrap();
    let beta = player_token::sign(KEY, "player-beta", unix_now() + 3600).unwrap();
    let mut ws_alpha = connect_with_player(&host_ws, &alpha).expect("玩家 A 应能连接");
    let base = state(&mut ws_alpha);
    let possessed = command(
        &mut ws_alpha,
        &base,
        1,
        json!({"kind":"possess","resident":resident}),
    );
    assert_eq!(possessed["ok"], true, "{possessed}");
    let resume_token = possessed["state"]["resume_token"].clone();
    assert!(resume_token.is_string(), "{possessed}");
    drop(ws_alpha);
    std::thread::sleep(Duration::from_millis(200));

    let mut ws_beta = connect_with_player(&host_ws, &beta).expect("玩家 B 应能连接");
    let beta_base = state(&mut ws_beta);
    let stolen = command(
        &mut ws_beta,
        &beta_base,
        1,
        json!({"kind":"resume","token":resume_token}),
    );
    assert_eq!(stolen["ok"], false, "另一个玩家不应能接回控制：{stolen}");
    assert_eq!(stolen["code"], "control_lost", "{stolen}");

    // 拒绝 B 不影响凭据：原玩家重连仍能接回自己的居民。
    let mut ws_alpha = connect_with_player(&host_ws, &alpha).expect("玩家 A 重连");
    let again = state(&mut ws_alpha);
    let resumed = command(
        &mut ws_alpha,
        &again,
        1,
        json!({"kind":"resume","token":resume_token}),
    );
    assert_eq!(resumed["ok"], true, "同一玩家重连应能接回：{resumed}");
    assert_eq!(resumed["state"]["actor"]["id"], resident);
    town.shutdown();
}
