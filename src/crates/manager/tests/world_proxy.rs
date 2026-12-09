//! /world/ 的 WebSocket 代理（单端口网关）：升级识别、来源校验、未运行的小镇，以及经代理的双向转发。
//! 走完整调用路径：真实管理服务 + 假世界进程，客户端用 WebSocket 连管理服务的单端口。
//! player token 只在断言失败时的诊断输出里出现，不写日志。
mod common;

use common::{Manager, SECRET};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::{Duration, Instant};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

const ADMIN: &str = "admin";
const ADMIN_PASS: &str = "admin-pass-123";
const TOWN: &str = "default-town";

/// 单条消息最多等 5 秒：代理挂住时用例直接失败，不跟着挂死
const WAIT: Duration = Duration::from_secs(5);

type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

fn admin_env() -> [(&'static str, &'static str); 2] {
    [
        ("TOWN_ADMIN_USER", ADMIN),
        ("TOWN_ADMIN_PASSWORD", ADMIN_PASS),
    ]
}

fn fake_host() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_fake-host"))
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

fn login(manager: &Manager) -> String {
    let head = format!(
        "POST /api/auth/login HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nX-Town-Client: 1\r\n\
         Content-Type: application/json\r\n",
        manager.port
    );
    let body = json!({ "nickname": ADMIN, "password": ADMIN_PASS }).to_string();
    let (_, response) = manager.request(&head, &body);
    assert_eq!(status_of(&response), 200, "{response}");
    cookie_of(&response).expect("登录应签发会话 Cookie")
}

/// 打开内置小镇，返回开镇回执（含相对世界地址）
fn open(manager: &Manager, user: &str) -> Value {
    let head = format!(
        "POST /api/towns/{TOWN}/open HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nX-Town-Client: 1\r\n\
         Content-Type: application/json\r\nCookie: town_session={SECRET}; town_user={user}\r\n",
        manager.port
    );
    let (status, response) = manager.request(&head, "{}");
    assert_eq!(status, 200, "{response}");
    body_of(&response)
}

fn close_town(manager: &Manager, user: &str) {
    let head = format!(
        "POST /api/towns/{TOWN}/close HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nX-Town-Client: 1\r\n\
         Content-Type: application/json\r\nCookie: town_session={SECRET}; town_user={user}\r\n",
        manager.port
    );
    let (status, response) = manager.request(&head, "{}");
    assert_eq!(status, 200, "{response}");
}

/// 带完整升级头的世界连接请求
fn upgrade_head(town: &str, host: &str) -> String {
    format!(
        "GET /world/{town}?player=abc HTTP/1.1\r\nHost: {host}\r\n\
         Upgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n"
    )
}

/// 读下一条消息：读超时只算这一轮没等到，在期限内继续重试
fn next(socket: &mut Socket) -> Result<Message, tungstenite::Error> {
    let deadline = Instant::now() + WAIT;
    loop {
        assert!(Instant::now() < deadline, "代理没有在期限内转发消息");
        match socket.read() {
            Ok(message) => return Ok(message),
            Err(tungstenite::Error::Io(e))
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(other) => return Err(other),
        }
    }
}

/// 读下一条文本消息，忽略中间的 ping/pong
fn text(socket: &mut Socket) -> String {
    loop {
        match next(socket) {
            Ok(Message::Text(text)) => return text,
            Ok(Message::Close(_)) => panic!("连接在收到文本前被关闭"),
            Ok(_) => {}
            Err(other) => panic!("读消息失败：{other}"),
        }
    }
}

#[test]
fn world_upgrade_of_closed_town_answers_404() {
    // 小镇没有在运行：直接回 404，不挂起连接，也不去连世界
    let manager = Manager::start("world-proxy-closed");
    let head = upgrade_head(TOWN, &format!("127.0.0.1:{}", manager.port));
    let (status, response) = manager.request(&head, "");
    assert_eq!(status, 404, "{response}");
    assert!(
        body_of(&response)["error"]
            .as_str()
            .unwrap_or_default()
            .contains("未在运行"),
        "{response}"
    );
}

#[test]
fn world_upgrade_from_foreign_host_answers_403() {
    // Host 不在白名单：403；来源校验在查运行表和连世界之前
    let mut env = admin_env().to_vec();
    env.push(("TOWN_ALLOWED_HOSTS", ""));
    let manager = Manager::start_env("world-proxy-foreign", json!({}), &env);
    let head = upgrade_head(TOWN, "192.168.1.10:5174");
    let (status, response) = manager.request(&head, "");
    assert_eq!(status, 403, "{response}");
}

#[test]
fn world_proxy_forwards_both_directions() {
    // 浏览器视角的完整路径：开镇拿相对地址，用 WebSocket 连管理服务的单端口，
    // 收到世界主动发的身份广播（世界到客户端方向），发查询收到回执（客户端到世界方向）
    let manager = Manager::start_env_host(
        "world-proxy-forward",
        json!({}),
        &admin_env(),
        Some(fake_host()),
    );
    let user = login(&manager);
    let opened = open(&manager, &user);
    let endpoint = opened["endpoint"].as_str().expect("开镇返回世界地址");
    let url = format!("ws://127.0.0.1:{}{}", manager.port, endpoint);

    let (mut socket, _) = tungstenite::connect(url.as_str()).expect("世界升级握手应成功");
    if let MaybeTlsStream::Plain(stream) = socket.get_ref() {
        stream
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
    }
    let identity: Value = serde_json::from_str(&text(&mut socket)).expect("身份广播是 JSON");
    assert_eq!(identity["type"], "world_identity");
    assert_eq!(identity["town_id"], TOWN);

    socket
        .send(Message::Text(
            json!({ "type": "get_world_settings" }).to_string(),
        ))
        .expect("经代理发查询");
    let settings: Value = serde_json::from_str(&text(&mut socket)).expect("设定回执是 JSON");
    assert_eq!(settings["type"], "world_settings");

    // 客户端先关：close 会传到世界一侧，代理回 close 后两侧连接都释放
    socket.close(None).expect("发送关闭帧");
    assert!(matches!(
        next(&mut socket),
        Ok(Message::Close(_)) | Err(tungstenite::Error::ConnectionClosed)
    ));
    close_town(&manager, &user);
}

#[test]
fn plain_http_request_arriving_late_still_serves() {
    // peek 等请求头时把读超时临时改短；确认不是世界升级后必须恢复 HTTP 层的读超时，
    // 否则迟到的请求头会在 50ms 内被当成读错误，普通请求全部失败
    let manager = Manager::start("world-proxy-slow-http");
    let mut stream = TcpStream::connect(("127.0.0.1", manager.port)).unwrap();
    let head = format!(
        "GET /api/towns/health HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nCookie: town_session={SECRET}\r\n",
        manager.port
    );
    stream.write_all(head.as_bytes()).unwrap();
    // 超过 peek 等请求头的期限后头仍未完整，之后补上空行
    std::thread::sleep(Duration::from_millis(300));
    stream.write_all(b"\r\n").unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    assert_eq!(status_of(&response), 200, "{response}");
    assert_eq!(body_of(&response)["kind"], "town-manager");
}
