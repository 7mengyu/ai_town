//! `/world/` 的 WebSocket 代理：浏览器经管理服务的单端口连世界进程。
//! 端口只从内部运行表取，不接受客户端指定；player token 原样转给世界进程校验，不写日志。
use crate::error::ApiError;
use crate::http;
use crate::ws;
use crate::App;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

/// 一次 `/world/` 升级请求：小镇、玩家 token、来源 Host，以及请求头占的字节数。
/// peek 不消费数据；拒绝升级时要按 head_len 把头读掉（见 serve）。
pub(crate) struct Upgrade {
    pub town: String,
    pub player: String,
    pub host: String,
    /// 请求头（含末尾空行）的字节数
    pub(crate) head_len: usize,
}

/// 收齐请求头的期限；到点还不完整就当普通 HTTP 请求交给 HTTP 层
const PEEK_DEADLINE: Duration = Duration::from_millis(200);
/// 等请求头时单次读的时限
const PEEK_READ: Duration = Duration::from_millis(50);
/// 转发循环里单侧读的超时，也是一条消息在另一侧空闲时最多多等的时限
const PUMP_TICK: Duration = Duration::from_millis(20);
/// 写超时：对端长时间不收（挂起的标签页等）就断开，不留下长期线程
const PUMP_WRITE: Duration = Duration::from_secs(30);

/// 解析请求头，只认 `GET /world/<小镇ID>?player=<token>` 的 WebSocket 升级。
fn parse_upgrade(head: &str) -> Option<Upgrade> {
    let mut lines = head.split("\r\n");
    let first = lines.next()?;
    let mut parts = first.split(' ');
    let method = parts.next()?;
    let target = parts.next()?;
    if method != "GET" {
        return None;
    }
    let mut host = None;
    let mut upgrade = false;
    let mut connection = false;
    for line in lines {
        // 头部结束的空行跳过（peek 只传头字段，直接调用可能带上结尾空行）；
        // 其余没有冒号的行是残缺请求，不当世界升级处理
        let Some((name, value)) = line.split_once(':') else {
            if line.is_empty() {
                continue;
            }
            return None;
        };
        let value = value.trim();
        match name.trim().to_ascii_lowercase().as_str() {
            "host" => host = Some(value.to_owned()),
            "upgrade" => upgrade = value.eq_ignore_ascii_case("websocket"),
            "connection" => {
                connection = value
                    .split(',')
                    .any(|token| token.trim().eq_ignore_ascii_case("upgrade"))
            }
            _ => {}
        }
    }
    if !upgrade || !connection {
        return None;
    }
    let host = host?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let town = path.strip_prefix("/world/")?;
    crate::storage::safe_id(town).ok()?;
    let player = query
        .split('&')
        .find_map(|pair| pair.strip_prefix("player="))?
        .to_owned();
    Some(Upgrade {
        town: town.to_owned(),
        player,
        host,
        // head 不含末尾的空行（\r\n\r\n 的后半），完整请求头多 4 字节
        head_len: head.len() + 4,
    })
}

/// 等请求头到齐并识别 `/world/` 升级。`TcpStream::peek` 不消费数据，完整握手由
/// `tungstenite::accept` 自己读；不是世界升级返回 None，连接继续走普通 HTTP。
pub(crate) fn peek(stream: &TcpStream) -> Option<Upgrade> {
    let deadline = Instant::now() + PEEK_DEADLINE;
    let _ = stream.set_read_timeout(Some(PEEK_READ));
    let mut chunk = vec![0u8; 2048];
    loop {
        let seen = match stream.peek(&mut chunk) {
            Ok(0) => return None,
            Ok(n) => n,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                if Instant::now() > deadline {
                    return None;
                }
                continue;
            }
            Err(_) => return None,
        };
        if let Some(end) = chunk[..seen].windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&chunk[..end]).into_owned();
            return parse_upgrade(&head);
        }
        if Instant::now() > deadline {
            return None;
        }
        if seen == chunk.len() {
            // 头比当前缓冲还长：加倍再试，上限与 HTTP 层一致
            if chunk.len() >= http::MAX_HEAD {
                return None;
            }
            chunk.resize((chunk.len() * 2).min(http::MAX_HEAD), 0);
        } else {
            // 头还没到齐：稍等新数据，避免空转
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

/// 处理一次 `/world/` WebSocket 升级：校验来源、查运行表、连世界、双向转发。
/// 任一侧关闭或出错就返回，两侧连接随之释放。
pub(crate) fn serve(app: &App, mut stream: TcpStream, upgrade: Upgrade) {
    let Upgrade {
        town,
        player,
        host,
        head_len,
    } = upgrade;
    if !crate::routes::allowed_host(app, &host) {
        drain_head(&mut stream, head_len);
        refuse(&mut stream, 403, "仅提供本机服务");
        return;
    }
    // 端口只从内部运行表取，客户端不能指定目标
    let Some(port) = app.hosts.port(&town) else {
        drain_head(&mut stream, head_len);
        refuse(&mut stream, 404, "世界未在运行，请从小镇列表重新打开");
        return;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let Ok(mut client) = tungstenite::accept(stream) else {
        return;
    };
    // player token 只放进连接地址交给世界进程校验，不落日志
    let endpoint = format!("ws://127.0.0.1:{port}/?player={player}");
    let mut world = match ws::connect_plain(&endpoint) {
        Ok(socket) => socket,
        Err(_) => {
            eprintln!("[town-manager] 代理连接 {town} 的世界失败");
            let _ = client.close(None);
            let _ = client.flush();
            return;
        }
    };
    // 两端都关 Nagle；读超时让转发循环轮换两侧，写超时挡住不收数据的对端
    let _ = client.get_ref().set_nodelay(true);
    let _ = client.get_ref().set_read_timeout(Some(PUMP_TICK));
    let _ = client.get_ref().set_write_timeout(Some(PUMP_WRITE));
    if let MaybeTlsStream::Plain(stream) = world.get_ref() {
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(PUMP_TICK));
        let _ = stream.set_write_timeout(Some(PUMP_WRITE));
    }
    pump(&mut client, &mut world);
    // 任一侧断开后，把两侧还留在缓冲里的帧（自动回的 pong、close 回执）尽量刷出去再释放
    let _ = client.flush();
    let _ = world.flush();
}

/// 拒绝升级前把 peek 看到的请求头读掉：接收缓冲里留着未读数据时关闭连接，TCP 会发
/// RST 而不是 FIN，刚写出去的错误响应可能还没送到对端就被重置丢掉。
fn drain_head(stream: &mut TcpStream, head_len: usize) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
    let mut sink = vec![0u8; head_len];
    let _ = stream.read_exact(&mut sink);
}

/// 升级请求被拒：回普通 HTTP 错误，浏览器按 WebSocket 连接失败处理
fn refuse(stream: &mut TcpStream, status: u16, message: &str) {
    let error = ApiError::new(status, message);
    let _ = http::write_response(stream, &http::Response::json(status, &error.body()), false);
}

/// 双向转发。tungstenite 0.21 没有 `split`，两侧放在同一个循环里按读超时轮换：
/// 读超时（WouldBlock/TimedOut）只算这一轮没有消息，不破坏连接——编解码器把读到一半的
/// 帧留在自己的缓冲里，下次 `read` 接着拼（`ws::query` 的短时限轮询用的就是这一点）。
/// 任一侧读到 Close 就给另一侧发 Close 并结束；其他错误同样结束。
/// 消息原样转发（含 ping/pong），不解析内容；tungstenite 收到 ping 后自动排队的 pong
/// 会在本循环后续的 read/send/flush 中写出，不需要手动回。
fn pump<A: Read + Write, B: Read + Write>(client: &mut WebSocket<A>, world: &mut WebSocket<B>) {
    loop {
        match client.read() {
            Ok(Message::Close(_)) => {
                let _ = world.close(None);
                break;
            }
            Ok(message) => {
                if world.send(message).is_err() {
                    break;
                }
            }
            Err(e) if idle(&e) => {}
            Err(_) => break,
        }
        match world.read() {
            Ok(Message::Close(_)) => {
                let _ = client.close(None);
                break;
            }
            Ok(message) => {
                if client.send(message).is_err() {
                    break;
                }
            }
            Err(e) if idle(&e) => {}
            Err(_) => break,
        }
    }
}

/// 读超时或暂时无数据：本轮没有消息，不是连接出问题
fn idle(e: &tungstenite::Error) -> bool {
    matches!(
        e,
        tungstenite::Error::Io(e)
            if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_world_upgrade() {
        let head = "GET /world/default-town?player=abc HTTP/1.1\r\nHost: 8.138.85.19:63000\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n";
        let upgrade = parse_upgrade(head).expect("world upgrade");
        assert_eq!(upgrade.town, "default-town");
        assert_eq!(upgrade.player, "abc");
        assert_eq!(upgrade.host, "8.138.85.19:63000");
    }

    #[test]
    fn rejects_other_paths() {
        let head = "GET /api/towns HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\n\r\n";
        assert!(parse_upgrade(head).is_none());
    }
}
