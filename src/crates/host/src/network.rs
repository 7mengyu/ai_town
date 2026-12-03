//! WebSocket 会话与广播。只传输消息，不读取或修改运行配置。
use crate::{access::TownAccess, avatar::Controls};
use host::{player_token::PlayerIdentity, recording::Tape, HostError};
use kernel::World;
use protocol::{ClientMsg, EventInfo, RosterLocale, ServerMsg, WorldRole as Role};
use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::{
    mpsc::{sync_channel, Receiver, SyncSender, TryRecvError, TrySendError},
    Arc, Mutex,
};
use std::{
    thread,
    time::{Duration, Instant},
};
use tungstenite::{
    handshake::server::{Request, Response},
    Message, WebSocket,
};

/// 每个连接最多积压这么多条待发消息（每拍至少广播一条名册）；超出说明客户端收不过来，断开这条连接。
const OUTBOUND_QUEUE: usize = 1024;
/// 一次写入超过这么久没写完就断开这条连接。
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);
/// 连接线程读一条客户端消息最多等这么久，等完才回头发广播：等得越久，名册和化身状态晚到得越多、
/// 越不均匀（原来 50 毫秒，每拍的位置随机晚到 0–50 毫秒，玩家自己的小人一走一顿）。
const READ_WAIT: Duration = Duration::from_millis(5);
/// 握手阶段读一次最多等这么久。客户端连上以后才发握手请求，机器忙时这两步会隔开几十毫秒以上；
/// 握手也只等 READ_WAIT 的那阵子，请求晚到 6 毫秒连接就被丢掉，管理服务开镇时报「无法连接世界服务」，
/// 还会关掉刚启动的世界。
const HANDSHAKE_WAIT: Duration = Duration::from_secs(5);
/// 每个连接最多攒这么多条还没交给模拟循环的方向输入（客户端 0.1 秒一条，模拟循环 0.1 秒取一次）。
const INPUT_QUEUE: usize = 32;

pub(crate) struct Peer {
    sender: SyncSender<String>,
    player: bool,
    /// 同一个套接字的副本：积压超限时从这里关闭，连接线程的读写随即失败退出。
    socket: TcpStream,
    /// 还没交给模拟循环的方向输入和到达的时刻，按先后排：化身按到达时刻换方向（见 avatar/tick.rs）。
    inputs: Vec<(Instant, ClientMsg)>,
}

impl Peer {
    /// 放进发送队列。连接已断开，或积压超限（这时关闭连接并记日志）时返回 false，
    /// 调用方把它移出连接表。
    fn deliver(&self, connection: u64, message: String) -> bool {
        match self.sender.try_send(message) {
            Ok(()) => true,
            Err(TrySendError::Full(_)) => {
                eprintln!("[host] 连接 {connection} 积压超过 {OUTBOUND_QUEUE} 条消息，已断开");
                let _ = self.socket.shutdown(Shutdown::Both);
                false
            }
            Err(TrySendError::Disconnected(_)) => false,
        }
    }
}

type Peers = Arc<Mutex<BTreeMap<u64, Peer>>>;

/// 所有连接，外加录像（见 host::recording）：每条广播发给各连接以后，录像开着就顺手记一份。
#[derive(Clone)]
pub(crate) struct Clients {
    peers: Peers,
    tape: Tape,
}
pub(crate) enum NetworkEvent {
    /// 客户端命令；消息体比断线事件大得多，装箱后队列里每项占用一样小。
    Command {
        connection: u64,
        message: Box<ClientMsg>,
        /// 玩家 token 验证通过时的玩家身份；未验证时为空。
        player: Option<PlayerIdentity>,
        /// 管理服务的受信内部连接：配了玩家 token 密钥、没带玩家 token，且会话校验通过。
        trusted: bool,
    },
    Disconnected(u64),
}
pub(crate) fn send_to(clients: &Clients, connection: u64, message: &ServerMsg) {
    let mut peers = clients.peers.lock().unwrap();
    if peers
        .get(&connection)
        .is_some_and(|peer| !peer.deliver(connection, encode(message)))
    {
        peers.remove(&connection);
    }
}
/// 取走各连接攒下的方向输入：连接编号、到达时刻、输入，同一连接的按先后排。
pub(crate) fn take_inputs(clients: &Clients) -> Vec<(u64, Instant, ClientMsg)> {
    clients
        .peers
        .lock()
        .unwrap()
        .iter_mut()
        .flat_map(|(id, p)| {
            std::mem::take(&mut p.inputs)
                .into_iter()
                .map(move |(at, input)| (*id, at, input))
        })
        .collect()
}

/// 所有连接共用的命令队列上限；满了就退回发送方，模拟循环每拍最多处理一批。
const COMMAND_QUEUE: usize = 256;

/// `greeting` 是握手成功后先发给每个连接的世界身份；没有时不发。`tape` 是录像，广播都过它一遍。
pub(crate) fn listen(
    bind: &str,
    port: u16,
    greeting: Option<ServerMsg>,
    token: Option<String>,
    player_token_key: Option<String>,
    access: Option<TownAccess>,
    tape: Tape,
) -> Result<(Clients, Receiver<NetworkEvent>, u16), HostError> {
    let peers: Peers = Arc::new(Mutex::new(BTreeMap::new()));
    let (to_sim, from_net) = sync_channel(COMMAND_QUEUE);
    let listener = TcpListener::bind((bind, port))
        .map_err(|e| HostError::Runtime(format!("无法在 {bind}:{port} 监听：{e}")))?;
    let actual_port = listener
        .local_addr()
        .map_err(|e| HostError::Runtime(format!("读取监听端口失败：{e}")))?
        .port();
    println!("[host] ws://{bind}:{actual_port}/");
    let accepted = peers.clone();
    let welcome = Arc::new((token, greeting, player_token_key, access));
    thread::spawn(move || {
        for (id, stream) in (1..).zip(listener.incoming().flatten()) {
            let (welcome, peers, to_sim) = (welcome.clone(), accepted.clone(), to_sim.clone());
            // 从握手起，每条连接都在自己的线程里：握手慢的客户端只占着自己，不挡住后面来的连接。
            let spawned = thread::Builder::new().spawn(move || {
                let (token, greeting, player_token_key, access) = &*welcome;
                let Ok(socket) = stream.try_clone() else {
                    return;
                };
                let Some((ws, player, trusted, role)) = handshake(
                    stream,
                    token.as_deref(),
                    player_token_key.as_deref(),
                    greeting.as_ref(),
                    access.as_ref(),
                ) else {
                    return;
                };
                let (tx, rx) = sync_channel::<String>(OUTBOUND_QUEUE);
                peers.lock().unwrap().insert(
                    id,
                    Peer {
                        sender: tx,
                        player: player.is_some(),
                        socket,
                        inputs: Vec::new(),
                    },
                );
                serve_connection(
                    ws,
                    rx,
                    to_sim.clone(),
                    id,
                    player,
                    trusted,
                    &peers,
                    access.as_ref(),
                    role,
                );
                peers.lock().unwrap().remove(&id);
                let _ = to_sim.send(NetworkEvent::Disconnected(id));
            });
            if let Err(error) = spawned {
                eprintln!("[host] 开不了连接线程，丢掉一条新连接：{error}");
            }
        }
    });
    Ok((Clients { peers, tape }, from_net, actual_port))
}

/// 握手：校验会话标识与玩家 token，成功后先发世界身份。任何一步失败都丢弃这条连接。
/// 握手请求照 HANDSHAKE_WAIT 等；握完把读等待换成 READ_WAIT，再交给 serve_connection。
/// 玩家 token 验证通过时返回玩家身份和当前角色；
/// 受信表示配了玩家 token 密钥、这条连接没带玩家 token，且会话校验通过（管理服务的内部连接）。
fn handshake(
    stream: TcpStream,
    token: Option<&str>,
    player_token_key: Option<&str>,
    greeting: Option<&ServerMsg>,
    access: Option<&TownAccess>,
) -> Option<(
    WebSocket<TcpStream>,
    Option<PlayerIdentity>,
    bool,
    Option<Role>,
)> {
    stream.set_nodelay(true).ok();
    stream.set_read_timeout(Some(HANDSHAKE_WAIT)).ok();
    stream.set_write_timeout(Some(WRITE_TIMEOUT)).ok();
    let expected = token.map(|t| format!("session={t}"));
    let key = player_token_key.map(str::to_owned);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut player = None;
    let mut trusted = false;
    let mut role = None;
    let mut ws = tungstenite::accept_hdr(stream, |request: &Request, response: Response| {
        let query = request.uri().query().unwrap_or("");
        // Check player token first (takes precedence)
        if let Some(player_value) = query.split('&').find_map(|p| p.strip_prefix("player=")) {
            if let (Some(k), Some(access)) = (&key, access) {
                if let Some(identity) =
                    host::player_token::verify(k, player_value, &access.town, now)
                {
                    role = access.role(&identity);
                    if role.is_some() {
                        player = Some(identity);
                        return Ok(response);
                    }
                }
            }
            // Player token provided but invalid or no key configured
            return Err(tungstenite::http::Response::builder()
                .status(403)
                .body(Some("世界连接已失效，请从小镇列表重新进入".into()))
                .unwrap());
        }
        // Fall back to session token compat
        let valid = match &expected {
            None => key.is_none() || (access.is_none() && greeting.is_none()),
            Some(expected) => query.split('&').any(|part| part == expected),
        };
        if valid {
            trusted = key.is_some() && expected.is_some();
            Ok(response)
        } else {
            Err(tungstenite::http::Response::builder()
                .status(403)
                .body(Some("世界连接已失效，请从小镇列表重新进入".into()))
                .unwrap())
        }
    })
    .ok()?;
    // 换不回短等待的连接不能用：往后每读一次都要等满握手的时限，广播跟着晚到。
    ws.get_ref().set_read_timeout(Some(READ_WAIT)).ok()?;
    if let Some(mut greeting) = greeting.cloned() {
        if let ServerMsg::WorldIdentity { role: current, .. } = &mut greeting {
            *current = role;
        }
        if ws
            .send(Message::Text(
                serde_json::to_value(&greeting).ok()?.to_string(),
            ))
            .is_err()
        {
            return None;
        }
    }
    Some((ws, player, trusted, role))
}

/// 一条连接：把广播队列全部发出，再读一条客户端命令（超时即过），直到任一方向断开。
fn serve_connection(
    mut ws: WebSocket<TcpStream>,
    rx: Receiver<String>,
    to_sim: SyncSender<NetworkEvent>,
    connection: u64,
    player: Option<PlayerIdentity>,
    trusted: bool,
    peers: &Peers,
    access: Option<&TownAccess>,
    role: Option<Role>,
) {
    let mut checked = Instant::now();
    loop {
        if checked.elapsed() >= Duration::from_secs(1) {
            if let (Some(access), Some(player)) = (access, player.as_ref()) {
                if access.role(player) != role {
                    return;
                }
            }
            checked = Instant::now();
        }
        loop {
            match rx.try_recv() {
                Ok(msg) => {
                    if !send(&mut ws, connection, msg) {
                        return;
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }
        match ws.read() {
            Ok(Message::Text(txt)) => match serde_json::from_str::<ClientMsg>(&txt) {
                Ok(msg) => {
                    if matches!(msg, ClientMsg::AvatarInput { .. }) {
                        if let Some(peer) = peers.lock().unwrap().get_mut(&connection) {
                            if peer.inputs.len() >= INPUT_QUEUE {
                                peer.inputs.remove(0);
                            }
                            peer.inputs.push((Instant::now(), msg));
                        }
                        continue;
                    }
                    let request_id = msg.request_id().map(str::to_owned);
                    match to_sim.try_send(NetworkEvent::Command {
                        connection,
                        message: Box::new(msg),
                        player: player.clone(),
                        trusted,
                    }) {
                        Ok(()) => {}
                        Err(TrySendError::Full(_)) => {
                            let error = ServerMsg::Error {
                                request_id,
                                message: "命令过多，这条已丢弃，请稍后再试".into(),
                            };
                            if !send(&mut ws, connection, encode(&error)) {
                                return;
                            }
                        }
                        Err(TrySendError::Disconnected(_)) => return,
                    }
                }
                Err(e) => {
                    eprintln!("[host] 客户端消息解析失败：{e}");
                    if !send(&mut ws, connection, encode(&malformed(&txt, &e))) {
                        return;
                    }
                }
            },
            Ok(Message::Close(_)) => return,
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut => {}
            Err(_) => return,
        }
    }
}

/// 发出一条消息；返回 false 时连接不能再用。写超时记日志，对方正常断开不记。
fn send(ws: &mut WebSocket<TcpStream>, connection: u64, text: String) -> bool {
    match ws.send(Message::Text(text)) {
        Ok(()) => true,
        Err(tungstenite::Error::Io(e))
            if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
        {
            eprintln!(
                "[host] 连接 {connection} 写入 {} 秒未完成，已断开",
                WRITE_TIMEOUT.as_secs()
            );
            false
        }
        Err(_) => false,
    }
}

fn encode(msg: &ServerMsg) -> String {
    serde_json::to_string(msg).expect("服务端消息都能编码")
}

/// 读不懂的命令：回一条错误。原文是 JSON 对象且带字符串编号（request_id，加入小镇是 op_id）时
/// 带上这个编号，发出者据此结束等待。
fn malformed(text: &str, error: &serde_json::Error) -> ServerMsg {
    let value = serde_json::from_str::<serde_json::Value>(text).ok();
    let request_id = ["request_id", "op_id"].into_iter().find_map(|key| {
        value
            .as_ref()?
            .get(key)?
            .as_str()
            .filter(|id| id.len() <= kernel::ID_MAX_BYTES)
            .map(str::to_owned)
    });
    ServerMsg::Error {
        request_id,
        message: format!("命令格式错误：{error}"),
    }
}

/// 世界日志一行：正文给人读，info 是种类、人物与提示卡细节。
pub(crate) fn broadcast_event(clients: &Clients, world: &World, text: String, info: EventInfo) {
    broadcast(
        clients,
        &ServerMsg::Event {
            sim_minutes: world.minutes(),
            clock: world.clock(),
            text,
            info,
        },
    );
}

pub(crate) fn broadcast(clients: &Clients, msg: &ServerMsg) {
    let json = encode(msg);
    clients
        .peers
        .lock()
        .unwrap()
        .retain(|id, peer| peer.deliver(*id, json.clone()));
    // 在线名单随连接变化，只发给正在看世界的页面。
    if !matches!(msg, ServerMsg::Players { .. }) {
        clients.tape.record(msg, &json);
    }
}

/// 广播名册，按连接裁剪 thought：旁观连接（未控制角色）去掉所有人的 thought；
/// 控制者只看得到自己控制的那位成员的 thought。录像保留完整名册（未裁剪）。
pub(crate) fn broadcast_roster(clients: &Clients, controls: &Controls, roster: &ServerMsg) {
    let full_json = encode(roster);
    // 录像记录完整名册，所有人都保留 thought
    clients.tape.record(roster, &full_json);
    // 每条连接收到裁剪后的名册
    clients.peers.lock().unwrap().retain(|id, peer| {
        let actor = if peer.player {
            controls.online_actor_of(*id)
        } else {
            controls.actor_of(*id)
        };
        let filtered = filter_roster(roster, actor);
        peer.deliver(*id, encode(&filtered))
    });
}

/// 裁剪名册的 thought 字段：allowed_actor 为 None 时去掉所有人的 thought；
/// 为 Some(actor) 时只保留该 actor 的 thought，其他成员的去掉。
fn filter_roster(roster: &ServerMsg, allowed_actor: Option<&str>) -> ServerMsg {
    let ServerMsg::Roster {
        environment,
        game_mode,
        sim_minutes,
        clock,
        speed,
        pace,
        period,
        holds,
        locales,
    } = roster
    else {
        return roster.clone();
    };
    let locales: Vec<RosterLocale> = locales
        .iter()
        .map(|locale| RosterLocale {
            locale: locale.locale.clone(),
            members: locale
                .members
                .iter()
                .map(|member| {
                    let mut m = member.clone();
                    if !allowed_actor.is_some_and(|actor| actor == member.id) {
                        m.thought = None;
                    }
                    m
                })
                .collect(),
        })
        .collect();
    ServerMsg::Roster {
        environment: environment.clone(),
        game_mode: game_mode.clone(),
        sim_minutes: *sim_minutes,
        clock: clock.clone(),
        speed: *speed,
        pace: *pace,
        period: period.clone(),
        holds: holds.clone(),
        locales,
    }
}
