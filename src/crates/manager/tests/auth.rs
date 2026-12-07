//! 用户账户与登录（T2.1）：邀请码注册、口令加盐慢哈希、登录会话、管理员环境变量同步、用户管理。
//! 真实进程、临时目录，不启动世界、不读用户数据和密钥。
mod common;

use common::Manager;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

const ADMIN: &str = "admin";
const ADMIN_PASS: &str = "admin-pass-123";
const ADMIN_ENV: [(&str, &str); 2] = [
    ("TOWN_ADMIN_USER", ADMIN),
    ("TOWN_ADMIN_PASSWORD", ADMIN_PASS),
];

fn admin_manager(name: &str) -> Manager {
    Manager::start_env(name, json!({}), &ADMIN_ENV)
}

/// 发一个 JSON 接口请求，返回状态码与响应体；cookie 是登录拿到的 town_user 令牌
fn call(
    manager: &Manager,
    method: &str,
    path: &str,
    body: &Value,
    cookie: Option<&str>,
) -> (u16, Value) {
    let head = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Town-Client: 1\r\n\
         Content-Type: application/json\r\n{}",
        cookie
            .map(|c| format!("Cookie: town_user={c}\r\n"))
            .unwrap_or_default()
    );
    let (status, response) = manager.request(&head, &body.to_string());
    (status, body_of(&response))
}

/// 发一个 JSON 接口请求，返回整段原始响应（要看 Set-Cookie 时用）
fn raw_call(
    manager: &Manager,
    method: &str,
    path: &str,
    body: &Value,
    cookie: Option<&str>,
) -> String {
    let head = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Town-Client: 1\r\n\
         Content-Type: application/json\r\n{}",
        cookie
            .map(|c| format!("Cookie: town_user={c}\r\n"))
            .unwrap_or_default()
    );
    manager.request(&head, &body.to_string()).1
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

fn register(
    manager: &Manager,
    code: &str,
    nickname: &str,
    password: &str,
) -> (u16, Value, Option<String>) {
    let response = raw_call(
        manager,
        "POST",
        "/api/auth/register",
        &json!({ "code": code, "nickname": nickname, "password": password }),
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
    assert_eq!(me["nickname"], ADMIN);
    assert_eq!(me["admin"], true);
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
    let (status, body, cookie) = register(manager, code, nickname, password);
    assert_eq!(status, 200, "{body}");
    (
        cookie.expect("注册应签发会话 Cookie"),
        body["id"].as_str().unwrap().to_owned(),
    )
}

#[test]
fn players_register_with_code_and_login() {
    let manager = admin_manager("auth-flow");
    let (admin, _) = admin_login(&manager);

    // 错误口令与不存在的昵称给同一句提示，不泄露账号是否存在
    let (s1, b1, _) = login(&manager, ADMIN, "wrong-pass-123");
    let (s2, b2, _) = login(&manager, "ghost", "whatever-123");
    assert_eq!(s1, 401);
    assert_eq!((s2, &b2), (401, &b1));
    assert_eq!(b1["error"], "昵称或口令错误");

    // 未登录查不到自己
    let (status, _) = call(&manager, "GET", "/api/auth/me", &json!({}), None);
    assert_eq!(status, 401);

    // 管理员生成注册码，玩家凭码注册
    let code = new_code(&manager, &admin);
    let (player, player_id) = register_player(&manager, &code, "xiaomei", "player-pass-1");
    let (status, me) = call(&manager, "GET", "/api/auth/me", &json!({}), Some(&player));
    assert_eq!(status, 200, "{me}");
    assert_eq!(me["nickname"], "xiaomei");
    assert_eq!(me["admin"], false);

    // 昵称 2-16 个字符（中文、字母、数字、下划线），口令 8-64
    let code2 = new_code(&manager, &admin);
    for (nickname, password) in [
        ("a", "player-pass-1"),
        ("合法昵称", "short"),
        ("this-nickname-is-way-too-long", "player-pass-1"),
        (
            "合法昵称",
            "this-password-is-way-too-long-for-the-limit-of-sixty-four-characters",
        ),
    ] {
        let (status, body, _) = register(&manager, &code2, nickname, password);
        assert_eq!(status, 400, "昵称 {nickname} 应被拒绝：{body}");
    }

    // 重复昵称被拒（注册失败不消耗注册码）
    let (status, body, _) = register(&manager, &code2, "xiaomei", "another-pass-1");
    assert_eq!(status, 400);
    assert_eq!(body["error"], "昵称已被使用");

    // 注册码用一次就失效；列表里记着被谁用了
    let (status, body, _) = register(&manager, &code, "xiaolan", "another-pass-1");
    assert_eq!(status, 400, "{body}");
    assert_eq!(body["error"], "注册码无效或已使用");
    let (status, codes) = call(
        &manager,
        "GET",
        "/api/admin/codes",
        &json!({}),
        Some(&admin),
    );
    assert_eq!(status, 200);
    let used = codes["codes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["code"] == code.as_str())
        .unwrap();
    assert_eq!(used["used_by"], player_id.as_str());

    // 假码不能注册，提示一致
    let (status, body, _) = register(&manager, "deadbeef", "xiaolan", "another-pass-1");
    assert_eq!(status, 400, "{body}");
    assert_eq!(body["error"], "注册码无效或已使用");

    // 玩家不是管理员，管理接口拒绝
    let (status, _) = call(
        &manager,
        "GET",
        "/api/admin/users",
        &json!({}),
        Some(&player),
    );
    assert_eq!(status, 403);

    // 登出后会话失效，Cookie 被清掉，再登录拿到新会话
    let response = raw_call(
        &manager,
        "POST",
        "/api/auth/logout",
        &json!({}),
        Some(&player),
    );
    assert_eq!(response[9..12].parse::<u16>().unwrap(), 200);
    assert!(response.contains("Max-Age=0"), "{response}");
    let (status, _) = call(&manager, "GET", "/api/auth/me", &json!({}), Some(&player));
    assert_eq!(status, 401);
    let (status, _, fresh) = login(&manager, "xiaomei", "player-pass-1");
    assert_eq!(status, 200);
    assert_ne!(fresh.unwrap(), player);

    // users.json 里只有加盐慢哈希：没有明文口令，不同用户的盐和哈希都不同
    let text = fs::read_to_string(manager.dir.join("home/users.json")).unwrap();
    assert!(!text.contains("player-pass-1"), "{text}");
    assert!(!text.contains(ADMIN_PASS), "{text}");
    let users: Value = serde_json::from_str(&text).unwrap();
    let list = users["users"].as_array().unwrap();
    let a = list.iter().find(|u| u["nickname"] == "admin").unwrap();
    let p = list.iter().find(|u| u["nickname"] == "xiaomei").unwrap();
    assert!(p["salt"].as_str().unwrap().len() >= 16, "{text}");
    assert_ne!(a["salt"], p["salt"]);
    assert_ne!(a["password_hash"], p["password_hash"]);
    assert_ne!(a["password_hash"], p["salt"]);
}

#[test]
fn admin_deletes_registration_codes_without_deleting_registered_users() {
    let manager = admin_manager("auth-delete-codes");
    let (admin, _) = admin_login(&manager);
    let used = new_code(&manager, &admin);
    let (player, _) = register_player(&manager, &used, "code_player", "player-pass-123");
    let unused = new_code(&manager, &admin);
    let remaining = new_code(&manager, &admin);
    let path = format!("/api/admin/codes/{unused}");
    for (cookie, expected) in [(None, 401), (Some(player.as_str()), 403)] {
        let (status, body) = call(&manager, "DELETE", &path, &json!({}), cookie);
        assert_eq!(status, expected, "{body}");
    }
    let (status, _) = manager.request(
        &format!("DELETE {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nCookie: town_user={admin}\r\nContent-Type: application/json\r\n"),
        "{}",
    );
    assert_eq!(status, 403, "删除注册码仍要求防跨站请求头");
    let (status, body) = call(&manager, "DELETE", &path, &json!({}), Some(&admin));
    assert_eq!(status, 200, "{body}");
    let (status, body, _) = register(&manager, &unused, "deleted_user", "player-pass-123");
    assert_eq!(status, 400, "{body}");
    let (status, body) = call(&manager, "DELETE", &path, &json!({}), Some(&admin));
    assert_eq!(status, 404, "{body}");

    // 已使用的码也能清理记录，但不能删除用户或让旧码重新可用。
    let (status, body) = call(
        &manager,
        "DELETE",
        &format!("/api/admin/codes/{used}"),
        &json!({}),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(login(&manager, "code_player", "player-pass-123").0, 200);
    assert_eq!(
        register(&manager, &used, "reuse_code", "player-pass-123").0,
        400
    );
    let (status, body) = call(
        &manager,
        "GET",
        "/api/admin/codes",
        &json!({}),
        Some(&admin),
    );
    assert_eq!(status, 200);
    assert_eq!(body["codes"].as_array().unwrap().len(), 1);
    assert_eq!(body["codes"][0]["code"], remaining);
    let stored: Value =
        serde_json::from_slice(&fs::read(manager.dir.join("home/register-codes.json")).unwrap())
            .unwrap();
    assert!(!stored.to_string().contains(&unused) && !stored.to_string().contains(&used));
    assert_eq!(
        register(&manager, &remaining, "remaining_user", "player-pass-123").0,
        200
    );
}

#[test]
fn admin_creates_users_without_registration_or_replacing_own_session() {
    let manager = admin_manager("auth-create-users");
    let (admin, admin_id) = admin_login(&manager);
    let payload = json!({
        "nickname": "新管理员", "password": "created-pass-123", "admin": true,
    });
    let response = raw_call(&manager, "POST", "/api/admin/users", &payload, Some(&admin));
    assert_eq!(&response[9..12], "200", "{response}");
    assert!(
        session_cookie(&response).is_none(),
        "创建用户不能切换管理员会话"
    );
    let created = body_of(&response);
    assert_eq!(created["nickname"], "新管理员");
    assert_eq!(created["admin"], true);
    assert_eq!(created["disabled"], false);
    assert!(created.get("password_hash").is_none() && created.get("salt").is_none());
    let (status, me) = call(&manager, "GET", "/api/auth/me", &json!({}), Some(&admin));
    assert_eq!(status, 200);
    assert_eq!(me["id"], admin_id);

    // 创建的管理员立即可以登录并使用管理接口，无需注册码。
    let (status, logged_in, cookie) = login(&manager, "新管理员", "created-pass-123");
    assert_eq!(status, 200, "{logged_in}");
    assert_eq!(logged_in["id"], created["id"]);
    let (status, list) = call(
        &manager,
        "GET",
        "/api/admin/users",
        &json!({}),
        cookie.as_deref(),
    );
    assert_eq!(status, 200, "{list}");
    let stored = fs::read_to_string(manager.dir.join("home/users.json")).unwrap();
    assert!(!stored.contains("created-pass-123"));
    let (status, codes) = call(
        &manager,
        "GET",
        "/api/admin/codes",
        &json!({}),
        Some(&admin),
    );
    assert_eq!(status, 200);
    assert_eq!(codes["codes"], json!([]));

    // 普通用户同样可以由管理员创建，但不能自行创建管理员或修改权限。
    let (status, player) = call(
        &manager,
        "POST",
        "/api/admin/users",
        &json!({ "nickname": "新玩家", "password": "player-pass-123", "admin": false }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{player}");
    assert_eq!(player["admin"], false);
    let (status, _, player_cookie) = login(&manager, "新玩家", "player-pass-123");
    assert_eq!(status, 200);
    for (cookie, expected) in [(None, 401), (player_cookie.as_deref(), 403)] {
        let (status, body) = call(&manager, "POST", "/api/admin/users", &payload, cookie);
        assert_eq!(status, expected, "{body}");
    }
    let (status, _) = call(
        &manager,
        "POST",
        &format!("/api/admin/users/{}/admin", player["id"].as_str().unwrap()),
        &json!({ "admin": true }),
        player_cookie.as_deref(),
    );
    assert_eq!(status, 403);
    let (status, _) = manager.request(
        &format!("POST /api/admin/users HTTP/1.1\r\nHost: 127.0.0.1\r\nCookie: town_user={admin}\r\nContent-Type: application/json\r\n"),
        &payload.to_string(),
    );
    assert_eq!(status, 403, "创建用户保留跨站写请求防护");

    // 昵称唯一、口令强度和显式权限必填；拒绝后不能留下半个账号。
    for invalid in [
        payload,
        json!({ "nickname": "a", "password": "created-pass-123", "admin": true }),
        json!({ "nickname": "无效口令", "password": "short", "admin": true }),
        json!({ "nickname": "缺少权限", "password": "created-pass-123" }),
    ] {
        let (status, body) = call(&manager, "POST", "/api/admin/users", &invalid, Some(&admin));
        assert_eq!(status, 400, "{body}");
    }
    let (_, list) = call(
        &manager,
        "GET",
        "/api/admin/users",
        &json!({}),
        Some(&admin),
    );
    assert_eq!(list["users"].as_array().unwrap().len(), 3);

    // 公共注册接口忽略伪造的管理员标记，仍只注册普通玩家。
    let code = new_code(&manager, &admin);
    let (status, registered) = call(
        &manager,
        "POST",
        "/api/auth/register",
        &json!({ "code": code, "nickname": "注册玩家", "password": "register-pass-123", "admin": true }),
        None,
    );
    assert_eq!(status, 200, "{registered}");
    assert_eq!(registered["admin"], false);
}

#[test]
fn admin_manages_users() {
    let manager = admin_manager("auth-manage");
    let (admin, _) = admin_login(&manager);
    let code = new_code(&manager, &admin);
    let (player, player_id) = register_player(&manager, &code, "xiaomei", "player-pass-1");

    // 用户列表看得见禁用状态，但不外发口令哈希和盐
    let (status, list) = call(
        &manager,
        "GET",
        "/api/admin/users",
        &json!({}),
        Some(&admin),
    );
    assert_eq!(status, 200, "{list}");
    let entry = list["users"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["id"] == player_id.as_str())
        .unwrap()
        .clone();
    assert_eq!(entry["nickname"], "xiaomei");
    assert_eq!(entry["admin"], false);
    assert_eq!(entry["disabled"], false);
    assert!(entry.get("password_hash").is_none() && entry.get("salt").is_none());

    // 重置口令：旧口令与旧会话立刻失效，新口令能登录
    let (status, body) = call(
        &manager,
        "POST",
        &format!("/api/admin/users/{player_id}/password"),
        &json!({ "password": "new-pass-456" }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    let (status, _, _) = login(&manager, "xiaomei", "player-pass-1");
    assert_eq!(status, 401);
    let (status, _) = call(&manager, "GET", "/api/auth/me", &json!({}), Some(&player));
    assert_eq!(status, 401);
    let (status, _, fresh) = login(&manager, "xiaomei", "new-pass-456");
    assert_eq!(status, 200);
    let player = fresh.unwrap();

    // 禁用后登录失败、会话失效；启用后恢复
    let (status, body) = call(
        &manager,
        "POST",
        &format!("/api/admin/users/{player_id}/disabled"),
        &json!({ "disabled": true }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    let (status, _, _) = login(&manager, "xiaomei", "new-pass-456");
    assert_eq!(status, 401);
    let (status, _) = call(&manager, "GET", "/api/auth/me", &json!({}), Some(&player));
    assert_eq!(status, 401);
    let (status, body) = call(
        &manager,
        "POST",
        &format!("/api/admin/users/{player_id}/disabled"),
        &json!({ "disabled": false }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    let (status, _, player) = login(&manager, "xiaomei", "new-pass-456");
    assert_eq!(status, 200);
    let player = player.unwrap();

    // 授予与撤销管理员
    let (status, body) = call(
        &manager,
        "POST",
        &format!("/api/admin/users/{player_id}/admin"),
        &json!({ "admin": true }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    let (status, me) = call(&manager, "GET", "/api/auth/me", &json!({}), Some(&player));
    assert_eq!(status, 200, "{me}");
    assert_eq!(me["admin"], true);
    let (status, body) = call(
        &manager,
        "POST",
        &format!("/api/admin/users/{player_id}/admin"),
        &json!({ "admin": false }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    let (status, me) = call(&manager, "GET", "/api/auth/me", &json!({}), Some(&player));
    assert_eq!(status, 200, "{me}");
    assert_eq!(me["admin"], false);

    // 删除后不能登录，列表里也没有了
    let (status, body) = call(
        &manager,
        "DELETE",
        &format!("/api/admin/users/{player_id}"),
        &json!({}),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    let (status, _, _) = login(&manager, "xiaomei", "new-pass-456");
    assert_eq!(status, 401);
    let (status, list) = call(
        &manager,
        "GET",
        "/api/admin/users",
        &json!({}),
        Some(&admin),
    );
    assert_eq!(status, 200);
    assert!(!list.to_string().contains("xiaomei"), "{list}");

    // 操作不存在的用户
    let (status, _) = call(
        &manager,
        "POST",
        "/api/admin/users/deadbeef/password",
        &json!({ "password": "new-pass-456" }),
        Some(&admin),
    );
    assert_eq!(status, 404);
}

#[test]
fn last_admin_is_protected() {
    let manager = admin_manager("auth-last-admin");
    let (admin, admin_id) = admin_login(&manager);

    // 管理员不能禁用或删除自己
    let (status, _) = call(
        &manager,
        "POST",
        &format!("/api/admin/users/{admin_id}/disabled"),
        &json!({ "disabled": true }),
        Some(&admin),
    );
    assert_eq!(status, 403);
    let (status, _) = call(
        &manager,
        "DELETE",
        &format!("/api/admin/users/{admin_id}"),
        &json!({}),
        Some(&admin),
    );
    assert_eq!(status, 403);

    // 唯一的管理员不能把自己的管理员身份撤掉
    let (status, _) = call(
        &manager,
        "POST",
        &format!("/api/admin/users/{admin_id}/admin"),
        &json!({ "admin": false }),
        Some(&admin),
    );
    assert_eq!(status, 403);

    // 授予第二个管理员成功后，原来的管理员可以退位
    let code = new_code(&manager, &admin);
    let (player, player_id) = register_player(&manager, &code, "xiaomei", "player-pass-1");
    let (status, body) = call(
        &manager,
        "POST",
        &format!("/api/admin/users/{player_id}/admin"),
        &json!({ "admin": true }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    let (status, body) = call(
        &manager,
        "POST",
        &format!("/api/admin/users/{admin_id}/admin"),
        &json!({ "admin": false }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");

    // 换成第二个管理员是唯一的管理员：同样不能禁用、删除自己，不能退位
    for (method, path, body) in [
        (
            "POST",
            format!("/api/admin/users/{player_id}/disabled"),
            json!({ "disabled": true }),
        ),
        ("DELETE", format!("/api/admin/users/{player_id}"), json!({})),
        (
            "POST",
            format!("/api/admin/users/{player_id}/admin"),
            json!({ "admin": false }),
        ),
    ] {
        let (status, body) = call(&manager, method, &path, &body, Some(&player));
        assert_eq!(status, 403, "{path}");
        assert!(body["error"].as_str().is_some_and(|e| !e.is_empty()));
    }
}

#[test]
fn admin_password_follows_environment_on_restart() {
    let dir =
        std::env::temp_dir().join(format!("town-manager-auth-restart-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let first = Manager::start_at("auth-restart", Path::new(&dir), json!({}), &ADMIN_ENV);

    // 后台改掉的口令马上能用
    let (admin, admin_id) = admin_login(&first);
    let (status, body) = call(
        &first,
        "POST",
        &format!("/api/admin/users/{admin_id}/password"),
        &json!({ "password": "changed-pass-1" }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    let (status, _, _) = login(&first, ADMIN, "changed-pass-1");
    assert_eq!(status, 200);
    drop(first);

    // 重启后口令回到环境变量里的值：环境变量同步覆盖
    let second = Manager::start_at("auth-restart", Path::new(&dir), json!({}), &ADMIN_ENV);
    let (status, _, _) = login(&second, ADMIN, "changed-pass-1");
    assert_eq!(status, 401);
    let (status, body, _) = login(&second, ADMIN, ADMIN_PASS);
    assert_eq!(status, 200, "{body}");
    drop(second);
    let _ = fs::remove_dir_all(&dir);
}

/// T2.4: /api/towns/<id>/open requires login (returns 401 for unauthenticated).
#[test]
fn open_requires_login() {
    use common::SECRET;

    let manager = admin_manager("open-auth");

    // Admin login to create a registration code
    let (status, body, admin_cookie) = login(&manager, ADMIN, ADMIN_PASS);
    assert_eq!(status, 200, "{body}");
    let admin_cookie = admin_cookie.expect("admin login should return cookie");

    // Create a registration code
    let (status, body) = call(
        &manager,
        "POST",
        "/api/admin/codes",
        &json!({}),
        Some(&admin_cookie),
    );
    assert_eq!(status, 200, "{body}");
    let code = body["code"].as_str().unwrap().to_owned();

    // Register a player
    let (status, body, player_cookie) = register(&manager, &code, "opentester", "test-pass-123");
    assert_eq!(status, 200, "{body}");
    let player_cookie = player_cookie.expect("player registration should return cookie");

    // POST to /api/towns/<id>/open needs both town_session and town_user cookies.
    // Without town_user: should get 401 (it passes session check first, then auth).
    let session_cookie = format!("town_session={SECRET}");
    let (status, body) = town_call(
        &manager,
        "POST",
        "/api/towns/default-town/open",
        &json!({}),
        Some(&session_cookie),
        None,
    );
    assert_eq!(
        status, 401,
        "unauthenticated open should return 401: {body}"
    );
    assert!(body["error"].as_str().is_some_and(|e| !e.is_empty()));

    // With both cookies: should not get 401 (may get other error since host binary can't start)
    let (status, _body) = town_call(
        &manager,
        "POST",
        "/api/towns/default-town/open",
        &json!({}),
        Some(&session_cookie),
        Some(&player_cookie),
    );
    assert_ne!(status, 401, "authenticated open should not return 401");
}

/// Call /api/towns/ with both session and user cookies.
fn town_call(
    manager: &Manager,
    method: &str,
    path: &str,
    body: &Value,
    session_cookie: Option<&str>,
    user_cookie: Option<&str>,
) -> (u16, Value) {
    let mut cookies = String::new();
    if let Some(s) = session_cookie {
        cookies.push_str(&format!("Cookie: {s}\r\n"));
    }
    if let Some(u) = user_cookie {
        cookies.push_str(&format!("Cookie: town_user={u}\r\n"));
    }
    let head = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Town-Client: 1\r\n\
         Content-Type: application/json\r\n{cookies}",
    );
    let (status, response) = manager.request(&head, &body.to_string());
    (status, body_of(&response))
}
