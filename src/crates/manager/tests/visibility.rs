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

/// 某世界的邀请码（管理员或房主才能看）
fn invite_code(manager: &Manager, user: &str, id: &str) -> String {
    let (status, body) = call(
        manager,
        "GET",
        &format!("/api/towns/{id}/invite"),
        &json!({}),
        Some(user),
    );
    assert_eq!(status, 200, "{body}");
    body["code"].as_str().unwrap().to_owned()
}

/// 凭邀请码加入世界
fn join(manager: &Manager, user: &str, code: &str) -> (u16, Value) {
    call(
        manager,
        "POST",
        "/api/worlds/join",
        &json!({ "code": code }),
        Some(user),
    )
}

/// 把随应用发的内置地图复制成另一个世界：模拟玩家建的可删世界，不经过建镇接口
fn copy_world(manager: &Manager, source: &str, id: &str) {
    let towns = manager.dir.join("home").join("towns");
    fs::create_dir_all(towns.join(id)).unwrap();
    fs::copy(
        towns.join(source).join("map.json"),
        towns.join(id).join("map.json"),
    )
    .unwrap();
}

fn town_entry<'a>(body: &'a Value, id: &str) -> &'a Value {
    body["towns"]
        .as_array()
        .unwrap()
        .iter()
        .find(|town| town["id"] == id)
        .unwrap_or_else(|| panic!("列表里没有 {id}：{body}"))
}

#[test]
fn world_management_requires_owner_or_admin() {
    let manager = admin_manager("visibility-manage");
    let (admin, _) = admin_login(&manager);
    let (player, _) = register_player(
        &manager,
        &new_code(&manager, &admin),
        "xiaomei",
        "player-pass-1",
    );
    let (member, member_id) = register_player(
        &manager,
        &new_code(&manager, &admin),
        "xiaolan",
        "player-pass-2",
    );
    // 普通成员加入一个世界，但还不是房主
    let code = invite_code(&manager, &admin, TOWN);
    let (status, body) = join(&manager, &member, &code);
    assert_eq!(status, 200, "{body}");

    // 非成员与普通成员都不能关闭、删除、重置
    for user in [&player, &member] {
        for action in ["close", "delete", "reset"] {
            let (status, body) = call(
                &manager,
                "POST",
                &format!("/api/towns/{TOWN}/{action}"),
                &json!({}),
                Some(user),
            );
            assert_eq!(status, 403, "{action} 应拒绝：{body}");
            assert_eq!(body["error"], "需要房主或管理员权限");
        }
    }

    // 管理员可以关闭、删除、重置任意世界
    let (status, body) = call(
        &manager,
        "POST",
        &format!("/api/towns/{TOWN}/close"),
        &json!({}),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    copy_world(&manager, OTHER, "test-admin-delete");
    let (status, body) = call(
        &manager,
        "POST",
        "/api/towns/test-admin-delete/delete",
        &json!({}),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    copy_world(&manager, OTHER, "prefab-admin-reset");
    let (status, body) = call(
        &manager,
        "POST",
        "/api/towns/prefab-admin-reset/reset",
        &json!({}),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");

    // 房主可以关闭和删除自己的世界；内置地图仍然不能删
    copy_world(&manager, OTHER, "test-owned");
    let (status, body) = call(
        &manager,
        "POST",
        "/api/admin/towns/test-owned/owner",
        &json!({ "user_id": member_id }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    let (status, body) = call(
        &manager,
        "POST",
        "/api/towns/test-owned/close",
        &json!({}),
        Some(&member),
    );
    assert_eq!(status, 200, "{body}");
    let (status, body) = call(
        &manager,
        "POST",
        "/api/towns/test-owned/delete",
        &json!({}),
        Some(&member),
    );
    assert_eq!(status, 200, "{body}");
    assert!(!manager.dir.join("home/towns/test-owned").exists());
    let (status, body) = call(
        &manager,
        "POST",
        &format!("/api/towns/{TOWN}/delete"),
        &json!({}),
        Some(&admin),
    );
    assert_eq!(status, 403, "{body}");
    assert_eq!(body["error"], "内置地图不能删除");
}

#[test]
fn list_reports_owner_and_can_manage() {
    let manager = admin_manager("visibility-fields");
    let (admin, _) = admin_login(&manager);
    let (player, player_id) = register_player(
        &manager,
        &new_code(&manager, &admin),
        "xiaomei",
        "player-pass-1",
    );
    let code = invite_code(&manager, &admin, TOWN);
    let (status, body) = join(&manager, &player, &code);
    assert_eq!(status, 200, "{body}");

    // 没有房主时：管理员能管，成员不能管
    let (status, body) = call(&manager, "GET", "/api/towns", &json!({}), Some(&admin));
    assert_eq!(status, 200, "{body}");
    let town = town_entry(&body, TOWN);
    assert_eq!(town["owner"], Value::Null, "{body}");
    assert_eq!(town["canManage"], true, "{body}");
    let (status, body) = call(&manager, "GET", "/api/towns", &json!({}), Some(&player));
    assert_eq!(status, 200, "{body}");
    assert_eq!(list_ids(&manager, &player), vec![TOWN.to_owned()]);
    let town = town_entry(&body, TOWN);
    assert_eq!(town["owner"], Value::Null);
    assert_eq!(town["canManage"], false);

    // 指派房主后：本人能管，管理员也能管；未加入的世界不出现在普通玩家列表里
    let (status, body) = call(
        &manager,
        "POST",
        &format!("/api/admin/towns/{TOWN}/owner"),
        &json!({ "user_id": player_id }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    let (status, body) = call(&manager, "GET", "/api/towns", &json!({}), Some(&player));
    assert_eq!(status, 200, "{body}");
    let town = town_entry(&body, TOWN);
    assert_eq!(town["owner"], player_id.as_str());
    assert_eq!(town["canManage"], true);
    let (status, body) = call(&manager, "GET", "/api/towns", &json!({}), Some(&admin));
    assert_eq!(status, 200, "{body}");
    let town = town_entry(&body, TOWN);
    assert_eq!(town["owner"], player_id.as_str());
    assert_eq!(town["canManage"], true);
    let other = town_entry(&body, OTHER);
    assert_eq!(other["owner"], Value::Null);
    assert_eq!(other["canManage"], true);
}

#[test]
fn list_tolerates_one_broken_members_file() {
    let manager = admin_manager("visibility-broken-list");
    let (admin, _) = admin_login(&manager);
    let (player, player_id) = register_player(
        &manager,
        &new_code(&manager, &admin),
        "xiaomei",
        "player-pass-1",
    );
    let code = invite_code(&manager, &admin, TOWN);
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

    // 一个世界的成员文件坏掉：列表仍然返回，其余世界的房主字段照常
    copy_world(&manager, OTHER, "aaa-bad-members");
    let bad = manager.dir.join("home/towns/aaa-bad-members/members.json");
    fs::write(&bad, b"{ not json").unwrap();

    let (status, body) = call(&manager, "GET", "/api/towns", &json!({}), Some(&admin));
    assert_eq!(status, 200, "{body}");
    let town = town_entry(&body, TOWN);
    assert_eq!(town["owner"], player_id.as_str(), "{body}");
    assert_eq!(town["canManage"], true, "{body}");
    let broken = town_entry(&body, "aaa-bad-members");
    assert_eq!(broken["owner"], Value::Null, "{body}");
    assert_eq!(broken["canManage"], true, "{body}");
}

#[test]
fn deleting_user_keeps_cleaning_other_worlds_when_one_file_is_broken() {
    let manager = admin_manager("visibility-broken-members");
    let (admin, _) = admin_login(&manager);
    let (player, player_id) = register_player(
        &manager,
        &new_code(&manager, &admin),
        "xiaomei",
        "player-pass-1",
    );
    let code = invite_code(&manager, &admin, TOWN);
    let (status, body) = join(&manager, &player, &code);
    assert_eq!(status, 200, "{body}");

    // 排在前面（编号更小）的世界成员文件坏掉：不能挡住后面世界的清理
    copy_world(&manager, OTHER, "aaa-bad-members");
    let bad = manager.dir.join("home/towns/aaa-bad-members/members.json");
    fs::write(&bad, b"{ not json").unwrap();

    let (status, body) = call(
        &manager,
        "DELETE",
        &format!("/api/admin/users/{player_id}"),
        &json!({}),
        Some(&admin),
    );
    assert_ne!(status, 200, "清理失败应报告错误：{body}");
    let joined: Value = serde_json::from_str(
        &fs::read_to_string(
            manager
                .dir
                .join("home/towns")
                .join(TOWN)
                .join("members.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert!(joined["members"]
        .as_array()
        .unwrap()
        .iter()
        .all(|m| m["user"] != player_id.as_str()));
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
