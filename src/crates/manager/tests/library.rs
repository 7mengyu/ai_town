//! 角色库（T3.1）：管理员通过 HTTP 维护共用的村民模板，存储与校验沿用 host::library。
//! 真实进程、临时目录，不启动世界、不读用户数据和密钥。
mod common;

use common::Manager;
use serde_json::{json, Value};
use std::fs;

const ADMIN: &str = "admin";
const ADMIN_PASS: &str = "admin-pass-123";
const ADMIN_ENV: [(&str, &str); 2] = [
    ("TOWN_ADMIN_USER", ADMIN),
    ("TOWN_ADMIN_PASSWORD", ADMIN_PASS),
];

fn admin_manager(name: &str) -> Manager {
    Manager::start_env(name, json!({}), &ADMIN_ENV)
}

/// 固定回复模式：生成角色不连模型，走 host::library::mock_generated
fn mock_admin_manager(name: &str) -> Manager {
    Manager::start_env_flags(name, json!({}), &ADMIN_ENV, &["--mock-llm"])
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

/// 环境变量管理员登录，返回会话 Cookie
fn admin_login(manager: &Manager) -> String {
    let (status, body, cookie) = login(manager, ADMIN, ADMIN_PASS);
    assert_eq!(status, 200, "{body}");
    cookie.expect("登录应签发会话 Cookie")
}

fn new_code(manager: &Manager, admin: &str) -> String {
    let (status, body) = call(manager, "POST", "/api/admin/codes", &json!({}), Some(admin));
    assert_eq!(status, 200, "{body}");
    body["code"].as_str().unwrap().to_owned()
}

fn register_player(manager: &Manager, code: &str, nickname: &str, password: &str) -> String {
    let response = raw_call(
        manager,
        "POST",
        "/api/auth/register",
        &json!({ "code": code, "nickname": nickname, "password": password }),
        None,
    );
    assert_eq!(response[9..12].parse::<u16>().unwrap(), 200, "{response}");
    session_cookie(&response).expect("注册应签发会话 Cookie")
}

fn fields(name: &str) -> Value {
    json!({ "name": name, "intro": "刚到小镇的人", "tags": ["测试"] })
}

fn builtin_template(id: &str, name: &str) -> Value {
    json!({
        "template_id": id,
        "version": 1,
        "builtin": true,
        "archived": false,
        "fields": fields(name),
    })
}

fn listed(manager: &Manager, admin: &str) -> Vec<Value> {
    let (status, body) = call(
        manager,
        "GET",
        "/api/admin/library",
        &json!({}),
        Some(admin),
    );
    assert_eq!(status, 200, "{body}");
    body["templates"].as_array().cloned().unwrap_or_default()
}

#[test]
fn lists_builtin_templates_added_after_start() {
    let manager = admin_manager("library-list");
    let admin = admin_login(&manager);

    // 内置模板目录在 <应用数据>/config/resident-library；每次请求都重新加载，启动后放进去也看得见
    let dir = manager.dir.join("app/config/resident-library");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("builtin_a.json"),
        builtin_template("builtin_a", "B角色").to_string(),
    )
    .unwrap();
    fs::write(
        dir.join("builtin_b.json"),
        builtin_template("builtin_b", "A角色").to_string(),
    )
    .unwrap();

    let templates = listed(&manager, &admin);
    let names: Vec<&str> = templates
        .iter()
        .map(|t| t["fields"]["name"].as_str().unwrap())
        .collect();
    // 按姓名再按编号排序，不按文件名或编号
    assert_eq!(names, ["A角色", "B角色"]);
    assert!(templates.iter().all(|t| t["builtin"] == true));
}

#[test]
fn creates_updates_and_rejects_stale_versions() {
    let manager = admin_manager("library-save");
    let admin = admin_login(&manager);

    let (status, body) = call(
        &manager,
        "POST",
        "/api/admin/library",
        &json!({ "fields": fields("新角色") }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    let template = &body["template"];
    let id = template["template_id"].as_str().unwrap().to_owned();
    assert_eq!(template["version"], 1);
    assert_eq!(template["builtin"], false);
    assert_eq!(template["archived"], false);
    // 自定义模板落在用户目录的共用村民库里
    assert!(manager
        .dir
        .join("home/resident-library/templates")
        .join(format!("{id}.json"))
        .exists());

    let (status, body) = call(
        &manager,
        "GET",
        &format!("/api/admin/library/{id}"),
        &json!({}),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["template"]["template_id"], id.as_str());
    let persona = body["persona"].as_str().unwrap();
    assert!(!persona.is_empty());
    assert!(persona.contains("新角色"), "{persona}");

    // 带 template_id 与 expected_version 修改，版本加一
    let (status, body) = call(
        &manager,
        "POST",
        "/api/admin/library",
        &json!({
            "template_id": id.as_str(),
            "expected_version": 1,
            "fields": fields("改过的名字"),
        }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["template"]["version"], 2);
    assert_eq!(body["template"]["fields"]["name"], "改过的名字");

    // 过期版本被拒，存储的版本不变
    let (status, body) = call(
        &manager,
        "POST",
        "/api/admin/library",
        &json!({
            "template_id": id.as_str(),
            "expected_version": 1,
            "fields": fields("落后的一版"),
        }),
        Some(&admin),
    );
    assert_ne!(status, 200, "{body}");
    assert!(body["error"].as_str().is_some_and(|e| !e.is_empty()));

    let (status, body) = call(
        &manager,
        "GET",
        &format!("/api/admin/library/{id}"),
        &json!({}),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["template"]["version"], 2);
    assert_eq!(body["template"]["fields"]["name"], "改过的名字");
}

#[test]
fn rejects_invalid_fields_without_saving() {
    let manager = admin_manager("library-validate");
    let admin = admin_login(&manager);

    for name in [String::new(), "超".repeat(21)] {
        let (status, body) = call(
            &manager,
            "POST",
            "/api/admin/library",
            &json!({ "fields": fields(&name) }),
            Some(&admin),
        );
        assert_eq!(status, 400, "姓名 {name} 应被拒绝：{body}");
        assert_eq!(body["error"], "姓名须为 1–20 个字符");
    }

    // 被拒的模板没有存下来
    assert!(listed(&manager, &admin).is_empty());
}

#[test]
fn archive_keeps_template_listed_and_can_restore() {
    let manager = admin_manager("library-archive");
    let admin = admin_login(&manager);

    let (status, body) = call(
        &manager,
        "POST",
        "/api/admin/library",
        &json!({ "fields": fields("待归档") }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    let id = body["template"]["template_id"].as_str().unwrap().to_owned();

    let (status, body) = call(
        &manager,
        "POST",
        &format!("/api/admin/library/{id}/archive"),
        &json!({ "expected_version": 1, "archived": true }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["template"]["archived"], true);
    assert_eq!(body["template"]["version"], 2);

    // 归档后仍在列表里，管理员可以恢复
    let archived = listed(&manager, &admin)
        .into_iter()
        .find(|t| t["template_id"] == id.as_str())
        .expect("归档的模板仍应出现在列表里");
    assert_eq!(archived["archived"], true);

    let (status, body) = call(
        &manager,
        "POST",
        &format!("/api/admin/library/{id}/archive"),
        &json!({ "expected_version": 2, "archived": false }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["template"]["archived"], false);
    assert_eq!(body["template"]["version"], 3);

    let restored = listed(&manager, &admin)
        .into_iter()
        .find(|t| t["template_id"] == id.as_str())
        .expect("恢复的模板仍在列表里");
    assert_eq!(restored["archived"], false);
}

#[test]
fn generates_fields_with_mock_and_saves_them() {
    let manager = mock_admin_manager("library-generate");
    let admin = admin_login(&manager);

    let (status, body) = call(
        &manager,
        "POST",
        "/api/admin/library/generate",
        &json!({ "brief": "一个爱种花、说话慢吞吞的邮差" }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    let fields = &body["fields"];
    let name = fields["name"].as_str().unwrap_or_default();
    assert!(!name.is_empty(), "{fields}");
    assert!(
        fields["intro"].as_str().is_some_and(|i| !i.is_empty()),
        "{fields}"
    );

    // 生成只填表，不保存
    assert!(listed(&manager, &admin).is_empty());

    // 管理员微调后走原来的保存接口
    let (status, body) = call(
        &manager,
        "POST",
        "/api/admin/library",
        &json!({ "fields": fields }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    let template_id = body["template"]["template_id"].as_str().unwrap().to_owned();
    assert_eq!(body["template"]["fields"]["name"], name);
    assert!(listed(&manager, &admin)
        .iter()
        .any(|t| t["template_id"] == template_id.as_str()));
}

#[test]
fn rejects_empty_or_too_long_briefs_without_saving() {
    let manager = mock_admin_manager("library-generate-limit");
    let admin = admin_login(&manager);

    for brief in [String::new(), "   ".into(), "长".repeat(301)] {
        let (status, body) = call(
            &manager,
            "POST",
            "/api/admin/library/generate",
            &json!({ "brief": brief }),
            Some(&admin),
        );
        assert_eq!(status, 400, "描述「{brief}」应被拒绝：{body}");
        assert!(body["error"].as_str().is_some_and(|e| !e.is_empty()));
    }

    assert!(listed(&manager, &admin).is_empty());
}

#[test]
fn mock_generation_does_not_need_app_config() {
    let manager = mock_admin_manager("library-generate-config");
    let admin = admin_login(&manager);
    // 固定回复模式不读用户目录里的应用配置，删掉后照样能生成
    fs::remove_file(manager.dir.join("home/config/application.json")).unwrap();

    let (status, body) = call(
        &manager,
        "POST",
        "/api/admin/library/generate",
        &json!({ "brief": "一个爱种花的邮差" }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    assert!(!body["fields"]["name"]
        .as_str()
        .unwrap_or_default()
        .is_empty());
}

#[test]
fn get_generate_is_not_a_template_lookup() {
    let manager = mock_admin_manager("library-generate-get");
    let admin = admin_login(&manager);

    let (status, body) = call(
        &manager,
        "GET",
        "/api/admin/library/generate",
        &json!({}),
        Some(&admin),
    );
    assert_eq!(status, 404, "{body}");
    assert_eq!(body["error"], "操作不存在");
}

#[test]
fn only_admins_reach_the_library() {
    let manager = admin_manager("library-perm");
    let admin = admin_login(&manager);
    let code = new_code(&manager, &admin);
    let player = register_player(&manager, &code, "libraryplayer", "player-pass-1");

    for (method, path, body) in [
        ("GET", "/api/admin/library", json!({})),
        (
            "POST",
            "/api/admin/library",
            json!({ "fields": fields("玩家建的") }),
        ),
        (
            "POST",
            "/api/admin/library/generate",
            json!({ "brief": "玩家要生成的角色" }),
        ),
    ] {
        let (status, _) = call(&manager, method, path, &body, Some(&player));
        assert_eq!(status, 403, "普通玩家 {method} {path}");
        let (status, _) = call(&manager, method, path, &body, None);
        assert_eq!(status, 401, "未登录 {method} {path}");
    }

    // 玩家的请求没有建出模板
    assert!(listed(&manager, &admin).is_empty());
}
