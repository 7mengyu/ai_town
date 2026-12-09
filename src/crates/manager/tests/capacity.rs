//! 容量限制（T2.6）：一台服务器最多 10 个世界，单个世界最多 6 名玩家。
//! 世界数量走真实 Storage::create 与 Storage::list；玩家上限走真实管理服务与邀请码流程。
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

/// 环境变量管理员登录，返回会话 Cookie
fn admin_login(manager: &Manager) -> String {
    let (status, body, cookie) = login(manager, ADMIN, ADMIN_PASS);
    assert_eq!(status, 200, "{body}");
    cookie.expect("登录应签发会话 Cookie")
}

/// 管理员生成一个注册码
fn new_code(manager: &Manager, admin: &str) -> String {
    let (status, body) = call(manager, "POST", "/api/admin/codes", &json!({}), Some(admin));
    assert_eq!(status, 200, "{body}");
    body["code"].as_str().unwrap().to_owned()
}

/// 注册一个玩家，返回会话 Cookie 与用户 id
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
    let cookie = session_cookie(&response).expect("注册应签发会话 Cookie");
    (
        cookie,
        body_of(&response)["id"].as_str().unwrap().to_owned(),
    )
}

/// 建好邀请码并让 6 名玩家依次加入；返回邀请码与各玩家的（会话 Cookie, 用户 id）
fn six_members(manager: &Manager, admin: &str) -> (String, Vec<(String, String)>) {
    let (status, body) = call(
        manager,
        "GET",
        &format!("/api/towns/{TOWN}/invite"),
        &json!({}),
        Some(admin),
    );
    assert_eq!(status, 200, "{body}");
    let code = body["code"].as_str().unwrap().to_owned();
    let mut players = Vec::new();
    for i in 0..6 {
        let (player, player_id) = register_player(
            manager,
            &new_code(manager, admin),
            &format!("player{i}"),
            &format!("player-pass-{i}"),
        );
        let (status, body) = join(manager, &player, &code);
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["world_id"], TOWN);
        players.push((player, player_id));
    }
    (code, players)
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

fn repo_map_path() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/maps/2d-town/map.json")
}

fn repo_map() -> Value {
    serde_json::from_slice(&fs::read(repo_map_path()).unwrap()).unwrap()
}

/// 临时用户目录，里面先建好 towns/
fn temp_root(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "town-manager-capacity-{name}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("towns")).unwrap();
    dir
}

#[test]
fn town_list_reuses_unchanged_maps_and_revalidates_changed_files() {
    let root = temp_root("list-cache");
    let storage = manager::storage::Storage::new(root.clone(), root.join("app"));
    let document = repo_map();
    storage
        .create("test-town", &document, &json!({}), None)
        .unwrap();
    let start = std::time::Instant::now();
    let first = storage.list().unwrap();
    let cold = start.elapsed();
    let start = std::time::Instant::now();
    for _ in 0..5 {
        assert_eq!(storage.list().unwrap(), first);
    }
    let warm = start.elapsed() / 5;
    assert!(
        warm < cold / 3,
        "未变化的地图不应每次重新解析和校验：首次 {cold:?}，热请求 {warm:?}"
    );

    let town = root.join("towns/test-town");
    fs::write(
        town.join("world.json"),
        r#"{"world":{"minutes":2880},"population":{"residents":{}}}"#,
    )
    .unwrap();
    assert_eq!(storage.list().unwrap()[0]["progress"]["day"], 3);
    manager::storage::write_json(
        &town.join("creation.json"),
        &json!({"description":"更新的说明"}),
    )
    .unwrap();
    assert_eq!(storage.list().unwrap()[0]["description"], "更新的说明");
    fs::write(town.join("map.json"), "{}").unwrap();
    assert_eq!(
        storage.list().unwrap()[0]["available"],
        false,
        "缓存不能掩盖地图损坏"
    );
    fs::write(
        town.join("map.json"),
        serde_json::to_vec(&document).unwrap(),
    )
    .unwrap();
    assert_eq!(storage.list().unwrap()[0]["available"], true);
    storage.remove("test-town", false).unwrap();
    assert!(storage.list().unwrap().is_empty());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn server_rejects_the_eleventh_world_but_repeated_save_still_succeeds() {
    let root = temp_root("worlds");
    let storage = manager::storage::Storage::new(root.clone(), root.join("app"));
    let document = repo_map();
    let zones = root.join("towns");

    // 先放 9 个有效世界，外加隐藏目录、非法编号和坏地图：后三者不算有效世界
    for i in 0..9 {
        storage
            .create(
                &format!("town-{i}"),
                &document,
                &json!({ "origin": "test" }),
                None,
            )
            .unwrap();
    }
    fs::create_dir_all(zones.join(".hidden-town")).unwrap();
    fs::copy(repo_map_path(), zones.join(".hidden-town/map.json")).unwrap();
    fs::create_dir_all(zones.join("Bad_ID")).unwrap();
    fs::copy(repo_map_path(), zones.join("Bad_ID/map.json")).unwrap();
    fs::create_dir_all(zones.join("broken-town")).unwrap();
    fs::write(zones.join("broken-town/map.json"), "{}").unwrap();

    // 第 10 个有效世界可以创建
    storage
        .create("town-9", &document, &json!({ "origin": "test" }), None)
        .unwrap();
    let listed = storage.list().unwrap();
    assert_eq!(
        listed
            .iter()
            .filter(|town| town["available"] == true)
            .count(),
        10
    );

    // 第 11 个被拒，且不留下半个小镇或临时目录
    let err = storage
        .create("town-10", &document, &json!({ "origin": "test" }), None)
        .expect_err("超过 10 个世界应被拒绝");
    assert_eq!(err.status, 400, "{}", err.message);
    assert!(err.message.contains("10"), "{}", err.message);
    assert!(!zones.join("town-10").exists());
    assert!(fs::read_dir(&zones)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .all(|entry| !entry.file_name().to_string_lossy().starts_with(".saving-")));

    // 满员时重复保存已有的同一个世界（相同地图）仍然成功
    storage
        .create("town-0", &document, &json!({ "origin": "test" }), None)
        .unwrap();

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn world_rejects_the_seventh_member_but_rejoining_still_succeeds() {
    let manager = admin_manager("capacity-members");
    let admin = admin_login(&manager);
    // 6 名普通玩家依次加入都成功
    let (code, players) = six_members(&manager, &admin);

    // 第 7 名被拒，文案说明 6 人上限
    let (seventh, _) = register_player(
        &manager,
        &new_code(&manager, &admin),
        "player7",
        "player-pass-6",
    );
    let (status, body) = join(&manager, &seventh, &code);
    assert_eq!(status, 400, "{body}");
    let error = body["error"].as_str().unwrap_or_default();
    assert!(error.contains("满"), "{body}");
    assert!(error.contains('6'), "{body}");

    // 管理员加入同样受上限约束，没有特权绕过
    let (status, body) = join(&manager, &admin, &code);
    assert_eq!(status, 400, "{body}");

    // 已在世界里的玩家重复加入仍成功
    let (status, body) = join(&manager, &players[0].0, &code);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["world_id"], TOWN);
}

#[test]
fn owner_assignment_respects_the_member_limit() {
    let manager = admin_manager("capacity-owner");
    let admin = admin_login(&manager);
    let (_code, players) = six_members(&manager, &admin);
    let (_, outsider_id) = register_player(
        &manager,
        &new_code(&manager, &admin),
        "outsider",
        "player-pass-6",
    );

    // 满员时不能把非成员指派成房主
    let (status, body) = call(
        &manager,
        "POST",
        &format!("/api/admin/towns/{TOWN}/owner"),
        &json!({ "user_id": outsider_id }),
        Some(&admin),
    );
    assert_eq!(status, 400, "{body}");
    let error = body["error"].as_str().unwrap_or_default();
    assert!(error.contains("满"), "{body}");
    assert!(error.contains('6'), "{body}");

    // 指派已有成员为房主成功，成员数仍是 6
    let (status, body) = call(
        &manager,
        "POST",
        &format!("/api/admin/towns/{TOWN}/owner"),
        &json!({ "user_id": players[0].1 }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    let (status, body) = call(
        &manager,
        "GET",
        &format!("/api/towns/{TOWN}/members"),
        &json!({}),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["owner"], players[0].1.as_str());
    assert_eq!(body["members"].as_array().unwrap().len(), 6);
}
