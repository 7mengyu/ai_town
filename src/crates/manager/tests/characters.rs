//! 新建角色进世界（T3.3）：管理服务从角色库挑模板，向运行中的世界新建居民并绑定到玩家。
//! 真实管理服务与测试假世界进程、临时目录，不启动模拟、不读用户数据和密钥。
mod common;

use common::{Manager, SECRET};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

const ADMIN: &str = "admin";
const ADMIN_PASS: &str = "admin-pass-123";
const ADMIN_ENV: [(&str, &str); 2] = [
    ("TOWN_ADMIN_USER", ADMIN),
    ("TOWN_ADMIN_PASSWORD", ADMIN_PASS),
];
/// 夹具会把随应用发的内置小镇放进临时目录，直接用它
const TOWN: &str = "default-town";

fn fake_host() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_fake-host"))
}

fn admin_manager(name: &str) -> Manager {
    Manager::start_env_host(name, json!({}), &ADMIN_ENV, Some(fake_host()))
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

fn admin_login(manager: &Manager) -> (String, String) {
    let (status, body, cookie) = login(manager, ADMIN, ADMIN_PASS);
    assert_eq!(status, 200, "{body}");
    let cookie = cookie.expect("登录应签发会话 Cookie");
    let (status, me) = call(manager, "GET", "/api/auth/me", &json!({}), Some(&cookie));
    assert_eq!(status, 200, "{me}");
    (cookie, me["id"].as_str().unwrap().to_owned())
}

fn new_code(manager: &Manager, admin: &str) -> String {
    let (status, body) = call(manager, "POST", "/api/admin/codes", &json!({}), Some(admin));
    assert_eq!(status, 200, "{body}");
    body["code"].as_str().unwrap().to_owned()
}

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

fn invite_code(manager: &Manager, admin: &str) -> String {
    let (status, body) = call(
        manager,
        "GET",
        &format!("/api/towns/{TOWN}/invite"),
        &json!({}),
        Some(admin),
    );
    assert_eq!(status, 200, "{body}");
    body["code"].as_str().unwrap().to_owned()
}

fn join_town(manager: &Manager, user: &str, code: &str) {
    let (status, body) = call(
        manager,
        "POST",
        "/api/worlds/join",
        &json!({ "code": code }),
        Some(user),
    );
    assert_eq!(status, 200, "{body}");
}

/// 一名已加入世界的普通玩家。
fn member(manager: &Manager, admin: &str, code: &str, name: &str) -> (String, String) {
    let (user, id) = register_player(
        manager,
        &new_code(manager, admin),
        name,
        &format!("{name}-pass-1"),
    );
    join_town(manager, &user, code);
    (user, id)
}

fn template(id: &str, name: &str) -> Value {
    json!({
        "template_id": id,
        "version": 1,
        "builtin": true,
        "archived": false,
        "fields": { "name": name, "intro": "刚到小镇的人", "tags": ["测试"] },
    })
}

/// 内置村民模板目录在 <应用数据>/config/resident-library；管理服务每次请求都重新加载。
fn write_templates(manager: &Manager) {
    let dir = manager.dir.join("app/config/resident-library");
    fs::create_dir_all(&dir).unwrap();
    for (id, name) in [
        ("tpl_alpha", "Alpha"),
        ("tpl_beta", "Beta"),
        ("tpl_gamma", "Gamma"),
    ] {
        fs::write(
            dir.join(format!("{id}.json")),
            template(id, name).to_string(),
        )
        .unwrap();
    }
}

fn archive(manager: &Manager, admin: &str, id: &str) {
    let (status, body) = call(
        manager,
        "POST",
        &format!("/api/admin/library/{id}/archive"),
        &json!({ "expected_version": 1, "archived": true }),
        Some(admin),
    );
    assert_eq!(status, 200, "{body}");
}

fn open_world(manager: &Manager, user: &str) {
    let (status, body) = call(
        manager,
        "POST",
        &format!("/api/towns/{TOWN}/open"),
        &json!({}),
        Some(user),
    );
    assert_eq!(status, 200, "{body}");
}

fn close_world(manager: &Manager, user: &str) {
    let (status, body) = call(
        manager,
        "POST",
        &format!("/api/towns/{TOWN}/close"),
        &json!({}),
        Some(user),
    );
    assert_eq!(status, 200, "{body}");
}

fn characters(manager: &Manager, user: &str) -> (u16, Value) {
    call(
        manager,
        "GET",
        &format!("/api/towns/{TOWN}/characters"),
        &json!({}),
        Some(user),
    )
}

fn create_character(manager: &Manager, user: &str, body: Value) -> (u16, Value) {
    call(
        manager,
        "POST",
        &format!("/api/towns/{TOWN}/characters"),
        &body,
        Some(user),
    )
}

fn names(listed: &Value) -> Vec<String> {
    listed["templates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_owned())
        .collect()
}

fn binding_path(manager: &Manager) -> PathBuf {
    manager
        .dir
        .join("home/towns")
        .join(TOWN)
        .join("characters.json")
}

fn bindings(manager: &Manager) -> Value {
    let file: Value =
        serde_json::from_str(&fs::read_to_string(binding_path(manager)).unwrap()).unwrap();
    file["characters"].clone()
}

/// 直接把绑定改成指定的居民编号，模拟角色死亡或从世界里消失。
fn set_bound_resident(manager: &Manager, resident: &str) {
    let mut file: Value =
        serde_json::from_str(&fs::read_to_string(binding_path(manager)).unwrap()).unwrap();
    file["characters"][0]["resident_id"] = json!(resident);
    fs::write(binding_path(manager), file.to_string()).unwrap();
}

#[test]
fn players_create_one_character_from_the_library() {
    let manager = admin_manager("characters-flow");
    write_templates(&manager);
    let (admin, _) = admin_login(&manager);
    let code = invite_code(&manager, &admin);
    let (player, player_id) = member(&manager, &admin, &code, "xiaomei");
    let outsider = register_player(
        &manager,
        &new_code(&manager, &admin),
        "xiaolan",
        "xiaolan-pass-1",
    )
    .0;
    open_world(&manager, &admin);
    archive(&manager, &admin, "tpl_gamma");

    // 还没选角色：绑定为空，列表是未归档且不在世界里的模板。
    let (status, body) = characters(&manager, &player);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["binding"], Value::Null, "{body}");
    assert_eq!(names(&body), ["Alpha", "Beta"], "{body}");

    // 新建角色：绑定到玩家，世界里的模板从此不再可选。
    let (status, body) = create_character(
        &manager,
        &player,
        json!({ "template_id": "tpl_alpha", "template_version": 1, "name": "小明" }),
    );
    assert_eq!(status, 200, "{body}");
    let binding = body["binding"].clone();
    assert_eq!(binding["user"], player_id.as_str());
    assert_eq!(binding["template_id"], "tpl_alpha");
    assert_eq!(binding["name"], "小明");
    assert_eq!(binding["resident_id"], "resident-1");

    let (status, body) = characters(&manager, &player);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["binding"]["resident_id"], "resident-1");
    assert_eq!(names(&body), ["Beta"], "{body}");

    // 每人一个新建角色：再建被拒。
    let (status, body) = create_character(
        &manager,
        &player,
        json!({ "template_id": "tpl_beta", "template_version": 1 }),
    );
    assert_eq!(status, 409, "{body}");
    assert!(
        body["error"]
            .as_str()
            .unwrap_or_default()
            .contains("已经有角色"),
        "{body}"
    );

    // 版本不符、已归档、模板不存在。
    let (second, _) = member(&manager, &admin, &code, "xiaoyu");
    let (status, body) = create_character(
        &manager,
        &second,
        json!({ "template_id": "tpl_beta", "template_version": 99 }),
    );
    assert_eq!(status, 409, "{body}");
    assert!(
        body["error"].as_str().unwrap_or_default().contains("刷新"),
        "{body}"
    );
    let (status, body) = create_character(
        &manager,
        &second,
        json!({ "template_id": "tpl_gamma", "template_version": 1 }),
    );
    assert_eq!(status, 409, "{body}");
    let (status, body) = create_character(
        &manager,
        &second,
        json!({ "template_id": "missing", "template_version": 1 }),
    );
    assert_eq!(status, 404, "{body}");

    // 没加入世界的玩家看不了角色选择。
    let (status, body) = characters(&manager, &outsider);
    assert_eq!(status, 403, "{body}");
}

#[test]
fn a_joined_template_cannot_be_taken_by_another_player() {
    let manager = admin_manager("characters-taken");
    write_templates(&manager);
    let (admin, _) = admin_login(&manager);
    let code = invite_code(&manager, &admin);
    let (player_a, player_a_id) = member(&manager, &admin, &code, "xiaomei");
    let (player_b, _) = member(&manager, &admin, &code, "xiaolan");
    open_world(&manager, &admin);

    let (status, body) = create_character(
        &manager,
        &player_a,
        json!({ "template_id": "tpl_alpha", "template_version": 1 }),
    );
    assert_eq!(status, 200, "{body}");

    // 同一个模板已经在这个世界里：在发给世界之前就按人口拒绝，B 不产生绑定。
    let (status, body) = create_character(
        &manager,
        &player_b,
        json!({ "template_id": "tpl_alpha", "template_version": 1 }),
    );
    assert_eq!(status, 409, "{body}");
    assert!(
        body["error"]
            .as_str()
            .unwrap_or_default()
            .contains("已经在世界里"),
        "{body}"
    );
    let (status, body) = characters(&manager, &player_b);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["binding"], Value::Null, "{body}");

    let path = manager
        .dir
        .join("home/towns")
        .join(TOWN)
        .join("characters.json");
    let file: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let entries = file["characters"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "{file}");
    assert_eq!(entries[0]["user"], player_a_id.as_str(), "{file}");
}

#[test]
fn characters_need_a_running_world() {
    let manager = admin_manager("characters-not-running");
    write_templates(&manager);
    let (admin, _) = admin_login(&manager);
    let code = invite_code(&manager, &admin);
    let (player, _) = member(&manager, &admin, &code, "xiaomei");

    // 世界没开：不隐式开镇，直接让玩家先进入。
    let (status, body) = characters(&manager, &player);
    assert_eq!(status, 409, "{body}");
    assert!(
        body["error"]
            .as_str()
            .unwrap_or_default()
            .contains("请先进入小镇"),
        "{body}"
    );

    open_world(&manager, &admin);
    let (status, body) = characters(&manager, &player);
    assert_eq!(status, 200, "{body}");
    close_world(&manager, &admin);
}

/// 每人一个新建角色：活着时不能再建；角色死亡或不在世界里时自动释放，可以重新选。
#[test]
fn a_dead_or_missing_resident_releases_the_binding_and_allows_a_new_character() {
    let manager = admin_manager("characters-dead");
    write_templates(&manager);
    let (admin, _) = admin_login(&manager);
    let code = invite_code(&manager, &admin);
    let (player, _) = member(&manager, &admin, &code, "xiaomei");
    open_world(&manager, &admin);

    let (status, body) = create_character(
        &manager,
        &player,
        json!({ "template_id": "tpl_alpha", "template_version": 1 }),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["binding"]["resident_id"], "resident-1", "{body}");

    // 已有角色还活着：再建被拒，文件里仍只有一条绑定。
    let (status, body) = create_character(
        &manager,
        &player,
        json!({ "template_id": "tpl_beta", "template_version": 1 }),
    );
    assert_eq!(status, 409, "{body}");
    assert!(
        body["error"]
            .as_str()
            .unwrap_or_default()
            .contains("已经有角色"),
        "{body}"
    );
    let entries = bindings(&manager);
    assert_eq!(entries.as_array().unwrap().len(), 1, "{entries}");

    // 角色死亡（假世界按 dead- 前缀回报）：GET 释放绑定并给出当前可选角色。
    set_bound_resident(&manager, "dead-7");
    let (status, body) = characters(&manager, &player);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["binding"], Value::Null, "{body}");
    assert!(names(&body).contains(&"Beta".to_owned()), "{body}");
    assert_eq!(bindings(&manager), json!([]));

    // 死亡后可以重新新建，绑定指向新的居民。
    let (status, body) = create_character(
        &manager,
        &player,
        json!({ "template_id": "tpl_beta", "template_version": 1 }),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["binding"]["resident_id"], "resident-2", "{body}");

    // 居民不在世界里（exists: false）同样释放，随后可以再建。
    set_bound_resident(&manager, "gone-9");
    let (status, body) = characters(&manager, &player);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["binding"], Value::Null, "{body}");
    assert_eq!(bindings(&manager), json!([]));
    let (status, body) = create_character(
        &manager,
        &player,
        json!({ "template_id": "tpl_gamma", "template_version": 1 }),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["binding"]["resident_id"], "resident-3", "{body}");
}

#[test]
fn deleting_an_account_releases_its_character_binding() {
    let manager = admin_manager("characters-delete");
    write_templates(&manager);
    let (admin, _) = admin_login(&manager);
    let code = invite_code(&manager, &admin);
    let (player, player_id) = member(&manager, &admin, &code, "xiaomei");
    open_world(&manager, &admin);

    // 不填名字时取模板姓名。
    let (status, body) = create_character(
        &manager,
        &player,
        json!({ "template_id": "tpl_alpha", "template_version": 1 }),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["binding"]["name"], "Alpha", "{body}");

    let (status, body) = call(
        &manager,
        "DELETE",
        &format!("/api/admin/users/{player_id}"),
        &json!({}),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");

    // 绑定落盘在 towns/<id>/characters.json；删号后清空，居民本身留在世界。
    let path = manager
        .dir
        .join("home/towns")
        .join(TOWN)
        .join("characters.json");
    let file: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(file["characters"], json!([]), "{file}");
}
