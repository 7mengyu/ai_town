# T4.2 review package
Base: 3fd143227be70c49f2cecf22e6e6edf6f26d5f02
Head: 999fc58103da27a4f8867ac762f261c6a692d856
999fc581 实现多人联机在线玩家列表
 src/crates/host/src/avatar/command.rs              |  29 ++-
 src/crates/host/src/avatar/mod.rs                  |  32 ++-
 src/crates/host/src/main.rs                        |   1 +
 src/crates/host/src/network.rs                     |  25 +-
 src/crates/host/src/player_token.rs                | 126 +++++------
 src/crates/host/src/runtime.rs                     |  26 ++-
 src/crates/host/tests/player_token.rs              | 252 ++++++++++++++++++++-
 src/crates/host/tests/support/mod.rs               |   2 +-
 src/crates/manager/src/auth.rs                     |   2 +-
 src/crates/manager/src/hosts.rs                    |  21 +-
 src/crates/manager/src/routes.rs                   |   2 +-
 src/crates/manager/tests/network.rs                |  20 ++
 src/crates/protocol/src/client_msg.rs              |   2 +
 src/crates/protocol/src/lib.rs                     |   2 +-
 src/crates/protocol/src/server_msg.rs              |  30 ++-
 src/crates/protocol/tests/wire.rs                  |   2 +
 src/crates/protocol/tests/wire/samples.rs          |   7 +
 src/docs/plans/2026-12-02-multiplayer-town-plan.md |  23 +-
 src/docs/spec/2026-12-02-multiplayer-town-spec.md  |  19 +-
 src/frontend/town-shared/src/protocol.ts           |   7 +
 src/frontend/town-shared/src/shell/hud.css         |  41 +++-
 src/frontend/town-shared/src/shell/panel.ts        |  12 +-
 src/frontend/town-shared/src/shell/panels.ts       |   3 +
 src/frontend/town-shared/src/shell/players.ts      |  35 +++
 src/frontend/town-shared/tests/players.test.mjs    |  19 ++
 src/scripts/tests/towns.test.mjs                   |   9 +-
 26 files changed, 595 insertions(+), 154 deletions(-)
diff --git a/src/crates/host/src/avatar/command.rs b/src/crates/host/src/avatar/command.rs
index 48644af4..7c3ba183 100644
--- a/src/crates/host/src/avatar/command.rs
+++ b/src/crates/host/src/avatar/command.rs
@@ -27,21 +27,21 @@ pub(super) enum AvatarFailure {
     /// 租约失效、恢复窗口已过或恢复凭据不对。
     ControlLost(&'static str),
     /// 同一操作编号已用于其他内容。
     SequenceConflict,
     /// 上一次存盘失败还没恢复。
     SaveNotRecovered,
     Paused,
     /// 附身的村民还没走到。
     Busy(&'static str),
     /// 另一个页面正在控制。
-    Occupied(&'static str),
+    Occupied(String),
     /// 内核规则不允许。
     World(KernelError),
     /// 村民会话交接失败。
     Agent(AgentError),
     Rejected(String),
 }
 
 impl AvatarFailure {
     fn code(&self) -> AvatarResultCode {
         match self {
@@ -60,26 +60,24 @@ impl AvatarFailure {
 }
 
 impl fmt::Display for AvatarFailure {
     fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
         match self {
             Self::WrongWorld => f.write_str("世界已变化，请重新进入"),
             Self::NotReady => f.write_str("请先设置世界观"),
             Self::SequenceConflict => f.write_str("操作编号已用于其他内容"),
             Self::SaveNotRecovered => f.write_str("保存尚未恢复，请稍后重试"),
             Self::Paused => f.write_str("世界已暂停，请先继续运行"),
-            Self::ControlLost(message) | Self::Busy(message) | Self::Occupied(message) => {
-                f.write_str(message)
-            }
+            Self::ControlLost(message) | Self::Busy(message) => f.write_str(message),
+            Self::Occupied(message) | Self::Rejected(message) => f.write_str(message),
             Self::World(error) => write!(f, "{error}"),
             Self::Agent(error) => write!(f, "{error}"),
-            Self::Rejected(message) => f.write_str(message),
         }
     }
 }
 
 impl From<KernelError> for AvatarFailure {
     fn from(error: KernelError) -> Self {
         Self::World(error)
     }
 }
 
@@ -362,57 +360,66 @@ impl Runtime {
     fn enter(
         &mut self,
         connection: u64,
         name: &str,
         appearance: &Appearance,
     ) -> Result<(), AvatarFailure> {
         if let Some(holder) = self.avatar_control.holder_of(kernel::avatar::ID) {
             return if holder == connection {
                 Ok(())
             } else {
-                Err(AvatarFailure::Occupied("化身正在另一页面使用"))
+                Err(AvatarFailure::Occupied("化身正在另一页面使用".into()))
             };
         }
         self.world.avatar_enter(name, appearance.clone())?;
         self.grant_control(connection, kernel::avatar::ID);
         Ok(())
     }
 
     /// 附身村民：内核接管并记下控制归属，村民会话清掉在途请求与等待。同一页面对同一
     /// 村民重复附身算成功；目标被别的页面控制时明确报占用；一个页面想换目标先交还。
     fn take_over(&mut self, connection: u64, resident: &str) -> Result<(), AvatarFailure> {
         if let Some(holder) = self.avatar_control.holder_of(resident) {
             return if holder == connection {
                 Ok(())
             } else {
-                Err(AvatarFailure::Occupied("该村民正被另一个页面控制"))
+                let controller = self.connection_players.get(&holder).filter(|_| {
+                    self.avatar_control
+                        .get(holder)
+                        .is_some_and(|control| control.lease.online())
+                });
+                let message = controller.map_or_else(
+                    || "该村民正被另一个页面控制".into(),
+                    |player| format!("该村民正由 {} 控制", player.nickname),
+                );
+                Err(AvatarFailure::Occupied(message))
             };
         }
         if self.avatar_control.get(connection).is_some() {
             return Err(AvatarFailure::Occupied(
-                "请先交还当前控制目标；一个页面一次只控制一位",
+                "请先交还当前控制目标；一个页面一次只控制一位".into(),
             ));
         }
         let owner = self
             .connection_players
             .get(&connection)
-            .cloned()
+            .map(|player| player.id.clone())
             .unwrap_or_else(|| format!("c{connection}"));
         // 一个玩家身份同时只能控制一位居民：另一个页面（包括断线恢复窗口里的）已经
         // 控制着同一玩家的角色时不再放行；不自动交还那一页，由玩家自己决定。
         for control in self.avatar_control.map.values() {
             if control.lease.connection == connection || control.actor == resident {
                 continue;
             }
             if self.world.controller_of(&control.actor) == Some(owner.as_str()) {
                 return Err(AvatarFailure::Occupied(
-                    "你已在另一个页面控制着一位角色，请先交还或等待重连窗口结束",
+                    "你已在另一个页面控制着一位角色，请先交还或等待重连窗口结束".into(),
                 ));
             }
         }
         self.world.possess_by(resident, &owner)?;
         self.driver
             .runtime
             .player_handover(&mut self.world, resident)?;
         self.grant_control(connection, resident);
         Ok(())
     }
@@ -435,21 +442,21 @@ impl Runtime {
         {
             return Err(AvatarFailure::ControlLost(
                 "控制目标已交还给 AI，请重新附身",
             ));
         }
         // 恢复凭据只在原玩家手里有意义：别的玩家拿着它也接不回控制。
         if let (Some(player), Some(owner)) = (
             self.connection_players.get(&connection),
             self.world.controller_of(&actor),
         ) {
-            if owner != player.as_str() {
+            if owner != player.id {
                 return Err(AvatarFailure::ControlLost("控制已丢失，请重新附身"));
             }
         }
         self.avatar_control.remove(holder);
         self.grant_control(connection, &actor);
         Ok(())
     }
 
     /// 交还控制：附身的村民还给 AI，化身离场；只撤这个连接的租约，别的连接不受影响。
     fn release_player(&mut self, connection: u64) -> Result<(), AvatarFailure> {
diff --git a/src/crates/host/src/avatar/mod.rs b/src/crates/host/src/avatar/mod.rs
index b75392d6..113c7876 100644
--- a/src/crates/host/src/avatar/mod.rs
+++ b/src/crates/host/src/avatar/mod.rs
@@ -6,24 +6,24 @@ mod lease;
 mod tick;
 mod view;
 
 use crate::{
     network::{self, Clients, NetworkEvent},
     runtime::Runtime,
 };
 use command::{AvatarFailure, AvatarRequest};
 use kernel::KernelError;
 use lease::Lease;
-use protocol::{ClientMsg, ServerMsg};
+use protocol::{ClientMsg, PlayerView, ServerMsg};
 use serde_json::Value;
 use std::{
-    collections::BTreeMap,
+    collections::{BTreeMap, BTreeSet},
     time::{Duration, Instant},
 };
 
 /// 每个世界一份：哪些连接各在控制谁。一个连接一次控制一位居民或化身；同一目标
 /// 同时只能被一个连接控制（kernel 的附身互斥与这里的租约表共同保证）。不存档。
 #[derive(Clone, Default)]
 pub(crate) struct Controls {
     map: BTreeMap<u64, Control>,
 }
 
@@ -154,24 +154,22 @@ impl Runtime {
                     // 存盘失败由检查点自己记日志；断线本身不需要回执。
                     let _ = self.checkpoint(true);
                 }
             }
             NetworkEvent::Command {
                 connection,
                 message,
                 player,
                 trusted,
             } => {
-                if let Some(ref p) = player {
-                    self.connection_players
-                        .entry(connection)
-                        .or_insert_with(|| p.clone());
+                if let Some(player) = player {
+                    self.connection_players.entry(connection).or_insert(player);
                 }
                 match *message {
                     ClientMsg::Avatar {
                         world_id,
                         request_id,
                         epoch,
                         sequence,
                         command,
                     } => self.avatar_command(
                         connection,
@@ -186,20 +184,42 @@ impl Runtime {
                     ),
                     message @ ClientMsg::AvatarInput { .. } => {
                         self.avatar_input(connection, message, Instant::now())
                     }
                     other => self.command(connection, trusted, other, clients),
                 }
             }
         }
     }
 
+    pub(crate) fn players_view(&self) -> Vec<PlayerView> {
+        let mut seen = BTreeSet::new();
+        let mut players: Vec<_> = self
+            .avatar_control
+            .online()
+            .into_iter()
+            .filter_map(|(connection, actor)| {
+                let player = self.connection_players.get(&connection)?;
+                let actor = self.world.actor(&actor)?;
+                if !actor.present() || !actor.player_controlled() || actor.needs.body.dead {
+                    return None;
+                }
+                seen.insert(&player.id).then(|| PlayerView {
+                    nickname: player.nickname.clone(),
+                    character_name: actor.name.clone(),
+                })
+            })
+            .collect();
+        players.sort_by(|a, b| a.nickname.cmp(&b.nickname));
+        players
+    }
+
     /// 命令或输入带的控制代次必须是这个连接当前在线的租约。
     fn check_control(&self, connection: u64, epoch: &str) -> Result<(), AvatarFailure> {
         if self
             .avatar_control
             .get(connection)
             .is_some_and(|c| c.lease.admits(connection, epoch))
         {
             Ok(())
         } else {
             Err(AvatarFailure::ControlLost("你离开了一会儿，已自动退出控制"))
diff --git a/src/crates/host/src/main.rs b/src/crates/host/src/main.rs
index 88882a5b..464466c7 100644
--- a/src/crates/host/src/main.rs
+++ b/src/crates/host/src/main.rs
@@ -246,20 +246,21 @@ fn build_runtime(
         store,
         population,
         library,
         prop_library,
         tasks: host::tasks::TaskPool::new(2, 4),
         save_failed: false,
         tape: Default::default(),
         reels,
         watchers: Default::default(),
         connection_players: std::collections::BTreeMap::new(),
+        published_players: Vec::new(),
         multiplayer: args.player_token_key.is_some(),
     })
 }
 
 /// 按存档恢复村民会话；上次退出时玩家附身的村民交还给 AI。
 fn start_driver(
     world: &mut World,
     population: &Population,
     world_settings: &WorldSettings,
     args: &Args,
diff --git a/src/crates/host/src/network.rs b/src/crates/host/src/network.rs
index 1921ba5d..04b1b040 100644
--- a/src/crates/host/src/network.rs
+++ b/src/crates/host/src/network.rs
@@ -1,13 +1,13 @@
 //! WebSocket 会话与广播。只传输消息，不读取或修改运行配置。
 use crate::avatar::Controls;
-use host::{recording::Tape, HostError};
+use host::{player_token::PlayerIdentity, recording::Tape, HostError};
 use kernel::World;
 use protocol::{ClientMsg, EventInfo, RosterLocale, ServerMsg};
 use std::collections::BTreeMap;
 use std::io::ErrorKind;
 use std::net::{Shutdown, TcpListener, TcpStream};
 use std::sync::{
     mpsc::{sync_channel, Receiver, SyncSender, TryRecvError, TrySendError},
     Arc, Mutex,
 };
 use std::{
@@ -63,22 +63,22 @@ type Peers = Arc<Mutex<BTreeMap<u64, Peer>>>;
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
-        /// 玩家 token 验证通过时的玩家 ID；未验证时为空。
-        player: Option<String>,
+        /// 玩家 token 验证通过时的玩家身份；未验证时为空。
+        player: Option<PlayerIdentity>,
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
@@ -157,46 +157,46 @@ pub(crate) fn listen(
             if let Err(error) = spawned {
                 eprintln!("[host] 开不了连接线程，丢掉一条新连接：{error}");
             }
         }
     });
     Ok((Clients { peers, tape }, from_net, actual_port))
 }
 
 /// 握手：校验会话标识与玩家 token，成功后先发世界身份。任何一步失败都丢弃这条连接。
 /// 握手请求照 HANDSHAKE_WAIT 等；握完把读等待换成 READ_WAIT，再交给 serve_connection。
-/// 返回 (WebSocket, 玩家 ID, 是否受信)。玩家 token 验证通过时返回玩家 ID，否则为 None；
+/// 返回 (WebSocket, 玩家身份, 是否受信)。玩家 token 验证通过时返回玩家身份，否则为 None；
 /// 受信表示配了玩家 token 密钥、这条连接没带玩家 token，且会话校验通过（管理服务的内部连接）。
 fn handshake(
     stream: TcpStream,
     token: Option<&str>,
     player_token_key: Option<&str>,
     greeting: Option<&str>,
-) -> Option<(WebSocket<TcpStream>, Option<String>, bool)> {
+) -> Option<(WebSocket<TcpStream>, Option<PlayerIdentity>, bool)> {
     stream.set_nodelay(true).ok();
     stream.set_read_timeout(Some(HANDSHAKE_WAIT)).ok();
     stream.set_write_timeout(Some(WRITE_TIMEOUT)).ok();
     let expected = token.map(|t| format!("session={t}"));
     let key = player_token_key.map(str::to_owned);
     let now = std::time::SystemTime::now()
         .duration_since(std::time::UNIX_EPOCH)
         .map(|d| d.as_secs())
         .unwrap_or(0);
-    let mut player_id: Option<String> = None;
+    let mut player = None;
     let mut trusted = false;
     let mut ws = tungstenite::accept_hdr(stream, |request: &Request, response: Response| {
         let query = request.uri().query().unwrap_or("");
         // Check player token first (takes precedence)
         if let Some(player_value) = query.split('&').find_map(|p| p.strip_prefix("player=")) {
             if let Some(ref k) = key {
-                if let Some(id) = host::player_token::verify(k, player_value, now) {
-                    player_id = Some(id);
+                if let Some(identity) = host::player_token::verify(k, player_value, now) {
+                    player = Some(identity);
                     return Ok(response);
                 }
             }
             // Player token provided but invalid or no key configured
             return Err(tungstenite::http::Response::builder()
                 .status(403)
                 .body(Some("世界连接已失效，请从小镇列表重新进入".into()))
                 .unwrap());
         }
         // Fall back to session token compat
@@ -215,30 +215,30 @@ fn handshake(
         }
     })
     .ok()?;
     // 换不回短等待的连接不能用：往后每读一次都要等满握手的时限，广播跟着晚到。
     ws.get_ref().set_read_timeout(Some(READ_WAIT)).ok()?;
     if let Some(greeting) = greeting {
         if ws.send(Message::Text(greeting.into())).is_err() {
             return None;
         }
     }
-    Some((ws, player_id, trusted))
+    Some((ws, player, trusted))
 }
 
 /// 一条连接：把广播队列全部发出，再读一条客户端命令（超时即过），直到任一方向断开。
 fn serve_connection(
     mut ws: WebSocket<TcpStream>,
     rx: Receiver<String>,
     to_sim: SyncSender<NetworkEvent>,
     connection: u64,
-    player: Option<String>,
+    player: Option<PlayerIdentity>,
     trusted: bool,
     peers: &Peers,
 ) {
     loop {
         loop {
             match rx.try_recv() {
                 Ok(msg) => {
                     if !send(&mut ws, connection, msg) {
                         return;
                     }
@@ -348,21 +348,24 @@ pub(crate) fn broadcast_event(clients: &Clients, world: &World, text: String, in
     );
 }
 
 pub(crate) fn broadcast(clients: &Clients, msg: &ServerMsg) {
     let json = encode(msg);
     clients
         .peers
         .lock()
         .unwrap()
         .retain(|id, peer| peer.deliver(*id, json.clone()));
-    clients.tape.record(msg, &json);
+    // 在线名单随连接变化，只发给正在看世界的页面。
+    if !matches!(msg, ServerMsg::Players { .. }) {
+        clients.tape.record(msg, &json);
+    }
 }
 
 /// 广播名册，按连接裁剪 thought：旁观连接（未控制角色）去掉所有人的 thought；
 /// 控制者只看得到自己控制的那位成员的 thought。录像保留完整名册（未裁剪）。
 pub(crate) fn broadcast_roster(clients: &Clients, controls: &Controls, roster: &ServerMsg) {
     let full_json = encode(roster);
     // 录像记录完整名册，所有人都保留 thought
     clients.tape.record(roster, &full_json);
     // 每条连接收到裁剪后的名册
     clients.peers.lock().unwrap().retain(|id, peer| {
diff --git a/src/crates/host/src/player_token.rs b/src/crates/host/src/player_token.rs
index 24f61129..1bf73b5a 100644
--- a/src/crates/host/src/player_token.rs
+++ b/src/crates/host/src/player_token.rs
@@ -1,13 +1,13 @@
 //! Player token signing and verification: HMAC-SHA256 with hex-encoded signatures.
-//! Token format: "{player}.{expires_unix}.{signature_hex}"
-//! The signature covers "{player}.{expires_unix}".
+//! Token format: "{player}.{nickname_hex}.{expires_unix}.{signature_hex}".
+//! The signature covers all three claims. Hex keeps UTF-8 nicknames safe in the WebSocket URL.
 use sha2::{Digest, Sha256};
 
 const IPAD: u8 = 0x36;
 const OPAD: u8 = 0x5c;
 const BLOCK_SIZE: usize = 64;
 
 fn hmac_sha256(key: &[u8], message: &[u8]) -> Vec<u8> {
     let key = if key.len() > BLOCK_SIZE {
         let mut hashed = [0u8; 32];
         hashed.copy_from_slice(&Sha256::digest(key));
@@ -24,137 +24,123 @@ fn hmac_sha256(key: &[u8], message: &[u8]) -> Vec<u8> {
     let outer: Vec<u8> = key.iter().map(|b| b ^ OPAD).collect();
 
     let inner_hash = Sha256::digest([&inner[..], message].concat());
     Sha256::digest([&outer[..], &inner_hash[..]].concat()).to_vec()
 }
 
 fn to_hex(bytes: &[u8]) -> String {
     bytes.iter().map(|b| format!("{b:02x}")).collect()
 }
 
-/// Sign a player token: HMAC-SHA256(key, "{player}.{expires}").
-/// Returns "{player}.{expires}.{signature_hex}".
-pub fn sign(key: &str, player: &str, expires: u64) -> Result<String, String> {
-    if player.contains('.') {
-        return Err("player id must not contain '.'".into());
-    }
-    let message = format!("{player}.{expires}");
-    let sig = hmac_sha256(key.as_bytes(), message.as_bytes());
-    Ok(format!("{player}.{expires}.{}", to_hex(&sig)))
+#[derive(Clone)]
+pub struct PlayerIdentity {
+    pub id: String,
+    pub nickname: String,
 }
 
-/// Verify a player token. Returns Some(player_id) if valid, None otherwise.
-/// All comparisons run in constant-ish time: no early exit leaks format or length
-/// information. The HMAC-SHA256 output is always 32 bytes; we always decode hex into
-/// a 32-byte buffer (zero-filled on invalid input) and compare.
-pub fn verify(key: &str, token: &str, now: u64) -> Option<String> {
-    let mut parts = token.rsplitn(3, '.');
-    let sig_hex = parts.next().unwrap_or("");
-    let expires_str = parts.next().unwrap_or("");
-    let player = parts.next().unwrap_or("");
-
-    if player.is_empty() {
-        return None;
+pub fn sign(key: &str, player: &str, nickname: &str, expires: u64) -> Result<String, String> {
+    if player.is_empty() || player.contains('.') {
+        return Err("player id must be non-empty and not contain '.'".into());
     }
-
-    // Parse expires; invalid / non-numeric becomes 0 (which is always expired:
-    // now > 0, so diff below will fail). We still compute the full HMAC and
-    // run the same comparison so the timing path does not branch on validity.
-    let expires: u64 = expires_str.parse().unwrap_or(0);
-    let message = format!("{player}.{expires}");
-    let expected = hmac_sha256(key.as_bytes(), message.as_bytes());
-    let provided = from_hex_fixed(sig_hex, expected.len());
-    let mut diff = 0u8;
-    for i in 0..expected.len() {
-        diff |= provided[i] ^ expected[i];
-    }
-    if diff == 0 && now <= expires {
-        Some(player.to_string())
-    } else {
-        None
+    if nickname.is_empty() {
+        return Err("player nickname must be non-empty".into());
     }
+    let claims = format!("{player}.{}.{expires}", to_hex(nickname.as_bytes()));
+    let sig = hmac_sha256(key.as_bytes(), claims.as_bytes());
+    Ok(format!("{claims}.{}", to_hex(&sig)))
 }
 
-/// Decode hex into a fixed-length buffer. If the input is not exactly
-/// `len * 2` hex characters or contains invalid hex, returns a zero-filled
-/// buffer that will fail constant-time comparison without leaking length
-/// information.
-fn from_hex_fixed(text: &str, len: usize) -> Vec<u8> {
-    let bytes = text.as_bytes();
-    if bytes.len() != len * 2 {
-        return vec![0u8; len];
+/// Verify the signature over the exact claims before trusting the identity.
+pub fn verify(key: &str, token: &str, now: u64) -> Option<PlayerIdentity> {
+    let (claims, sig_hex) = token.rsplit_once('.')?;
+    let (identity, expires) = claims.rsplit_once('.')?;
+    let (id, nickname_hex) = identity.split_once('.')?;
+    let expires = expires.parse::<u64>().ok()?;
+    if id.is_empty() || sig_hex.len() != 64 {
+        return None;
     }
-    let mut out = vec![0u8; len];
-    let mut valid = true;
-    for i in 0..len {
-        let hi = hex_digit(bytes[i * 2]);
-        let lo = hex_digit(bytes[i * 2 + 1]);
-        if hi > 15 || lo > 15 {
-            valid = false;
-        }
-        out[i] = hi * 16 + lo;
+    let provided = from_hex(sig_hex)?;
+    let expected = hmac_sha256(key.as_bytes(), claims.as_bytes());
+    let diff = provided
+        .iter()
+        .zip(expected)
+        .fold(0u8, |diff, (a, b)| diff | (a ^ b));
+    if diff != 0 || now > expires {
+        return None;
     }
-    if !valid {
-        return vec![0u8; len];
+    let nickname = String::from_utf8(from_hex(nickname_hex)?).ok()?;
+    (!nickname.is_empty()).then(|| PlayerIdentity {
+        id: id.to_owned(),
+        nickname,
+    })
+}
+
+fn from_hex(text: &str) -> Option<Vec<u8>> {
+    if text.len() % 2 != 0 {
+        return None;
     }
-    out
+    text.as_bytes()
+        .chunks_exact(2)
+        .map(|pair| Some((hex_digit(pair[0])? << 4) | hex_digit(pair[1])?))
+        .collect()
 }
 
-fn hex_digit(b: u8) -> u8 {
+fn hex_digit(b: u8) -> Option<u8> {
     match b {
-        b'0'..=b'9' => b - b'0',
-        b'a'..=b'f' => b - b'a' + 10,
-        b'A'..=b'F' => b - b'A' + 10,
-        _ => 255,
+        b'0'..=b'9' => Some(b - b'0'),
+        b'a'..=b'f' => Some(b - b'a' + 10),
+        b'A'..=b'F' => Some(b - b'A' + 10),
+        _ => None,
     }
 }
 
 #[cfg(test)]
 mod tests {
     use super::*;
 
     const KEY: &str = "test-key-32-bytes-long-!!!!!!";
 
     #[test]
     fn sign_and_verify_roundtrip() {
-        let token = sign(KEY, "player1", 9999999999).unwrap();
+        let token = sign(KEY, "player1", "玩家_甲", 9999999999).unwrap();
         let player = verify(KEY, &token, 100).unwrap();
-        assert_eq!(player, "player1");
+        assert_eq!(player.id, "player1");
+        assert_eq!(player.nickname, "玩家_甲");
     }
 
     #[test]
     fn expired_token_is_rejected() {
-        let token = sign(KEY, "player1", 100).unwrap();
+        let token = sign(KEY, "player1", "Alpha", 100).unwrap();
         assert!(verify(KEY, &token, 101).is_none());
     }
 
     #[test]
     fn tampered_signature_is_rejected() {
-        let token = sign(KEY, "player1", 9999999999).unwrap();
+        let token = sign(KEY, "player1", "Alpha", 9999999999).unwrap();
         // Change last character of signature
         let mut chars: Vec<char> = token.chars().collect();
         let last = chars.len() - 1;
         chars[last] = if chars[last] == 'a' { 'b' } else { 'a' };
         let tampered: String = chars.into_iter().collect();
         assert!(verify(KEY, &tampered, 100).is_none());
     }
 
     #[test]
     fn wrong_key_is_rejected() {
-        let token = sign(KEY, "player1", 9999999999).unwrap();
+        let token = sign(KEY, "player1", "Alpha", 9999999999).unwrap();
         assert!(verify("different-key", &token, 100).is_none());
     }
 
     #[test]
     fn malformed_token_is_rejected() {
         assert!(verify(KEY, "not-a-token", 100).is_none());
         assert!(verify(KEY, "a.b", 100).is_none());
         assert!(verify(KEY, "a.b.nothex", 100).is_none());
         assert!(verify(KEY, "", 100).is_none());
         assert!(verify(KEY, ".100.sig", 100).is_none());
     }
 
     #[test]
     fn player_id_with_dot_is_rejected_on_sign() {
-        assert!(sign(KEY, "bad.id", 9999999999).is_err());
+        assert!(sign(KEY, "bad.id", "Alpha", 9999999999).is_err());
     }
 }
diff --git a/src/crates/host/src/runtime.rs b/src/crates/host/src/runtime.rs
index e6557bde..d8d014d0 100644
--- a/src/crates/host/src/runtime.rs
+++ b/src/crates/host/src/runtime.rs
@@ -4,25 +4,26 @@
 use crate::{
     join::JoinRequest,
     network::{broadcast, broadcast_event, broadcast_roster, send_to, Clients},
     resident_driver::ResidentDriver,
     settings::Settings,
     startup::WorldSetup,
     transaction::Abort,
 };
 use agent::AgentError;
 use host::{
-    library::Library, population::Population, tasks::TaskPool, world_settings::valid_speed,
-    HostError,
+    library::Library, player_token::PlayerIdentity, population::Population, tasks::TaskPool,
+    world_settings::valid_speed, HostError,
 };
 use kernel::World;
-use protocol::{Alert, ClientMsg, ContentCommand, EventInfo, ServerMsg, WeatherCode};
+use protocol::{Alert, ClientMsg, ContentCommand, EventInfo, PlayerView, ServerMsg, WeatherCode};
+use std::collections::BTreeMap;
 
 pub(crate) struct Runtime {
     /// 建新世界的地图数据与规则；重置时用它再建一次。
     pub setup: WorldSetup,
     pub avatar_control: crate::avatar::Controls,
     pub world_settings: host::world_settings::WorldSettings,
     pub world: World,
     /// 玩家选定的速度：正常速度（见 base_pace）的倍数，0 为暂停，界面上只有 0 和 1；随存档保存。
     pub speed: f64,
     /// 这一拍实际的推进速度（模拟分钟 / 现实秒）：大家都在做一件还要好一阵的事时比正常速度快
@@ -37,22 +38,24 @@ pub(crate) struct Runtime {
     /// 连接测试、模板生成这类一次性模型调用的有界池。
     pub tasks: TaskPool,
     /// 上一次存盘是否失败；只在状态变化时写日志，避免每秒刷屏。
     pub save_failed: bool,
     /// 录像：广播都过它一遍（见 host::recording）；和网络层共用一份
     pub tape: host::recording::Tape,
     /// 开新一卷录像要的小镇目录与地图；世界不存档时为空
     pub reels: Option<crate::recording_commands::ReelSource>,
     /// 各连接在看哪位村民的角色卡细节（见 resident_detail.rs）
     pub watchers: crate::resident_detail::Watchers,
-    /// 连接编号 -> 玩家 ID（由 player token 握手时绑定）
-    pub(crate) connection_players: std::collections::BTreeMap<u64, String>,
+    /// 连接编号 -> 玩家身份（由 player token 握手时绑定）
+    pub(crate) connection_players: BTreeMap<u64, PlayerIdentity>,
+    /// 上次广播的在线玩家，名单变化时才推送。
+    pub(crate) published_players: Vec<PlayerView>,
     /// 多人联机：host 配了玩家 token 密钥；玩家连接不能直接改角色库或新建居民
     pub multiplayer: bool,
 }
 
 /// 一条消息发给谁。
 #[derive(Debug, Clone, Copy, PartialEq, Eq)]
 pub(crate) enum To {
     /// 发出命令的连接：命令的回执、查询结果与错误。
     Sender,
     /// 所有连接：命令改动后的世界与设定状态。
@@ -289,20 +292,21 @@ impl Runtime {
                 request_id: request_id.clone(),
                 resident_id: resident_id.clone(),
                 exists: false,
                 alive: false,
             },
             // 没有专用回执：门槛只可能拦下其中的 SetSpeed。
             ClientMsg::Avatar { .. }
             | ClientMsg::AvatarInput { .. }
             | ClientMsg::GetChatHistory { .. }
             | ClientMsg::GetWorldSettings
+            | ClientMsg::GetPlayers
             | ClientMsg::GetRecordings
             | ClientMsg::GetProps
             | ClientMsg::ValidateProp { .. }
             | ClientMsg::SaveProp { .. }
             | ClientMsg::DeleteProp { .. }
             | ClientMsg::SetSpeed { .. }
             | ClientMsg::GetModelConfig
             | ClientMsg::SetModelConfig { .. }
             | ClientMsg::SetResidentModel { .. }
             | ClientMsg::RestartBuiltinModel { .. }
@@ -347,20 +351,23 @@ impl Runtime {
             } => self.save_weather(kernel::weather::WeatherRequest {
                 request_id,
                 expected_revision,
                 mode,
                 kind,
             }),
             Avatar { .. } | AvatarInput { .. } => {
                 Outcome::reply(error_msg("化身命令走专门的入口".into()))
             }
             GetWorldSettings => Outcome::reply(self.world_settings_msg()),
+            GetPlayers => Outcome::reply(ServerMsg::Players {
+                players: self.players_view(),
+            }),
             BeginPrefabSetup {
                 request_id,
                 setup_id,
                 expected_revision,
                 plan,
                 ..
             } => self.begin_prefab_setup(request_id, setup_id, expected_revision, plan),
             AdvancePrefabSetup {
                 request_id,
                 setup_id,
@@ -707,20 +714,27 @@ impl Runtime {
             clients,
         ) {
             eprintln!("[host] {error}");
         }
         if inventory_before != self.world.inventory().revision() {
             broadcast(clients, &self.props_message());
         }
         broadcast_roster(clients, &self.avatar_control, &self.roster());
         self.publish_details(clients);
         self.avatar_publish(clients);
+        if self.multiplayer {
+            let players = self.players_view();
+            if players != self.published_players {
+                self.published_players.clone_from(&players);
+                broadcast(clients, &ServerMsg::Players { players });
+            }
+        }
         self.report_tape(clients);
     }
 
     /// 这一拍的推进速度。平时按正常速度走，走路、交谈都看得清；只有大家都在做一件还要好一阵的事
     /// （都睡了、都在干活）时才快进：每拍加快一点，最多每秒一小时，离最近一个人做完越近越慢，
     /// 到点时正好回到正常速度，接着出门的人不会一闪而过。
     /// 有人要做决定、玩家在控制化身或有人倒下时不快进，回复也就不会因为世界跑得太快而过时；
     /// 有人还没有能用的模型时也不快进。
     fn next_pace(&self) -> f64 {
         let normal = self.normal_pace();
@@ -885,20 +899,21 @@ fn world_id_of(msg: &ClientMsg) -> Option<&str> {
         | ClientMsg::SetResidentAppearance { world_id, .. }
         | ClientMsg::SetResidentBody { world_id, .. } => Some(world_id),
         ClientMsg::CreatePlayerCharacter { world_id, .. } => Some(world_id),
         // 化身命令自己核对世界，查加入结果按世界编号查不到就返回空。
         ClientMsg::Avatar { .. }
         | ClientMsg::AvatarInput { .. }
         | ClientMsg::GetResidentJoinResult { .. }
         | ClientMsg::GetResidentStatus { .. } => None,
         ClientMsg::GetChatHistory { .. }
         | ClientMsg::GetWorldSettings
+        | ClientMsg::GetPlayers
         | ClientMsg::GetRecordings
         | ClientMsg::GetProps
         | ClientMsg::ValidateProp { .. }
         | ClientMsg::SaveProp { .. }
         | ClientMsg::DeleteProp { .. }
         | ClientMsg::SetSpeed { .. }
         | ClientMsg::GetModelConfig
         | ClientMsg::SetModelConfig { .. }
         | ClientMsg::SetResidentModel { .. }
         | ClientMsg::RestartBuiltinModel { .. }
@@ -936,20 +951,21 @@ fn requires_ready(msg: &ClientMsg) -> bool {
         | ClientMsg::SetResidentAppearance { .. }
         | ClientMsg::SetResidentBody { .. } => true,
         ClientMsg::CreatePlayerCharacter { .. } => true,
         ClientMsg::GameModeControl { .. } => true,
         ClientMsg::SetSpeed { speed, .. } => *speed > 0.0,
         ClientMsg::Content { command, .. } => !matches!(command, ContentCommand::Detail { .. }),
         ClientMsg::Avatar { .. }
         | ClientMsg::AvatarInput { .. }
         | ClientMsg::GetChatHistory { .. }
         | ClientMsg::GetWorldSettings
+        | ClientMsg::GetPlayers
         | ClientMsg::BeginPrefabSetup { .. }
         | ClientMsg::AdvancePrefabSetup { .. }
         | ClientMsg::SetWorldview { .. }
         | ClientMsg::SetPhysiology { .. }
         | ClientMsg::SetMiracles { .. }
         | ClientMsg::SetClimate { .. }
         | ClientMsg::SetRecording { .. }
         | ClientMsg::GetRecordings
         | ClientMsg::DeleteRecording { .. }
         | ClientMsg::SetStrangers { .. }
diff --git a/src/crates/host/tests/player_token.rs b/src/crates/host/tests/player_token.rs
index be498986..fc222302 100644
--- a/src/crates/host/tests/player_token.rs
+++ b/src/crates/host/tests/player_token.rs
@@ -1,20 +1,25 @@
 //! Player token handshake integration tests: host started with --player-token-key
 //! validates ?player=<token> at WebSocket upgrade.
 use crate::avatar::{command, state};
 use crate::support::*;
 use host::player_token;
-use serde_json::json;
+use serde_json::{json, Value};
+use std::fs;
 use std::net::TcpStream;
-use std::time::{Duration, SystemTime, UNIX_EPOCH};
+use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
 
 const KEY: &str = "test-key-for-player-token-tests";
+// 固定样本由独立的 HMAC 实现生成，以免签发与验证同时出错时测试仍通过。
+const ALPHA: &str = "player-alpha.e78ea9e5aeb65fe794b2.9999999999.7e33cf8169e66a7523495bb47f083941fa53dfc1b0ace5f02aab125567a33999";
+const BETA: &str = "player-beta.42657461.9999999999.9a40c88a2b512cb49969e8130934753f658374e555e3af8c4e0595643c73a70e";
+const OBSERVER: &str = "player-observer.4f62736572766572.9999999999.a1d3b81b7dff77d74d235210d5ec635788efaf5dde5a622f7357478086e8e9de";
 
 fn unix_now() -> u64 {
     SystemTime::now()
         .duration_since(UNIX_EPOCH)
         .unwrap()
         .as_secs()
 }
 
 /// Connect to the same host with a player token query parameter.
 fn connect_with_player(
@@ -70,63 +75,69 @@ fn anonymous_connection_works_with_player_token_key() {
 
 /// A valid player token connects and the connection can receive data.
 #[test]
 fn valid_player_token_connects() {
     let mut town = Town::new();
     town.persistent = false;
     town.setup = false;
     town.args = vec!["--player-token-key".into(), KEY.into()];
     let ws = town.start();
 
-    let token = player_token::sign(KEY, "test-player-1", unix_now() + 3600).unwrap();
+    let token = player_token::sign(KEY, "test-player-1", "Test1", unix_now() + 3600).unwrap();
     let mut ws2 = connect_with_player(&ws, &token).expect("valid player token should connect");
 
     // Should be able to ask for world settings
     let settings = reply(
         &mut ws2,
         json!({"type":"get_world_settings"}),
         "world_settings",
     );
     assert!(settings["state"]["world_id"].is_string());
 }
 
 /// An invalid signature (tampered) should be rejected with 403.
 #[test]
 fn bad_signature_is_rejected() {
     let mut town = Town::new();
     town.persistent = false;
     town.setup = false;
     town.args = vec!["--player-token-key".into(), KEY.into()];
     let ws = town.start();
 
-    let token = player_token::sign(KEY, "test-player-1", unix_now() + 3600).unwrap();
+    let token = player_token::sign(KEY, "test-player-1", "Test1", unix_now() + 3600).unwrap();
     // Corrupt the signature by flipping the last hex char
     let mut chars: Vec<char> = token.chars().collect();
     let last = chars.len() - 1;
     chars[last] = if chars[last] == 'a' { 'b' } else { 'a' };
     let bad_token: String = chars.into_iter().collect();
 
     let result = connect_with_player(&ws, &bad_token);
     assert!(result.is_err(), "bad signature should be rejected");
 }
 
 /// An expired token should be rejected with 403.
 #[test]
 fn expired_token_is_rejected() {
     let mut town = Town::new();
     town.persistent = false;
     town.setup = false;
     town.args = vec!["--player-token-key".into(), KEY.into()];
     let ws = town.start();
 
     // Token that expired 1 hour ago
-    let token = player_token::sign(KEY, "test-player-1", unix_now().saturating_sub(3600)).unwrap();
+    let token = player_token::sign(
+        KEY,
+        "test-player-1",
+        "Test1",
+        unix_now().saturating_sub(3600),
+    )
+    .unwrap();
     let result = connect_with_player(&ws, &token);
     assert!(result.is_err(), "expired token should be rejected");
 }
 
 /// A malformed player token should be rejected.
 #[test]
 fn malformed_player_token_is_rejected() {
     let mut town = Town::new();
     town.persistent = false;
     town.setup = false;
@@ -140,21 +151,22 @@ fn malformed_player_token_is_rejected() {
 /// When both player and session params are present, player takes precedence.
 /// A valid player token with a wrong session should still connect.
 #[test]
 fn player_token_takes_precedence_over_session() {
     let mut town = Town::new();
     town.persistent = false;
     town.setup = false;
     town.args = vec!["--player-token-key".into(), KEY.into()];
     let ws = town.start();
 
-    let token = player_token::sign(KEY, "test-player-precedence", unix_now() + 3600).unwrap();
+    let token =
+        player_token::sign(KEY, "test-player-precedence", "Test1", unix_now() + 3600).unwrap();
     // Both params present; player should win even with wrong session
     let mut ws2 = connect_with_both(&ws, &token, "wrong-session")
         .expect("player token should take precedence");
 
     let settings = reply(
         &mut ws2,
         json!({"type":"get_world_settings"}),
         "world_settings",
     );
     assert!(settings["state"]["world_id"].is_string());
@@ -177,22 +189,21 @@ fn old_anonymous_path_unchanged_without_player_key() {
 
 /// 附身归属写的是 token 里的玩家 id，不是 host 内部的连接编号。
 #[test]
 fn player_token_binds_possession_ownership_to_player_identity() {
     let mut town = Town::new();
     town.args = map_args(MAP_2D);
     town.args.extend(["--player-token-key".into(), KEY.into()]);
     let mut host_ws = town.start();
     let resident = join_id(&mut host_ws, "tpl_a");
 
-    let token = player_token::sign(KEY, "player-alpha", unix_now() + 3600).unwrap();
-    let mut player_ws = connect_with_player(&host_ws, &token).expect("有效 player token 应能连接");
+    let mut player_ws = connect_with_player(&host_ws, ALPHA).expect("有效 player token 应能连接");
     let base = state(&mut player_ws);
     let possessed = command(
         &mut player_ws,
         &base,
         1,
         json!({"kind":"possess","resident":resident}),
     );
     assert_eq!(possessed["ok"], true, "{possessed}");
 
     // 名册广播给所有连接：被附身居民的控制归属应是玩家 id。
@@ -206,31 +217,252 @@ fn player_token_binds_possession_ownership_to_player_identity() {
         .into_iter()
         .find(|member| member["id"] == resident)
         .expect("名册里应有被附身的居民");
     assert_eq!(
         member["controlled_by"], "player-alpha",
         "控制归属应为 token 里的玩家 id：{member}"
     );
     town.shutdown();
 }
 
+#[test]
+fn nickname_claim_cannot_be_changed_without_resigning() {
+    let mut town = players_town();
+    let ws = town.start();
+    let tampered = ALPHA.replacen("e78ea9e5aeb65fe794b2", "416c706861", 1);
+    assert!(
+        connect_with_player(&ws, &tampered).is_err(),
+        "未重新签名的昵称不得通过握手"
+    );
+}
+
+#[test]
+fn non_hex_player_signature_is_rejected() {
+    let (claims, _) = ALPHA.rsplit_once('.').unwrap();
+    let invalid = format!("{claims}.{}", "z".repeat(64));
+    assert!(player_token::verify(KEY, &invalid, unix_now()).is_none());
+}
+
+fn players_town() -> Town {
+    let mut town = Town::new();
+    town.args = map_args(MAP_2D);
+    town.args.extend(["--player-token-key".into(), KEY.into()]);
+    town.session = Some("players-test-session".into());
+    town
+}
+
+#[track_caller]
+fn request_players(ws: &mut tungstenite::WebSocket<TcpStream>) -> Value {
+    send(ws, json!({"type":"get_players"}));
+    let reply = until(ws, |m| {
+        matches!(m["type"].as_str(), Some("players" | "error"))
+    });
+    assert_eq!(reply["type"], "players", "{reply}");
+    reply["players"].clone()
+}
+
+#[track_caller]
+fn possess(ws: &mut tungstenite::WebSocket<TcpStream>, resident: &str) -> Value {
+    let before = state(ws);
+    let entered = command(
+        ws,
+        &before,
+        1,
+        json!({"kind":"possess","resident":resident}),
+    );
+    assert_eq!(entered["ok"], true, "{entered}");
+    entered["state"].clone()
+}
+
+#[test]
+fn player_list_shows_only_authenticated_controllers_once() {
+    let mut town = players_town();
+    let mut internal = town.start();
+    let alice = join_id(&mut internal, "tpl_a");
+    let bob = join_id(&mut internal, "tpl_b");
+    let third = join_id(&mut internal, "tpl_c");
+    let mut observer = connect_with_player(&internal, OBSERVER).unwrap();
+    assert_eq!(request_players(&mut observer), json!([]));
+
+    // 带 session 的管理服务即使持有控制也没有签名的玩家身份。
+    possess(&mut internal, &third);
+    let mut alpha = connect_with_player(&internal, ALPHA).unwrap();
+    let held = possess(&mut alpha, &alice);
+    let mut second_page = connect_with_player(&internal, ALPHA).unwrap();
+    let base = state(&mut second_page);
+    let denied = command(
+        &mut second_page,
+        &base,
+        1,
+        json!({"kind":"possess","resident":bob}),
+    );
+    assert_eq!(denied["code"], "occupied", "{denied}");
+    let mut beta = connect_with_player(&internal, BETA).unwrap();
+    possess(&mut beta, &bob);
+
+    let pushed = until(&mut observer, |m| {
+        m["type"] == "players" && m["players"].as_array().is_some_and(|p| p.len() >= 2)
+    });
+    let expected = json!([
+        {"nickname":"Beta","character_name":"阿乙"},
+        {"nickname":"玩家_甲","character_name":"阿甲"},
+    ]);
+    assert_eq!(pushed["players"], expected);
+    let mut another_observer = connect_with_player(&internal, OBSERVER).unwrap();
+    assert_eq!(request_players(&mut another_observer), expected);
+
+    let base = state(&mut observer);
+    let occupied = command(
+        &mut observer,
+        &base,
+        1,
+        json!({"kind":"possess","resident":alice}),
+    );
+    assert_eq!(occupied["code"], "occupied", "{occupied}");
+    assert!(
+        occupied["message"].as_str().unwrap().contains("玩家_甲"),
+        "{occupied}"
+    );
+    assert_eq!(
+        command(&mut alpha, &held, 2, json!({"kind":"leave"}))["ok"],
+        true
+    );
+    assert_eq!(
+        until(&mut observer, |m| m["type"] == "players")["players"],
+        json!([{"nickname":"Beta","character_name":"阿乙"}])
+    );
+    town.shutdown();
+}
+
+#[test]
+fn player_list_tracks_resumption_and_removes_players_after_the_reconnect_window() {
+    let mut town = players_town();
+    let mut internal = town.start();
+    let resident = join_id(&mut internal, "tpl_a");
+    let mut observer = connect_with_player(&internal, OBSERVER).unwrap();
+    assert_eq!(request_players(&mut observer), json!([]));
+    let mut player = connect_with_player(&internal, ALPHA).unwrap();
+    let held = possess(&mut player, &resident);
+    let expected = json!([{"nickname":"玩家_甲","character_name":"阿甲"}]);
+    assert_eq!(
+        until(&mut observer, |m| m["type"] == "players")["players"],
+        expected
+    );
+
+    drop(player);
+    assert_eq!(
+        until(&mut observer, |m| m["type"] == "players")["players"],
+        json!([])
+    );
+    let mut player = connect_with_player(&internal, ALPHA).unwrap();
+    let base = state(&mut player);
+    let resumed = command(
+        &mut player,
+        &base,
+        1,
+        json!({"kind":"resume","token":held["resume_token"]}),
+    );
+    assert_eq!(resumed["ok"], true, "{resumed}");
+    assert_eq!(
+        until(&mut observer, |m| m["type"] == "players")["players"],
+        expected
+    );
+
+    drop(player);
+    assert_eq!(
+        until(&mut observer, |m| m["type"] == "players")["players"],
+        json!([])
+    );
+    // 经过真实 30 秒租约窗口，验证旧凭据已过期且角色已交还。
+    let deadline = Instant::now() + Duration::from_secs(31);
+    while Instant::now() < deadline {
+        until(&mut observer, |m| m["type"] == "roster");
+        until(&mut internal, |m| m["type"] == "roster");
+    }
+    let mut player = connect_with_player(&internal, ALPHA).unwrap();
+    let base = state(&mut player);
+    assert_eq!(base["occupied"], false, "{base}");
+    let expired = command(
+        &mut player,
+        &base,
+        1,
+        json!({"kind":"resume","token":resumed["state"]["resume_token"]}),
+    );
+    assert_eq!(expired["code"], "control_lost", "{expired}");
+    assert_eq!(request_players(&mut player), json!([]));
+    town.shutdown();
+}
+
+#[test]
+fn player_list_updates_when_a_controlled_character_dies() {
+    let mut town = players_town();
+    let mut internal = town.start();
+    let resident = join_id(&mut internal, "tpl_a");
+    town.shutdown();
+    drop(internal);
+    let mut save = read_json(&town.save());
+    save["world"]["actors"][&resident]["needs"]["body"]["conditions"] =
+        json!([{"kind":"poison","severity":1,"since":0,"source":"死亡测试"}]);
+    fs::write(town.save(), serde_json::to_vec(&save).unwrap()).unwrap();
+
+    let mut internal = town.start();
+    let mut player = connect_with_player(&internal, ALPHA).unwrap();
+    let held = possess(&mut player, &resident);
+    assert_eq!(
+        request_players(&mut player),
+        json!([{"nickname":"玩家_甲","character_name":"阿甲"}])
+    );
+    let adjusted = reply(
+        &mut internal,
+        json!({"type":"set_resident_body","request_id":"adjust-health","world_id":held["world_id"],
+            "resident_id":resident,"values":{"health":1}}),
+        "agent_saved",
+    );
+    assert_eq!(adjusted["ok"], true, "{adjusted}");
+
+    send(
+        &mut internal,
+        json!({"type":"set_speed","request_id":"run","speed":600}),
+    );
+    let death = until(&mut internal, |m| {
+        m["type"] == "event" && m["alert"]["kind"] == "death"
+    });
+    assert_eq!(death["alert"]["kind"], "death");
+    let cleared = until(&mut player, |m| {
+        m["type"] == "players" && m["players"] == json!([])
+    });
+    assert_eq!(cleared["players"], json!([]));
+    let roster = until(&mut internal, |m| {
+        m["type"] == "roster"
+            && members(m).iter().any(|member| {
+                member["id"] == resident
+                    && member["body"]["life"] == "dead"
+                    && member.get("controlled_by").is_none()
+            })
+    });
+    assert!(members(&roster)
+        .iter()
+        .any(|member| member["id"] == resident));
+    town.shutdown();
+}
+
 /// 玩家 A 的恢复凭据被玩家 B 的连接使用时应被拒绝；A 自己重连仍可接回。
 #[test]
 fn resume_token_belongs_to_the_player_who_held_the_control() {
     let mut town = Town::new();
     town.args = map_args(MAP_2D);
     town.args.extend(["--player-token-key".into(), KEY.into()]);
     let mut host_ws = town.start();
     let resident = join_id(&mut host_ws, "tpl_a");
 
-    let alpha = player_token::sign(KEY, "player-alpha", unix_now() + 3600).unwrap();
-    let beta = player_token::sign(KEY, "player-beta", unix_now() + 3600).unwrap();
+    let alpha = player_token::sign(KEY, "player-alpha", "Alpha", unix_now() + 3600).unwrap();
+    let beta = player_token::sign(KEY, "player-beta", "Beta", unix_now() + 3600).unwrap();
     let mut ws_alpha = connect_with_player(&host_ws, &alpha).expect("玩家 A 应能连接");
     let base = state(&mut ws_alpha);
     let possessed = command(
         &mut ws_alpha,
         &base,
         1,
         json!({"kind":"possess","resident":resident}),
     );
     assert_eq!(possessed["ok"], true, "{possessed}");
     let resume_token = possessed["state"]["resume_token"].clone();
diff --git a/src/crates/host/tests/support/mod.rs b/src/crates/host/tests/support/mod.rs
index 4c433145..93aa3440 100644
--- a/src/crates/host/tests/support/mod.rs
+++ b/src/crates/host/tests/support/mod.rs
@@ -367,21 +367,21 @@ pub fn connect_again(ws: &WebSocket<TcpStream>) -> WebSocket<TcpStream> {
 /// 以指定玩家身份连同一个世界：用服务器密钥签一个一小时后过期的 player token。
 pub fn connect_player(ws: &WebSocket<TcpStream>, key: &str, player: &str) -> WebSocket<TcpStream> {
     let address = ws.get_ref().peer_addr().unwrap();
     let stream = TcpStream::connect(address).unwrap();
     stream.set_read_timeout(Some(WAIT)).unwrap();
     let expires = std::time::SystemTime::now()
         .duration_since(std::time::UNIX_EPOCH)
         .unwrap()
         .as_secs()
         + 3600;
-    let token = host::player_token::sign(key, player, expires).unwrap();
+    let token = host::player_token::sign(key, player, player, expires).unwrap();
     tungstenite::client(format!("ws://{address}/?player={token}"), stream)
         .unwrap()
         .0
 }
 
 #[track_caller]
 pub fn reply(ws: &mut WebSocket<TcpStream>, command: Value, kind: &str) -> Value {
     send(ws, command);
     until(ws, |m| m["type"] == kind)
 }
diff --git a/src/crates/manager/src/auth.rs b/src/crates/manager/src/auth.rs
index 78a37f82..d4d9e997 100644
--- a/src/crates/manager/src/auth.rs
+++ b/src/crates/manager/src/auth.rs
@@ -101,21 +101,21 @@ fn validate_password(password: &str) -> Result<(), ApiError> {
 }
 
 /// 可用管理员数：既是管理员又没被禁用
 fn usable_admins(users: &[User]) -> usize {
     users.iter().filter(|u| u.admin && !u.disabled).count()
 }
 
 #[derive(Clone, serde::Serialize, serde::Deserialize)]
 pub struct User {
     pub id: String,
-    nickname: String,
+    pub(crate) nickname: String,
     password_hash: String,
     salt: String,
     pub admin: bool,
     #[serde(default)]
     pub disabled: bool,
     created_at: u64,
 }
 
 #[derive(Default, serde::Serialize, serde::Deserialize)]
 struct UserFile {
diff --git a/src/crates/manager/src/hosts.rs b/src/crates/manager/src/hosts.rs
index a97ec885..7505e279 100644
--- a/src/crates/manager/src/hosts.rs
+++ b/src/crates/manager/src/hosts.rs
@@ -1,11 +1,12 @@
 //! 按需启动的世界进程：一个小镇一个 host。
+use crate::auth::User;
 use crate::error::ApiError;
 use crate::storage::{read_json, Storage};
 use crate::ws;
 use serde_json::{json, Value};
 use std::collections::HashMap;
 use std::fs::{self, OpenOptions};
 use std::net::TcpStream;
 use std::path::PathBuf;
 use std::process::{Child, ChildStdin, Command, Stdio};
 use std::sync::Mutex;
@@ -110,21 +111,21 @@ impl Hosts {
 
     /// 打开小镇：已在运行就核对身份后直接返回，否则启动 host 并等它写就绪文件。
     /// 调用方把各次打开排成一个接一个（App::opening），正在启动的小镇不在 running 里，
     /// 并排着启动的话这里的名额检查拦不住；同一小镇的开关也由调用方串行，跑满时由调用方先腾出位置。
     /// `player_id` 是当前登录用户，用于签发玩家专属 token；`host` 是发起请求的 Host 头，
     /// 决定返回给浏览器的世界地址用哪个主机名。
     pub fn open(
         &self,
         storage: &Storage,
         id: &str,
-        player_id: &str,
+        player: &User,
         host: &str,
     ) -> Result<Value, ApiError> {
         let map = storage.map(id)?;
         let existing = self
             .is_running(id)
             .then(|| self.running_endpoint(id))
             .flatten();
         if let Some((endpoint, port)) = existing {
             let lease = crate::token();
             if let Some(record) = self.running.lock().unwrap().get_mut(id) {
@@ -134,22 +135,27 @@ impl Hosts {
                 record.used = Instant::now();
                 record.lease = lease.clone();
             }
             verify(&endpoint, id, &map.hash)?;
             // Generate a player-specific endpoint for this user (no session param)
             let expires = std::time::SystemTime::now()
                 .duration_since(std::time::UNIX_EPOCH)
                 .map(|d| d.as_secs())
                 .unwrap_or(0)
                 + 3600;
-            let player_token = host::player_token::sign(&self.player_token_key, player_id, expires)
-                .map_err(|e| ApiError::bad(e))?;
+            let player_token = host::player_token::sign(
+                &self.player_token_key,
+                &player.id,
+                &player.nickname,
+                expires,
+            )
+            .map_err(ApiError::bad)?;
             // Frontend endpoint uses only ?player= (no session)
             let front_endpoint = browser_endpoint(host, port, &player_token);
             return info(
                 storage,
                 id,
                 &map.document,
                 &map.hash,
                 &endpoint,
                 &front_endpoint,
                 &lease,
@@ -235,22 +241,27 @@ impl Hosts {
                 }
             }
             std::thread::sleep(Duration::from_millis(80));
         };
         // Generate player token for frontend (no session param)
         let expires = std::time::SystemTime::now()
             .duration_since(std::time::UNIX_EPOCH)
             .map(|d| d.as_secs())
             .unwrap_or(0)
             + 3600;
-        let player_token = host::player_token::sign(&self.player_token_key, player_id, expires)
-            .map_err(|e| ApiError::bad(e))?;
+        let player_token = host::player_token::sign(
+            &self.player_token_key,
+            &player.id,
+            &player.nickname,
+            expires,
+        )
+        .map_err(ApiError::bad)?;
         // Frontend endpoint uses only ?player= (no session);
         // internal Record.endpoint keeps ?session= for management paths.
         let front_endpoint = browser_endpoint(host, port, &player_token);
         self.running.lock().unwrap().insert(
             id.to_owned(),
             Record {
                 child,
                 _stdin: stdin,
                 shutdown_port,
                 shutdown_token,
diff --git a/src/crates/manager/src/routes.rs b/src/crates/manager/src/routes.rs
index 6b175e21..30fbe6ee 100644
--- a/src/crates/manager/src/routes.rs
+++ b/src/crates/manager/src/routes.rs
@@ -284,21 +284,21 @@ fn api(app: &App, req: &Request, rest: &str, get: bool) -> Result<Response, ApiE
             let _opening = app.opening();
             if app.stopping() {
                 return Err(ApiError::new(503, "应用正在退出"));
             }
             app.refuse_displaced(id, automatic)?;
             app.make_room(id)?;
             let _serial = app.town_lock(id);
             ok(app.hosts.open(
                 &app.storage,
                 id,
-                &user.id,
+                &user,
                 req.header("host").unwrap_or_default(),
             )?)
         }
         (false, "close") => {
             let lease = body(req)?["lease"].as_str().map(str::to_owned);
             require_manager(app, req, id)?;
             let _serial = app.town_lock(id);
             // 带着打开凭证来关：之后又有页面打开过这个小镇（比如刷新），旧页面晚到的关闭不算数
             let superseded =
                 lease.is_some_and(|lease| app.hosts.is_running(id) && !app.hosts.holds(id, &lease));
diff --git a/src/crates/manager/tests/network.rs b/src/crates/manager/tests/network.rs
index c76c91e6..b87b51c9 100644
--- a/src/crates/manager/tests/network.rs
+++ b/src/crates/manager/tests/network.rs
@@ -141,20 +141,40 @@ fn start_does_not_force_a_paused_world() {
     assert_eq!(status, 200, "{body}");
     let args = host_args(&manager);
     let speed = args
         .iter()
         .position(|arg| arg == "--speed")
         .map(|index| args[index + 1].as_str());
     assert_ne!(speed, Some("0"), "冷启动不应强制暂停：{args:?}");
     close_town(&manager, &user, &host);
 }
 
+#[test]
+fn first_open_and_reopen_include_the_authenticated_player_nickname() {
+    let mut env = admin_env().to_vec();
+    env.push(("TOWN_BIND", "127.0.0.1"));
+    let manager = Manager::start_env_host("player-nickname", json!({}), &env, Some(fake_host()));
+    let user = login(&manager);
+    let host = format!("127.0.0.1:{}", manager.port);
+    for _ in 0..2 {
+        let (status, body) = open(&manager, &user, &host);
+        assert_eq!(status, 200, "{body}");
+        let endpoint = body["endpoint"].as_str().unwrap();
+        let (_, token) = endpoint.split_once("?player=").expect("有玩家令牌");
+        assert_eq!(
+            token.split('.').nth(1),
+            Some("61646d696e"),
+            "认证账号 admin 的昵称应出现在令牌声明中",
+        );
+    }
+}
+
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
diff --git a/src/crates/protocol/src/client_msg.rs b/src/crates/protocol/src/client_msg.rs
index a15649c8..58e37bc0 100644
--- a/src/crates/protocol/src/client_msg.rs
+++ b/src/crates/protocol/src/client_msg.rs
@@ -73,20 +73,21 @@ pub enum ClientMsg {
     },
     GetChatHistory {
         resident: String,
         request_id: String,
         #[serde(default, skip_serializing_if = "Option::is_none")]
         chat_id: Option<String>,
         #[serde(default)]
         offset: usize,
     },
     GetWorldSettings,
+    GetPlayers,
     BeginPrefabSetup {
         request_id: String,
         world_id: String,
         setup_id: String,
         expected_revision: u64,
         plan: crate::PrefabSetupPlan,
     },
     AdvancePrefabSetup {
         request_id: String,
         world_id: String,
@@ -435,20 +436,21 @@ impl ClientMsg {
             | ArchiveResidentTemplate { request_id, .. }
             | GetNotebook { request_id, .. }
             | GetNotebookDetail { request_id, .. }
             | SetAgentLimits { request_id, .. }
             | SetAgentTrace { request_id, .. }
             | CreatePlayerCharacter { request_id, .. }
             | GetResidentStatus { request_id, .. } => Some(request_id),
             JoinResident { op_id, .. } | GetResidentJoinResult { op_id, .. } => Some(op_id),
             AvatarInput { .. }
             | GetWorldSettings
+            | GetPlayers
             | GetRecordings
             | GetProps
             | GetModelConfig
             | GetAgentConfig { .. }
             | WatchResident { .. }
             | GetPopulation
             | GetUsage
             | GetResidentLibrary { .. }
             | GetResidentTemplate { .. }
             | PreviewTemplatePersona { .. }
diff --git a/src/crates/protocol/src/lib.rs b/src/crates/protocol/src/lib.rs
index 3bb94979..c7b59abc 100644
--- a/src/crates/protocol/src/lib.rs
+++ b/src/crates/protocol/src/lib.rs
@@ -90,21 +90,21 @@ pub use resident::{
     ActionResultView, AgentLimitRanges, AgentLimits, AgentState, AgentUsage, AgentWaitView,
     EvidenceSource, GoalMark, GoalStatus, HoldCause, LimitRange, MemoryKind, MemoryStatus,
     PauseKind, RequestKind, RequestStatus, RequestView, ResidentAgentView, ResidentDetailView,
     ResidentGoalView, ResidentInteractionView, ResidentMemoryView, ResidentUsage, UsageSummary,
     WorldHold,
 };
 pub use roster::{
     ActivityKind, MemberKind, MovementPhase, MovementView, PlanView, RosterLocale, RosterMember,
     VerbKind,
 };
-pub use server_msg::{AgentTraceView, ServerMsg, WorldSettingsView};
+pub use server_msg::{AgentTraceView, PlayerView, ServerMsg, WorldSettingsView};
 pub use spatial::{PlaceGrid, Point3, PropPosition, Route, SpatialOverride, SpatialOverridesView};
 
 /// 把值当作 `serde_json::Value` 输出：对象的键按字母序排列。
 ///
 /// 内核视图改用结构体之前由 `serde_json::json!` 拼成，输出时对象键按字母序。视图结构体
 /// 自己的字段按字母序声明；嵌进视图、字段声明顺序不是字母序的已有类型用这个函数输出，
 /// 线上 JSON 与改动前逐字节一致。
 pub fn sorted<T: serde::Serialize, S: serde::Serializer>(
     value: &T,
     serializer: S,
diff --git a/src/crates/protocol/src/server_msg.rs b/src/crates/protocol/src/server_msg.rs
index 238efcc6..2b69250f 100644
--- a/src/crates/protocol/src/server_msg.rs
+++ b/src/crates/protocol/src/server_msg.rs
@@ -48,32 +48,42 @@ pub struct AgentTraceView {
     pub dir: String,
     /// 一份写到这么大换下一份
     pub file_bytes: u64,
     pub files: usize,
     /// 记不记每次请求的完整题面（整份 messages 和工具表）；不记时只记每轮新给的那条
     pub full_prompts: bool,
     /// 每个小镇最多留这么大，超了先删最早的
     pub keep_bytes: u64,
 }
 
+/// 公开给世界内连接的在线玩家与所控角色。
+#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
+pub struct PlayerView {
+    pub nickname: String,
+    pub character_name: String,
+}
+
 /// host 只发送、不解析这些消息，所以只实现 Serialize。
 /// 改成结构体之前由 `serde_json::json!` 拼出的几个字段经 `crate::sorted` 输出，键按字母序，线上 JSON 不变。
 #[derive(Debug, Clone, Serialize)]
 #[serde(tag = "type", rename_all = "snake_case")]
 pub enum ServerMsg {
     /// 连接后的第一条：这是哪个小镇、哪版地图。
     WorldIdentity {
         town_id: Option<String>,
         map_hash: String,
         /// 多人联机：host 配了玩家 token 密钥，玩家连接带身份；新建角色走管理服务。
         multiplayer: bool,
     },
+    Players {
+        players: Vec<PlayerView>,
+    },
     AvatarState {
         #[serde(serialize_with = "crate::sorted")]
         state: crate::AvatarSession,
     },
     AvatarResult {
         request_id: String,
         ok: bool,
         code: crate::AvatarResultCode,
         message: String,
         #[serde(serialize_with = "crate::sorted")]
@@ -214,21 +224,23 @@ pub enum ServerMsg {
         detail: Option<ResidentDetailView>,
     },
     /// 通用错误：命令无法执行、格式错误、读取失败或保存失败。request_id 是引起错误的命令自带的
     /// 编号（加入小镇的命令是它的操作编号）；不是由某条命令引起的（周期存盘失败）或命令没有编号时省略。
     Error {
         #[serde(default, skip_serializing_if = "Option::is_none")]
         request_id: Option<String>,
         message: String,
     },
     /// 世界已重置：人口与历史清空，回到第一天并暂停；村民库保留
-    WorldReset { clock: String },
+    WorldReset {
+        clock: String,
+    },
     /// 这个小镇录下的几卷（新的在前）与正在录的那一卷的编号（没在录时省略）。
     /// 查询时只回给发出者；开始录、停下、删掉一卷时广播。
     Recordings {
         reels: Vec<crate::ReelView>,
         #[serde(default, skip_serializing_if = "Option::is_none")]
         live: Option<String>,
     },
     /// 日志：按天归档的执行记录、想法与他自己写的「昨天」（观察仪日志页用）
     Diary {
         resident: String,
@@ -246,23 +258,27 @@ pub enum ServerMsg {
         detail: Option<Box<NotebookDetail>>,
         error: Option<String>,
     },
     /// 调用额度、各项的取值范围与用量回读（设定中心调用额度页用）
     AgentLimits {
         limits: AgentLimits,
         ranges: crate::AgentLimitRanges,
         usage: AgentUsage,
     },
     /// Agent 轨迹日志的开关和这个小镇的日志用了多少（设定中心「日志」页用）
-    AgentTrace { state: AgentTraceView },
+    AgentTrace {
+        state: AgentTraceView,
+    },
     /// 当前人口：世界标识、人口版本、居民登记与住宅占用
-    Population { population: PopulationView },
+    Population {
+        population: PopulationView,
+    },
     /// 已入住居民外观的保存结果；总是带当前人口，前端可据此处理版本冲突。
     ResidentAppearanceSaved {
         request_id: String,
         resident_id: String,
         ok: bool,
         message: String,
         population: PopulationView,
     },
     /// 消耗页：汇总、按人用量与最近的请求台账（新的在前）
     Usage {
@@ -299,23 +315,27 @@ pub enum ServerMsg {
     },
     /// 模板保存/归档结果
     TemplateSaved {
         request_id: String,
         ok: bool,
         message: String,
         #[serde(default, skip_serializing_if = "Option::is_none")]
         template: Option<ResidentTemplate>,
     },
     /// 加入预览：只校验，不占房
-    JoinPreview { preview: JoinPreview },
+    JoinPreview {
+        preview: JoinPreview,
+    },
     /// 只在保存成功后广播：新人已在名册里
-    ResidentJoined { outcome: JoinOutcome },
+    ResidentJoined {
+        outcome: JoinOutcome,
+    },
     /// 加入命令失败或按操作编号查询的结果；outcome 为空表示该操作从未提交
     JoinResult {
         op_id: String,
         #[serde(default, skip_serializing_if = "Option::is_none")]
         outcome: Option<JoinOutcome>,
     },
     /// 管理服务按角色库新建居民的结果
     CharacterCreated {
         request_id: String,
         ok: bool,
diff --git a/src/crates/protocol/tests/wire.rs b/src/crates/protocol/tests/wire.rs
index 450a8f10..f9bd7c73 100644
--- a/src/crates/protocol/tests/wire.rs
+++ b/src/crates/protocol/tests/wire.rs
@@ -34,20 +34,21 @@ fn snake_case(name: &str) -> String {
         } else {
             out.push(c);
         }
     }
     out
 }
 
 fn server_variants() -> Vec<String> {
     variants!(ServerMsg {
         WorldIdentity,
+        Players,
         WeatherSaved,
         AvatarState,
         AvatarResult,
         ChatHistory,
         WorldSettings,
         WorldSettingsSaved,
         PrefabSetupSaved,
         Props,
         PropResult,
         PlacementGrid,
@@ -84,20 +85,21 @@ fn server_variants() -> Vec<String> {
     })
 }
 
 fn client_variants() -> Vec<String> {
     variants!(ClientMsg {
         SetWeather,
         Avatar,
         AvatarInput,
         GetChatHistory,
         GetWorldSettings,
+        GetPlayers,
         BeginPrefabSetup,
         AdvancePrefabSetup,
         SetWorldview,
         SetPhysiology,
         SetClimate,
         SetMiracles,
         SetRecording,
         GetRecordings,
         DeleteRecording,
         SetStrangers,
diff --git a/src/crates/protocol/tests/wire/samples.rs b/src/crates/protocol/tests/wire/samples.rs
index 812842c0..c5dde3ae 100644
--- a/src/crates/protocol/tests/wire/samples.rs
+++ b/src/crates/protocol/tests/wire/samples.rs
@@ -422,20 +422,26 @@ pub fn server_samples() -> Vec<ServerMsg> {
             ok: false,
             code: Some(WeatherCode::RevisionConflict),
             message: "请重新读取".into(),
             environment: Some(weather_view()),
         },
         ServerMsg::WorldIdentity {
             town_id: Some("default-town".into()),
             map_hash: "abc".into(),
             multiplayer: true,
         },
+        ServerMsg::Players {
+            players: vec![PlayerView {
+                nickname: "玩家_甲".into(),
+                character_name: "阿甲".into(),
+            }],
+        },
         ServerMsg::AvatarState {
             state: AvatarSession {
                 view: AvatarSight::Own(AvatarView::Unsupported { supported: false }),
                 world_id: "w1".into(),
                 speed: 1.0,
                 controlled: true,
                 occupied: true,
                 recent: None,
                 goals: None,
                 lease: Some(AvatarLease {
@@ -1733,20 +1739,21 @@ pub fn client_samples() -> Vec<ClientMsg> {
             offset: 50,
         },
         ClientMsg::SetWeather {
             world_id: "world-1".into(),
             request_id: "weather-1".into(),
             expected_revision: 0,
             mode: WeatherMode::Fixed,
             kind: Some(WeatherKind::Rain),
         },
         ClientMsg::GetWorldSettings,
+        ClientMsg::GetPlayers,
         ClientMsg::BeginPrefabSetup {
             request_id: "setup".into(),
             world_id: "w1".into(),
             setup_id: "setup-1".into(),
             expected_revision: 0,
             plan: prefab_plan(),
         },
         ClientMsg::AdvancePrefabSetup {
             request_id: "step".into(),
             world_id: "w1".into(),
diff --git a/src/docs/plans/2026-12-02-multiplayer-town-plan.md b/src/docs/plans/2026-12-02-multiplayer-town-plan.md
index b7315e5c..038bc291 100644
--- a/src/docs/plans/2026-12-02-multiplayer-town-plan.md
+++ b/src/docs/plans/2026-12-02-multiplayer-town-plan.md
@@ -157,21 +157,21 @@ host：
 - `crates/host/src/avatar/command.rs`：`enter`、`take_over`、`resume_control`、`release_player` 的占用判断改为按目标。
 - `crates/host/src/avatar/input.rs`、`tick.rs`：方向输入按控制者独立。
 - `crates/host/src/avatar/view.rs`：`occupied_elsewhere` 保留"世界有任何控制"语义，用于没有控制权的连接显示占用；前端入口不再据此禁用，改按名册 `controlled_by` 判断。
 - `crates/host/src/runtime.rs`：`next_pace` 暂停语义。
 - `crates/host/src/transaction.rs`：回滚覆盖新的控制结构。
 - `crates/host/src/network.rs`：阶段 1 不绑定玩家身份；控制归属 owner 由 `avatar/command.rs` 的 `take_over` 用连接号 `c{connection}` 生成，前端 `?player=` 参数只用于租约令牌分键。真实玩家 token 的握手校验在 T2.4 做。
 
 协议：
 
 - `crates/protocol/src/roster.rs`：`RosterMember` 增加控制者字段。
-- 玩家列表消息整体推迟到阶段 4（T4.2），阶段 1 不定义结构。
+- 独立玩家列表消息已在 T4.2 补齐。
 - `crates/protocol/tests/wire.rs`、`tests/wire/samples.rs`、`frontend/town-shared/src/protocol.ts` 同步。
 
 前端：
 
 - `frontend/town-shared/src/avatar/lease.ts`：存储键加入玩家维度。
 - `frontend/town-shared/src/avatar/controller.ts`：处理控制权变更和新名册字段。
 - `frontend/town-shared/src/info/strip.ts`：显示角色由谁控制。
 - `frontend/town-shared/src/avatar/playerId.ts`：从 game.html 的 `?player=` 读取本页玩家标识（缺省 local），`shell/panels.ts` 传给控制器；两个浏览器各带不同值即可模拟两个玩家，launcher 页不生成该参数。
 
 ### 2.3 任务
@@ -213,21 +213,21 @@ host：
 
 **T1.5 暂停语义**
 
 - 先写测试：多人持控时世界时间仍推进；房主暂停才停。
 - 实现：`runtime.rs` 的 `next_pace`。
 - 验收：`cargo +1.88.0 test -p host`。
 
 **T1.6 协议与名册**
 
 - 先写测试：`crates/protocol/tests/wire.rs` 的变体清单与样本。
-- 实现：`RosterMember` 控制者字段、玩家列表消息、前端 `protocol.ts`。
+- 实现 `RosterMember` 控制者字段并同步前端 `protocol.ts`。玩家列表消息由 T4.2 实现。
 - 验收：`cargo +1.88.0 test -p protocol`、`corepack pnpm test`。
 
 **T1.7 前端多控制者**
 
 - 先写测试：`frontend/town-shared/tests/` 或 `scripts/tests/` 中增加租约键与名册渲染用例。
 - 实现：`lease.ts`、`controller.ts`、`info/strip.ts`。
 - 验收：`corepack pnpm test`、`corepack pnpm typecheck`。
 
 ### 2.4 手工验收
 
@@ -241,23 +241,23 @@ host：
 ### 2.5 风险
 
 - `possession.rs` 被 game_mode、miracle、sightings、interactions 广泛引用，改动后必须跑全量测试。
 - `history.rs` 的显式字段拷贝容易漏，必须用往返测试覆盖。
 - 两个 `check_identity` 和两个 `SCHEMA_VERSION` 不要混用。
 
 ### 2.6 当前状态
 
 - T1.1 到 T1.7 的代码与自动化测试已完成并提交。
 - 已知缺口（不阻塞阶段 2）：
-  - 断线超过 30 秒交还 AI 与心跳超时路径没有自动化测试，代码已实现。
+  - T4.2 已自动化验证断线超过 30 秒交还 AI。心跳超时路径仍待独立验证。
   - 双玩家互相交谈没有自动化测试；双玩家须在同一驻留处所才能开始交谈。
-  - 玩家列表消息推迟到阶段 4。
+  - 玩家列表消息已在阶段 4 的 T4.2 补齐。
   - 进镇前暂停世界已在阶段 2 去掉：管理服务启动世界不再传 `--speed 0`，进镇也不再调用 `pauseWorld`（R1b、T2.7）。
 - 待用户最终统一手工验收。
 
 ## 3. 阶段 2：公网接入
 
 ### 3.1 目标
 
 玩家用昵称和口令登录，凭邀请码加入世界；世界只能由管理员创建。阶段 2 先做本地局域网与可配置监听，公网 Nginx 反向代理留到部署阶段。
 
 ### 3.2 改动清单
@@ -307,21 +307,21 @@ host：
 - 先写测试：非管理员建镇与保存被拒绝；管理员可以创建。
 - 实现：`creation.rs` 权限校验，前端入口按角色显示。
 - 验收：manager 测试、前端 typecheck。
 - 补充：建镇的 `options`、`parse`、`drafts`、`save` 都要求管理员；保存后默认房主是保存该世界的管理员，并自动生成邀请码（失败只记日志，不回滚已保存的世界）。
 
 **T2.4 玩家 token 与世界连接**
 
 - 先写测试：host 握手拒绝无效或过期 token；有效 token 绑定玩家 ID。
 - 实现：token 签发与验证、endpoint 生成、前端连接参数。
 - 验收：host 测试、端到端测试。
-- 补充：token 用 HMAC-SHA256 签名，格式为 `玩家.过期时间.签名`；握手校验签名与过期时间并绑定玩家 ID。修订移除了冗余的 `Peer.player` 字段、修正连接映射的写入模式，并消除 token 验证的时序侧信道。
+- 阶段 2 用 HMAC-SHA256 签发 `玩家.过期时间.签名` 格式的 token，握手验证后绑定玩家 ID。阶段 2 的修订清理了 `Peer.player` 冗余字段和连接映射，完整比较签名字节。T4.2 增加受签名保护的昵称，当前格式为 `玩家.昵称十六进制.过期时间.签名`。
 
 **T2.5 监听地址与反向代理**
 
 - 先写测试：监听地址配置生效；本机来源校验可配置为局域网或反向代理来源。
 - 实现：`bind` 可配置、`routes.rs` 的来源校验策略。
 - 交付：局域网访问说明；Nginx 反向代理与 HTTP 明文风险说明留到公网部署时启用。
 - 验收：本地局域网另一台设备可以访问。
 - 补充：管理服务用 `TOWN_BIND` 配监听地址、`TOWN_ALLOWED_HOSTS` 配 Host 白名单；管理服务非回环监听时世界进程监听 `0.0.0.0`，回环时监听 `127.0.0.1`，返回给页面的世界地址使用访问时的主机名。
 
 **T2.6 容量限制**
@@ -347,23 +347,23 @@ host：
 5. 启动器里普通成员看不到邀请码、关闭、删除、预制小镇重置入口，直接调用这些 HTTP 接口被拒（403）；房主（非管理员）可以查看/重置自己世界的邀请码。世界面板的设置与重置不校验房主，见 3.5。
 6. 管理员重置某玩家口令，玩家用新口令登录。
 7. 同一世界已有 6 名成员（含房主）时，第 7 名玩家加入被拒；服务器世界总数已达 10 个（含 3 个内置小镇）时，再创建新世界被拒。
 8. 管理员撤销某世界房主后 owner 为空、成员仍在；重新指派恢复。
 
 ### 3.5 当前状态
 
 - T2.1-T2.7 已完成并提交（`4117ab56` 到 `b7c01c98`）：T2.1 用户与登录、T2.2 邀请码与成员关系、T2.3 世界创建权限、T2.4 玩家 token、T2.5 监听与来源校验、T2.6 容量限制、T2.7 前端登录与列表过滤。
 - 阶段 2 门禁已执行：只读核对发现的问题由 R1、R1b、R2 修复并提交。T2.1-T2.7 的自动化测试随各任务提交完成；本次只同步文档，未重新执行全量测试，统一手工验收时一并复核。
 - 已确认接受、阶段 2 不修的遗留：
-  - host 世界内 WS 管理命令没有房主校验：开始/暂停与设置（`set_speed`、世界观、生理、陌生环境等）和 `reset_world` 都没有房主判断，`reset_world` 会直接清空共享世界。世界连接当前只验证玩家 token 的签名与过期，不校验该玩家是否属于这个世界：token 只含玩家 ID 与过期时间，管理服务所有世界共用一把 `player_token_key`，知道另一个世界随机端口的人可以用任意有效 token 连入。这些推迟到阶段 4 的 T4.3，与房主离场一并按世界成员判断，阶段 3/4 或公网前补 world_id 绑定；在此之前只允许可信局域网验收，公网部署前必须修。
+  - host 世界内 WS 管理命令没有房主校验：开始/暂停与设置（`set_speed`、世界观、生理、陌生环境等）和 `reset_world` 都没有房主判断，`reset_world` 会直接清空共享世界。世界连接当前验证玩家 token 的签名与过期。签名声明包含玩家 ID、昵称与过期时间，管理服务的所有世界共用一把 `player_token_key`，T4.3 一并补上房主判断、世界成员校验与 `world_id` 绑定。在此之前只允许可信局域网验收。
   - 世界内 WS 模型设置没有管理员校验：`GetModelConfig`、`SetModelConfig`、`RestartBuiltinModel`、`TestModelConnection` 由 host 直接分派（`crates/host/src/runtime.rs`），任何能进入世界的玩家都可以读写全局模型服务和密钥（`crates/host/src/settings.rs` 写 `providers_path`/`credentials_path`）。管理服务 HTTP 的 `/models` 已限制管理员，但这不覆盖世界内 WS；随上一条一并推迟到阶段 4 的 T4.3，公网部署前必须修。
-  - 控制者昵称与玩家列表：推迟到阶段 4 的 T4.2。
+  - 控制者昵称与玩家列表已由阶段 4 的 T4.2 补齐。
   - 登录与加入接口限流：公网部署前补。
   - 会话不持久化：manager 重启后玩家需重新登录，未完成的控制交还 AI；已接受。
   - 删除用户与成员清理不是事务：账号删除成功后若个别世界清理失败会返回 500，残留成员需手工处理。
   - 全新世界完成开场设置后仍保持暂停：保存世界观或预制开局每一步都会把速度设为 0，需要玩家点左上角的开始；之后世界持续运转，再次打开沿用存档速度。
   - 普通用户的列表经 `joined()` 读取已加入世界的 `members.json`，单个文件损坏时列表失败；管理员路径已容错。
   - 前端没有 DOM 级自动化测试，登录、管理后台、邀请码入口靠手工验收。
   - 安全加固尚未完成：登录失败按 IP 锁定与可信代理真实 IP 由 T4.6 补；注册/加入的限流与失败退避、并发连接上限、Host 字符校验均未实现，安全响应头目前只有 `nosniff`。这些等整体开发完成后统一沟通与实施；公网部署前必须完成，当前只允许在可信局域网验收。
 
 ## 4. 阶段 3：新建角色
 
@@ -466,23 +466,24 @@ host 与 kernel：
 用户要求先补登录加固：T4.6 在 T4.1 完成后先于 T4.2 执行，其余任务编号不变。
 
 **T4.1 旁观可见性过滤**
 
 - 先写测试：旁观连接收到的名册不含任何角色的心里话；控制者能看到自己的。
 - 实现：host 广播按连接裁剪，录像保持完整并记录说明。
 - 验收：host 测试、手工旁观对比。
 
 **T4.2 玩家列表**
 
-- 先写测试：在线玩家与控制角色显示；观战者匿名。
-- 实现：玩家列表面板，挂到 `frontend/town-shared/src/shell/panels.ts` 的登记表。
-- 验收：前端测试、手工验收。
+- 自动化用例覆盖双人控制、旁观匿名、同账号多页、交还控制、断线重连、等待真实的 30 秒重连窗口结束和角色死亡。
+- 管理服务在冷启动与重开路径签发含认证昵称的 token。host 通过 `get_players` 和 `players` 提供按玩家 ID 去重的名单。前端「在线玩家」面板已登记在 `frontend/town-shared/src/shell/panels.ts`，名单为空时隐藏。
+- Rust 工作区串行执行 257 项通过。前端 59 项通过，2 项按现有 Windows 条件跳过。Rust 格式、前端类型和构建检查通过。
+- 浏览器手工验收待执行。
 
 **T4.3 房主离场与权限收口**
 
 - 先写测试：房主离线后管理操作被拒，管理员仍可介入；非房主无法调用世界内管理命令。
 - 实现：房主判断按世界成员，不按连接；世界内 WS 的 `set_speed`、世界设置、`reset_world`、模型设置按管理员/房主校验。
 - 实现：玩家 token 绑定 `world_id` 并在 host 校验世界成员，替代当前“有任意有效 token 即可连入”的临时边界。
 - 实现：房主/管理员管理角色库（若保留 spec 4.8 的房主管理需求）；否则同步修正 spec。
 - 验收：manager、host 测试。
 
 **T4.4 手机端适配**
@@ -520,11 +521,11 @@ host 与 kernel：
 1. 对照 `docs/spec/2026-12-02-multiplayer-town-spec.md` 和本计划，逐条核对实际实现。
 2. 检查是否有功能未实现、行为与文档不一致、文档遗漏。
 3. 输出差异清单；由我修正代码或文档，直到一致。
 
 ## 8. 风险与未决
 
 - 阶段 1 触碰内核核心，回归面最大，必须先完成并有完整测试。
 - `Control` 从单例改为映射后，事务回滚和录像路径都要重新验证。
 - 玩家 token 的设计涉及 manager 与 host 的信任边界，需要在阶段 2 单独评审。
 - 角色库的 AI 生成依赖模型可用性和费用，需要失败回退。
-- 世界持续运转的模型费用需要监控，阶段 4 给出统计方式。
\ No newline at end of file
+- 世界持续运转的模型费用需要监控，阶段 4 给出统计方式。
diff --git a/src/docs/spec/2026-12-02-multiplayer-town-spec.md b/src/docs/spec/2026-12-02-multiplayer-town-spec.md
index 9adf7425..de1233ae 100644
--- a/src/docs/spec/2026-12-02-multiplayer-town-spec.md
+++ b/src/docs/spec/2026-12-02-multiplayer-town-spec.md
@@ -132,42 +132,42 @@
 
 - 玩家之间只能通过角色在世界里交流：走近、发起交谈、输入话语。
 - 不提供全局文字频道、私聊窗口或语音。
 - 玩家与 AI 居民、AI 居民之间继续使用现有交谈机制。
 
 ### 4.6 旁观与可见性
 
 - 没有角色的玩家可以留在世界里旁观。
 - 旁观只能看到地图和公开事件，看不到任何角色的心里话。
 - 可见性按"是否控制角色"区分，由服务端过滤，不能只靠前端隐藏。
-- 世界内提供玩家列表：显示在线玩家的昵称和各自控制的角色名。
-- 观战者匿名，不在玩家列表中列出。
+- 世界地图的「在线玩家」面板显示当前在线并持有控制权的玩家昵称和角色名。host 按玩家 ID 去重。
+- 观战者和管理服务内部连接保持匿名。名单为空时隐藏面板。
 
 ### 4.7 断线与重连
 
-- 保留短重连窗口，窗口内可以凭凭据接回原角色。
+- 断线后立即从名单移除，保留 30 秒重连窗口。窗口内凭恢复凭据接回原角色后重新列出。
 - 超过窗口后，附身的居民和新建角色都交给 AI 接管，继续在世界里生活。
 - 玩家重连后收回控制，需要中断 AI 当前动作并交还控制权。
 - 离线期间角色可能自己作决定、受伤甚至死亡，玩家需要接受这一规则。
 
 ### 4.8 管理权限
 
 - 服务器级管理员：至少一个初始管理员，由部署配置产生，用户名和口令可通过环境变量设置；可以管理用户、重置口令、设置世界的房主。
 - 管理员可以授予或撤销其他用户的管理员身份。
 - 房主由管理员按世界指派，默认是管理员本人；房主是某个世界的管理角色。
 - 房主独占该世界的管理权：开始/暂停世界、修改世界设置、重置世界、删除存档。
 - 角色库当前由服务器管理员维护；房主在世界内管理角色库的界面与校验推迟到阶段 4 的 T4.3，届时若保留该需求会补充房主校验。
 - 其他玩家只能扮演角色与旁观。
 - 前端对非房主隐藏管理入口，服务端必须独立校验。
 - 房主离场不影响世界继续运转，管理操作暂时无人可执行，管理员仍可介入。
 - 阶段 2 已在管理服务的 HTTP 接口实现房主与管理员校验：关闭、删除世界、预制小镇的重置（自制世界没有重置接口）、查看与重置邀请码、指派与撤销房主；非房主调用返回 403。
-- 世界进程内的 WebSocket 管理命令尚未做房主校验：开始/暂停（`set_speed`）、世界设置（世界观、生理、陌生环境等）和 `reset_world` 都没有房主判断，`reset_world` 会直接清空共享世界。连接当前只验证玩家 token 的签名与过期，不校验世界成员：token 只含玩家 ID 与过期时间，管理服务所有世界共用一把 `player_token_key`，知道另一个世界随机端口的人可用任意有效 token 连入。这些推迟到阶段 4 的 T4.3，与房主离场一并按世界成员判断，阶段 3/4 或公网前补 world_id 绑定；在此之前只允许可信局域网使用。
+- 世界进程内的 WebSocket 管理命令尚未做房主校验：开始/暂停（`set_speed`）、世界设置（世界观、生理、陌生环境等）和 `reset_world` 都没有房主判断，`reset_world` 会直接清空共享世界。连接当前验证玩家 token 的签名与过期。签名声明包含玩家 ID、昵称与过期时间，管理服务的所有世界共用一把 `player_token_key`，世界成员校验与 `world_id` 绑定由 T4.3 补齐。在此之前只允许可信局域网使用。
 - 世界进程内的模型设置尚未做管理员校验：`GetModelConfig`、`SetModelConfig`、`RestartBuiltinModel`、`TestModelConnection` 由 host 直接分派（`crates/host/src/runtime.rs`），任何能进入世界的玩家都可以读写全局模型服务和密钥（`crates/host/src/settings.rs`）。管理服务 HTTP 的 `/models` 已限制管理员，但这不覆盖世界内 WS；随上一条一并推迟到阶段 4 的 T4.3，公网部署前必须修。
 - 阶段 3 已补的边界：多人世界下，带玩家身份的连接不能直接 `JoinResident`、保存/生成/归档角色库；`CreatePlayerCharacter` 与 `GetResidentStatus` 只接受管理服务的受信 session 连接（同时要求配置玩家 token 密钥与会话口令）。角色库的增删改只走管理服务的 `/api/admin/library`，要求服务器管理员。
 - 前端的 `canManage` 只控制邀请码、关闭、删除与预制小镇重置这些入口，世界面板的设置齿轮对所有人可见。
 
 ### 4.9 模型与成本
 
 - 服务器统一配置一套模型密钥，所有 AI 居民和玩家角色共用。
 - 模型费用由服务器管理方承担，玩家不需要自带密钥，房主不需要为成本另外付费。
 - 需要基本的调用量监控或上限，避免无人时调用失控。
 
@@ -252,22 +252,23 @@ Nginx 反向代理
 - 初始管理员：由环境变量 `TOWN_ADMIN_USER`、`TOWN_ADMIN_PASSWORD` 在每次启动时同步；昵称不存在则创建，已存在则更新口令。
 - 世界成员：玩家、世界、加入时间。
 - 角色绑定：世界、玩家、居民编号、模板编号、角色名、创建时间；按小镇保存在 `towns/<小镇 ID>/characters.json`。
 - 角色库：管理员维护的角色定义，字段复用现有村民模板；仍是全服共用的一份，存储与校验复用 `host::library`。
 - 世界内角色：角色归属玩家、控制状态、是否被 AI 接管。
 - 邀请码：所属世界、值、是否有效、创建与重置时间。
 
 ### 6.4 协议扩展草案
 
 - HTTP 接口：注册、登录、登出、世界列表、邀请码、角色库（`/api/admin/library`）、玩家角色（`/api/towns/<id>/characters`）、用户管理。
-- 世界内 WebSocket 消息（客户端到服务端）：加入世界、预览加入、附身、收起/交还控制、离开附身、查询居民状态（管理服务受信连接）、管理服务受信新建角色、玩家列表请求（阶段 4）。
-- 世界内 WebSocket 消息（服务端到客户端）：角色列表、玩家列表（阶段 4）、控制权变更、被顶下线的通知、可见性过滤后的世界状态、角色创建回执与居民状态回执。
+- 世界内 WebSocket 消息（客户端到服务端）：加入世界、预览加入、附身、收起/交还控制、离开附身、查询居民状态（管理服务受信连接）、管理服务受信新建角色、玩家列表请求 `get_players`。
+- 世界内 WebSocket 消息（服务端到客户端）：角色列表、玩家列表 `players`、控制权变更、被顶下线的通知、可见性过滤后的世界状态、角色创建回执与居民状态回执。
+- host 回复 `get_players` 时根据在线控制租约和已签名的账号昵称生成名单。控制权变更、断线、恢复和死亡使名单变化时向世界内连接推送。
 
 ### 6.5 关键数据流
 
 **加入世界**：登录 -> 世界列表 -> 输入邀请码 -> 校验 -> 建立成员关系 -> 进入世界 -> 选择角色。
 
 **创建世界**：管理员登录 -> 进入管理后台 -> 使用现有建镇流程 -> 指定房主 -> 生成邀请码。
 
 **附身**：选择未被控制的居民 -> 校验可附身 -> 授予控制租约 -> 内核记录控制归属 -> 开始接收输入。
 
 **断线**：心跳超时 -> 租约标记断线 -> 超过重连窗口 -> 角色交给 AI -> 世界继续推进。
@@ -277,22 +278,22 @@ Nginx 反向代理
 **新建角色**：玩家在角色面板选模板 -> 管理服务校验成员、世界运行、每人一个、模板未占用 -> 通过内部受信连接让 host 用 `join` 创建 resident -> host 返回居民编号 -> 管理服务写绑定 -> 玩家附身该居民。
 
 **角色死亡**：生理系统判定死亡 -> host 广播既有死亡事件并释放控制 -> 玩家下一次查看/新建角色时管理服务查询 `GetResidentStatus` -> 按居民编号比较释放绑定 -> 玩家可以重新新建；尸身留在世界。
 
 ### 6.6 错误处理
 
 - 登录失败、昵称冲突、口令错误、口令过长：明确提示，不泄露账号是否存在。
 - 登录失败次数达到上限：返回 429，提示该 IP 已被锁定并联系管理员，不透露账号是否存在；管理员解锁后可立即重试。
 - 邀请码错误或失效：提示已失效，可由房主重新生成。
 - 世界满员：拒绝加入并说明上限。
-- 角色已被其他玩家控制：拒绝并提示当前控制者；控制者昵称推迟到阶段 4 的玩家列表（T4.2）一并实现，当前提示只说明角色已被其他玩家控制。
-- 角色死亡：沿用世界内既有死亡事件通知本人与在线玩家；绑定在玩家下一次查看/新建角色时释放，尸身保留。
+- 角色已被其他玩家控制时拒绝操作。当前控制者在线且有已认证昵称时提示昵称，其余情况提示角色已被占用。
+- 角色死亡时沿用世界内既有死亡事件通知本人与在线玩家，并从在线名单移除控制者。绑定在玩家下一次查看或新建角色时释放，尸身保留。
 - 玩家已有存活角色时再次新建：拒绝并提示先收回/等待角色死亡。
 - 模板已被其他玩家占用、已归档或版本不一致：拒绝并提示重新选择。
 - 世界未运行时查看/新建角色：提示先进入小镇。
 - 服务端重启：重启后玩家需重新登录，未完成的控制交还 AI（阶段 2 已接受）。
 - 模型调用失败：沿用现有重试与降级，不影响多人连接。
 
 ### 6.7 安全
 
 - 阶段 2 只在可信局域网内以 HTTP 明文验收；最终的公网入口是 Nginx 反向代理、按公网 IP 访问，已确认接受 HTTP 明文。
 - 明文带来的风险：口令、会话令牌和世界内容在公网上可被窃听或篡改。已实现的基础缓解：
@@ -389,11 +390,11 @@ Nginx 反向代理
 | 2026-12-02 | 邀请码：每个世界一个长期码，与注册码分开 |
 | 2026-12-02 | 玩家列表：显示在线玩家与控制的角色，观战者匿名 |
 | 2026-12-02 | 存档：共享一份世界存档；客户端沿用现有手机与桌面分支 |
 | 2026-12-02 | 部署：Nginx 反向代理，按公网 IP 访问，接受 HTTP 明文 |
 | 2026-12-02 | 管理员初始化：支持环境变量设置初始管理员用户名和口令 |
 | 2026-12-02 | 管理员口令：每次启动都用环境变量覆盖，后台修改不持久 |
 | 2026-12-02 | 世界：一台服务器暂定最多 10 个；世界只能由管理员创建 |
 | 2026-12-02 | 实施路径：先完善文档，暂不实施 |
 | 2026-12-03 | 阶段 2 实现完成；公网部署后置，先局域网验收 |
 | 2026-12-03 | 阶段 3 实现完成：角色库由管理服务复用 host 共享库并通过管理员 HTTP 维护；玩家新建角色由 manager 持久化绑定、host 用受信连接创建 resident；死亡释放按需进行、尸身保留；同一玩家按身份互斥控制。角色库暂只由服务器管理员管理，房主世界内管理随 T4.3 |
-| 2026-12-03 | 阶段 4 增加登录加固：独立登录页，未登录首页/游戏页服务端跳转；同一 IP 连续失败 5 次锁定 99 天，管理员可查看并解锁；反向代理用 `TOWN_TRUSTED_PROXY=1` 取 `X-Real-IP` |
\ No newline at end of file
+| 2026-12-03 | 阶段 4 增加登录加固：独立登录页，未登录首页/游戏页服务端跳转；同一 IP 连续失败 5 次锁定 99 天，管理员可查看并解锁；反向代理用 `TOWN_TRUSTED_PROXY=1` 取 `X-Real-IP` |
diff --git a/src/frontend/town-shared/src/protocol.ts b/src/frontend/town-shared/src/protocol.ts
index a411d26d..9e94e0b3 100644
--- a/src/frontend/town-shared/src/protocol.ts
+++ b/src/frontend/town-shared/src/protocol.ts
@@ -956,33 +956,39 @@ export interface PlaceGrid {
   locale: string
   origin: [number, number]
   props: string[]
   room: number
   room_capped: boolean
   rows: number
   size: [number, number]
   step: number
 }
 
+export interface PlayerView {
+  nickname: string
+  character_name: string
+}
+
 export type ServerMsg =
   | { type: 'avatar_state'; state: AvatarState }
   | {
       type: 'avatar_result'
       request_id: string
       ok: boolean
       code: AvatarResultCode
       message: string
       state: AvatarState
     }
   /** 连接后的第一条：客户端据此核对进的是哪个小镇、哪版地图；不是管理进程启动的小镇没有 town_id。
    *  多人联机（host 配了玩家 token 密钥）为 true，玩家新建角色走管理服务 */
   | { type: 'world_identity'; town_id: string | null; map_hash: string; multiplayer: boolean }
+  | { type: 'players'; players: PlayerView[] }
   | {
       type: 'chat_history'
       resident: string
       request_id: string
       chat_id: string | null
       offset: number
       total: number
       chats: ChatSummary[]
       entries: ChatEntry[]
     }
@@ -1156,20 +1162,21 @@ export interface IntentDraft {
 }
 
 export interface ProviderConfig {
   id: string
   name: string
   base_url: string
   /** 这个服务记着的模型名；整表保存时要原样带回去，不带等于清掉 */
   model?: string
 }
 export type ClientMsg =
+  | { type: 'get_players' }
   | {
       type: 'avatar'
       world_id: string
       request_id: string
       epoch: string
       sequence: number
       command: AvatarCommand
     }
   | {
       type: 'avatar_input'
diff --git a/src/frontend/town-shared/src/shell/hud.css b/src/frontend/town-shared/src/shell/hud.css
index aea127c1..1f41b178 100644
--- a/src/frontend/town-shared/src/shell/hud.css
+++ b/src/frontend/town-shared/src/shell/hud.css
@@ -37,20 +37,53 @@
 }
 .hud-row > *,
 .hud-flags > * {
   pointer-events: auto;
 }
 /* 头像条排在这一列里，跟着上面的提示往下让；化身时头像条藏起来，时钟牌和开始钮还在 */
 #hud-left > .resident-strip {
   position: static;
   max-width: 100%;
 }
+.hud-players {
+  max-width: min(16rem, 100%);
+  border: 1px solid var(--hud-line);
+  border-radius: 10px;
+  background: var(--surface);
+  box-shadow: var(--hud-shadow);
+  font-size: 13px;
+  pointer-events: auto;
+}
+.hud-players > summary {
+  padding: 7px 10px;
+  font-weight: 600;
+  cursor: pointer;
+}
+.hud-players > ul {
+  max-height: min(14rem, 38dvh);
+  margin: 0;
+  padding: 0 10px 6px;
+  list-style: none;
+  overflow: auto;
+  overflow-wrap: anywhere;
+  touch-action: pan-y;
+}
+.hud-players li {
+  display: grid;
+  grid-template-columns: repeat(2, minmax(0, 1fr));
+  gap: 8px;
+  padding: 4px 0;
+  border-top: 1px solid var(--hud-line);
+}
+.hud-players li span {
+  color: var(--text-2);
+}
 /* 时钟牌：天气、时间、第几天和小镇名 */
 .hud-clock {
   display: flex;
   align-items: center;
   gap: 10px;
   min-width: 0;
   height: 58px;
   padding: 0 16px;
   border: 1px solid var(--hud-line);
   border-radius: 12px;
@@ -179,22 +212,26 @@ html[data-empty-town] .speed-toggle.go .pixel-icon {
 }
 /* 地图上点道具弹出的卡片原来停在右上角：让到菜单钮下面 */
 html:not([data-layout='compact']) .prop-card.ui-float {
   top: 86px;
   max-height: calc(100% - 100px);
 }
 /* 鼠标操作的化身：「回到化身」和右侧面板（交谈、背包、状态）从菜单钮下面开始 */
 html:not([data-input='touch']) :is(.avatar-return, .avatar-panel) {
   top: 86px;
 }
-/* 触屏的化身操作条贴在地图顶上：左上那一列和菜单钮先收起，交还控制后再出来 */
-[data-input='touch'].avatar-controlling :is(.hud-left, .hud-menu-button) {
+/* 触屏控制角色时，玩家列表让到顶部操作条下面，其余左上角控件随菜单一同收起。 */
+[data-input='touch'].avatar-controlling .hud-left {
+  top: 64px;
+}
+[data-input='touch'].avatar-controlling .hud-left > :not(.hud-players),
+[data-input='touch'].avatar-controlling .hud-menu-button {
   display: none;
 }
 /* 平板（宽屏 + 触屏）：右上角的两个圆钮让到菜单钮下面 */
 html:not([data-layout='compact'])[data-input='touch']:not(.avatar-controlling) .map-fabs {
   top: 86px;
 }
 /* 窄屏的角色卡盖在地图右边：菜单钮挪到卡片左边，不压住卡片的「收起」 */
 @media (max-width: 1023px) {
   #obs-main:has(> #info-panel:not([hidden]):not(.collapsed)) .hud-menu-button {
     right: calc(min(340px, 85vw) + 14px);
diff --git a/src/frontend/town-shared/src/shell/panel.ts b/src/frontend/town-shared/src/shell/panel.ts
index 68f79117..2517e26e 100644
--- a/src/frontend/town-shared/src/shell/panel.ts
+++ b/src/frontend/town-shared/src/shell/panel.ts
@@ -1,30 +1,40 @@
 // 外壳与各面板之间的统一接口：面板先登记，外壳再按登记顺序把消息和事件逐个交给它们。
 import type { ResidentEntry } from '../gameMap'
-import type { ServerMsg } from '../protocol'
+import type { PlayerView, ServerMsg } from '../protocol'
 
 export type RosterMsg = Extract<ServerMsg, { type: 'roster' }>
 
 /** 一拍名册：entries 含化身，residents 只含居民 */
 export interface RosterFrame {
   msg: RosterMsg
   entries: ResidentEntry[]
   residents: ResidentEntry[]
 }
 
 export function rosterFrame(msg: RosterMsg): RosterFrame {
   const entries = msg.locales.flatMap((l) =>
     l.members.map((member) => ({ locale: l.locale, member }))
   )
   return { msg, entries, residents: entries.filter((e) => e.member.kind !== 'avatar') }
 }
 
+/** 管理服务的昵称唯一，面板仅整理服务端给出的条目。 */
+export function playerRows(players: readonly PlayerView[]): PlayerView[] {
+  const seen = new Set<string>()
+  return players.filter(({ nickname, character_name }) => {
+    if (!nickname || !character_name || seen.has(nickname)) return false
+    seen.add(nickname)
+    return true
+  })
+}
+
 /**
  * 登记到外壳的面板。handleMsg 按登记顺序收到服务端消息，返回 true 表示已经处理完，
  * 不再交给后面的面板；其余方法在名册到达、连接变化、世界重置和卸载时按登记顺序调用。
  */
 export interface ShellPanel {
   handleMsg?(message: ServerMsg): boolean | void
   roster?(frame: RosterFrame): void
   connected?(): void
   disconnected?(): void
   onReset?(): void
diff --git a/src/frontend/town-shared/src/shell/panels.ts b/src/frontend/town-shared/src/shell/panels.ts
index 6db441ea..a43f0a6b 100644
--- a/src/frontend/town-shared/src/shell/panels.ts
+++ b/src/frontend/town-shared/src/shell/panels.ts
@@ -32,20 +32,21 @@ import { initProps } from '../props/page'
 import type { ClientMsg, JoinOutcome, ServerMsg, TemplateCard } from '../protocol'
 import type { ModelOption } from '../models/session'
 import { priceOf, type Price } from '../pricing'
 import { initResidentsPage } from '../residents'
 import { initSettingsCenter } from '../settingsCenter'
 import { initUsage } from '../usage'
 import { createWeatherPanel } from '../weather/panel'
 import { createWorldSettings } from '../worldSettings'
 import { rememberPopulation } from '../portraits'
 import { createPanelRegistry, rosterFrame, type RosterMsg, type ShellPanel } from './panel'
+import { createPlayersPanel } from './players'
 import { createSettingsSession, type SettingsSession } from './settingsSession'
 import { installBackToMaps, installSpeedBar, topbarPanel, type SpeedBar } from './topbar'
 
 interface ShellInputs {
   normalSpeed: number
   /** 游戏界面；2D 地图用平铺界面 */
   game: boolean
   selectedMap: MapEntry
   map: GameMap
   events: EventsHandle
@@ -502,20 +503,21 @@ interface RegisteredParts {
   avatar: ReturnType<typeof createAvatar>
   chatHistory: ReturnType<typeof createChatHistory>
   chatBubbles: ChatBubbles | null
   worldSettings: ReturnType<typeof createWorldSettings>
   town: ReturnType<typeof createTownPanel>
   diary: ReturnType<typeof initDiary>
   memory: ReturnType<typeof initMemory>
   infoPanel: ReturnType<typeof initInfoPanel>
   strip: ReturnType<typeof createResidentStrip>
   residents: ReturnType<typeof initResidentsPage>
+  multiplayer: boolean
   characters: ReturnType<typeof initCharactersPanel>
   usage: ReturnType<typeof initUsage>
   books: ReturnType<typeof initBooks>
   models: ReturnType<typeof createModelSession>
   props: ReturnType<typeof initProps>
   center: ReturnType<typeof initSettingsCenter>
   notices: ReturnType<typeof createNotices>
   emptyTown: ReturnType<typeof installEmptyTown>
   modelWait: ReturnType<typeof installModelWait>
 }
@@ -613,20 +615,21 @@ function register(input: ShellInputs, p: RegisteredParts) {
     hubs.roster,
     p.chatBubbles,
     events,
     p.diary,
     p.memory,
     hubs.reset,
     hubs.population,
     p.infoPanel,
     // 排在信息栏后面：第一份名册替玩家选中的人，头像条同一拍就高亮
     p.strip,
+    p.multiplayer && !input.replay ? createPlayersPanel($('hud-left'), send) : null,
     p.residents,
     p.characters.panel,
     p.usage,
     // 书与公告只旁听道具目录，要排在道具页前面：道具页收到目录就认领了
     p.books.panel,
     p.props,
     hubs.tuning,
     // 模型配置只旁听，排在设定中心前面
     p.models.panel,
     p.center,
diff --git a/src/frontend/town-shared/src/shell/players.ts b/src/frontend/town-shared/src/shell/players.ts
new file mode 100644
index 00000000..8f0ed027
--- /dev/null
+++ b/src/frontend/town-shared/src/shell/players.ts
@@ -0,0 +1,35 @@
+import { el } from '../dom'
+import type { ClientMsg, PlayerView } from '../protocol'
+import { playerRows, type ShellPanel } from './panel'
+
+export function createPlayersPanel(dock: HTMLElement, send: (msg: ClientMsg) => void): ShellPanel {
+  const panel = el('details', '', 'hud-players')
+  const list = el('ul')
+  panel.hidden = true
+  panel.append(el('summary', '在线玩家'), list)
+  dock.append(panel)
+
+  function render(players: readonly PlayerView[]) {
+    const rows = playerRows(players).map(({ nickname, character_name }) => {
+      const row = el('li')
+      row.append(el('b', nickname), el('span', character_name))
+      return row
+    })
+    list.replaceChildren(...rows)
+    panel.hidden = rows.length === 0
+    if (panel.hidden) panel.open = false
+  }
+
+  const clear = () => render([])
+  return {
+    connected: () => send({ type: 'get_players' }),
+    disconnected: clear,
+    onReset: clear,
+    dispose: () => panel.remove(),
+    handleMsg(message) {
+      if (message.type !== 'players') return
+      render(message.players)
+      return true
+    },
+  }
+}
diff --git a/src/frontend/town-shared/tests/players.test.mjs b/src/frontend/town-shared/tests/players.test.mjs
new file mode 100644
index 00000000..64a9ebb8
--- /dev/null
+++ b/src/frontend/town-shared/tests/players.test.mjs
@@ -0,0 +1,19 @@
+import test from 'node:test'
+import assert from 'node:assert/strict'
+import { playerRows } from '../src/shell/panel.ts'
+
+test('玩家列表只呈现服务端下发的角色与昵称，每个昵称一条', () => {
+  const alpha = { nickname: '玩家_甲', character_name: '阿甲' }
+  const beta = { nickname: 'Beta', character_name: '阿乙' }
+  const message = {
+    type: 'players',
+    players: [
+      alpha,
+      { nickname: '', character_name: '' },
+      { ...alpha, character_name: '重复角色' },
+      beta,
+    ],
+  }
+  assert.deepEqual(playerRows(message.players), [alpha, beta])
+  assert.deepEqual(playerRows([]), [])
+})
diff --git a/src/scripts/tests/towns.test.mjs b/src/scripts/tests/towns.test.mjs
index 1c076e1d..a74a4efb 100644
--- a/src/scripts/tests/towns.test.mjs
+++ b/src/scripts/tests/towns.test.mjs
@@ -31,20 +31,23 @@ const spec = {
   resources: 'normal-life',
 }
 const alive = (pid) => {
   try {
     process.kill(pid, 0)
     return true
   } catch {
     return false
   }
 }
+// 同一世界进程的地址保持可用，每次打开会重新签发玩家 token。
+const endpointHost = (endpoint) => new URL(endpoint).host
+
 test('saved towns open in isolated worlds, come back after a restart, and are deleted only with their world closed', async () => {
   const root = await fs.mkdtemp(path.join(os.tmpdir(), 'town-manager-test-'))
   let m
   try {
     const retired = path.join(root, 'towns/old-3d-town')
     await fs.mkdir(retired, { recursive: true })
     const oldMap = JSON.stringify(
       seal({
         ...JSON.parse(await fs.readFile(path.join(source, 'data/maps/2d-town/map.json'))),
         renderer: 'authored-island-v1',
@@ -78,21 +81,21 @@ test('saved towns open in isolated worlds, come back after a restart, and are de
     const body = {
       draft_id: draft.id,
       expected_version: draft.version,
       request_id: 'save-exact-preview',
       creation: { description: '海边的小渔村', worldview: '这里的人想靠海吃饭。', residents: [] },
     }
     const [saved, repeated] = await Promise.all([api('/save', body), api('/save', body)])
     assert.equal(saved.id, repeated.id)
     assert.equal(saved.mapHash, document.content_hash)
     const [a, aa] = await Promise.all([api(`/${saved.id}/open`, {}), api(`/${saved.id}/open`, {})])
-    assert.equal(a.endpoint, aa.endpoint)
+    assert.equal(endpointHost(a.endpoint), endpointHost(aa.endpoint))
     // 进镇时带着一句话建镇的世界观建议
     assert.equal(a.creation.worldview, '这里的人想靠海吃饭。')
     assert.equal((await api('')).towns.find((town) => town.id === a.id).running, true)
     const b = await api('/default-town/open', {})
     assert.notEqual(a.worldId, b.worldId)
     assert.notEqual(a.endpoint, b.endpoint)
     const query = (town, command, type) =>
       worldQuery(town.endpoint, command, (msg) => msg.type === type)
     const wa = (await query(a, { type: 'get_world_settings' }, 'world_settings')).state
     assert.equal(wa.ready, false)
@@ -380,23 +383,21 @@ test('safe close: failed saves preserve the same live world, block switching, an
     tmp = file + '.tmp'
     await fs.mkdir(tmp)
     const before = await roster(town)
     await assert.rejects(m.api('/default-town/close', { lease: town.lease }), /保存失败.*仍在运行/)
     await assert.rejects(m.api('/spring-valley/open', {}), /保存失败.*仍在运行/)
     const towns = (await m.api('')).towns
     assert.equal(towns.find((t) => t.id === 'default-town').running, true)
     assert.equal(towns.find((t) => t.id === 'spring-valley').running, false)
     assert.equal(alive(pid), true)
     const reopened = await m.api('/default-town/open', { automatic: true })
-    // 同一个世界进程：玩家 token 每次打开都会重新签发，比较主机与端口
-    const target = (endpoint) => new URL(endpoint).host
-    assert.equal(target(reopened.endpoint), target(town.endpoint))
+    assert.equal(endpointHost(reopened.endpoint), endpointHost(town.endpoint))
     assert.equal(reopened.worldId, town.worldId)
     const after = await roster(town)
     assert(after.sim_minutes > before.sim_minutes)
     assert.deepEqual(await readJson(file), previous)
     await fs.rm(tmp, { recursive: true })
     assert.equal((await m.api('/default-town/close', { lease: reopened.lease })).closed, true)
     assert.equal(alive(pid), false)
     const saved = await readJson(file)
     assert(saved.world.minutes >= after.sim_minutes)
     const resumed = await m.api('/default-town/open', {})
