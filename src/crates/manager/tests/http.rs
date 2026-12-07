//! 手机上同一台设备的其他应用也连得到这个本机端口：小镇接口要会话 Cookie，写操作要应用自己的请求头，
//! 静态文件读不出前端目录以外的东西。建镇时网页交上来的地图要过 host 的校验才能存成小镇。
//! 内置模型下到一半断网能接着下，核对不上的文件不会换掉在用的模型。
//! 真实进程、临时目录，不启动世界、不读用户数据和密钥。
mod common;

use common::{Manager, SECRET};
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[test]
fn town_api_needs_session_and_static_files_stay_in_web_dir() {
    let manager = admin_manager("http");
    let cookie = format!("Cookie: town_session={SECRET}\r\n");

    // 没有会话、口令不对、冒充别的站点：都拿不到小镇列表
    assert_eq!(manager.get("/api/towns", "").0, 403);
    assert_eq!(manager.get("/__session?k=wrong", "").0, 403);
    let (status, _) = manager.request(
        "GET /api/towns HTTP/1.1\r\nHost: evil.example\r\nCookie: town_session=test-session-secret\r\n",
        "",
    );
    assert_eq!(status, 403);

    // 应用壳用口令换到只给本站、脚本读不到的 Cookie
    let (status, response) = manager.get(&format!("/__session?k={SECRET}"), "");
    assert_eq!(status, 302);
    assert!(response.contains("HttpOnly; SameSite=Strict"), "{response}");
    // 应用会话还不够：没登录玩家身份时列表要 401
    assert_eq!(manager.get("/api/towns", &cookie).0, 401);
    let user = admin_login(&manager);
    let (status, response) = manager.get(
        "/api/towns",
        &format!("Cookie: town_session={SECRET}; town_user={user}\r\n"),
    );
    assert_eq!(status, 200, "{response}");
    // 随应用发的内置小镇第一次运行就都在
    for (id, _) in manager::storage::BUILTIN_TOWNS {
        assert!(response.contains(id), "{response}");
    }

    // 写操作还要应用自己的请求头：别的网页带不上，就发不出跨站请求
    let post = format!(
        "POST /api/towns/default-town/close HTTP/1.1\r\nHost: 127.0.0.1\r\n{cookie}Content-Type: text/plain\r\n"
    );
    assert_eq!(manager.request(&post, "{}").0, 403);

    // 未登录时首页重定向到登录页
    assert_eq!(manager.get("/", "").0, 302);
    // 登录页、静态文件公开
    assert_eq!(manager.get("/login.html", "").0, 200);
    assert_eq!(manager.get("/assets/app.js", "").0, 200);
    for path in [
        "/assets/../app/config/application.json",
        "/assets/..%2Fapp%2Fconfig%2Fapplication.json",
        "/assets/%2e%2e%2fhome%2fconfig%2fcredentials.json",
        "/home/config/credentials.json",
        "/config/application.json",
    ] {
        assert_eq!(manager.get(path, "").0, 404, "{path}");
    }
}

/// JSON 接口请求（无会话 Cookie），返回状态码与响应体；cookie 是登录拿到的 town_user 令牌
fn call(
    manager: &Manager,
    method: &str,
    path: &str,
    body: &serde_json::Value,
    cookie: Option<&str>,
) -> (u16, serde_json::Value) {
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

/// 带用户 Cookie、应用会话和应用请求头的任意请求，返回状态码与响应体
fn post(manager: &Manager, path: &str, body: &serde_json::Value) -> (u16, serde_json::Value) {
    let text = body.to_string();
    let (status, response) = manager.request(
        &format!(
            "POST /api/towns{path} HTTP/1.1\r\nHost: 127.0.0.1\r\nCookie: town_session={SECRET}\r\n\
             X-Town-Client: 1\r\nContent-Type: application/json\r\n"
        ),
        &text,
    );
    let json = response
        .split_once("\r\n\r\n")
        .and_then(|(_, b)| serde_json::from_str(b).ok())
        .unwrap_or_default();
    (status, json)
}

/// 带会话 Cookie、用户 Cookie 和应用请求头的 POST
fn post_user(
    manager: &Manager,
    path: &str,
    body: &serde_json::Value,
    user: &str,
) -> (u16, serde_json::Value) {
    let text = body.to_string();
    let (status, response) = manager.request(
        &format!(
            "POST /api/towns{path} HTTP/1.1\r\nHost: 127.0.0.1\r\n\
             Cookie: town_session={SECRET}; town_user={user}\r\n\
             X-Town-Client: 1\r\nContent-Type: application/json\r\n"
        ),
        &text,
    );
    let json = response
        .split_once("\r\n\r\n")
        .and_then(|(_, b)| serde_json::from_str(b).ok())
        .unwrap_or_default();
    (status, json)
}

const ADMIN: &str = "admin";
const ADMIN_PASS: &str = "admin-pass-123";
const ADMIN_ENV: [(&str, &str); 2] = [
    ("TOWN_ADMIN_USER", ADMIN),
    ("TOWN_ADMIN_PASSWORD", ADMIN_PASS),
];

/// 启动带管理员的 Manager
fn admin_manager(name: &str) -> Manager {
    Manager::start_env(name, serde_json::json!({}), &ADMIN_ENV)
}

/// JSON 接口响应体解析
fn body_of(response: &str) -> serde_json::Value {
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

/// 管理员登录，返回用户会话 Cookie
fn admin_login(manager: &Manager) -> String {
    let response = manager
        .request(
            "POST /api/auth/login HTTP/1.1\r\nHost: 127.0.0.1\r\n\
         X-Town-Client: 1\r\nContent-Type: application/json\r\n",
            &serde_json::json!({ "nickname": ADMIN, "password": ADMIN_PASS }).to_string(),
        )
        .1;
    assert_eq!(response[9..12].parse::<u16>().unwrap(), 200);
    session_cookie(&response).expect("登录应签发会话 Cookie")
}

/// 管理员生成注册码，返回 code 字符串
fn new_code(manager: &Manager, admin: &str) -> String {
    let head = format!(
        "POST /api/admin/codes HTTP/1.1\r\nHost: 127.0.0.1\r\n\
         X-Town-Client: 1\r\nContent-Type: application/json\r\n\
         Cookie: town_user={admin}\r\n"
    );
    let response = manager.request(&head, "{}").1;
    let status: u16 = response[9..12].parse().unwrap();
    let body = body_of(&response);
    assert_eq!(status, 200, "{body}");
    body["code"].as_str().unwrap().to_owned()
}

/// 注册玩家，返回用户会话 Cookie
fn register_player(manager: &Manager, code: &str, nickname: &str, password: &str) -> String {
    let response = manager
        .request(
            "POST /api/auth/register HTTP/1.1\r\nHost: 127.0.0.1\r\n\
         X-Town-Client: 1\r\nContent-Type: application/json\r\n",
            &serde_json::json!({ "code": code, "nickname": nickname, "password": password })
                .to_string(),
        )
        .1;
    assert_eq!(response[9..12].parse::<u16>().unwrap(), 200);
    session_cookie(&response).expect("注册应签发会话 Cookie")
}

#[test]
fn created_maps_are_validated_before_they_become_towns() {
    let manager = admin_manager("creation");
    let admin = admin_login(&manager);
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let map: serde_json::Value =
        serde_json::from_slice(&fs::read(repo.join("data/maps/2d-town/map.json")).unwrap())
            .unwrap();

    // 改过内容却没重新封摘要的地图：拒收，不留草稿
    let mut tampered = map.clone();
    tampered["name"] = "改过的小镇".into();
    let (status, _) = post_user(
        &manager,
        "/drafts",
        &serde_json::json!({ "document": tampered }),
        &admin,
    );
    assert_eq!(status, 400);

    // 完整的地图：校验通过，草稿版本就是它的内容摘要
    let (status, draft) = post_user(
        &manager,
        "/drafts",
        &serde_json::json!({ "document": map }),
        &admin,
    );
    assert_eq!(status, 200, "{draft}");
    assert_eq!(draft["version"], map["content_hash"]);

    // 版本对不上（页面拿着旧预览）：不保存。预览后改的名字随保存提交，只换名字、重算摘要
    let save = |version: &serde_json::Value| {
        post_user(
            &manager,
            "/save",
            &serde_json::json!({
                "draft_id": draft["id"],
                "request_id": "save-1",
                "expected_version": version,
                "name": "改过名的小镇",
                "creation": {
                    "description": "海边的小渔村，村口有一家小酒馆",
                    "worldview": "这里的人想靠海吃饭。",
                    "residents": ["在村口酒馆当老板娘的寡妇"],
                    "prefab": "battle-royale",
                },
            }),
            &admin,
        )
    };
    assert_eq!(save(&"旧版本".into()).0, 400);
    let (status, town) = save(&draft["version"]);
    assert_eq!(status, 200, "{town}");
    // 重复提交同一次保存：还是同一个小镇
    assert_eq!(save(&draft["version"]).1["id"], town["id"]);

    let (status, list) = manager.get(
        "/api/towns",
        &format!("Cookie: town_session={SECRET}; town_user={admin}\r\n"),
    );
    assert_eq!(status, 200);
    let id = town["id"].as_str().unwrap();
    assert!(list.contains(id), "{list}");
    // 一句话建镇的说明和小镇存在一起：列表简介是玩家那句话，条目里带着世界观建议和适合住进来的人
    assert!(list.contains("海边的小渔村，村口有一家小酒馆"), "{list}");
    assert!(list.contains("在村口酒馆当老板娘的寡妇"), "{list}");
    // 从预制小镇开的一局记着是哪个预制小镇，进镇时据此出开局设置
    assert!(list.contains(r#""prefab":"battle-royale""#), "{list}");
    let saved: serde_json::Value = serde_json::from_slice(
        &fs::read(manager.dir.join("home/towns").join(id).join("map.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(saved["name"], "改过名的小镇");
    assert_eq!(saved["content_hash"], host::maps::hash(&saved).as_str());
    assert_eq!(town["mapHash"], saved["content_hash"]);
    assert_eq!(saved["layout"], map["layout"]);
}

#[test]
fn only_admins_can_create_towns() {
    let manager = admin_manager("creation-perm");
    let admin = admin_login(&manager);
    let code = new_code(&manager, &admin);
    let player = register_player(&manager, &code, "xiaomei", "player-pass-1");
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let map: serde_json::Value =
        serde_json::from_slice(&fs::read(repo.join("data/maps/2d-town/map.json")).unwrap())
            .unwrap();

    // 非管理员调用建镇接口均被拒绝
    for (method, path, body) in [
        ("GET", "/api/towns/options", serde_json::json!({})),
        (
            "POST",
            "/api/towns/parse",
            serde_json::json!({ "description": "海边小村" }),
        ),
        (
            "POST",
            "/api/towns/drafts",
            serde_json::json!({ "document": map }),
        ),
        (
            "POST",
            "/api/towns/save",
            serde_json::json!({ "draft_id": "draft-none", "request_id": "r1", "expected_version": "v1", "name": "test" }),
        ),
    ] {
        let head = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n\
             Cookie: town_session={SECRET}; town_user={player}\r\n\
             X-Town-Client: 1\r\nContent-Type: application/json\r\n"
        );
        let response = manager.request(&head, &body.to_string()).1;
        let status: u16 = response[9..12].parse().unwrap();
        let body = body_of(&response);
        assert_eq!(status, 403, "{path}: {body}");
        assert_eq!(body["error"], "需要管理员权限", "{path}: {body}");
    }

    // 只有 town_session、没有 town_user 的请求也被拒绝（current() 返回 401）
    let (status, _) = post(&manager, "/drafts", &serde_json::json!({ "document": map }));
    assert_eq!(status, 401);

    // 管理员可以完整走通建镇：提交草稿并保存
    let (status, draft) = post_user(
        &manager,
        "/drafts",
        &serde_json::json!({ "document": map }),
        &admin,
    );
    assert_eq!(status, 200, "{draft}");
    let (status, town) = post_user(
        &manager,
        "/save",
        &serde_json::json!({
            "draft_id": draft["id"],
            "request_id": "admin-save",
            "expected_version": draft["version"],
            "name": "管理员建的小镇",
            "creation": {
                "description": "管理员亲自创建的小镇",
            },
        }),
        &admin,
    );
    assert_eq!(status, 200, "{town}");
    assert!(town["id"]
        .as_str()
        .is_some_and(|id| id.starts_with("town-")));
}

/// 带用户 Cookie、应用会话和应用请求头的任意请求，返回状态码与响应体
fn call_path(
    manager: &Manager,
    method: &str,
    path: &str,
    body: &serde_json::Value,
    user: &str,
) -> (u16, serde_json::Value) {
    let head = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n\
         Cookie: town_session={SECRET}; town_user={user}\r\n\
         X-Town-Client: 1\r\nContent-Type: application/json\r\n"
    );
    let (status, response) = manager.request(&head, &body.to_string());
    (status, body_of(&response))
}

fn me(manager: &Manager, user: &str) -> serde_json::Value {
    let (status, response) = manager.get("/api/auth/me", &format!("Cookie: town_user={user}\r\n"));
    assert_eq!(status, 200, "{response}");
    body_of(&response)
}

#[test]
fn saved_worlds_get_the_admin_as_default_owner() {
    let manager = admin_manager("creation-owner");
    let admin = admin_login(&manager);
    let admin_id = me(&manager, &admin)["id"].as_str().unwrap().to_owned();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let map: serde_json::Value =
        serde_json::from_slice(&fs::read(repo.join("data/maps/2d-town/map.json")).unwrap())
            .unwrap();
    let (status, draft) = post_user(
        &manager,
        "/drafts",
        &serde_json::json!({ "document": map }),
        &admin,
    );
    assert_eq!(status, 200, "{draft}");
    let save = || {
        post_user(
            &manager,
            "/save",
            &serde_json::json!({
                "draft_id": draft["id"],
                "request_id": "save-owner",
                "expected_version": draft["version"],
                "name": "管理员的小镇",
            }),
            &admin,
        )
    };
    let (status, town) = save();
    assert_eq!(status, 200, "{town}");
    let id = town["id"].as_str().unwrap().to_owned();

    // 列表里房主是保存的管理员，本人能管理
    let cookie = format!("Cookie: town_session={SECRET}; town_user={admin}\r\n");
    let (status, response) = manager.get("/api/towns", &cookie);
    assert_eq!(status, 200);
    let list = body_of(&response);
    let entry = list["towns"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == id.as_str())
        .unwrap();
    assert_eq!(entry["owner"], admin_id.as_str(), "{list}");
    assert_eq!(entry["canManage"], true, "{list}");

    // 保存成功同时生成了邀请码
    let (status, response) = manager.get(&format!("/api/towns/{id}/invite"), &cookie);
    assert_eq!(status, 200, "{response}");
    let code = body_of(&response)["code"].as_str().unwrap().to_owned();
    assert!(!code.is_empty(), "{response}");

    // 普通玩家加入后看到世界的房主是管理员，但自己不能管理
    let player = register_player(
        &manager,
        &new_code(&manager, &admin),
        "xiaomei",
        "player-pass-1",
    );
    let player_id = me(&manager, &player)["id"].as_str().unwrap().to_owned();
    let (status, body) = call_path(
        &manager,
        "POST",
        "/api/worlds/join",
        &serde_json::json!({ "code": code }),
        &player,
    );
    assert_eq!(status, 200, "{body}");
    let player_cookie = format!("Cookie: town_session={SECRET}; town_user={player}\r\n");
    let (status, response) = manager.get("/api/towns", &player_cookie);
    assert_eq!(status, 200);
    let list = body_of(&response);
    let entry = list["towns"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == id.as_str())
        .unwrap();
    assert_eq!(entry["owner"], admin_id.as_str(), "{list}");
    assert_eq!(entry["canManage"], false, "{list}");

    // 指派别人当房主后，重复保存不会把房主改回管理员
    let (status, body) = call_path(
        &manager,
        "POST",
        &format!("/api/admin/towns/{id}/owner"),
        &serde_json::json!({ "user_id": player_id }),
        &admin,
    );
    assert_eq!(status, 200, "{body}");
    let (status, town) = save();
    assert_eq!(status, 200, "{town}");
    let (status, response) = manager.get(&format!("/api/towns/{id}/members"), &cookie);
    assert_eq!(status, 200, "{response}");
    assert_eq!(body_of(&response)["owner"], player_id.as_str());
}

#[test]
fn model_settings_are_admin_only() {
    let manager = admin_manager("model-settings-perm");
    let admin = admin_login(&manager);
    let player = register_player(
        &manager,
        &new_code(&manager, &admin),
        "xiaomei",
        "player-pass-1",
    );
    for (method, path) in [
        ("GET", "/api/towns/models"),
        ("POST", "/api/towns/models"),
        ("GET", "/api/towns/models/test"),
        ("POST", "/api/towns/models/test"),
        ("POST", "/api/towns/models/list"),
        ("GET", "/api/towns/builtin-model"),
        ("POST", "/api/towns/builtin-model"),
    ] {
        let (status, body) = call_path(&manager, method, path, &serde_json::json!({}), &player);
        assert_eq!(status, 403, "{method} {path}: {body}");
        assert_eq!(body["error"], "需要管理员权限", "{method} {path}: {body}");
    }

    // 管理员能到实际处理这一步（模型文件可能缺失，断言不是权限拒绝）
    for (method, path) in [
        ("GET", "/api/towns/models"),
        ("POST", "/api/towns/models"),
        ("POST", "/api/towns/models/test"),
        ("POST", "/api/towns/models/list"),
        ("GET", "/api/towns/builtin-model"),
        ("POST", "/api/towns/builtin-model"),
    ] {
        let (status, body) = call_path(&manager, method, path, &serde_json::json!({}), &admin);
        assert_ne!(status, 403, "{method} {path}: {body}");
    }
}

#[test]
fn town_model_list_uses_configured_service_and_saved_key_then_manual_choice() {
    let manager = admin_manager("town-model-list");
    let admin = admin_login(&manager);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let provider = serde_json::json!({
        "id": "deepseek", "name": "DeepSeek",
        "base_url": format!("http://{}/v1/", listener.local_addr().unwrap()),
    });
    let file = serde_json::json!({ "active": null, "providers": [provider],
        "keys": [{ "provider": "deepseek", "api_key": "fixture-secret-key" }] });
    assert_eq!(post_user(&manager, "/models", &file, &admin).0, 200);
    let service = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut request = String::new();
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if line == "\r\n" {
                break;
            }
            request.push_str(&line);
        }
        assert!(request.starts_with("GET /v1/models HTTP/1.1"), "{request}");
        assert!(request.contains("Authorization: Bearer fixture-secret-key"));
        let body = r#"{"object":"list","data":[{"id":"live-alpha"},{"id":"live-beta"},{"id":"live-alpha"}]}"#;
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
    });
    let (status, listed) = post_user(
        &manager,
        "/models/list",
        &serde_json::json!({ "provider": provider }),
        &admin,
    );
    assert_eq!(status, 200, "{listed}");
    service.join().unwrap();
    assert_eq!(
        listed,
        serde_json::json!({ "models": ["live-alpha", "live-beta"] })
    );
    let cookie = format!("Cookie: town_session={SECRET}; town_user={admin}\r\n");
    let (_, response) = manager.get("/api/towns/models", &cookie);
    assert!(
        body_of(&response)["active"].is_null(),
        "读取列表不能自动选择模型"
    );
    let mut chosen = file;
    chosen["active"] = serde_json::json!({ "provider": "deepseek", "model": "live-beta" });
    chosen["keys"] = serde_json::json!([]);
    let (status, saved) = post_user(&manager, "/models", &chosen, &admin);
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["active"]["model"], "live-beta");
    assert!(!saved.to_string().contains("fixture-secret-key"));
    let (_, response) = manager.get("/api/towns/options", &cookie);
    assert_eq!(body_of(&response)["model"]["model"], "live-beta");
}

#[test]
fn model_list_reports_empty_or_invalid_responses_without_preset_fallback() {
    let manager = admin_manager("bad-model-list");
    let admin = admin_login(&manager);
    let source = Source::start();
    let provider = serde_json::json!({ "id": "deepseek", "name": "DeepSeek",
        "base_url": format!("http://127.0.0.1:{}", source.port) });
    for body in [r#"{"data":[]}"#, r#"{"unexpected":true}"#, "not-json"] {
        source.put("/models", body.as_bytes().to_vec());
        let (status, result) = post_user(
            &manager,
            "/models/list",
            &serde_json::json!({ "provider": provider, "api_key": "temporary-fixture-key" }),
            &admin,
        );
        assert_eq!(status, 400, "{result}");
        assert!(!result.to_string().contains("temporary-fixture-key"));
    }
    let mut unsupported = provider;
    unsupported["id"] = "kimi".into();
    assert_eq!(
        post_user(
            &manager,
            "/models/list",
            &serde_json::json!({ "provider": unsupported }),
            &admin
        )
        .0,
        400
    );
}

/// 假的发布处：清单和模型文件，文件支持 Range。cut 打开时下一次整个模型文件的请求只给一半就断开，像网断了。
struct Source {
    port: u16,
    files: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    ranges: Arc<Mutex<Vec<String>>>,
    cut: Arc<AtomicBool>,
}

impl Source {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let source = Source {
            port,
            files: Default::default(),
            ranges: Default::default(),
            cut: Default::default(),
        };
        let (files, ranges, cut) = (
            source.files.clone(),
            source.ranges.clone(),
            source.cut.clone(),
        );
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                Self::answer(stream, &files, &ranges, &cut);
            }
        });
        source
    }

    fn answer(
        mut stream: TcpStream,
        files: &Mutex<HashMap<String, Vec<u8>>>,
        ranges: &Mutex<Vec<String>>,
        cut: &AtomicBool,
    ) {
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut first = String::new();
        reader.read_line(&mut first).unwrap();
        let path = first.split(' ').nth(1).unwrap_or_default().to_owned();
        let mut start = None;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                break;
            }
            if let Some(range) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                start = range.trim().trim_end_matches('-').parse::<usize>().ok();
                ranges.lock().unwrap().push(line.trim().to_owned());
            }
        }
        let Some(body) = files.lock().unwrap().get(&path).cloned() else {
            let _ = write!(
                stream,
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n"
            );
            return;
        };
        let _ = match start {
            Some(start) => write!(
                stream,
                "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{}/{}\r\nContent-Length: {}\r\n\r\n",
                body.len() - 1,
                body.len(),
                body.len() - start
            )
            .and_then(|()| stream.write_all(&body[start..])),
            None => write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n",
                body.len()
            )
            .and_then(|()| {
                let end = if path.ends_with(".gguf") && cut.swap(false, Ordering::SeqCst) {
                    body.len() / 2
                } else {
                    body.len()
                };
                stream.write_all(&body[..end])
            }),
        };
    }

    fn put(&self, path: &str, bytes: Vec<u8>) {
        self.files.lock().unwrap().insert(path.to_owned(), bytes);
    }
}

fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn version(date: &str, format: u32, bytes: &[u8]) -> serde_json::Value {
    serde_json::json!({
        "date": date, "format": format, "file": format!("{date}/model.gguf"),
        "size": bytes.len(), "sha256": sha256(bytes), "notes": format!("{date} 的版本"),
    })
}

/// 等到内置模型的状态满足条件，返回那一刻的状态
fn builtin_until(
    manager: &Manager,
    user: &str,
    done: impl Fn(&serde_json::Value) -> bool,
) -> serde_json::Value {
    let cookie = format!("Cookie: town_session={SECRET}; town_user={user}\r\n");
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let (_, response) = manager.get("/api/towns/builtin-model", &cookie);
        let status: serde_json::Value = response
            .split_once("\r\n\r\n")
            .and_then(|(_, b)| serde_json::from_str(b).ok())
            .unwrap_or_default();
        if done(&status) {
            return status;
        }
        assert!(
            Instant::now() < deadline,
            "内置模型一直没到预期的状态：{status}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn builtin_model_resumes_after_network_break_and_never_installs_a_bad_file() {
    let source = Source::start();
    // 几 MB，下载线程要读好多次；内容不重复，接错位置一定核对不上
    let first: Vec<u8> = (0..3_000_000u32)
        .map(|i| (i.wrapping_mul(2654435761) >> 13) as u8)
        .collect();
    source.put(
        "/manifest.json",
        serde_json::to_vec(&serde_json::json!({ "models": [
            version("2026-10-08", 1, &first),
            // 格式号更大的只提示要先更新游戏，不会下
            version("2026-11-02", 99, b"newer"),
        ]}))
        .unwrap(),
    );
    source.put("/2026-10-08/model.gguf", first.clone());
    source.cut.store(true, Ordering::SeqCst);
    let manager = Manager::start_env(
        "builtin-model",
        serde_json::json!({ "builtin_model_source": format!("http://127.0.0.1:{}", source.port) }),
        &ADMIN_ENV,
    );
    let admin = admin_login(&manager);
    let model = manager.dir.join("home/builtin-model/model.gguf");

    let (status, checked) = post_user(
        &manager,
        "/builtin-model",
        &serde_json::json!({ "action": "check" }),
        &admin,
    );
    assert_eq!(status, 200, "{checked}");
    assert!(checked["supported"].as_bool().unwrap() && checked["installed"].is_null());
    assert_eq!(checked["latest"]["date"], "2026-10-08");
    assert_eq!(checked["needs_app"]["date"], "2026-11-02");

    // 第一次只下到一半就断了：隔一会儿带着 Range 接着下，下完核对过才换上
    let (status, started) = post_user(
        &manager,
        "/builtin-model",
        &serde_json::json!({ "action": "download" }),
        &admin,
    );
    assert_eq!(status, 200, "{started}");
    let done = builtin_until(&manager, &admin, |s| s["installed"]["date"] == "2026-10-08");
    assert!(
        done["download"].is_null() && !done["update"].as_bool().unwrap(),
        "{done}"
    );
    assert_eq!(fs::read(&model).unwrap(), first);
    let ranges = source.ranges.lock().unwrap().clone();
    assert_eq!(ranges, [format!("Range: bytes={}-", first.len() / 2)]);

    // 新版本发布了，可服务器上的文件和清单写的对不上：在用的模型不动，停在出错上等玩家
    let second: Vec<u8> = first.iter().rev().copied().collect();
    let manifest = serde_json::json!({ "models": [
        version("2026-10-08", 1, &first),
        version("2026-10-20", 1, &second),
    ]});
    source.put("/manifest.json", serde_json::to_vec(&manifest).unwrap());
    source.put("/2026-10-20/model.gguf", first.clone());
    let (_, checked) = post_user(
        &manager,
        "/builtin-model",
        &serde_json::json!({ "action": "check" }),
        &admin,
    );
    assert!(checked["update"].as_bool().unwrap(), "{checked}");
    post_user(
        &manager,
        "/builtin-model",
        &serde_json::json!({ "action": "download" }),
        &admin,
    );
    let failed = builtin_until(&manager, &admin, |s| s["download"]["state"] == "error-file");
    assert_eq!(failed["installed"]["date"], "2026-10-08", "{failed}");
    assert_eq!(fs::read(&model).unwrap(), first);
    assert!(!manager
        .dir
        .join("home/builtin-model/model.gguf.part")
        .exists());
}

// ---------- T4.6 登录页与失败锁定 ----------

/// T4.6: 未登录访问首页、游戏页重定向到登录页；已登录访问登录页回到首页；静态资源公开
#[test]
fn html_redirect_when_not_logged_in() {
    let manager = admin_manager("html-redirect");

    // 未登录：首页和游戏页重定向到登录页，带着原路径
    for path in ["/", "/index.html", "/game.html"] {
        let (status, response) = manager.get(path, "");
        assert_eq!(status, 302, "{path}: {response}");
        let location = response
            .lines()
            .find_map(|line| line.strip_prefix("Location: "))
            .unwrap_or_default();
        let encoded = path.trim_start_matches('/');
        let expected = if encoded.is_empty() {
            "/login.html"
        } else {
            &format!("/login.html?next=%2F{encoded}")
        };
        assert_eq!(
            location, expected,
            "{path}: location mismatch in {response}"
        );
    }

    // 未登录：登录页和静态资源公开
    assert_eq!(manager.get("/login.html", "").0, 200);
    assert_eq!(manager.get("/assets/app.js", "").0, 200);

    // 登录后首页正常返回
    let user = admin_login(&manager);
    let cookie = format!("Cookie: town_user={user}\r\n");
    assert_eq!(manager.get("/", &cookie).0, 200);
    assert_eq!(manager.get("/index.html", &cookie).0, 200);
    assert_eq!(manager.get("/game.html", &cookie).0, 200);

    // 已登录访问登录页重定向到首页
    let (status, response) = manager.get("/login.html", &cookie);
    assert_eq!(status, 302, "{response}");
    let location = response
        .lines()
        .find_map(|line| line.strip_prefix("Location: "))
        .unwrap_or_default();
    assert_eq!(location, "/");
}

/// T4.6: 同一 IP 连续失败 5 次后锁定 99 天；成功登录清零；管理员可查看与解锁
#[test]
fn ip_lock_after_5_login_failures() {
    let trust: [(&str, &str); 3] = [
        ("TOWN_ADMIN_USER", ADMIN),
        ("TOWN_ADMIN_PASSWORD", ADMIN_PASS),
        ("TOWN_TRUSTED_PROXY", "1"),
    ];
    let manager = Manager::start_env("ip-lock", serde_json::json!({}), &trust);
    let admin = admin_login(&manager);

    // 辅助：带 X-Real-IP 头发登录请求
    let login_ip = |ip: &str, password: &str| -> (u16, serde_json::Value) {
        let body = serde_json::json!({ "nickname": ADMIN, "password": password }).to_string();
        let head = format!(
            "POST /api/auth/login HTTP/1.1\r\nHost: 127.0.0.1\r\n\
             X-Town-Client: 1\r\nContent-Type: application/json\r\n\
             X-Real-IP: {ip}\r\n"
        );
        let response = manager.request(&head, &body).1;
        let status: u16 = response[9..12].parse().unwrap();
        let body = body_of(&response);
        (status, body)
    };

    // 前 4 次错误口令：401，提示一致
    for i in 1..=4 {
        let (status, body) = login_ip("10.0.0.1", "wrong");
        assert_eq!(status, 401, "第 {i} 次失败: {body}");
        assert_eq!(body["error"], "昵称或口令错误", "第 {i} 次: {body}");
    }

    // 第 5 次失败后锁定
    let (status, body) = login_ip("10.0.0.1", "wrong");
    assert_eq!(status, 429, "第 5 次应锁定: {body}");
    assert!(
        body["error"].as_str().is_some_and(|e| e.contains("锁定")),
        "{body}"
    );

    // 锁定期间正确口令也返回 429
    let (status, body) = login_ip("10.0.0.1", ADMIN_PASS);
    assert_eq!(status, 429, "锁定后正确口令也应被拒: {body}");

    // 管理员查看锁定列表
    let (status, list) = call(
        &manager,
        "GET",
        "/api/admin/locks",
        &serde_json::json!({}),
        Some(&admin),
    );
    assert_eq!(status, 200, "{list}");
    let locks = list["locks"].as_array().unwrap();
    assert!(!locks.is_empty(), "应有锁定记录");
    let lock = &locks[0];
    assert_eq!(lock["ip"], "10.0.0.1");
    assert_eq!(lock["failures"], 5);
    assert!(lock["locked_until"].as_u64().is_some_and(|t| t > 0));

    // 普通玩家不能查看锁定列表
    let code = new_code(&manager, &admin);
    let player = register_player(&manager, &code, "xiaomei_lock", "player-pass-1");
    let (status, body) = call(
        &manager,
        "GET",
        "/api/admin/locks",
        &serde_json::json!({}),
        Some(&player),
    );
    assert_eq!(status, 403, "{body}");

    // 管理员解锁
    let (status, body) = call(
        &manager,
        "POST",
        "/api/admin/locks/unlock",
        &serde_json::json!({ "ip": "10.0.0.1" }),
        Some(&admin),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["ok"], true);

    // 解锁后正确口令可以登录
    let (status, body) = login_ip("10.0.0.1", ADMIN_PASS);
    assert_eq!(status, 200, "解锁后应能登录: {body}");

    // 空锁定列表
    let (status, list) = call(
        &manager,
        "GET",
        "/api/admin/locks",
        &serde_json::json!({}),
        Some(&admin),
    );
    assert_eq!(status, 200);
    let locks = list["locks"].as_array().unwrap();
    assert!(locks.is_empty(), "解锁后列表应为空");
}

/// T4.6: 成功登录清零之前失败次数（失败+成功+失败不累计）
#[test]
fn successful_login_resets_failure_count() {
    let trust: [(&str, &str); 3] = [
        ("TOWN_ADMIN_USER", ADMIN),
        ("TOWN_ADMIN_PASSWORD", ADMIN_PASS),
        ("TOWN_TRUSTED_PROXY", "1"),
    ];
    let manager = Manager::start_env("ip-reset", serde_json::json!({}), &trust);
    let _admin = admin_login(&manager);

    let login_ip = |ip: &str, password: &str| -> (u16, serde_json::Value) {
        let body = serde_json::json!({ "nickname": ADMIN, "password": password }).to_string();
        let head = format!(
            "POST /api/auth/login HTTP/1.1\r\nHost: 127.0.0.1\r\n\
             X-Town-Client: 1\r\nContent-Type: application/json\r\n\
             X-Real-IP: {ip}\r\n"
        );
        let response = manager.request(&head, &body).1;
        let status: u16 = response[9..12].parse().unwrap();
        (status, body_of(&response))
    };

    // 先失败 2 次
    for _ in 0..2 {
        let (status, _) = login_ip("10.0.0.2", "wrong");
        assert_eq!(status, 401);
    }

    // 成功登录清零
    let (status, _) = login_ip("10.0.0.2", ADMIN_PASS);
    assert_eq!(status, 200);

    // 再错 4 次仍不锁（计数从 0 重新开始）
    for i in 1..=4 {
        let (status, body) = login_ip("10.0.0.2", "wrong");
        assert_eq!(status, 401, "清零后第 {i} 次失败: {body}");
    }

    // 第 5 次（从清零后算）才锁
    let (status, _) = login_ip("10.0.0.2", "wrong");
    assert_eq!(status, 429, "清零后累计 5 次应锁定");
}

/// T4.6: 锁定状态持久化到 login-locks.json，重启后仍生效
#[test]
fn lock_persists_across_restart() {
    let dir =
        std::env::temp_dir().join(format!("town-manager-lock-persist-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let trust: [(&str, &str); 3] = [
        ("TOWN_ADMIN_USER", ADMIN),
        ("TOWN_ADMIN_PASSWORD", ADMIN_PASS),
        ("TOWN_TRUSTED_PROXY", "1"),
    ];
    let first = Manager::start_at(
        "lock-persist",
        Path::new(&dir),
        serde_json::json!({}),
        &trust,
    );

    let login_ip = |mgr: &Manager, ip: &str, password: &str| -> (u16, serde_json::Value) {
        let body = serde_json::json!({ "nickname": ADMIN, "password": password }).to_string();
        let head = format!(
            "POST /api/auth/login HTTP/1.1\r\nHost: 127.0.0.1\r\n\
             X-Town-Client: 1\r\nContent-Type: application/json\r\n\
             X-Real-IP: {ip}\r\n"
        );
        let response = mgr.request(&head, &body).1;
        let status: u16 = response[9..12].parse().unwrap();
        (status, body_of(&response))
    };

    // 锁定一个 IP
    for _ in 0..5 {
        login_ip(&first, "192.168.1.100", "wrong");
    }
    let (status, _) = login_ip(&first, "192.168.1.100", ADMIN_PASS);
    assert_eq!(status, 429, "应被锁定");

    // 确认文件存在
    let lock_file = dir.join("home/login-locks.json");
    assert!(lock_file.exists(), "锁定文件应存在");

    drop(first);

    // 重启：锁定仍有效
    let second = Manager::start_at(
        "lock-persist",
        Path::new(&dir),
        serde_json::json!({}),
        &trust,
    );
    let (status, _) = login_ip(&second, "192.168.1.100", ADMIN_PASS);
    assert_eq!(status, 429, "重启后锁定应仍有效");

    drop(second);
    let _ = fs::remove_dir_all(&dir);
}

/// T4.6: 未设置 TOWN_TRUSTED_PROXY 时不信任 X-Real-IP，按 TCP 对端地址记录
#[test]
fn ignores_x_real_ip_without_trusted_proxy() {
    let manager = admin_manager("no-proxy");
    let _admin = admin_login(&manager);

    // 发带 X-Real-IP 的登录请求：没有 TOWN_TRUSTED_PROXY 时应忽略该头
    // 所有失败都记在 127.0.0.1 上（TCP 对端）
    let login_ip = |ip: &str, password: &str| -> (u16, serde_json::Value) {
        let body = serde_json::json!({ "nickname": ADMIN, "password": password }).to_string();
        let head = format!(
            "POST /api/auth/login HTTP/1.1\r\nHost: 127.0.0.1\r\n\
             X-Town-Client: 1\r\nContent-Type: application/json\r\n\
             X-Real-IP: {ip}\r\n"
        );
        let response = manager.request(&head, &body).1;
        let status: u16 = response[9..12].parse().unwrap();
        (status, body_of(&response))
    };

    // 用不同的 X-Real-IP 失败 5 次：因为没有信任代理，都记在 127.0.0.1 上
    // 第 5 次会锁定 127.0.0.1
    for i in 1..=5 {
        let ip = format!("10.0.0.{}", i);
        let (status, _) = login_ip(&ip, "wrong");
        if i < 5 {
            assert_eq!(status, 401, "第 {i} 次");
        } else {
            assert_eq!(status, 429, "第 5 次应锁定 127.0.0.1");
        }
    }
}
