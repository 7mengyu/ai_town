//! 监听地址与来源校验（T2.5）：TOWN_BIND、TOWN_ALLOWED_HOSTS，以及局域网设备进入世界时用到的地址。
//! 真实进程、临时目录；开镇用测试假世界进程，不启动模拟、不读用户数据和密钥。
mod common;

use common::{Manager, SECRET};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

const ADMIN: &str = "admin";
const ADMIN_PASS: &str = "admin-pass-123";
const TOWN: &str = "default-town";

fn admin_env() -> [(&'static str, &'static str); 2] {
    [
        ("TOWN_ADMIN_USER", ADMIN),
        ("TOWN_ADMIN_PASSWORD", ADMIN_PASS),
    ]
}

fn ready(manager: &Manager) -> Value {
    let bytes = fs::read(manager.dir.join("ready.json")).unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

fn status_of(response: &str) -> u16 {
    response[9..12].parse().unwrap()
}

fn body_of(response: &str) -> Value {
    response
        .split_once("\r\n\r\n")
        .and_then(|(_, body)| serde_json::from_str(body).ok())
        .unwrap_or_default()
}

fn cookie_of(response: &str) -> Option<String> {
    response.lines().find_map(|line| {
        let value = line.strip_prefix("Set-Cookie: ")?;
        let (name, rest) = value.split_once('=')?;
        (name == "town_user").then(|| rest.split(';').next().unwrap_or_default().to_owned())
    })
}

/// 带应用会话与登录用户 Cookie 的 /api/towns 列表请求，Host 由调用方指定
fn list_with_host(manager: &Manager, host: &str, user: &str) -> (u16, Value) {
    let head = format!(
        "GET /api/towns HTTP/1.1\r\nHost: {host}\r\n\
         Cookie: town_session={SECRET}; town_user={user}\r\n"
    );
    let (status, response) = manager.request(&head, "");
    (status, body_of(&response))
}

fn raw(
    manager: &Manager,
    method: &str,
    path: &str,
    host: &str,
    body: &Value,
    cookies: &str,
) -> String {
    let head = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\nX-Town-Client: 1\r\n\
         Content-Type: application/json\r\nCookie: {cookies}\r\n"
    );
    manager.request(&head, &body.to_string()).1
}

fn login(manager: &Manager) -> String {
    let host = format!("127.0.0.1:{}", manager.port);
    let response = raw(
        manager,
        "POST",
        "/api/auth/login",
        &host,
        &json!({ "nickname": ADMIN, "password": ADMIN_PASS }),
        "",
    );
    assert_eq!(status_of(&response), 200, "{response}");
    cookie_of(&response).expect("登录应签发会话 Cookie")
}

/// 用指定 Host 打开内置小镇，返回状态与响应体
fn open(manager: &Manager, user: &str, host: &str) -> (u16, Value) {
    let cookies = format!("town_session={SECRET}; town_user={user}");
    let response = raw(
        manager,
        "POST",
        &format!("/api/towns/{TOWN}/open"),
        host,
        &json!({}),
        &cookies,
    );
    (status_of(&response), body_of(&response))
}

fn close_town(manager: &Manager, user: &str, host: &str) {
    let cookies = format!("town_session={SECRET}; town_user={user}");
    let response = raw(
        manager,
        "POST",
        &format!("/api/towns/{TOWN}/close"),
        host,
        &json!({}),
        &cookies,
    );
    assert_eq!(status_of(&response), 200, "{response}");
}

fn host_ready(manager: &Manager) -> Value {
    let path = manager
        .dir
        .join("home/towns")
        .join(TOWN)
        .join("host-ready.json");
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn fake_host() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_fake-host"))
}

fn host_args(manager: &Manager) -> Vec<String> {
    let path = manager
        .dir
        .join("home/towns")
        .join(TOWN)
        .join("host-args.json");
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

/// 冷启动世界沿用存档里的速度：管理服务不再固定传 --speed 0 把世界停在原地。
#[test]
fn start_does_not_force_a_paused_world() {
    let manager =
        Manager::start_env_host("start-speed", json!({}), &admin_env(), Some(fake_host()));
    let user = login(&manager);
    let host = format!("127.0.0.1:{}", manager.port);
    let (status, body) = open(&manager, &user, &host);
    assert_eq!(status, 200, "{body}");
    let args = host_args(&manager);
    let speed = args
        .iter()
        .position(|arg| arg == "--speed")
        .map(|index| args[index + 1].as_str());
    assert_ne!(speed, Some("0"), "冷启动不应强制暂停：{args:?}");
    close_town(&manager, &user, &host);
}

#[test]
fn first_open_and_reopen_include_the_authenticated_player_nickname() {
    let mut env = admin_env().to_vec();
    env.push(("TOWN_BIND", "127.0.0.1"));
    let manager = Manager::start_env_host("player-nickname", json!({}), &env, Some(fake_host()));
    let user = login(&manager);
    let host = format!("127.0.0.1:{}", manager.port);
    for _ in 0..2 {
        let (status, body) = open(&manager, &user, &host);
        assert_eq!(status, 200, "{body}");
        let endpoint = body["endpoint"].as_str().unwrap();
        let (_, token) = endpoint.split_once("?player=").expect("有玩家令牌");
        assert_eq!(
            token.split('.').nth(2),
            Some(TOWN),
            "令牌应绑定成员所属的小镇"
        );
        assert_eq!(body["canManage"], true);
        assert_eq!(body["admin"], true);
        assert_eq!(
            token.split('.').nth(1),
            Some("61646d696e"),
            "认证账号 admin 的昵称应出现在令牌声明中",
        );
    }
}

#[test]
fn bind_address_is_configurable_and_reaches_towns_api() {
    let mut env = admin_env().to_vec();
    env.push(("TOWN_BIND", "0.0.0.0"));
    let manager = Manager::start_env("bind-lan", json!({}), &env);
    assert_eq!(ready(&manager)["bind"], "0.0.0.0");
    let user = login(&manager);
    let (status, body) = list_with_host(&manager, &format!("127.0.0.1:{}", manager.port), &user);
    assert_eq!(status, 200, "{body}");
}

#[test]
fn bind_defaults_to_loopback() {
    // 显式给空值，避免开发机上已有的 TOWN_BIND 影响断言
    let manager = Manager::start_env("bind-default", json!({}), &[("TOWN_BIND", "")]);
    assert_eq!(ready(&manager)["bind"], "127.0.0.1");
}

#[test]
fn world_bind_follows_manager_bind() {
    let env = [
        ("TOWN_BIND", "0.0.0.0"),
        ("TOWN_ADMIN_USER", ADMIN),
        ("TOWN_ADMIN_PASSWORD", ADMIN_PASS),
    ];
    let manager = Manager::start_env_host("world-bind-lan", json!({}), &env, Some(fake_host()));
    let user = login(&manager);
    let host = format!("127.0.0.1:{}", manager.port);
    let (status, body) = open(&manager, &user, &host);
    assert_eq!(status, 200, "{body}");
    assert_eq!(host_ready(&manager)["bind"], "0.0.0.0");
    close_town(&manager, &user, &host);

    let mut env = admin_env().to_vec();
    env.push(("TOWN_BIND", "127.0.0.1"));
    let manager =
        Manager::start_env_host("world-bind-loopback", json!({}), &env, Some(fake_host()));
    let user = login(&manager);
    let host = format!("127.0.0.1:{}", manager.port);
    let (status, body) = open(&manager, &user, &host);
    assert_eq!(status, 200, "{body}");
    assert_eq!(host_ready(&manager)["bind"], "127.0.0.1");
    close_town(&manager, &user, &host);
}

#[test]
fn allowed_hosts_controls_remote_origins() {
    // Host 头的端口只参与白名单比较，不必等于实际监听端口
    let remote = "192.168.1.10:5174";

    // 未配置白名单：局域网来源被拒，本机来源始终允许
    let mut env = admin_env().to_vec();
    env.push(("TOWN_ALLOWED_HOSTS", ""));
    let manager = Manager::start_env("hosts-default", json!({}), &env);
    let user = login(&manager);
    let (status, body) = list_with_host(&manager, remote, &user);
    assert_eq!(status, 403, "{body}");
    let (status, _) = list_with_host(&manager, &format!("127.0.0.1:{}", manager.port), &user);
    assert_eq!(status, 200);

    // 白名单里的来源通过；本机来源不受影响
    let mut env = admin_env().to_vec();
    env.push(("TOWN_ALLOWED_HOSTS", remote));
    let manager = Manager::start_env("hosts-allow", json!({}), &env);
    let user = login(&manager);
    let (status, body) = list_with_host(&manager, remote, &user);
    assert_eq!(status, 200, "{body}");
    let (status, _) = list_with_host(&manager, &format!("127.0.0.1:{}", manager.port), &user);
    assert_eq!(status, 200);

    // 通配允许任意 Host
    let mut env = admin_env().to_vec();
    env.push(("TOWN_ALLOWED_HOSTS", "*"));
    let manager = Manager::start_env("hosts-wildcard", json!({}), &env);
    let user = login(&manager);
    let (status, body) = list_with_host(&manager, "town.example:9000", &user);
    assert_eq!(status, 200, "{body}");
}

#[test]
fn allowed_hosts_ignores_spaces_empty_items_and_case() {
    let mut env = admin_env().to_vec();
    env.push((
        "TOWN_ALLOWED_HOSTS",
        " Town.Example:9000 , ,192.168.1.10:5174 ",
    ));
    let manager = Manager::start_env("hosts-normalize", json!({}), &env);
    let user = login(&manager);
    let (status, body) = list_with_host(&manager, "town.example:9000", &user);
    assert_eq!(status, 200, "{body}");
    let (status, body) = list_with_host(&manager, "192.168.1.10:5174", &user);
    assert_eq!(status, 200, "{body}");
    let (status, _) = list_with_host(&manager, "192.168.1.11:5174", &user);
    assert_eq!(status, 403);
}

#[test]
fn open_endpoint_uses_request_host_for_lan_players() {
    let env = [
        ("TOWN_BIND", "0.0.0.0"),
        ("TOWN_ALLOWED_HOSTS", "*"),
        ("TOWN_ADMIN_USER", ADMIN),
        ("TOWN_ADMIN_PASSWORD", ADMIN_PASS),
    ];
    let manager = Manager::start_env_host("lan-endpoint", json!({}), &env, Some(fake_host()));
    let user = login(&manager);

    // 局域网设备用局域网地址访问：世界地址也用这个主机名，浏览器才不会连到它自己的 127.0.0.1
    let lan = format!("192.168.1.10:{}", manager.port);
    let (status, body) = open(&manager, &user, &lan);
    assert_eq!(status, 200, "{body}");
    let endpoint = body["endpoint"].as_str().unwrap();
    assert!(endpoint.starts_with("ws://192.168.1.10:"), "{endpoint}");
    assert!(endpoint.contains("?player="), "{endpoint}");

    // 本机来源仍统一用 127.0.0.1，和原来的地址一致
    for host in [
        format!("localhost:{}", manager.port),
        format!("127.0.0.1:{}", manager.port),
    ] {
        let (status, body) = open(&manager, &user, &host);
        assert_eq!(status, 200, "{body}");
        let endpoint = body["endpoint"].as_str().unwrap();
        assert!(endpoint.starts_with("ws://127.0.0.1:"), "{endpoint}");
    }
    close_town(&manager, &user, &lan);
}
