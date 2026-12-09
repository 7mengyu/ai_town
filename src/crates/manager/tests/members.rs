//! 世界成员与邀请码的集成测试。使用真实进程和临时目录，在线移出用例启动正式 host 和固定回复模型。
mod common;

use common::{Manager, SECRET};
use serde_json::{json, Value};
use std::io::ErrorKind;
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::{env, fs};
use tungstenite::error::ProtocolError;
use tungstenite::{Error as SocketError, HandshakeError, Message, WebSocket};

const ADMIN: &str = "admin";
const ADMIN_PASS: &str = "admin-pass-123";
const ADMIN_ENV: [(&str, &str); 2] = [
    ("TOWN_ADMIN_USER", ADMIN),
    ("TOWN_ADMIN_PASSWORD", ADMIN_PASS),
];
/// 夹具会把随应用发的内置小镇放进临时目录，直接用它
const TOWN: &str = "default-town";

fn admin_manager(name: &str) -> Manager {
    Manager::start_env(name, json!({}), &ADMIN_ENV)
}

/// 发一个 JSON 接口请求，返回整段原始响应（要看 Set-Cookie 时用）。
/// 登录后带 town_user；/api/towns 下的接口还要带应用会话。
fn raw_call(
    manager: &Manager,
    method: &str,
    path: &str,
    body: &Value,
    user: Option<&str>,
) -> String {
    let head = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Town-Client: 1\r\n\
         Content-Type: application/json\r\n{}",
        user.map(|u| format!("Cookie: town_session={SECRET}; town_user={u}\r\n"))
            .unwrap_or_default()
    );
    manager.request(&head, &body.to_string()).1
}

/// 发一个 JSON 接口请求，返回状态码与响应体
fn call(
    manager: &Manager,
    method: &str,
    path: &str,
    body: &Value,
    user: Option<&str>,
) -> (u16, Value) {
    let response = raw_call(manager, method, path, body, user);
    (response[9..12].parse().unwrap(), body_of(&response))
}

fn body_of(response: &str) -> Value {
    response
        .split_once("\r\n\r\n")
        .and_then(|(_, b)| serde_json::from_str(b).ok())
        .unwrap_or_default()
}

/// 从 Set-Cookie 头里取 town_user 的值
fn session_cookie(response: &str) -> Option<String> {
    response.lines().find_map(|line| {
        let value = line.strip_prefix("Set-Cookie: ")?;
        let (name, rest) = value.split_once('=')?;
        (name == "town_user").then(|| rest.split(';').next().unwrap_or_default().to_owned())
    })
}

fn login(manager: &Manager, nickname: &str, password: &str) -> (u16, Value, Option<String>) {
    let response = raw_call(
        manager,
        "POST",
        "/api/auth/login",
        &json!({ "nickname": nickname, "password": password }),
        None,
    );
    (
        response[9..12].parse().unwrap(),
        body_of(&response),
        session_cookie(&response),
    )
}

/// 环境变量管理员登录，返回会话 Cookie 和用户 id
fn admin_login(manager: &Manager) -> (String, String) {
    let (status, body, cookie) = login(manager, ADMIN, ADMIN_PASS);
    assert_eq!(status, 200, "{body}");
    let cookie = cookie.expect("登录应签发会话 Cookie");
    let (status, me) = call(manager, "GET", "/api/auth/me", &json!({}), Some(&cookie));
    assert_eq!(status, 200, "{me}");
    (cookie, me["id"].as_str().unwrap().to_owned())
}

/// 管理员生成一个注册码
fn new_code(manager: &Manager, admin: &str) -> String {
    let (status, body) = call(manager, "POST", "/api/admin/codes", &json!({}), Some(admin));
    assert_eq!(status, 200, "{body}");
    body["code"].as_str().unwrap().to_owned()
}

/// 注册一个玩家，返回（会话 Cookie，用户 id）
fn register_player(
    manager: &Manager,
    code: &str,
    nickname: &str,
    password: &str,
) -> (String, String) {
    let response = raw_call(
        manager,
        "POST",
        "/api/auth/register",
        &json!({ "code": code, "nickname": nickname, "password": password }),
        None,
    );
    assert_eq!(response[9..12].parse::<u16>().unwrap(), 200);
    (
        session_cookie(&response).expect("注册应签发会话 Cookie"),
        body_of(&response)["id"].as_str().unwrap().to_owned(),
    )
}

fn invite(manager: &Manager, user: &str) -> (u16, Value) {
    call(
        manager,
        "GET",
        &format!("/api/towns/{TOWN}/invite"),
        &json!({}),
        Some(user),
    )
}

fn members(manager: &Manager, user: &str) -> (u16, Value) {
    call(
        manager,
        "GET",
        &format!("/api/towns/{TOWN}/members"),
        &json!({}),
        Some(user),
    )
}

fn join(manager: &Manager, user: &str, code: &str) -> (u16, Value) {
    call(
        manager,
        "POST",
        "/api/worlds/join",
        &json!({ "code": code }),
        Some(user),
    )
}

fn remove_member(manager: &Manager, town: &str, actor: &str, body: Value) -> (u16, Value) {
    call(
        manager,
        "POST",
        &format!("/api/towns/{town}/members/remove"),
        &body,
        Some(actor),
    )
}

#[test]
fn owner_removes_only_this_town_membership_and_invite_allows_rejoining() {
    let manager = admin_manager("members-remove");
    let (admin, _) = admin_login(&manager);
    let (owner, owner_id) = register_player(
        &manager,
        &new_code(&manager, &admin),
        "xiaomei",
        "player-pass-1",
    );
    let (player, player_id) = register_player(
        &manager,
        &new_code(&manager, &admin),
        "xiaolan",
        "player-pass-2",
    );
    let (status, body) = call(
        &manager,
        "POST",
        &format!("/api/admin/towns/{TOWN}/owner"),
        &json!({ "user_id": owner_id }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");

    let (status, body) = invite(&manager, &owner);
    assert_eq!(status, 200, "{body}");
    let code = body["code"].as_str().unwrap();
    assert_eq!(join(&manager, &player, code).0, 200);
    assert_eq!(join(&manager, &admin, code).0, 200);
    let (status, body) = call(
        &manager,
        "GET",
        "/api/towns/spring-valley/invite",
        &json!({}),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        join(&manager, &player, body["code"].as_str().unwrap()).0,
        200
    );

    let home = manager.dir.join("home");
    let save = home.join("towns").join(TOWN).join("world.json");
    let characters = save.with_file_name("characters.json");
    fs::write(&save, r#"{"world":{"actors":{"resident-a":{}}}}"#).unwrap();
    fs::write(
        &characters,
        json!({"characters": [{"user": player_id, "resident_id": "resident-a",
            "template_id": "template-a", "name": "阿甲", "created_at": 42}]})
        .to_string(),
    )
    .unwrap();
    let untouched = [
        home.join("users.json"),
        home.join("towns/spring-valley/members.json"),
        save,
        characters,
    ];
    let original_bytes = untouched.each_ref().map(|path| fs::read(path).unwrap());
    let (status, before) = members(&manager, &owner);
    assert_eq!(status, 200, "{before}");
    assert_eq!(before["members"][1]["user"], player_id);

    let target = json!({ "user_id": player_id });
    assert_eq!(
        remove_member(&manager, TOWN, &owner, target.clone()),
        (200, json!({ "ok": true }))
    );
    let (status, after) = members(&manager, &owner);
    assert_eq!(status, 200, "{after}");
    assert_eq!(after["owner"], owner_id);
    assert_eq!(
        after["members"],
        json!([before["members"][0], before["members"][2]])
    );
    assert_eq!(
        untouched.each_ref().map(|path| fs::read(path).unwrap()),
        original_bytes
    );
    assert_eq!(remove_member(&manager, TOWN, &owner, target).0, 404);
    let (status, body) = call(
        &manager,
        "POST",
        &format!("/api/towns/{TOWN}/open"),
        &json!({}),
        Some(&player),
    );
    assert_eq!(status, 403, "{body}");
    assert_eq!(
        join(&manager, &player, code),
        (200, json!({ "world_id": TOWN }))
    );
    let (status, after_rejoin) = members(&manager, &owner);
    assert_eq!(status, 200, "{after_rejoin}");
    assert_eq!(after_rejoin["members"][2]["user"], player_id);
}

#[test]
fn remove_member_rejects_bad_requests_and_protects_owner_and_admin() {
    let manager = admin_manager("members-remove-rejected");
    let (admin, admin_id) = admin_login(&manager);
    let (_, owner_id) = register_player(
        &manager,
        &new_code(&manager, &admin),
        "xiaomei",
        "player-pass-1",
    );
    let (player, player_id) = register_player(
        &manager,
        &new_code(&manager, &admin),
        "xiaolan",
        "player-pass-2",
    );
    let (status, body) = call(
        &manager,
        "POST",
        &format!("/api/admin/towns/{TOWN}/owner"),
        &json!({ "user_id": owner_id }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    let (status, body) = invite(&manager, &admin);
    assert_eq!(status, 200, "{body}");
    let code = body["code"].as_str().unwrap();
    assert_eq!(join(&manager, &player, code).0, 200);
    assert_eq!(join(&manager, &admin, code).0, 200);

    let path = manager
        .dir
        .join("home/towns")
        .join(TOWN)
        .join("members.json");
    let before = fs::read(&path).unwrap();
    for (town, actor, target, expected) in [
        (TOWN, "no-login", json!({ "user_id": player_id }), 401),
        (TOWN, player.as_str(), json!({ "user_id": player_id }), 403),
        (TOWN, admin.as_str(), json!({ "user_id": owner_id }), 409),
        (TOWN, admin.as_str(), json!({ "user_id": admin_id }), 403),
        (TOWN, admin.as_str(), json!({}), 400),
        (TOWN, admin.as_str(), json!({ "user_id": " " }), 400),
        (TOWN, admin.as_str(), json!({ "user_id": 42 }), 400),
        (
            "missing-town",
            admin.as_str(),
            json!({ "user_id": player_id }),
            404,
        ),
    ] {
        let (status, body) = remove_member(&manager, town, actor, target.clone());
        assert_eq!(status, expected, "{town}, {target}: {body}");
        assert_eq!(fs::read(&path).unwrap(), before);
    }
}

fn world_settings(socket: &mut WebSocket<TcpStream>) -> Value {
    socket
        .send(Message::Text(
            json!({ "type": "get_world_settings" }).to_string(),
        ))
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(!remaining.is_zero(), "世界未响应设置查询");
        socket.get_ref().set_read_timeout(Some(remaining)).unwrap();
        if let Message::Text(text) = socket.read().expect("应能继续读取已建立的连接") {
            let body: Value = serde_json::from_str(&text).unwrap();
            if body["type"] == "world_settings" {
                return body;
            }
        }
    }
}

#[test]
#[ignore = "requires building the workspace host binary alongside town-manager"]
fn removing_online_member_closes_only_their_connection_and_rejects_the_old_token() {
    let host = env::var_os("TOWN_TEST_HOST")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_BIN_EXE_town-manager"))
                .with_file_name(format!("host{}", env::consts::EXE_SUFFIX))
        });
    let host = host
        .canonicalize()
        .expect("请先构建真实 host 或设置 TOWN_TEST_HOST");
    let config = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config");
    let manager = Manager::start_full(
        "members-remove-online",
        json!({
            "needs_rules_path": config.join("needs_rules.json").canonicalize().unwrap(),
            "weather_rules_path": config.join("weather_rules.json").canonicalize().unwrap(),
        }),
        &ADMIN_ENV,
        Some(&host),
        &["--mock-llm"],
    );
    let (admin, _) = admin_login(&manager);
    let (owner, owner_id) = register_player(
        &manager,
        &new_code(&manager, &admin),
        "xiaomei",
        "player-pass-1",
    );
    let (player, player_id) = register_player(
        &manager,
        &new_code(&manager, &admin),
        "xiaolan",
        "player-pass-2",
    );
    let (status, body) = call(
        &manager,
        "POST",
        &format!("/api/admin/towns/{TOWN}/owner"),
        &json!({ "user_id": owner_id }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    let (status, body) = invite(&manager, &owner);
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        join(&manager, &player, body["code"].as_str().unwrap()).0,
        200
    );

    let open = |user| {
        let (status, body) = call(
            &manager,
            "POST",
            &format!("/api/towns/{TOWN}/open"),
            &json!({}),
            Some(user),
        );
        if status != 200 {
            let log =
                fs::read_to_string(manager.dir.join("home/towns").join(TOWN).join("host.log"));
            panic!("真实 host 开镇失败，HTTP {status}: {body}; {log:?}");
        }
        body
    };
    let connect = |opened: &Value| {
        let stream = TcpStream::connect(("127.0.0.1", manager.port)).unwrap();
        let timeout = Some(Duration::from_secs(5));
        stream.set_read_timeout(timeout).unwrap();
        stream.set_write_timeout(timeout).unwrap();
        let endpoint = opened["endpoint"].as_str().unwrap();
        tungstenite::client(format!("ws://127.0.0.1:{}{endpoint}", manager.port), stream)
    };
    let owner_opened = open(&owner);
    let player_opened = open(&player);
    let (mut owner_socket, _) = connect(&owner_opened).expect("房主应能连接真实 host");
    let (mut player_socket, _) = connect(&player_opened).expect("普通成员应能连接真实 host");
    let world_id = &owner_opened["worldId"];
    assert!(world_id.is_string());
    assert_eq!(
        &world_settings(&mut player_socket)["state"]["world_id"],
        world_id
    );

    let deadline = Instant::now() + Duration::from_secs(5);
    assert_eq!(
        remove_member(&manager, TOWN, &admin, json!({ "user_id": player_id })),
        (200, json!({ "ok": true }))
    );
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(!remaining.is_zero(), "移出成员后 5 秒内仍未断线");
        player_socket
            .get_ref()
            .set_read_timeout(Some(remaining))
            .unwrap();
        match player_socket.read() {
            Ok(Message::Close(_))
            | Err(
                SocketError::ConnectionClosed
                | SocketError::Protocol(ProtocolError::ResetWithoutClosingHandshake),
            ) => break,
            Err(SocketError::Io(error))
                if matches!(
                    error.kind(),
                    ErrorKind::ConnectionReset
                        | ErrorKind::ConnectionAborted
                        | ErrorKind::UnexpectedEof
                ) =>
            {
                break
            }
            Ok(_) => {}
            Err(error) => panic!("未观察到成员断线：{error}"),
        }
    }
    assert!(Instant::now() <= deadline, "成员断线超过 5 秒");
    match connect(&player_opened) {
        // 网关先升级浏览器连接，真实 host 拒绝令牌后，网关立即发送 Close。
        Ok((mut rejected, _)) => assert!(
            matches!(rejected.read(), Ok(Message::Close(_))),
            "旧令牌重连时，网关应在转发任何世界数据前关闭连接"
        ),
        Err(HandshakeError::Failure(SocketError::Http(response))) => {
            assert_eq!(response.status(), 403)
        }
        _ => panic!("旧令牌重连应被拒绝"),
    }
    assert_eq!(
        &world_settings(&mut owner_socket)["state"]["world_id"],
        world_id
    );

    let (status, body) = call(
        &manager,
        "POST",
        &format!("/api/towns/{TOWN}/close"),
        &json!({}),
        Some(&owner),
    );
    assert_eq!(status, 200, "{body}");
}

#[test]
fn invite_codes_admit_players_and_owner_gets_access() {
    let manager = admin_manager("members-flow");
    let (admin, _) = admin_login(&manager);

    // 都要已登录；世界不存在 404
    let (status, _) = invite(&manager, "not-a-session");
    assert_eq!(status, 401);
    let (status, _) = join(&manager, "not-a-session", "whatever");
    assert_eq!(status, 401);
    let (status, _) = call(
        &manager,
        "GET",
        "/api/towns/no-such-town/invite",
        &json!({}),
        Some(&admin),
    );
    assert_eq!(status, 404);

    // 管理员生成邀请码；再看还是同一个码
    let (status, body) = invite(&manager, &admin);
    assert_eq!(status, 200, "{body}");
    let code = body["code"].as_str().unwrap().to_owned();
    let (status, body) = invite(&manager, &admin);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["code"].as_str().unwrap(), code);

    // 玩家凭码加入，成员列表里有了
    let (player, player_id) = register_player(
        &manager,
        &new_code(&manager, &admin),
        "xiaomei",
        "player-pass-1",
    );
    let (status, body) = join(&manager, &player, &code);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["world_id"], TOWN);
    let (status, body) = members(&manager, &admin);
    assert_eq!(status, 200, "{body}");
    let entry = body["members"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["user"] == player_id.as_str())
        .unwrap()
        .clone();
    assert!(entry["joined_at"].as_u64().unwrap() > 0);

    // 同一个玩家重复加入算成功，不重复记
    let (status, body) = join(&manager, &player, &code);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["world_id"], TOWN);
    let (status, body) = members(&manager, &admin);
    assert_eq!(status, 200, "{body}");
    let count = body["members"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["user"] == player_id.as_str())
        .count();
    assert_eq!(count, 1, "{body}");

    // 无效邀请码被拒
    let (status, body) = join(&manager, &player, "deadbeef");
    assert_eq!(status, 400, "{body}");
    assert_eq!(body["error"], "邀请码无效");

    // 非房主非管理员看不了邀请码和成员
    let (status, body) = invite(&manager, &player);
    assert_eq!(status, 403, "{body}");
    assert_eq!(body["error"], "需要房主或管理员权限");
    let (status, _) = members(&manager, &player);
    assert_eq!(status, 403);

    // 重置后旧码作废，新码能用
    let (status, body) = call(
        &manager,
        "POST",
        &format!("/api/towns/{TOWN}/invite/reset"),
        &json!({}),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    let fresh = body["code"].as_str().unwrap().to_owned();
    assert_ne!(fresh, code);
    let (status, body) = join(&manager, &player, &code);
    assert_eq!(status, 400, "{body}");
    let (player2, player2_id) = register_player(
        &manager,
        &new_code(&manager, &admin),
        "xiaolan",
        "player-pass-2",
    );
    let (status, body) = join(&manager, &player2, &fresh);
    assert_eq!(status, 200, "{body}");

    // 管理员指派房主：不存在的用户 404；指派后房主能看邀请码和成员，且自动成为成员
    let (status, _) = call(
        &manager,
        "POST",
        &format!("/api/admin/towns/{TOWN}/owner"),
        &json!({ "user_id": "deadbeef" }),
        Some(&admin),
    );
    assert_eq!(status, 404);
    let (status, body) = call(
        &manager,
        "POST",
        &format!("/api/admin/towns/{TOWN}/owner"),
        &json!({ "user_id": player_id }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    let (status, body) = invite(&manager, &player);
    assert_eq!(status, 200, "{body}");
    let (status, body) = members(&manager, &player);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["owner"], player_id.as_str());
    let list = body["members"].as_array().unwrap();
    assert!(list.iter().any(|m| m["user"] == player_id.as_str()));
    assert!(list.iter().any(|m| m["user"] == player2_id.as_str()));

    // 非管理员不能指派房主
    let (status, _) = call(
        &manager,
        "POST",
        &format!("/api/admin/towns/{TOWN}/owner"),
        &json!({ "user_id": player2_id }),
        Some(&player2),
    );
    assert_eq!(status, 403);

    // 成员与邀请码都落盘在小镇目录里
    let town = manager.dir.join("home").join("towns").join(TOWN);
    let file: Value =
        serde_json::from_str(&fs::read_to_string(town.join("members.json")).unwrap()).unwrap();
    assert_eq!(file["owner"], player_id.as_str());
    assert!(file["members"]
        .as_array()
        .unwrap()
        .iter()
        .all(|m| m["joined_at"].as_u64().unwrap() > 0));
    let invite: Value =
        serde_json::from_str(&fs::read_to_string(town.join("invite.json")).unwrap()).unwrap();
    assert_eq!(invite["code"], fresh.as_str());
}

#[test]
fn admin_can_revoke_owner_but_keeps_members() {
    let manager = admin_manager("members-revoke");
    let (admin, _) = admin_login(&manager);
    let (player, player_id) = register_player(
        &manager,
        &new_code(&manager, &admin),
        "xiaomei",
        "player-pass-1",
    );
    let (status, body) = invite(&manager, &admin);
    assert_eq!(status, 200, "{body}");
    let code = body["code"].as_str().unwrap().to_owned();
    let (status, body) = join(&manager, &player, &code);
    assert_eq!(status, 200, "{body}");
    let (status, body) = call(
        &manager,
        "POST",
        &format!("/api/admin/towns/{TOWN}/owner"),
        &json!({ "user_id": player_id }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    let (_, body) = members(&manager, &admin);
    assert_eq!(body["owner"], player_id.as_str());

    // null 撤销房主：成员关系保留
    let (status, body) = call(
        &manager,
        "POST",
        &format!("/api/admin/towns/{TOWN}/owner"),
        &json!({ "user_id": null }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    let (status, body) = members(&manager, &admin);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["owner"], Value::Null);
    assert!(body["members"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m["user"] == player_id.as_str()));

    // 重新指派恢复房主
    let (status, body) = call(
        &manager,
        "POST",
        &format!("/api/admin/towns/{TOWN}/owner"),
        &json!({ "user_id": player_id }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    let (_, body) = members(&manager, &admin);
    assert_eq!(body["owner"], player_id.as_str());

    // 空字符串同样撤销
    let (status, body) = call(
        &manager,
        "POST",
        &format!("/api/admin/towns/{TOWN}/owner"),
        &json!({ "user_id": "" }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    let (_, body) = members(&manager, &admin);
    assert_eq!(body["owner"], Value::Null);
    assert!(body["members"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m["user"] == player_id.as_str()));
}

#[test]
fn missing_owner_user_id_does_not_revoke_the_owner() {
    let manager = admin_manager("members-missing-owner");
    let (admin, _) = admin_login(&manager);
    let (player, player_id) = register_player(
        &manager,
        &new_code(&manager, &admin),
        "xiaomei",
        "player-pass-1",
    );
    let (status, body) = invite(&manager, &admin);
    assert_eq!(status, 200, "{body}");
    let code = body["code"].as_str().unwrap().to_owned();
    let (status, body) = join(&manager, &player, &code);
    assert_eq!(status, 200, "{body}");
    let (status, body) = call(
        &manager,
        "POST",
        &format!("/api/admin/towns/{TOWN}/owner"),
        &json!({ "user_id": player_id }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");

    // 少传 user_id 是错误请求，不能当成撤销房主
    let (status, body) = call(
        &manager,
        "POST",
        &format!("/api/admin/towns/{TOWN}/owner"),
        &json!({}),
        Some(&admin),
    );
    assert_eq!(status, 400, "{body}");
    assert_eq!(body["error"], "缺少用户编号");
    let (_, body) = members(&manager, &admin);
    assert_eq!(body["owner"], player_id.as_str(), "{body}");
}

#[test]
fn membership_and_invite_survive_restart() {
    let dir = std::env::temp_dir().join(format!(
        "town-manager-members-restart-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    let first = Manager::start_at("members-restart", Path::new(&dir), json!({}), &ADMIN_ENV);
    let (admin, _) = admin_login(&first);
    let (status, body) = invite(&first, &admin);
    assert_eq!(status, 200, "{body}");
    let code = body["code"].as_str().unwrap().to_owned();
    let (player, player_id) = register_player(
        &first,
        &new_code(&first, &admin),
        "xiaomei",
        "player-pass-1",
    );
    let (status, body) = join(&first, &player, &code);
    assert_eq!(status, 200, "{body}");
    drop(first);

    // 重启后成员与邀请码都还在；会话在内存里，要重新登录
    let second = Manager::start_at("members-restart", Path::new(&dir), json!({}), &ADMIN_ENV);
    let (admin, _) = admin_login(&second);
    let (status, body) = members(&second, &admin);
    assert_eq!(status, 200, "{body}");
    assert!(body["members"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m["user"] == player_id.as_str()));
    let (status, body) = invite(&second, &admin);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["code"].as_str().unwrap(), code);
    let (status, _, cookie) = login(&second, "xiaomei", "player-pass-1");
    assert_eq!(status, 200);
    let (status, body) = join(&second, &cookie.as_deref().unwrap(), &code);
    assert_eq!(status, 200, "{body}");
    drop(second);
    let _ = fs::remove_dir_all(&dir);
}
