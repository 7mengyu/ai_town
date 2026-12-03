//! 世界成员与邀请码（T2.2）：邀请码生成、重置后旧码作废、凭码加入（幂等）、成员与邀请码落盘重启仍在、
//! 管理员指派房主后房主的权限。真实进程、临时目录，不启动世界、不读用户数据和密钥。
mod common;

use common::{Manager, SECRET};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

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
