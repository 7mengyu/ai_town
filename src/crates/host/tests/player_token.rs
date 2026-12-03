//! Player token handshake integration tests: host started with --player-token-key
//! validates ?player=<token> at WebSocket upgrade.
use crate::avatar::{command, state};
use crate::support::*;
use host::player_token;
use serde_json::{json, Value};
use std::fs;
use std::net::TcpStream;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const KEY: &str = "test-key-for-player-token-tests";
// 固定样本由独立的 HMAC 实现生成，以免签发与验证同时出错时测试仍通过。
const ALPHA: &str = "player-alpha.e78ea9e5aeb65fe794b2.test-town.9999999999.a6cca087be823319a6b0a3c801c1e0edab61efe29f9902087f328f4e4751676e";
const BETA: &str = "player-beta.42657461.test-town.9999999999.658bac73e4a2626fb309fa7b3fb112731ec9000e8b764e14cddf89639cf4281b";
const OBSERVER: &str = "player-observer.4f62736572766572.test-town.9999999999.3a2fa57f8bd327af2b5dc1099f05f79a0763387754bdd18e742c3fa37428cdbe";

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

#[test]
fn managed_credentials_follow_the_town_across_resets() {
    let mut town = players_town();
    let mut internal = town.start();
    let mut owner = connect_with_player(&internal, ALPHA).expect("已指派房主的本镇令牌应能进入");
    let identity = until(&mut owner, |m| m["type"] == "world_identity");
    assert_eq!(
        identity["role"], "owner",
        "重连时页面按本次握手的有效权限刷新"
    );
    let before = reply(
        &mut internal,
        json!({"type":"get_world_settings"}),
        "world_settings",
    );
    reply(
        &mut owner,
        json!({"type":"reset_world","request_id":"owner-reset"}),
        "world_reset",
    );
    let mut reopened = connect_with_player(&internal, ALPHA).expect("重置保留小镇成员身份");
    let after = reply(
        &mut reopened,
        json!({"type":"get_world_settings"}),
        "world_settings",
    );
    assert_ne!(before["state"]["world_id"], after["state"]["world_id"]);
    let stale = reply(
        &mut reopened,
        json!({"type":"set_recording","request_id":"stale","world_id":before["state"]["world_id"],"enabled":true}),
        "world_settings_saved",
    );
    assert_eq!(stale["ok"], false, "{stale}");
}

#[test]
fn managed_town_rechecks_membership_and_account_state() {
    let mut town = players_town();
    let internal = town.start();
    let other = player_token::sign(
        KEY,
        "player-alpha",
        "Alpha",
        "other-town",
        unix_now() + 3600,
    )
    .unwrap();
    assert!(connect_with_player(&internal, &other).is_err());
    let unknown =
        player_token::sign(KEY, "stranger", "Visitor", "test-town", unix_now() + 3600).unwrap();
    assert!(connect_with_player(&internal, &unknown).is_err());
    let mut member = connect_with_player(&internal, BETA).unwrap();
    town.write(
        "towns/test-town/members.json",
        json!({"owner":null,"members":[]}),
    );
    assert!(connect_with_player(&internal, BETA).is_err());
    let deadline = Instant::now() + WAIT;
    while member.read().is_ok() {
        assert!(Instant::now() < deadline, "移除成员应断开已在旁观的连接");
    }
    town.write(
        "users.json",
        json!({"users":[{"id":"player-admin","admin":true,"disabled":true}]}),
    );
    let admin =
        player_token::sign(KEY, "player-admin", "Admin", "test-town", unix_now() + 3600).unwrap();
    assert!(connect_with_player(&internal, &admin).is_err());
}

#[test]
fn managed_world_commands_follow_current_owner_even_when_owner_leaves() {
    let mut town = players_town();
    let mut internal = town.start();
    let mut owner = connect_with_player(&internal, ALPHA).unwrap();
    let mut member = connect_with_player(&internal, BETA).unwrap();
    let state = reply(
        &mut internal,
        json!({"type":"get_world_settings"}),
        "world_settings",
    );
    let command = json!({"type":"set_strangers","request_id":"setting","world_id":state["state"]["world_id"],"enabled":true});
    assert_eq!(
        reply(&mut owner, command.clone(), "world_settings_saved")["ok"],
        true
    );
    drop(owner);
    assert_eq!(
        reply(&mut member, command.clone(), "world_settings_saved")["ok"],
        false
    );
    send(
        &mut member,
        json!({"type":"reset_world","request_id":"member-reset"}),
    );
    assert_eq!(
        until(&mut member, |m| m["type"] == "world_reset"
            || m["type"] == "error")["type"],
        "error"
    );
    send(
        &mut member,
        json!({"type":"set_speed","speed":1,"request_id":"member-speed"}),
    );
    send(&mut member, json!({"type":"get_players"}));
    assert!(received_until(&mut member, |m| m["type"] == "players")
        .iter()
        .any(|m| m["request_id"] == "member-speed" && m["type"] == "error"));
    let mut admin = connect_player(&internal, KEY, "player-admin");
    assert_eq!(
        reply(&mut admin, command.clone(), "world_settings_saved")["ok"],
        true
    );
    let mut old_owner = connect_with_player(&internal, ALPHA).unwrap();
    town.write(
        "towns/test-town/members.json",
        json!({"owner":"player-beta","members":[{"user":"player-alpha"},{"user":"player-beta"}]}),
    );
    assert_eq!(
        reply(&mut old_owner, command, "world_settings_saved")["ok"],
        false
    );
}

#[test]
fn managed_content_keeps_public_reads_and_posts_bound_to_a_controlled_actor() {
    let mut town = players_town();
    let mut definitions = read_json(&town.dir.join("props.json"));
    for board in definitions
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .filter(|d| d["id"] == "test:water" || d["id"] == "test:bed")
    {
        board["bulletin_board"] = json!(true);
    }
    town.write("props.json", definitions);
    let mut doc = read_json(&town.dir.join(MAP_2D));
    doc["topology"]["entry"] = json!({"locale":"square","station":"arrive_square"});
    doc["content_hash"] = json!(host::maps::hash(&doc));
    town.write(MAP_2D, doc);

    let mut internal = town.start();
    let mut owner = connect_with_player(&internal, ALPHA).unwrap();
    let mut member = connect_with_player(&internal, BETA).unwrap();
    let baseline = state(&mut internal);
    let content = |ws: &mut tungstenite::WebSocket<TcpStream>, command: Value| {
        reply(
            ws,
            json!({"type":"content","world_id":baseline["world_id"],"request_id":"content","command":command}),
            "prop_result",
        )
    };
    let notice = json!({"operation":"create","id":"user:notice","locale":"square","board":"water","title":"聚会","author":"房主","text":"明天见"});
    let detail = json!({"operation":"detail","id":"user:notice"});
    let create = content(&mut owner, notice.clone());
    assert_eq!(create["ok"], true, "{create}");
    let revise = json!({"operation":"revise","id":"user:notice","expected_version":1,"title":"约会","author":"代改","text":"改动"});
    let mut other = notice.clone();
    other["id"] = json!("user:other");
    let saved = read_json(&town.save())["world"]["contents"].clone();
    assert!(!saved.is_null());
    for denied in [
        revise.clone(),
        json!({"operation":"withdraw","id":"user:notice","expected_version":1}),
        other.clone(),
    ] {
        assert_eq!(content(&mut member, denied)["ok"], false);
    }
    assert_eq!(
        content(&mut member, detail.clone())["preview"]["content"]["text"],
        "明天见"
    );
    assert_eq!(read_json(&town.save())["world"]["contents"], saved);
    assert_eq!(content(&mut owner, revise)["ok"], true);

    let resident = join_id(&mut internal, "tpl_a");
    let held = possess(&mut member, &resident);
    let actor = &held["actor"];
    assert_eq!(actor["locus"]["locale"], "square");
    assert_eq!(
        content(&mut member, other.clone())["ok"],
        false,
        "不可冒用他人署名"
    );
    other["author"] = actor["name"].clone();
    let mut remote = other.clone();
    remote["id"] = json!("user:remote");
    remote["locale"] = json!("home_1");
    remote["board"] = json!("bed_home_1");
    assert_eq!(content(&mut member, remote.clone())["ok"], false);
    assert_eq!(
        content(&mut owner, remote)["ok"],
        true,
        "远处公告栏本身有效"
    );
    let mut book = other.clone();
    book.as_object_mut().unwrap().remove("board");
    assert_eq!(content(&mut member, book)["ok"], false);
    let posted = content(&mut member, other.clone());
    assert_eq!(posted["ok"], true, "{posted}");
    assert_eq!(posted["preview"]["content"]["author"], actor["name"]);

    // 保持同一 WebSocket 打开，不再发角色心跳。收到服务端确认租约离线后再写入。
    let deadline = Instant::now() + Duration::from_secs(25);
    loop {
        until(&mut member, |msg| msg["type"] == "roster");
        let view = state(&mut member);
        if view["controlled"] == false {
            assert_eq!(view["occupied"], true, "角色仍在恢复窗口中");
            break;
        }
        assert!(Instant::now() < deadline, "角色心跳应已超时");
    }
    let saved = read_json(&town.save())["world"]["contents"].clone();
    other["id"] = json!("user:offline");
    assert_eq!(
        content(&mut member, other)["ok"],
        false,
        "离线租约不能贴公告"
    );
    assert_eq!(read_json(&town.save())["world"]["contents"], saved);
}

#[test]
fn managed_settings_publish_the_same_private_roster_as_ticks() {
    let mut town = players_town();
    let mut internal = town.start();
    let resident = join_id(&mut internal, "tpl_a");
    let other = join_id(&mut internal, "tpl_b");
    town.shutdown();
    drop(internal);
    let mut save = read_json(&town.save());
    let journal = &mut save["world"]["actors"][&resident]["journal"];
    let thought = json!({"at":0.0,"text":"夹具心声","line":"夹具心声","trigger_info":protocol::TriggerInfo::text("测试")});
    journal["thought"] = thought.clone();
    journal["thoughts_today"] = json!([thought]);
    journal["today"] = json!([{"at":0.0,"text":"走进广场"}]);
    save["world"]["actors"][&other]["journal"]["thought"] = thought;
    save["resident_agent"]["runtime"]["sessions"][&resident]["goals"]["g:fixture"] = json!({
        "id":"g:fixture","title":"夹具目标","condition":{"kind":"action","verb":"去","locale":"square"},
        "status":"active","next_steps":[],"commitment":"","reason":"夹具理由","created_at":0.0,"updated_at":0.0,"evidence":[]
    });
    fs::write(town.save(), serde_json::to_vec(&save).unwrap()).unwrap();

    let mut internal = town.start();
    let mut owner = connect_with_player(&internal, ALPHA).unwrap();
    let mut player = connect_with_player(&internal, BETA).unwrap();
    possess(&mut player, &resident);
    let settings = reply(
        &mut owner,
        json!({"type":"get_world_settings"}),
        "world_settings",
    );
    let result = reply(
        &mut owner,
        json!({"type":"set_worldview","request_id":"privacy","world_id":settings["state"]["world_id"],
        "expected_revision":settings["state"]["revision"],"text":"新的世界观"}),
        "world_settings_saved",
    );
    assert_eq!(result["ok"], true);
    let roster = until(&mut owner, |m| m["type"] == "roster");
    assert!(
        members(&roster).iter().all(|m| m.get("thought").is_none()),
        "管理回执后的名册应使用旁观视图"
    );
    let own = until(&mut player, |m| m["type"] == "roster");
    let visible: Vec<_> = members(&own)
        .into_iter()
        .filter(|m| m.get("thought").is_some())
        .collect();
    assert_eq!(visible.len(), 1);
    assert_eq!(visible[0]["id"], resident);
    assert_eq!(visible[0]["thought"]["text"], "夹具心声");
    let diary = json!({"type":"get_diary","resident":"阿甲"});
    let own_days = reply(&mut player, diary.clone(), "diary");
    assert_eq!(own_days["days"][0]["thoughts"][0]["text"], "夹具心声");
    assert_eq!(
        reply(&mut internal, diary.clone(), "diary")["days"],
        own_days["days"]
    );
    let read = json!({"type":"get_notebook","resident":resident,"request_id":"notebook","query":{"category":"goals"}});
    let book = reply(&mut player, read.clone(), "notebook");
    let item = &book["notebook"]["entries"][0];
    assert_eq!(item["title"], "夹具目标");
    let read_detail = json!({"type":"get_notebook_detail","resident":resident,"request_id":"detail",
        "query":{"key": item["key"],"version":item["version"],"section":"text"}});
    assert!(reply(&mut player, read_detail.clone(), "notebook_detail")["detail"].is_object());
    send(
        &mut player,
        json!({"type":"watch_resident","resident":resident}),
    );
    let detail = until(&mut player, |m| m["type"] == "resident_detail");
    assert_eq!(detail["detail"]["goals"][0]["title"], "夹具目标");

    let public = reply(&mut owner, diary.clone(), "diary");
    assert_eq!(public["days"][0]["receipts"][0]["text"], "走进广场");
    assert_eq!(public["days"][0]["thoughts"], json!([]));
    // 保持页面和订阅打开，等心跳过期；名册、日记、笔记和已发过的详情都跟随在线控制变更。
    let deadline = Instant::now() + Duration::from_secs(25);
    let cleared = loop {
        let frame = until(&mut player, |m| {
            m["type"] == "resident_detail" || m["type"] == "roster"
        });
        if frame["type"] == "resident_detail" && frame["detail"]["goals"] == json!([]) {
            break frame;
        }
        assert!(Instant::now() < deadline, "租约到期应刷新已打开的详情");
    };
    assert!(cleared["detail"]["interactions"].is_array());
    let after = until(&mut player, |m| m["type"] == "roster");
    assert!(members(&after).iter().all(|m| m.get("thought").is_none()));
    assert_eq!(reply(&mut player, diary, "diary")["days"], public["days"]);
    let denied = reply(&mut player, read, "notebook");
    assert!(denied["notebook"].is_null() && denied["error"].is_string());
    let denied = reply(&mut player, read_detail, "notebook_detail");
    assert!(denied["detail"].is_null() && denied["error"].is_string());
    let reel = reply(
        &mut internal,
        json!({"type":"get_recordings"}),
        "recordings",
    )["live"]
        .as_str()
        .unwrap()
        .to_owned();
    town.shutdown();
    let lines = crate::visibility::reel_lines(&town.save().with_file_name("recordings").join(reel));
    let key = lines.iter().find(|line| line["k"].is_object()).unwrap();
    assert_eq!(
        members(&key["k"])
            .iter()
            .filter(|m| m.get("thought").is_some())
            .count(),
        2
    );
    assert_eq!(
        lines
            .iter()
            .filter(|line| line["m"]["state"]["worldview"] == "新的世界观")
            .count(),
        1
    );
    assert!(lines.iter().all(|line| line["m"]["type"] != "players"));
}

#[test]
fn managed_models_are_admin_only_and_replies_stay_private() {
    let mut town = players_town();
    let internal = town.start();
    let mut owner = connect_with_player(&internal, ALPHA).unwrap();
    let mut admin = connect_player(&internal, KEY, "player-admin");
    assert_eq!(
        reply(
            &mut admin,
            json!({"type":"get_model_config"}),
            "model_config"
        )["type"],
        "model_config"
    );
    send(&mut owner, json!({"type":"get_model_config"}));
    assert_eq!(
        until(&mut owner, |m| m["type"] == "error"
            || m["type"] == "model_config")["type"],
        "error"
    );
    let provider = json!({"id":"fixture","name":"Fixture","base_url":"http://127.0.0.1:1"});
    for command in [
        json!({"type":"restart_builtin_model","request_id":"denied"}),
        json!({"type":"test_model_connection","request_id":"denied","provider":provider,"model":"fixture"}),
    ] {
        send(&mut owner, command);
        assert_eq!(
            until(&mut owner, |m| m["request_id"] == "denied")["type"],
            "error"
        );
    }
    let save = json!({"type":"set_model_config","request_id":"save","providers":[provider],"keys":[{"provider":"fixture","api_key":"test-only-fixture-key"}],"active":null});
    send(&mut owner, save.clone());
    assert_eq!(
        until(&mut owner, |m| m["request_id"] == "save")["ok"]
            .as_bool()
            .unwrap_or(false),
        false
    );
    assert!(!town.dir.join("config/providers.json").exists());
    assert!(!town.dir.join("config/credentials.json").exists());
    assert_eq!(reply(&mut admin, save, "config_saved")["ok"], true);
    until(&mut admin, |m| m["type"] == "world_settings");
    assert!(town.dir.join("config/providers.json").is_file());
    assert!(fs::read_to_string(town.dir.join("config/credentials.json"))
        .unwrap()
        .contains("test-only-fixture-key"));
    let received = received_until(&mut owner, |m| m["type"] == "world_settings");
    assert!(
        received.iter().all(|m| m["type"] != "model_config"),
        "普通连接不应收到配置广播"
    );
    let mut admin = connect_player(&internal, KEY, "player-admin");
    town.write(
        "users.json",
        json!({"users":[{"id":"player-admin","admin":false}]}),
    );
    send(&mut admin, json!({"type":"get_model_config"}));
    assert_eq!(
        until(&mut admin, |m| m["type"] == "error"
            || m["type"] == "model_config")["type"],
        "error"
    );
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
    let mut town = players_town();
    let ws = town.start();

    let token =
        player_token::sign(KEY, "player-alpha", "Test1", "test-town", unix_now() + 3600).unwrap();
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
    let mut town = players_town();
    let ws = town.start();

    let token =
        player_token::sign(KEY, "player-alpha", "Test1", "test-town", unix_now() + 3600).unwrap();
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
    let mut town = players_town();
    let ws = town.start();

    // Token that expired 1 hour ago
    let token = player_token::sign(
        KEY,
        "player-alpha",
        "Test1",
        "test-town",
        unix_now().saturating_sub(3600),
    )
    .unwrap();
    let result = connect_with_player(&ws, &token);
    assert!(result.is_err(), "expired token should be rejected");
}

/// A malformed player token should be rejected.
#[test]
fn malformed_player_token_is_rejected() {
    let mut town = players_town();
    let ws = town.start();

    let result = connect_with_player(&ws, "garbage");
    assert!(result.is_err(), "malformed token should be rejected");
}

/// When both player and session params are present, player takes precedence.
/// A valid player token with a wrong session should still connect.
#[test]
fn player_token_takes_precedence_over_session() {
    let mut town = players_town();
    let ws = town.start();

    let token =
        player_token::sign(KEY, "player-alpha", "Test1", "test-town", unix_now() + 3600).unwrap();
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
    let mut town = players_town();
    let mut host_ws = town.start();
    let resident = join_id(&mut host_ws, "tpl_a");

    let mut player_ws = connect_with_player(&host_ws, ALPHA).expect("有效 player token 应能连接");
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

#[test]
fn nickname_claim_cannot_be_changed_without_resigning() {
    let mut town = players_town();
    let ws = town.start();
    let tampered = ALPHA.replacen("e78ea9e5aeb65fe794b2", "416c706861", 1);
    assert!(
        connect_with_player(&ws, &tampered).is_err(),
        "未重新签名的昵称不得通过握手"
    );
}

#[test]
fn non_hex_player_signature_is_rejected() {
    let (claims, _) = ALPHA.rsplit_once('.').unwrap();
    let invalid = format!("{claims}.{}", "z".repeat(64));
    assert!(player_token::verify(KEY, &invalid, "test-town", unix_now()).is_none());
}

fn players_town() -> Town {
    let mut town = Town::new();
    town.args = map_args(MAP_2D);
    town.args.extend(["--player-token-key".into(), KEY.into()]);
    town.configure_members(
        "test-town",
        "player-alpha",
        &[
            "player-alpha",
            "player-beta",
            "player-observer",
            "player-admin",
        ],
    );
    town.session = Some("players-test-session".into());
    town
}

#[track_caller]
fn request_players(ws: &mut tungstenite::WebSocket<TcpStream>) -> Value {
    send(ws, json!({"type":"get_players"}));
    let reply = until(ws, |m| {
        matches!(m["type"].as_str(), Some("players" | "error"))
    });
    assert_eq!(reply["type"], "players", "{reply}");
    reply["players"].clone()
}

#[track_caller]
fn possess(ws: &mut tungstenite::WebSocket<TcpStream>, resident: &str) -> Value {
    let before = state(ws);
    let entered = command(
        ws,
        &before,
        1,
        json!({"kind":"possess","resident":resident}),
    );
    assert_eq!(entered["ok"], true, "{entered}");
    entered["state"].clone()
}

#[test]
fn player_list_shows_only_authenticated_controllers_once() {
    let mut town = players_town();
    let mut internal = town.start();
    let alice = join_id(&mut internal, "tpl_a");
    let bob = join_id(&mut internal, "tpl_b");
    let third = join_id(&mut internal, "tpl_c");
    let mut observer = connect_with_player(&internal, OBSERVER).unwrap();
    assert_eq!(request_players(&mut observer), json!([]));

    // 带 session 的管理服务即使持有控制也没有签名的玩家身份。
    possess(&mut internal, &third);
    let mut alpha = connect_with_player(&internal, ALPHA).unwrap();
    let held = possess(&mut alpha, &alice);
    let mut second_page = connect_with_player(&internal, ALPHA).unwrap();
    let base = state(&mut second_page);
    let denied = command(
        &mut second_page,
        &base,
        1,
        json!({"kind":"possess","resident":bob}),
    );
    assert_eq!(denied["code"], "occupied", "{denied}");
    let mut beta = connect_with_player(&internal, BETA).unwrap();
    possess(&mut beta, &bob);

    let pushed = until(&mut observer, |m| {
        m["type"] == "players" && m["players"].as_array().is_some_and(|p| p.len() >= 2)
    });
    let expected = json!([
        {"nickname":"Beta","character_name":"阿乙"},
        {"nickname":"玩家_甲","character_name":"阿甲"},
    ]);
    assert_eq!(pushed["players"], expected);
    let mut another_observer = connect_with_player(&internal, OBSERVER).unwrap();
    assert_eq!(request_players(&mut another_observer), expected);

    let base = state(&mut observer);
    let occupied = command(
        &mut observer,
        &base,
        1,
        json!({"kind":"possess","resident":alice}),
    );
    assert_eq!(occupied["code"], "occupied", "{occupied}");
    assert!(
        occupied["message"].as_str().unwrap().contains("玩家_甲"),
        "{occupied}"
    );
    assert_eq!(
        command(&mut alpha, &held, 2, json!({"kind":"leave"}))["ok"],
        true
    );
    assert_eq!(
        until(&mut observer, |m| m["type"] == "players")["players"],
        json!([{"nickname":"Beta","character_name":"阿乙"}])
    );
    town.shutdown();
}

#[test]
fn player_list_tracks_resumption_and_removes_players_after_the_reconnect_window() {
    let mut town = players_town();
    let mut internal = town.start();
    let resident = join_id(&mut internal, "tpl_a");
    let mut observer = connect_with_player(&internal, OBSERVER).unwrap();
    assert_eq!(request_players(&mut observer), json!([]));
    let mut player = connect_with_player(&internal, ALPHA).unwrap();
    let held = possess(&mut player, &resident);
    let expected = json!([{"nickname":"玩家_甲","character_name":"阿甲"}]);
    assert_eq!(
        until(&mut observer, |m| m["type"] == "players")["players"],
        expected
    );

    drop(player);
    assert_eq!(
        until(&mut observer, |m| m["type"] == "players")["players"],
        json!([])
    );
    let mut player = connect_with_player(&internal, ALPHA).unwrap();
    let base = state(&mut player);
    let resumed = command(
        &mut player,
        &base,
        1,
        json!({"kind":"resume","token":held["resume_token"]}),
    );
    assert_eq!(resumed["ok"], true, "{resumed}");
    assert_eq!(
        until(&mut observer, |m| m["type"] == "players")["players"],
        expected
    );

    drop(player);
    assert_eq!(
        until(&mut observer, |m| m["type"] == "players")["players"],
        json!([])
    );
    // 经过真实 30 秒租约窗口，验证旧凭据已过期且角色已交还。
    let deadline = Instant::now() + Duration::from_secs(31);
    while Instant::now() < deadline {
        until(&mut observer, |m| m["type"] == "roster");
        until(&mut internal, |m| m["type"] == "roster");
    }
    let mut player = connect_with_player(&internal, ALPHA).unwrap();
    let base = state(&mut player);
    assert_eq!(base["occupied"], false, "{base}");
    let expired = command(
        &mut player,
        &base,
        1,
        json!({"kind":"resume","token":resumed["state"]["resume_token"]}),
    );
    assert_eq!(expired["code"], "control_lost", "{expired}");
    assert_eq!(request_players(&mut player), json!([]));
    town.shutdown();
}

#[test]
fn player_list_updates_when_a_controlled_character_dies() {
    let mut town = players_town();
    let mut internal = town.start();
    let resident = join_id(&mut internal, "tpl_a");
    town.shutdown();
    drop(internal);
    let mut save = read_json(&town.save());
    save["world"]["actors"][&resident]["needs"]["body"]["conditions"] =
        json!([{"kind":"poison","severity":1,"since":0,"source":"死亡测试"}]);
    fs::write(town.save(), serde_json::to_vec(&save).unwrap()).unwrap();

    let mut internal = town.start();
    let mut player = connect_with_player(&internal, ALPHA).unwrap();
    let held = possess(&mut player, &resident);
    assert_eq!(
        request_players(&mut player),
        json!([{"nickname":"玩家_甲","character_name":"阿甲"}])
    );
    let adjusted = reply(
        &mut internal,
        json!({"type":"set_resident_body","request_id":"adjust-health","world_id":held["world_id"],
            "resident_id":resident,"values":{"health":1}}),
        "agent_saved",
    );
    assert_eq!(adjusted["ok"], true, "{adjusted}");

    send(
        &mut internal,
        json!({"type":"set_speed","request_id":"run","speed":600}),
    );
    let death = until(&mut internal, |m| {
        m["type"] == "event" && m["alert"]["kind"] == "death"
    });
    assert_eq!(death["alert"]["kind"], "death");
    let cleared = until(&mut player, |m| {
        m["type"] == "players" && m["players"] == json!([])
    });
    assert_eq!(cleared["players"], json!([]));
    let roster = until(&mut internal, |m| {
        m["type"] == "roster"
            && members(m).iter().any(|member| {
                member["id"] == resident
                    && member["body"]["life"] == "dead"
                    && member.get("controlled_by").is_none()
            })
    });
    assert!(members(&roster)
        .iter()
        .any(|member| member["id"] == resident));
    town.shutdown();
}

/// 玩家 A 的恢复凭据被玩家 B 的连接使用时应被拒绝；A 自己重连仍可接回。
#[test]
fn resume_token_belongs_to_the_player_who_held_the_control() {
    let mut town = players_town();
    let mut host_ws = town.start();
    let resident = join_id(&mut host_ws, "tpl_a");

    let alpha =
        player_token::sign(KEY, "player-alpha", "Alpha", "test-town", unix_now() + 3600).unwrap();
    let beta =
        player_token::sign(KEY, "player-beta", "Beta", "test-town", unix_now() + 3600).unwrap();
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
