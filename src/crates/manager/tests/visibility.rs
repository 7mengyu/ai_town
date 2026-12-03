//! 世界可见性与成员校验（T2.7）：列表要登录、普通玩家只看到已加入的世界、
//! 未加入的世界不能进入、删除用户时清理成员关系与房主身份。真实进程、临时目录，不启动世界。
mod common;

use common::{Manager, SECRET};
use serde_json::{json, Value};
use std::fs;

const ADMIN: &str = "admin";
const ADMIN_PASS: &str = "admin-pass-123";
const ADMIN_ENV: [(&str, &str); 2] = [
    ("TOWN_ADMIN_USER", ADMIN),
    ("TOWN_ADMIN_PASSWORD", ADMIN_PASS),
];
const TOWN: &str = "default-town";
const OTHER: &str = "spring-valley";

fn admin_manager(name: &str) -> Manager {
    Manager::start_env(name, json!({}), &ADMIN_ENV)
}

/// 发一个接口请求，返回整段原始响应。有人登录时带应用会话和 town_user。
fn raw_call(
    manager: &Manager,
    method: &str,
    path: &str,
    body: &Value,
    user: Option<&str>,
) -> String {
    let cookies = match user {
        Some(user) => format!("Cookie: town_session={SECRET}; town_user={user}\r\n"),
        None => format!("Cookie: town_session={SECRET}\r\n"),
    };
    let head = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Town-Client: 1\r\n\
         Content-Type: application/json\r\n{cookies}"
    );
    manager.request(&head, &body.to_string()).1
}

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

fn list_ids(manager: &Manager, user: &str) -> Vec<String> {
    let (status, body) = call(manager, "GET", "/api/towns", &json!({}), Some(user));
    assert_eq!(status, 200, "{body}");
    body["towns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|town| town["id"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn list_shows_only_joined_worlds_and_open_requires_membership() {
    let manager = admin_manager("visibility-list");
    let (admin, _) = admin_login(&manager);

    // 没登录（只有应用会话）看不了列表
    let (status, body) = call(&manager, "GET", "/api/towns", &json!({}), None);
    assert_eq!(status, 401, "{body}");
    assert_eq!(body["error"], "请先登录");

    // 管理员看到服务器上的全部世界
    assert_eq!(list_ids(&manager, &admin).len(), 3);

    // 新玩家还没加入任何世界：列表为空
    let (player, _) = register_player(
        &manager,
        &new_code(&manager, &admin),
        "xiaomei",
        "player-pass-1",
    );
    assert!(list_ids(&manager, &player).is_empty());

    // 凭邀请码加入一个世界后，只看到这一个
    let (status, body) = call(
        &manager,
        "GET",
        &format!("/api/towns/{TOWN}/invite"),
        &json!({}),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    let code = body["code"].as_str().unwrap().to_owned();
    let (status, body) = call(
        &manager,
        "POST",
        "/api/worlds/join",
        &json!({ "code": code }),
        Some(&player),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["world_id"], TOWN);
    assert_eq!(list_ids(&manager, &player), vec![TOWN.to_owned()]);
    assert_eq!(list_ids(&manager, &admin).len(), 3);

    // 未加入的世界不能进入；加入的照常走到启动世界（夹具没有 host，启动会失败，但不再是 403）
    let (status, body) = call(
        &manager,
        "POST",
        &format!("/api/towns/{OTHER}/open"),
        &json!({}),
        Some(&player),
    );
    assert_eq!(status, 403, "{body}");
    assert_eq!(body["error"], "需要先加入这个世界");
    let (status, _) = call(
        &manager,
        "POST",
        &format!("/api/towns/{TOWN}/open"),
        &json!({}),
        Some(&player),
    );
    assert_ne!(status, 403);
}

#[test]
fn deleting_user_removes_memberships_and_ownership() {
    let manager = admin_manager("visibility-delete");
    let (admin, _) = admin_login(&manager);
    let (player, player_id) = register_player(
        &manager,
        &new_code(&manager, &admin),
        "xiaomei",
        "player-pass-1",
    );

    // 玩家加入一个世界；管理员把另一个世界指派给他：两处都记着这个人
    let (status, body) = call(
        &manager,
        "GET",
        &format!("/api/towns/{TOWN}/invite"),
        &json!({}),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    let code = body["code"].as_str().unwrap().to_owned();
    let (status, body) = call(
        &manager,
        "POST",
        "/api/worlds/join",
        &json!({ "code": code }),
        Some(&player),
    );
    assert_eq!(status, 200, "{body}");
    let (status, body) = call(
        &manager,
        "POST",
        &format!("/api/admin/towns/{OTHER}/owner"),
        &json!({ "user_id": player_id }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");

    // 删除用户：成员关系与房主身份都清掉，世界本身不删
    let (status, body) = call(
        &manager,
        "DELETE",
        &format!("/api/admin/users/{player_id}"),
        &json!({}),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    let towns = manager.dir.join("home").join("towns");
    let joined: Value =
        serde_json::from_str(&fs::read_to_string(towns.join(TOWN).join("members.json")).unwrap())
            .unwrap();
    assert!(joined["members"]
        .as_array()
        .unwrap()
        .iter()
        .all(|m| m["user"] != player_id.as_str()));
    let owned: Value =
        serde_json::from_str(&fs::read_to_string(towns.join(OTHER).join("members.json")).unwrap())
            .unwrap();
    assert_eq!(owned["owner"], Value::Null);
    assert!(owned["members"]
        .as_array()
        .unwrap()
        .iter()
        .all(|m| m["user"] != player_id.as_str()));

    // 世界还在，管理员看得到
    assert_eq!(list_ids(&manager, &admin).len(), 3);
    let (status, body, _) = login(&manager, "xiaomei", "player-pass-1");
    assert_eq!(status, 401, "{body}");
}
