# 本次续接范围只读核对
Base: 3fd143227be70c49f2cecf22e6e6edf6f26d5f02
Head: 69a92845107f8e1658571b412f828e8f5cb12492
Scope: T4.2-T4.4 continuation; T4.5 and user manual acceptance remain pending.
1a3fec29 防止迟到的角色回执抢占当前页面
87c1a834 修复手机端角色页和触屏控制条
c238200d 角色张贴公告时核验在线控制租约
ff18aee9 收紧共享作品写入和道具管理入口
f99feba4 按小镇核验玩家与房主权限并保留离场后的世界
a7b920de 修复同拍查询导致玩家名单残留
999fc581 实现多人联机在线玩家列表
 src/crates/host/src/access.rs                      |  70 +++
 src/crates/host/src/avatar/command.rs              |  29 +-
 src/crates/host/src/avatar/mod.rs                  |  38 +-
 src/crates/host/src/main.rs                        |  18 +-
 src/crates/host/src/network.rs                     |  96 +++-
 src/crates/host/src/player_token.rs                | 160 +++---
 src/crates/host/src/runtime.rs                     | 183 ++++++-
 src/crates/host/src/runtime/tests.rs               | 157 ++++++
 src/crates/host/src/settings.rs                    |  24 +-
 src/crates/host/tests/characters.rs                |  13 +
 src/crates/host/tests/player_token.rs              | 592 +++++++++++++++++++--
 src/crates/host/tests/support/mod.rs               |  16 +-
 src/crates/manager/src/auth.rs                     |   2 +-
 src/crates/manager/src/hosts.rs                    |  51 +-
 src/crates/manager/src/routes.rs                   |   9 +-
 src/crates/manager/tests/network.rs                |  27 +
 src/crates/protocol/src/client_msg.rs              |   4 +-
 src/crates/protocol/src/lib.rs                     |   2 +-
 src/crates/protocol/src/server_msg.rs              |  41 +-
 src/crates/protocol/tests/wire.rs                  |   2 +
 src/crates/protocol/tests/wire/samples.rs          |   8 +
 src/docs/plans/2026-12-02-multiplayer-town-plan.md |  49 +-
 src/docs/spec/2026-12-02-multiplayer-town-spec.md  |  35 +-
 .../town-2d/src/map/hd2d/gameModes/frostlight.css  |   4 +
 src/frontend/town-shared/src/avatar/chat.ts        |   4 +-
 src/frontend/town-shared/src/avatar/controller.ts  |   4 +-
 src/frontend/town-shared/src/avatar/panels.ts      |   7 +-
 src/frontend/town-shared/src/books.ts              |   2 +
 src/frontend/town-shared/src/characters/panel.ts   |   5 +-
 src/frontend/town-shared/src/connection.ts         |   8 +-
 src/frontend/town-shared/src/gameShell.ts          |  54 +-
 src/frontend/town-shared/src/info/tabs.ts          |  11 +-
 src/frontend/town-shared/src/infoPanel.ts          |   7 +-
 src/frontend/town-shared/src/mapDocument.ts        |   2 +
 src/frontend/town-shared/src/mobile/style.css      |   6 +-
 src/frontend/town-shared/src/notices.ts            |   9 +-
 src/frontend/town-shared/src/props/content.ts      |  18 +-
 src/frontend/town-shared/src/props/page.ts         |  65 ++-
 src/frontend/town-shared/src/props/pageState.ts    |   1 +
 src/frontend/town-shared/src/protocol.ts           |  15 +-
 src/frontend/town-shared/src/settings/nav.ts       |   2 +-
 src/frontend/town-shared/src/settingsCenter.ts     |  31 +-
 src/frontend/town-shared/src/shell/firstRun.ts     |  11 +-
 src/frontend/town-shared/src/shell/help.ts         |   4 +-
 src/frontend/town-shared/src/shell/hud.css         |  55 +-
 src/frontend/town-shared/src/shell/menu.ts         |   2 +-
 src/frontend/town-shared/src/shell/panel.ts        |  12 +-
 src/frontend/town-shared/src/shell/panels.ts       |  57 +-
 src/frontend/town-shared/src/shell/players.ts      |  35 ++
 src/frontend/town-shared/src/shell/topbar.ts       |  14 +-
 src/frontend/town-shared/src/style.css             |   5 +-
 src/frontend/town-shared/src/townApi.ts            |  12 +-
 src/frontend/town-shared/src/weather/panel.ts      |   6 +-
 src/frontend/town-shared/tests/characters.test.mjs |  37 ++
 src/frontend/town-shared/tests/players.test.mjs    |  19 +
 .../town-shared/tests/prefab-setup.test.mjs        | 264 ++++++++-
 src/scripts/tests/towns.test.mjs                   |   9 +-
 57 files changed, 2038 insertions(+), 385 deletions(-)
diff --git a/src/crates/host/src/access.rs b/src/crates/host/src/access.rs
new file mode 100644
index 00000000..d4f43f06
--- /dev/null
+++ b/src/crates/host/src/access.rs
@@ -0,0 +1,70 @@
+//! 只读管理服务原子替换的用户与本镇成员文件。授权域是镇编号，重置存档不会改变成员关系。
+use host::player_token::PlayerIdentity;
+use protocol::WorldRole as Role;
+use serde::Deserialize;
+use std::{
+    fs,
+    path::PathBuf,
+    time::{SystemTime, UNIX_EPOCH},
+};
+
+#[derive(Clone)]
+pub(crate) struct TownAccess {
+    pub root: PathBuf,
+    pub town: String,
+}
+
+#[derive(Deserialize)]
+struct Users {
+    users: Vec<User>,
+}
+#[derive(Deserialize)]
+struct User {
+    id: String,
+    admin: bool,
+    #[serde(default)]
+    disabled: bool,
+}
+#[derive(Deserialize)]
+struct Members {
+    owner: Option<String>,
+    members: Vec<Member>,
+}
+#[derive(Deserialize)]
+struct Member {
+    user: String,
+}
+
+impl TownAccess {
+    pub fn role(&self, player: &PlayerIdentity) -> Option<Role> {
+        if SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs() > player.expires {
+            return None;
+        }
+        let users: Users =
+            serde_json::from_slice(&fs::read(self.root.join("users.json")).ok()?).ok()?;
+        let user = users
+            .users
+            .iter()
+            .find(|u| u.id == player.id && !u.disabled)?;
+        if user.admin {
+            return Some(Role::Admin);
+        }
+        let path = self
+            .root
+            .join("towns")
+            .join(&self.town)
+            .join("members.json");
+        let members: Members = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
+        members
+            .members
+            .iter()
+            .any(|m| m.user == player.id)
+            .then(|| {
+                if members.owner.as_deref() == Some(&player.id) {
+                    Role::Owner
+                } else {
+                    Role::Member
+                }
+            })
+    }
+}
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
index b75392d6..84e77db4 100644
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
 
@@ -98,20 +98,26 @@ impl Controls {
         !self.map.is_empty()
     }
     pub(super) fn get(&self, connection: u64) -> Option<&Control> {
         self.map.get(&connection)
     }
     /// 这个连接当前控制的角色编号（居民编号或化身）；未控制时返回 None。
     /// 用于按连接裁剪名册 thought 的可见性。
     pub(crate) fn actor_of(&self, connection: u64) -> Option<&str> {
         self.map.get(&connection).map(|c| c.actor.as_str())
     }
+    /// 角色操作要求本连接此刻持有在线租约。
+    pub(crate) fn online_actor_of(&self, connection: u64) -> Option<&str> {
+        self.get(connection)
+            .filter(|c| c.lease.held_by(connection))
+            .map(|c| c.actor.as_str())
+    }
     pub(super) fn get_mut(&mut self, connection: u64) -> Option<&mut Control> {
         self.map.get_mut(&connection)
     }
     /// 目标被哪个连接控制（含恢复窗口）。
     pub(super) fn holder_of(&self, actor: &str) -> Option<u64> {
         self.map
             .values()
             .find(|c| c.actor == actor)
             .map(|c| c.lease.connection)
     }
@@ -154,24 +160,22 @@ impl Runtime {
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
@@ -186,20 +190,42 @@ impl Runtime {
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
index 88882a5b..dd7b66a6 100644
--- a/src/crates/host/src/main.rs
+++ b/src/crates/host/src/main.rs
@@ -3,20 +3,21 @@
 //! cargo run -p host -- [--mock-llm [--mock-delay 3]]
 //!   [--port 8787] [--bind 127.0.0.1] [--speed 1.0] [--map-document data/maps/2d-town/map.json]
 //!   [--save-file 路径 | --no-save] [--town-id ID] [--ready-file 路径] [--connection-token 标识]
 //!   [--stop-on-stdin-close] [--autosave-seconds 30]
 //!
 //! 村民由 Agent 会话驱动；旧的无会话存档由 Agent 接续。
 //! 模型和玩家的动作都走内核命令校验。
 //! 1 现实秒推进 speed 个模拟分钟；不指定 speed 时沿用存档值。
 //! 启动阶段的错误（配置损坏、存档不匹配）打印后退出；运行中的客户端命令不会让进程退出。
 
+mod access;
 mod avatar;
 mod join;
 mod library_commands;
 mod network;
 mod prefab_commands;
 mod prop_commands;
 mod recording_commands;
 mod resident_detail;
 mod resident_driver;
 mod runtime;
@@ -246,21 +247,30 @@ fn build_runtime(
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
+        published_players: Some(Vec::new()),
         multiplayer: args.player_token_key.is_some(),
+        access: args
+            .town_id
+            .clone()
+            .zip(std::env::var_os("TOWN_ACCESS_ROOT"))
+            .map(|(town, root)| access::TownAccess {
+                root: PathBuf::from(root),
+                town,
+            }),
     })
 }
 
 /// 按存档恢复村民会话；上次退出时玩家附身的村民交还给 AI。
 fn start_driver(
     world: &mut World,
     population: &Population,
     world_settings: &WorldSettings,
     args: &Args,
     settings: &Settings,
@@ -283,44 +293,46 @@ fn start_driver(
     }
     Ok(driver)
 }
 
 /// 监听、写就绪文件、主循环；收到退出信号或 stdin 关闭后保存并退出。
 fn serve(mut runtime: Runtime, args: &Args, map_hash: String) -> Result<(), HostError> {
     runtime.checkpoint(true)?;
     let identity = protocol::ServerMsg::WorldIdentity {
         town_id: args.town_id.clone(),
         map_hash,
+        role: None,
         multiplayer: args.player_token_key.is_some(),
     };
     // 经 Value 输出，键按字母序，与握手和就绪文件里原来的裸 JSON 逐字节相同。
-    let identity =
+    let ready_identity =
         serde_json::to_value(&identity).map_err(|e| HostError::Runtime(e.to_string()))?;
     // 只有管理进程启动的小镇（带 town_id）在握手后先发世界身份。
-    let greeting = args.town_id.is_some().then(|| identity.to_string());
+    let greeting = args.town_id.is_some().then_some(identity);
     let (clients, commands, port) = network::listen(
         &args.bind,
         args.port,
         greeting,
         args.connection_token.clone(),
         args.player_token_key.clone(),
+        runtime.access.clone(),
         runtime.tape.clone(),
     )?;
     runtime.resume_recording();
     let control = args
         .shutdown_token
         .clone()
         .map(host::shutdown::Control::listen)
         .transpose()
         .map_err(|e| HostError::Runtime(format!("启动关闭通道失败：{e}")))?;
     if let Some(path) = &args.ready_file {
-        let ready = serde_json::json!({"pid":std::process::id(),"port":port,"identity":identity,
+        let ready = serde_json::json!({"pid":std::process::id(),"port":port,"identity":ready_identity,
             "shutdown_port":control.as_ref().map(|c| c.port)});
         host::persistence::atomic_write(path, ready.to_string().as_bytes())?;
     }
     let tick = Duration::from_millis(100);
     loop {
         let start = Instant::now();
         let mut request = control.as_ref().and_then(|c| c.next());
         let stop = host::process::take_stop_request() || host::process::parent_gone();
         if stop || request.is_some() {
             // 最后一次抓取、提交与回执之间绝不处理玩家命令、推进或模型结果。
diff --git a/src/crates/host/src/network.rs b/src/crates/host/src/network.rs
index 1921ba5d..faf738b5 100644
--- a/src/crates/host/src/network.rs
+++ b/src/crates/host/src/network.rs
@@ -1,15 +1,15 @@
 //! WebSocket 会话与广播。只传输消息，不读取或修改运行配置。
-use crate::avatar::Controls;
-use host::{recording::Tape, HostError};
+use crate::{access::TownAccess, avatar::Controls};
+use host::{player_token::PlayerIdentity, recording::Tape, HostError};
 use kernel::World;
-use protocol::{ClientMsg, EventInfo, RosterLocale, ServerMsg};
+use protocol::{ClientMsg, EventInfo, RosterLocale, ServerMsg, WorldRole as Role};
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
@@ -101,148 +101,191 @@ pub(crate) fn take_inputs(clients: &Clients) -> Vec<(u64, Instant, ClientMsg)> {
         .collect()
 }
 
 /// 所有连接共用的命令队列上限；满了就退回发送方，模拟循环每拍最多处理一批。
 const COMMAND_QUEUE: usize = 256;
 
 /// `greeting` 是握手成功后先发给每个连接的世界身份；没有时不发。`tape` 是录像，广播都过它一遍。
 pub(crate) fn listen(
     bind: &str,
     port: u16,
-    greeting: Option<String>,
+    greeting: Option<ServerMsg>,
     token: Option<String>,
     player_token_key: Option<String>,
+    access: Option<TownAccess>,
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
-    let welcome = Arc::new((token, greeting, player_token_key));
+    let welcome = Arc::new((token, greeting, player_token_key, access));
     thread::spawn(move || {
         for (id, stream) in (1..).zip(listener.incoming().flatten()) {
             let (welcome, peers, to_sim) = (welcome.clone(), accepted.clone(), to_sim.clone());
             // 从握手起，每条连接都在自己的线程里：握手慢的客户端只占着自己，不挡住后面来的连接。
             let spawned = thread::Builder::new().spawn(move || {
-                let (token, greeting, player_token_key) = &*welcome;
+                let (token, greeting, player_token_key, access) = &*welcome;
                 let Ok(socket) = stream.try_clone() else {
                     return;
                 };
-                let Some((ws, player, trusted)) = handshake(
+                let Some((ws, player, trusted, role)) = handshake(
                     stream,
                     token.as_deref(),
                     player_token_key.as_deref(),
-                    greeting.as_deref(),
+                    greeting.as_ref(),
+                    access.as_ref(),
                 ) else {
                     return;
                 };
                 let (tx, rx) = sync_channel::<String>(OUTBOUND_QUEUE);
                 peers.lock().unwrap().insert(
                     id,
                     Peer {
                         sender: tx,
                         socket,
                         inputs: Vec::new(),
                     },
                 );
-                serve_connection(ws, rx, to_sim.clone(), id, player, trusted, &peers);
+                serve_connection(
+                    ws,
+                    rx,
+                    to_sim.clone(),
+                    id,
+                    player,
+                    trusted,
+                    &peers,
+                    access.as_ref(),
+                    role,
+                );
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
-/// 返回 (WebSocket, 玩家 ID, 是否受信)。玩家 token 验证通过时返回玩家 ID，否则为 None；
+/// 玩家 token 验证通过时返回玩家身份和当前角色；
 /// 受信表示配了玩家 token 密钥、这条连接没带玩家 token，且会话校验通过（管理服务的内部连接）。
 fn handshake(
     stream: TcpStream,
     token: Option<&str>,
     player_token_key: Option<&str>,
-    greeting: Option<&str>,
-) -> Option<(WebSocket<TcpStream>, Option<String>, bool)> {
+    greeting: Option<&ServerMsg>,
+    access: Option<&TownAccess>,
+) -> Option<(
+    WebSocket<TcpStream>,
+    Option<PlayerIdentity>,
+    bool,
+    Option<Role>,
+)> {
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
+    let mut role = None;
     let mut ws = tungstenite::accept_hdr(stream, |request: &Request, response: Response| {
         let query = request.uri().query().unwrap_or("");
         // Check player token first (takes precedence)
         if let Some(player_value) = query.split('&').find_map(|p| p.strip_prefix("player=")) {
-            if let Some(ref k) = key {
-                if let Some(id) = host::player_token::verify(k, player_value, now) {
-                    player_id = Some(id);
-                    return Ok(response);
+            if let (Some(k), Some(access)) = (&key, access) {
+                if let Some(identity) =
+                    host::player_token::verify(k, player_value, &access.town, now)
+                {
+                    role = access.role(&identity);
+                    if role.is_some() {
+                        player = Some(identity);
+                        return Ok(response);
+                    }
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
-            None => true,
+            None => key.is_none() || (access.is_none() && greeting.is_none()),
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
-    if let Some(greeting) = greeting {
-        if ws.send(Message::Text(greeting.into())).is_err() {
+    if let Some(mut greeting) = greeting.cloned() {
+        if let ServerMsg::WorldIdentity { role: current, .. } = &mut greeting {
+            *current = role;
+        }
+        if ws
+            .send(Message::Text(
+                serde_json::to_value(&greeting).ok()?.to_string(),
+            ))
+            .is_err()
+        {
             return None;
         }
     }
-    Some((ws, player_id, trusted))
+    Some((ws, player, trusted, role))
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
+    access: Option<&TownAccess>,
+    role: Option<Role>,
 ) {
+    let mut checked = Instant::now();
     loop {
+        if checked.elapsed() >= Duration::from_secs(1) {
+            if let (Some(access), Some(player)) = (access, player.as_ref()) {
+                if access.role(player) != role {
+                    return;
+                }
+            }
+            checked = Instant::now();
+        }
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
@@ -348,21 +391,24 @@ pub(crate) fn broadcast_event(clients: &Clients, world: &World, text: String, in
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
index 24f61129..495eb3d3 100644
--- a/src/crates/host/src/player_token.rs
+++ b/src/crates/host/src/player_token.rs
@@ -1,13 +1,13 @@
 //! Player token signing and verification: HMAC-SHA256 with hex-encoded signatures.
-//! Token format: "{player}.{expires_unix}.{signature_hex}"
-//! The signature covers "{player}.{expires_unix}".
+//! Token format: "{player}.{nickname_hex}.{world_id}.{expires_unix}.{signature_hex}".
+//! The signature covers all claims. Hex keeps UTF-8 nicknames safe in the WebSocket URL.
 use sha2::{Digest, Sha256};
 
 const IPAD: u8 = 0x36;
 const OPAD: u8 = 0x5c;
 const BLOCK_SIZE: usize = 64;
 
 fn hmac_sha256(key: &[u8], message: &[u8]) -> Vec<u8> {
     let key = if key.len() > BLOCK_SIZE {
         let mut hashed = [0u8; 32];
         hashed.copy_from_slice(&Sha256::digest(key));
@@ -24,137 +24,141 @@ fn hmac_sha256(key: &[u8], message: &[u8]) -> Vec<u8> {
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
+    pub expires: u64,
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
+pub fn sign(
+    key: &str,
+    player: &str,
+    nickname: &str,
+    world_id: &str,
+    expires: u64,
+) -> Result<String, String> {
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
+    if nickname.is_empty() {
+        return Err("player nickname must be non-empty".into());
     }
-    if diff == 0 && now <= expires {
-        Some(player.to_string())
-    } else {
-        None
+    if world_id.is_empty() || world_id.contains('.') {
+        return Err("invalid world id".into());
     }
+    let claims = format!(
+        "{player}.{}.{world_id}.{expires}",
+        to_hex(nickname.as_bytes())
+    );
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
+pub fn verify(key: &str, token: &str, world_id: &str, now: u64) -> Option<PlayerIdentity> {
+    let (claims, sig_hex) = token.rsplit_once('.')?;
+    let (identity, expires) = claims.rsplit_once('.')?;
+    let (identity, town) = identity.rsplit_once('.')?;
+    if town.is_empty() || town != world_id {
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
+    let (id, nickname_hex) = identity.split_once('.')?;
+    let expires = expires.parse::<u64>().ok()?;
+    if id.is_empty() || sig_hex.len() != 64 {
+        return None;
     }
-    if !valid {
-        return vec![0u8; len];
+    let provided = from_hex(sig_hex)?;
+    let expected = hmac_sha256(key.as_bytes(), claims.as_bytes());
+    let diff = provided
+        .iter()
+        .zip(expected)
+        .fold(0u8, |diff, (a, b)| diff | (a ^ b));
+    if diff != 0 || now > expires {
+        return None;
+    }
+    let nickname = String::from_utf8(from_hex(nickname_hex)?).ok()?;
+    (!nickname.is_empty()).then(|| PlayerIdentity {
+        id: id.to_owned(),
+        nickname,
+        expires,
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
-        let player = verify(KEY, &token, 100).unwrap();
-        assert_eq!(player, "player1");
+        let token = sign(KEY, "player1", "玩家_甲", "test-town", 9999999999).unwrap();
+        let player = verify(KEY, &token, "test-town", 100).unwrap();
+        assert_eq!(player.id, "player1");
+        assert_eq!(player.nickname, "玩家_甲");
     }
 
     #[test]
     fn expired_token_is_rejected() {
-        let token = sign(KEY, "player1", 100).unwrap();
-        assert!(verify(KEY, &token, 101).is_none());
+        let token = sign(KEY, "player1", "Alpha", "test-town", 100).unwrap();
+        assert!(verify(KEY, &token, "test-town", 101).is_none());
     }
 
     #[test]
     fn tampered_signature_is_rejected() {
-        let token = sign(KEY, "player1", 9999999999).unwrap();
+        let token = sign(KEY, "player1", "Alpha", "test-town", 9999999999).unwrap();
         // Change last character of signature
         let mut chars: Vec<char> = token.chars().collect();
         let last = chars.len() - 1;
         chars[last] = if chars[last] == 'a' { 'b' } else { 'a' };
         let tampered: String = chars.into_iter().collect();
-        assert!(verify(KEY, &tampered, 100).is_none());
+        assert!(verify(KEY, &tampered, "test-town", 100).is_none());
     }
 
     #[test]
     fn wrong_key_is_rejected() {
-        let token = sign(KEY, "player1", 9999999999).unwrap();
-        assert!(verify("different-key", &token, 100).is_none());
+        let token = sign(KEY, "player1", "Alpha", "test-town", 9999999999).unwrap();
+        assert!(verify("different-key", &token, "test-town", 100).is_none());
     }
 
     #[test]
     fn malformed_token_is_rejected() {
-        assert!(verify(KEY, "not-a-token", 100).is_none());
-        assert!(verify(KEY, "a.b", 100).is_none());
-        assert!(verify(KEY, "a.b.nothex", 100).is_none());
-        assert!(verify(KEY, "", 100).is_none());
-        assert!(verify(KEY, ".100.sig", 100).is_none());
+        assert!(verify(KEY, "not-a-token", "test-town", 100).is_none());
+        assert!(verify(KEY, "a.b", "test-town", 100).is_none());
+        assert!(verify(KEY, "a.b.nothex", "test-town", 100).is_none());
+        assert!(verify(KEY, "", "test-town", 100).is_none());
+        assert!(verify(KEY, ".100.sig", "test-town", 100).is_none());
     }
 
     #[test]
     fn player_id_with_dot_is_rejected_on_sign() {
-        assert!(sign(KEY, "bad.id", 9999999999).is_err());
+        assert!(sign(KEY, "bad.id", "Alpha", "test-town", 9999999999).is_err());
     }
 }
diff --git a/src/crates/host/src/runtime.rs b/src/crates/host/src/runtime.rs
index e6557bde..0ad367cb 100644
--- a/src/crates/host/src/runtime.rs
+++ b/src/crates/host/src/runtime.rs
@@ -1,28 +1,35 @@
 //! 应用的命令分派与单拍顺序。保持命令 → 推进 → 模型结果 → roster → 角色卡细节的时序。
 //! 客户端命令不能让进程退出：存盘失败只回错误回执并写日志，内存状态保留，下次检查点重试。
 //! 命令和事务当场存盘；世界自己往前走的进度（含模型回复）到点才存，写盘在后台线程。
+#[cfg(test)]
+mod tests;
+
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
+use protocol::{
+    Alert, ClientMsg, ContentCommand, EventInfo, PlayerView, ServerMsg, WeatherCode,
+    WorldRole as Role,
+};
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
@@ -37,24 +44,27 @@ pub(crate) struct Runtime {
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
+    /// 上次广播的在线玩家。查询回了不同名单时设成 None，拍末再广播最终名单。
+    pub(crate) published_players: Option<Vec<PlayerView>>,
     /// 多人联机：host 配了玩家 token 密钥；玩家连接不能直接改角色库或新建居民
     pub multiplayer: bool,
+    pub access: Option<crate::access::TownAccess>,
 }
 
 /// 一条消息发给谁。
 #[derive(Debug, Clone, Copy, PartialEq, Eq)]
 pub(crate) enum To {
     /// 发出命令的连接：命令的回执、查询结果与错误。
     Sender,
     /// 所有连接：命令改动后的世界与设定状态。
     All,
 }
@@ -109,25 +119,25 @@ const PLAYER_LIBRARY_MESSAGE: &str = "多人联机里请用角色选择新建角
 impl Runtime {
     /// 执行一条来自 `connection` 的命令：回执、查询结果与错误只发给它，状态变化广播给所有连接。
     pub(crate) fn command(
         &mut self,
         connection: u64,
         trusted: bool,
         msg: ClientMsg,
         clients: &Clients,
     ) {
         let request_id = msg.request_id().map(str::to_owned);
-        let outcome = match self.gate(&msg) {
+        let outcome = match self
+            .permission(connection, trusted, &msg)
+            .or_else(|| self.gate(&msg))
+        {
             Some(rejection) => Outcome::reply(rejection),
-            None if self.rejects_player_library(connection, &msg) => {
-                Outcome::reply(self.rejection(&msg, PLAYER_LIBRARY_MESSAGE))
-            }
             None => self.dispatch(msg, connection, trusted, clients),
         };
         let reply = |message: &mut ServerMsg| {
             if let ServerMsg::Error { request_id: id, .. } = message {
                 if id.is_none() {
                     id.clone_from(&request_id);
                 }
             }
             send_to(clients, connection, message);
         };
@@ -167,31 +177,147 @@ impl Runtime {
             )
         {
             return Some(self.rejection(msg, "预制开局尚未完成，请先继续开局设置"));
         }
         if requires_ready(msg) && !self.world_settings.ready() {
             return Some(self.rejection(msg, "请先设置世界观"));
         }
         None
     }
 
-    /// 多人联机里，带玩家身份的连接不能直接改角色库或新建居民；没有玩家身份的受信连接照常可用。
-    fn rejects_player_library(&self, connection: u64, msg: &ClientMsg) -> bool {
-        self.multiplayer
-            && self.connection_players.contains_key(&connection)
-            && matches!(
-                msg,
-                ClientMsg::JoinResident { .. }
-                    | ClientMsg::SaveResidentTemplate { .. }
-                    | ClientMsg::GenerateResidentTemplate { .. }
-                    | ClientMsg::ArchiveResidentTemplate { .. }
-            )
+    /// 管理命令执行前重读管理服务的授权，已连接的旧房主和被降级的管理员也受约束。
+    fn permission(&self, connection: u64, trusted: bool, msg: &ClientMsg) -> Option<ServerMsg> {
+        if !self.multiplayer || trusted {
+            return None;
+        }
+        let admin_only = match msg {
+            ClientMsg::GetModelConfig
+            | ClientMsg::SetModelConfig { .. }
+            | ClientMsg::TestModelConnection { .. }
+            | ClientMsg::RestartBuiltinModel { .. }
+            | ClientMsg::SetResidentModel { .. }
+            | ClientMsg::SetAgentTrace { .. } => true,
+            ClientMsg::SetSpeed { .. }
+            | ClientMsg::ResetWorld { .. }
+            | ClientMsg::SetWeather { .. }
+            | ClientMsg::BeginPrefabSetup { .. }
+            | ClientMsg::AdvancePrefabSetup { .. }
+            | ClientMsg::SetWorldview { .. }
+            | ClientMsg::SetPhysiology { .. }
+            | ClientMsg::SetClimate { .. }
+            | ClientMsg::SetRecording { .. }
+            | ClientMsg::DeleteRecording { .. }
+            | ClientMsg::SetMiracles { .. }
+            | ClientMsg::SetStrangers { .. }
+            | ClientMsg::SetGameMode { .. }
+            | ClientMsg::GameModeControl { .. }
+            | ClientMsg::SetAgentLimits { .. }
+            | ClientMsg::SetResidentAppearance { .. }
+            | ClientMsg::SetResidentBody { .. }
+            | ClientMsg::SetPersona { .. }
+            | ClientMsg::SaveProp { .. }
+            | ClientMsg::DeleteProp { .. }
+            | ClientMsg::PlaceProp { .. }
+            | ClientMsg::RemoveProp { .. }
+            | ClientMsg::Content {
+                command:
+                    ContentCommand::Create { .. }
+                    | ContentCommand::Revise { .. }
+                    | ContentCommand::Withdraw { .. },
+                ..
+            } => false,
+            ClientMsg::JoinResident { .. }
+            | ClientMsg::SaveResidentTemplate { .. }
+            | ClientMsg::GenerateResidentTemplate { .. }
+            | ClientMsg::ArchiveResidentTemplate { .. } => {
+                return Some(self.rejection(msg, PLAYER_LIBRARY_MESSAGE))
+            }
+            ClientMsg::CreatePlayerCharacter { .. } => {
+                return Some(self.rejection(msg, "只有管理服务可以新建角色"))
+            }
+            ClientMsg::GetResidentStatus { .. } => {
+                return Some(error_msg("只有管理服务可以查询角色状态".into()))
+            }
+            ClientMsg::Avatar { .. }
+            | ClientMsg::AvatarInput { .. }
+            | ClientMsg::GetChatHistory { .. }
+            | ClientMsg::GetWorldSettings
+            | ClientMsg::GetPlayers
+            | ClientMsg::GetRecordings
+            | ClientMsg::GetProps
+            | ClientMsg::ValidateProp { .. }
+            | ClientMsg::GetPlacementGrid { .. }
+            | ClientMsg::PreviewPlacement { .. }
+            | ClientMsg::Content {
+                command: ContentCommand::Detail { .. },
+                ..
+            }
+            | ClientMsg::GetAgentConfig { .. }
+            | ClientMsg::WatchResident { .. }
+            | ClientMsg::GetPopulation
+            | ClientMsg::GetUsage
+            | ClientMsg::GetResidentLibrary { .. }
+            | ClientMsg::GetResidentTemplate { .. }
+            | ClientMsg::PreviewTemplatePersona { .. }
+            | ClientMsg::PreviewResidentJoin { .. }
+            | ClientMsg::GetResidentJoinResult { .. }
+            | ClientMsg::GetDiary { .. }
+            | ClientMsg::GetNotebook { .. }
+            | ClientMsg::GetNotebookDetail { .. }
+            | ClientMsg::GetAgentLimits
+            | ClientMsg::GetAgentTrace => return None,
+        };
+        let role = self
+            .access
+            .as_ref()
+            .zip(self.connection_players.get(&connection))
+            .and_then(|(access, player)| access.role(player));
+        if role == Some(Role::Admin) || (!admin_only && role == Some(Role::Owner)) {
+            return None;
+        }
+        // 角色在所在处所署自己的名字贴新公告。内核继续确认公告栏地点与新编号。
+        if let (
+            Some(Role::Member),
+            ClientMsg::Content {
+                command:
+                    ContentCommand::Create {
+                        author,
+                        locale,
+                        board: Some(_),
+                        ..
+                    },
+                ..
+            },
+        ) = (role, msg)
+        {
+            let actor = self
+                .avatar_control
+                .online_actor_of(connection)
+                .and_then(|id| self.world.actor(id));
+            if actor.is_some_and(|a| {
+                a.present()
+                    && a.player_controlled()
+                    && !a.needs.body.dead
+                    && a.name == *author
+                    && a.locus.locale == *locale
+            }) {
+                return None;
+            }
+        }
+        Some(self.rejection(
+            msg,
+            if admin_only {
+                "需要服务器管理员权限"
+            } else {
+                "需要房主或管理员权限"
+            },
+        ))
     }
 
     /// 按命令自己的回执类型退回；没有专用回执的用通用错误。
     fn rejection(&self, msg: &ClientMsg, message: &str) -> ServerMsg {
         let message = message.to_string();
         match msg {
             ClientMsg::SetWeather {
                 request_id,
                 world_id,
                 ..
@@ -289,20 +415,21 @@ impl Runtime {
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
@@ -347,20 +474,27 @@ impl Runtime {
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
+            GetPlayers => {
+                let players = self.players_view();
+                if self.published_players.as_ref() != Some(&players) {
+                    self.published_players = None;
+                }
+                Outcome::reply(ServerMsg::Players { players })
+            }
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
@@ -707,20 +841,27 @@ impl Runtime {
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
+            if self.published_players.as_ref() != Some(&players) {
+                self.published_players = Some(players.clone());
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
@@ -885,20 +1026,21 @@ fn world_id_of(msg: &ClientMsg) -> Option<&str> {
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
@@ -936,20 +1078,21 @@ fn requires_ready(msg: &ClientMsg) -> bool {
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
diff --git a/src/crates/host/src/runtime/tests.rs b/src/crates/host/src/runtime/tests.rs
new file mode 100644
index 00000000..746483f7
--- /dev/null
+++ b/src/crates/host/src/runtime/tests.rs
@@ -0,0 +1,157 @@
+use crate::{
+    build_runtime, load_map, network,
+    runtime::Runtime,
+    startup::{Args, Mode},
+};
+use host::{application::Application, player_token, props::PropLibrary};
+use serde_json::{json, Value};
+use std::{fs, net::TcpStream, path::Path, time::Duration};
+use tungstenite::{Message, WebSocket};
+
+const WAIT: Duration = Duration::from_secs(5);
+const KEY: &str = "players-tick-test";
+
+fn multiplayer_runtime() -> Runtime {
+    let host = Path::new(env!("CARGO_MANIFEST_DIR"));
+    let fixtures = host.join("tests/fixtures");
+    let repo = host.join("../..");
+    let map = fixtures.join("town-2d.json");
+    let app: Application = serde_json::from_value(json!({
+        "port": 0,
+        "topology_path": map,
+        "prop_catalog_path": fixtures.join("props.json"),
+        "legacy_prop_catalog_path": repo.join("data/props/compatibility/retired-core-20260925.json"),
+        "scene_assets_path": repo.join("data/scene-assets"),
+        "providers_path": fixtures.join("no-providers.json"),
+        "credentials_path": fixtures.join("no-credentials.json"),
+        "resident_library_path": fixtures.join("library"),
+        "builtin_model_path": fixtures.join("no-builtin-model"),
+        "needs_rules_path": repo.join("config/needs_rules.json"),
+        "weather_rules_path": repo.join("config/weather_rules.json"),
+    }))
+    .unwrap();
+    let args = Args {
+        port: 0,
+        bind: "127.0.0.1".into(),
+        speed: Some(0.0),
+        mode: Mode::MockLlm {
+            delay: Duration::ZERO,
+        },
+        save_file: None,
+        map_document: None,
+        town_id: None,
+        ready_file: None,
+        connection_token: None,
+        shutdown_token: None,
+        stop_on_stdin_close: false,
+        autosave: None,
+        player_token_key: Some(KEY.into()),
+    };
+    let mut document: Value = serde_json::from_str(&fs::read_to_string(&map).unwrap()).unwrap();
+    let hash = host::maps::hash(&document);
+    document["content_hash"] = json!(hash);
+    let props = PropLibrary::load(
+        &app.prop_catalog_path,
+        &app.legacy_prop_catalog_path,
+        None,
+        &document,
+    )
+    .unwrap();
+    let setup = load_map(&app, document.to_string(), &document, &props.catalog).unwrap();
+    let mut runtime = build_runtime(&app, &args, setup, props, (&map, &hash)).unwrap();
+    runtime.world_settings.worldview = "居民在小镇自由生活。".into();
+    runtime
+}
+
+fn connect(port: u16, query: &str) -> WebSocket<TcpStream> {
+    let addr = ("127.0.0.1", port);
+    let stream = TcpStream::connect(addr).unwrap();
+    stream.set_read_timeout(Some(WAIT)).unwrap();
+    tungstenite::client(format!("ws://127.0.0.1:{port}/{query}"), stream)
+        .unwrap()
+        .0
+}
+
+fn messages(socket: &mut WebSocket<TcpStream>) -> impl Iterator<Item = Value> + '_ {
+    std::iter::repeat_with(move || {
+        let text = socket.read().unwrap().into_text().unwrap();
+        serde_json::from_str(&text).unwrap()
+    })
+}
+
+#[test]
+fn same_tick_player_list_query_receives_final_empty_list() {
+    let mut runtime = multiplayer_runtime();
+    let dir = std::env::temp_dir().join(format!("town-list-acl-{}", std::process::id()));
+    fs::create_dir_all(&dir).unwrap();
+    fs::write(
+        dir.join("users.json"),
+        r#"{"users":[{"id":"alpha","admin":true}]}"#,
+    )
+    .unwrap();
+    let access = crate::access::TownAccess {
+        root: dir.clone(),
+        town: "test-town".into(),
+    };
+    let (clients, events, port) = network::listen(
+        "127.0.0.1",
+        0,
+        None,
+        Some("internal".into()),
+        Some(KEY.into()),
+        Some(access),
+        runtime.tape.clone(),
+    )
+    .unwrap();
+    let token = player_token::sign(KEY, "alpha", "玩家_甲", "test-town", u64::MAX).unwrap();
+    let mut player = connect(port, &format!("?player={token}"));
+    let mut spectator = connect(port, "?session=internal");
+    let command = |runtime: &mut Runtime, socket: &mut WebSocket<TcpStream>, msg: Value| {
+        socket.send(Message::Text(msg.to_string())).unwrap();
+        runtime.network_command(events.recv_timeout(WAIT).unwrap(), &clients);
+    };
+    let world_id = runtime.population.world_id.clone();
+
+    // 模拟同一拍内的三个事件，中途不推进世界。
+    command(
+        &mut runtime,
+        &mut player,
+        json!({"type":"avatar","world_id":world_id,"request_id":"enter","command":{
+            "kind":"enter","name":"阿甲","appearance":{"marker":"我","color":"#387963"}}}),
+    );
+    let entered = messages(&mut player)
+        .find(|msg| msg["type"] == "avatar_result")
+        .unwrap();
+    assert_eq!(entered["ok"], true, "{entered}");
+    command(&mut runtime, &mut spectator, json!({"type":"get_players"}));
+    let queried = messages(&mut spectator)
+        .find(|msg| msg["type"] == "players")
+        .unwrap();
+    assert_eq!(
+        queried["players"],
+        json!([{"nickname":"玩家_甲","character_name":"阿甲"}])
+    );
+    drop(player);
+    let disconnected = events.recv_timeout(WAIT).unwrap();
+    assert!(matches!(
+        disconnected,
+        network::NetworkEvent::Disconnected(_)
+    ));
+    runtime.network_command(disconnected, &clients);
+
+    runtime.tick(&clients);
+    runtime.tick(&clients);
+    // 设定回执排在拍末推送之后，读取到它即可确认最终名单是否送出。
+    command(
+        &mut runtime,
+        &mut spectator,
+        json!({"type":"get_world_settings"}),
+    );
+    let pushes: Vec<_> = messages(&mut spectator)
+        .take_while(|msg| msg["type"] != "world_settings")
+        .filter(|msg| msg["type"] == "players")
+        .collect();
+    fs::remove_file(dir.join("users.json")).unwrap();
+    fs::remove_dir(dir).unwrap();
+    assert_eq!(pushes, [json!({"type":"players","players":[]})]);
+}
diff --git a/src/crates/host/src/settings.rs b/src/crates/host/src/settings.rs
index 234234a3..36a37fb6 100644
--- a/src/crates/host/src/settings.rs
+++ b/src/crates/host/src/settings.rs
@@ -336,25 +336,36 @@ impl Runtime {
             active: self.settings.providers.active.clone(),
             providers: models::views(
                 &self.settings.providers,
                 &self.settings.credentials,
                 self.settings.builtin,
             ),
             builtin_stale: builtin::stale(),
         }
     }
 
+    fn publish_model_config(&self, outcome: Outcome) -> Outcome {
+        if self.multiplayer {
+            outcome.and_reply(self.model_config_msg())
+        } else {
+            outcome.and_all(self.model_config_msg())
+        }
+    }
+
     /// 换上小镇开着时下好的内置模型新版：停掉服务，下一次请求用新文件重新起。
     pub(crate) fn restart_builtin_model(&mut self, request_id: String) -> Outcome {
         builtin::restart();
-        Outcome::reply(config_saved(request_id, Ok(()), "已换上新版内置模型"))
-            .and_all(self.model_config_msg())
+        self.publish_model_config(Outcome::reply(config_saved(
+            request_id,
+            Ok(()),
+            "已换上新版内置模型",
+        )))
     }
 
     /// 回读前先从磁盘重读：首页「设定」可能刚连上了模型
     pub(crate) fn model_config(&mut self) -> Outcome {
         if let Err(error) = self.settings.reload() {
             return Outcome::reply(error_msg(error.to_string()));
         }
         self.driver
             .set_target(&self.settings.providers, &self.settings.credentials);
         Outcome::reply(self.model_config_msg())
@@ -429,23 +440,26 @@ impl Runtime {
         }
         let file = config::ProvidersFile { active, providers };
         match self
             .settings
             .reload()
             .and_then(|()| self.settings.save_models(file, keys))
         {
             Ok(()) => {
                 self.driver
                     .set_target(&self.settings.providers, &self.settings.credentials);
-                Outcome::reply(config_saved(request_id, Ok(()), "配置已保存"))
-                    .and_all(self.model_config_msg())
-                    .and_all(self.world_settings_msg())
+                self.publish_model_config(Outcome::reply(config_saved(
+                    request_id,
+                    Ok(()),
+                    "配置已保存",
+                )))
+                .and_all(self.world_settings_msg())
             }
             Err(error) => Outcome::reply(config_saved(request_id, Err(error), "")),
         }
     }
 
     /// 设定 → 日志：轨迹记不记完整题面。跟着这台设备存进 preferences.json，开着的这个小镇马上照办，
     /// 别的小镇下次打开时照办。回执后广播新的日志状态。
     pub(crate) fn save_agent_trace(&mut self, request_id: String, full_prompts: bool) -> Outcome {
         let result = self.settings.save_trace_full_prompts(full_prompts);
         if result.is_ok() {
diff --git a/src/crates/host/tests/characters.rs b/src/crates/host/tests/characters.rs
index be673e87..5d5406c7 100644
--- a/src/crates/host/tests/characters.rs
+++ b/src/crates/host/tests/characters.rs
@@ -8,20 +8,32 @@ use std::net::TcpStream;
 use tungstenite::WebSocket;
 
 const KEY: &str = "test-key";
 
 /// 多人世界：配了玩家 token 密钥和内部会话口令，普通连接（带 session、没有 player 参数）
 /// 就是管理服务的受信连接。
 fn multiplayer_town() -> Town {
     let mut town = Town::new();
     town.args = map_args(MAP_2D);
     town.args.extend(["--player-token-key".into(), KEY.into()]);
+    town.configure_members(
+        "test-town",
+        "",
+        &[
+            "player-alpha",
+            "player-beta",
+            "player-gamma",
+            "player-pages",
+            "player-other",
+            "player-status",
+        ],
+    );
     town.session = Some("test-session".into());
     town
 }
 
 fn template(ws: &mut WebSocket<TcpStream>, template_id: &str) -> Value {
     reply(
         ws,
         json!({"type":"get_resident_template","template_id":template_id}),
         "resident_template",
     )["template"]
@@ -370,20 +382,21 @@ fn player_connections_cannot_query_resident_status() {
     );
     town.shutdown();
 }
 
 /// 只配玩家 token 密钥、没有内部会话口令时，匿名连接不能被当成管理服务的受信连接。
 #[test]
 fn anonymous_connection_cannot_create_a_character_without_an_internal_session() {
     let mut town = Town::new();
     town.args = map_args(MAP_2D);
     town.args.extend(["--player-token-key".into(), KEY.into()]);
+    town.setup = false;
     let mut ws = town.start();
     let tpl = template(&mut ws, "tpl_b");
     let world = world_id(&mut ws);
 
     let denied = create(&mut ws, &tpl, &world, None, "anonymous");
     assert_eq!(denied["ok"], false, "{denied}");
     assert!(
         denied["message"]
             .as_str()
             .unwrap_or_default()
diff --git a/src/crates/host/tests/player_token.rs b/src/crates/host/tests/player_token.rs
index be498986..8919b701 100644
--- a/src/crates/host/tests/player_token.rs
+++ b/src/crates/host/tests/player_token.rs
@@ -1,28 +1,327 @@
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
+const ALPHA: &str = "player-alpha.e78ea9e5aeb65fe794b2.test-town.9999999999.a6cca087be823319a6b0a3c801c1e0edab61efe29f9902087f328f4e4751676e";
+const BETA: &str = "player-beta.42657461.test-town.9999999999.658bac73e4a2626fb309fa7b3fb112731ec9000e8b764e14cddf89639cf4281b";
+const OBSERVER: &str = "player-observer.4f62736572766572.test-town.9999999999.3a2fa57f8bd327af2b5dc1099f05f79a0763387754bdd18e742c3fa37428cdbe";
 
 fn unix_now() -> u64 {
     SystemTime::now()
         .duration_since(UNIX_EPOCH)
         .unwrap()
         .as_secs()
 }
 
+#[test]
+fn managed_credentials_follow_the_town_across_resets() {
+    let mut town = players_town();
+    let mut internal = town.start();
+    let mut owner = connect_with_player(&internal, ALPHA).expect("已指派房主的本镇令牌应能进入");
+    let identity = until(&mut owner, |m| m["type"] == "world_identity");
+    assert_eq!(
+        identity["role"], "owner",
+        "重连时页面按本次握手的有效权限刷新"
+    );
+    let before = reply(
+        &mut internal,
+        json!({"type":"get_world_settings"}),
+        "world_settings",
+    );
+    reply(
+        &mut owner,
+        json!({"type":"reset_world","request_id":"owner-reset"}),
+        "world_reset",
+    );
+    let mut reopened = connect_with_player(&internal, ALPHA).expect("重置保留小镇成员身份");
+    let after = reply(
+        &mut reopened,
+        json!({"type":"get_world_settings"}),
+        "world_settings",
+    );
+    assert_ne!(before["state"]["world_id"], after["state"]["world_id"]);
+    let stale = reply(
+        &mut reopened,
+        json!({"type":"set_recording","request_id":"stale","world_id":before["state"]["world_id"],"enabled":true}),
+        "world_settings_saved",
+    );
+    assert_eq!(stale["ok"], false, "{stale}");
+}
+
+#[test]
+fn managed_town_rechecks_membership_and_account_state() {
+    let mut town = players_town();
+    let internal = town.start();
+    let other = player_token::sign(
+        KEY,
+        "player-alpha",
+        "Alpha",
+        "other-town",
+        unix_now() + 3600,
+    )
+    .unwrap();
+    assert!(connect_with_player(&internal, &other).is_err());
+    let unknown =
+        player_token::sign(KEY, "stranger", "Visitor", "test-town", unix_now() + 3600).unwrap();
+    assert!(connect_with_player(&internal, &unknown).is_err());
+    let mut member = connect_with_player(&internal, BETA).unwrap();
+    town.write(
+        "towns/test-town/members.json",
+        json!({"owner":null,"members":[]}),
+    );
+    assert!(connect_with_player(&internal, BETA).is_err());
+    let deadline = Instant::now() + WAIT;
+    while member.read().is_ok() {
+        assert!(Instant::now() < deadline, "移除成员应断开已在旁观的连接");
+    }
+    town.write(
+        "users.json",
+        json!({"users":[{"id":"player-admin","admin":true,"disabled":true}]}),
+    );
+    let admin =
+        player_token::sign(KEY, "player-admin", "Admin", "test-town", unix_now() + 3600).unwrap();
+    assert!(connect_with_player(&internal, &admin).is_err());
+}
+
+#[test]
+fn managed_world_commands_follow_current_owner_even_when_owner_leaves() {
+    let mut town = players_town();
+    let mut internal = town.start();
+    let mut owner = connect_with_player(&internal, ALPHA).unwrap();
+    let mut member = connect_with_player(&internal, BETA).unwrap();
+    let state = reply(
+        &mut internal,
+        json!({"type":"get_world_settings"}),
+        "world_settings",
+    );
+    let command = json!({"type":"set_strangers","request_id":"setting","world_id":state["state"]["world_id"],"enabled":true});
+    assert_eq!(
+        reply(&mut owner, command.clone(), "world_settings_saved")["ok"],
+        true
+    );
+    drop(owner);
+    assert_eq!(
+        reply(&mut member, command.clone(), "world_settings_saved")["ok"],
+        false
+    );
+    send(
+        &mut member,
+        json!({"type":"reset_world","request_id":"member-reset"}),
+    );
+    assert_eq!(
+        until(&mut member, |m| m["type"] == "world_reset"
+            || m["type"] == "error")["type"],
+        "error"
+    );
+    send(
+        &mut member,
+        json!({"type":"set_speed","speed":1,"request_id":"member-speed"}),
+    );
+    send(&mut member, json!({"type":"get_players"}));
+    assert!(received_until(&mut member, |m| m["type"] == "players")
+        .iter()
+        .any(|m| m["request_id"] == "member-speed" && m["type"] == "error"));
+    let mut admin = connect_player(&internal, KEY, "player-admin");
+    assert_eq!(
+        reply(&mut admin, command.clone(), "world_settings_saved")["ok"],
+        true
+    );
+    let mut old_owner = connect_with_player(&internal, ALPHA).unwrap();
+    town.write(
+        "towns/test-town/members.json",
+        json!({"owner":"player-beta","members":[{"user":"player-alpha"},{"user":"player-beta"}]}),
+    );
+    assert_eq!(
+        reply(&mut old_owner, command, "world_settings_saved")["ok"],
+        false
+    );
+}
+
+#[test]
+fn managed_content_keeps_public_reads_and_posts_bound_to_a_controlled_actor() {
+    let mut town = players_town();
+    let mut definitions = read_json(&town.dir.join("props.json"));
+    for board in definitions
+        .as_array_mut()
+        .unwrap()
+        .iter_mut()
+        .filter(|d| d["id"] == "test:water" || d["id"] == "test:bed")
+    {
+        board["bulletin_board"] = json!(true);
+    }
+    town.write("props.json", definitions);
+    let mut doc = read_json(&town.dir.join(MAP_2D));
+    doc["topology"]["entry"] = json!({"locale":"square","station":"arrive_square"});
+    doc["content_hash"] = json!(host::maps::hash(&doc));
+    town.write(MAP_2D, doc);
+
+    let mut internal = town.start();
+    let mut owner = connect_with_player(&internal, ALPHA).unwrap();
+    let mut member = connect_with_player(&internal, BETA).unwrap();
+    let baseline = state(&mut internal);
+    let content = |ws: &mut tungstenite::WebSocket<TcpStream>, command: Value| {
+        reply(
+            ws,
+            json!({"type":"content","world_id":baseline["world_id"],"request_id":"content","command":command}),
+            "prop_result",
+        )
+    };
+    let notice = json!({"operation":"create","id":"user:notice","locale":"square","board":"water","title":"聚会","author":"房主","text":"明天见"});
+    let detail = json!({"operation":"detail","id":"user:notice"});
+    let create = content(&mut owner, notice.clone());
+    assert_eq!(create["ok"], true, "{create}");
+    let revise = json!({"operation":"revise","id":"user:notice","expected_version":1,"title":"约会","author":"代改","text":"改动"});
+    let mut other = notice.clone();
+    other["id"] = json!("user:other");
+    let saved = read_json(&town.save())["world"]["contents"].clone();
+    assert!(!saved.is_null());
+    for denied in [
+        revise.clone(),
+        json!({"operation":"withdraw","id":"user:notice","expected_version":1}),
+        other.clone(),
+    ] {
+        assert_eq!(content(&mut member, denied)["ok"], false);
+    }
+    assert_eq!(
+        content(&mut member, detail.clone())["preview"]["content"]["text"],
+        "明天见"
+    );
+    assert_eq!(read_json(&town.save())["world"]["contents"], saved);
+    assert_eq!(content(&mut owner, revise)["ok"], true);
+
+    let entered = command(
+        &mut member,
+        &baseline,
+        1,
+        json!({"kind":"enter","name":"小明","appearance":{"marker":"明","color":"#387963"}}),
+    );
+    assert_eq!(entered["ok"], true, "{entered}");
+    let actor = &entered["state"]["actor"];
+    assert_eq!(actor["locus"]["locale"], "square");
+    assert_eq!(
+        content(&mut member, other.clone())["ok"],
+        false,
+        "不可冒用他人署名"
+    );
+    other["author"] = actor["name"].clone();
+    let mut remote = other.clone();
+    remote["id"] = json!("user:remote");
+    remote["locale"] = json!("home_1");
+    remote["board"] = json!("bed_home_1");
+    assert_eq!(content(&mut member, remote.clone())["ok"], false);
+    assert_eq!(
+        content(&mut owner, remote)["ok"],
+        true,
+        "远处公告栏本身有效"
+    );
+    let mut book = other.clone();
+    book.as_object_mut().unwrap().remove("board");
+    assert_eq!(content(&mut member, book)["ok"], false);
+    let posted = content(&mut member, other.clone());
+    assert_eq!(posted["ok"], true, "{posted}");
+    assert_eq!(posted["preview"]["content"]["author"], actor["name"]);
+
+    // 保持同一 WebSocket 打开，不再发角色心跳。收到服务端确认租约离线后再写入。
+    let deadline = Instant::now() + Duration::from_secs(25);
+    loop {
+        until(&mut member, |msg| msg["type"] == "roster");
+        let view = state(&mut member);
+        if view["controlled"] == false {
+            assert_eq!(view["occupied"], true, "角色仍在恢复窗口中");
+            break;
+        }
+        assert!(Instant::now() < deadline, "角色心跳应已超时");
+    }
+    let saved = read_json(&town.save())["world"]["contents"].clone();
+    other["id"] = json!("user:offline");
+    assert_eq!(
+        content(&mut member, other)["ok"],
+        false,
+        "离线租约不能贴公告"
+    );
+    assert_eq!(read_json(&town.save())["world"]["contents"], saved);
+}
+
+#[test]
+fn managed_models_are_admin_only_and_replies_stay_private() {
+    let mut town = players_town();
+    let internal = town.start();
+    let mut owner = connect_with_player(&internal, ALPHA).unwrap();
+    let mut admin = connect_player(&internal, KEY, "player-admin");
+    assert_eq!(
+        reply(
+            &mut admin,
+            json!({"type":"get_model_config"}),
+            "model_config"
+        )["type"],
+        "model_config"
+    );
+    send(&mut owner, json!({"type":"get_model_config"}));
+    assert_eq!(
+        until(&mut owner, |m| m["type"] == "error"
+            || m["type"] == "model_config")["type"],
+        "error"
+    );
+    let provider = json!({"id":"fixture","name":"Fixture","base_url":"http://127.0.0.1:1"});
+    for command in [
+        json!({"type":"restart_builtin_model","request_id":"denied"}),
+        json!({"type":"test_model_connection","request_id":"denied","provider":provider,"model":"fixture"}),
+    ] {
+        send(&mut owner, command);
+        assert_eq!(
+            until(&mut owner, |m| m["request_id"] == "denied")["type"],
+            "error"
+        );
+    }
+    let save = json!({"type":"set_model_config","request_id":"save","providers":[provider],"keys":[{"provider":"fixture","api_key":"test-only-fixture-key"}],"active":null});
+    send(&mut owner, save.clone());
+    assert_eq!(
+        until(&mut owner, |m| m["request_id"] == "save")["ok"]
+            .as_bool()
+            .unwrap_or(false),
+        false
+    );
+    assert!(!town.dir.join("config/providers.json").exists());
+    assert!(!town.dir.join("config/credentials.json").exists());
+    assert_eq!(reply(&mut admin, save, "config_saved")["ok"], true);
+    until(&mut admin, |m| m["type"] == "world_settings");
+    assert!(town.dir.join("config/providers.json").is_file());
+    assert!(fs::read_to_string(town.dir.join("config/credentials.json"))
+        .unwrap()
+        .contains("test-only-fixture-key"));
+    let received = received_until(&mut owner, |m| m["type"] == "world_settings");
+    assert!(
+        received.iter().all(|m| m["type"] != "model_config"),
+        "普通连接不应收到配置广播"
+    );
+    let mut admin = connect_player(&internal, KEY, "player-admin");
+    town.write(
+        "users.json",
+        json!({"users":[{"id":"player-admin","admin":false}]}),
+    );
+    send(&mut admin, json!({"type":"get_model_config"}));
+    assert_eq!(
+        until(&mut admin, |m| m["type"] == "error"
+            || m["type"] == "model_config")["type"],
+        "error"
+    );
+}
+
 /// Connect to the same host with a player token query parameter.
 fn connect_with_player(
     ws: &tungstenite::WebSocket<TcpStream>,
     player: &str,
 ) -> Result<tungstenite::WebSocket<TcpStream>, String> {
     let addr = ws.get_ref().peer_addr().unwrap();
     let stream = TcpStream::connect(addr).map_err(|_| "connect failed".to_string())?;
     stream
         .set_read_timeout(Some(WAIT))
         .map_err(|_| "set timeout failed".to_string())?;
@@ -64,97 +363,92 @@ fn anonymous_connection_works_with_player_token_key() {
     let _settings = reply(
         &mut ws2,
         json!({"type":"get_world_settings"}),
         "world_settings",
     );
 }
 
 /// A valid player token connects and the connection can receive data.
 #[test]
 fn valid_player_token_connects() {
-    let mut town = Town::new();
-    town.persistent = false;
-    town.setup = false;
-    town.args = vec!["--player-token-key".into(), KEY.into()];
+    let mut town = players_town();
     let ws = town.start();
 
-    let token = player_token::sign(KEY, "test-player-1", unix_now() + 3600).unwrap();
+    let token =
+        player_token::sign(KEY, "player-alpha", "Test1", "test-town", unix_now() + 3600).unwrap();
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
-    let mut town = Town::new();
-    town.persistent = false;
-    town.setup = false;
-    town.args = vec!["--player-token-key".into(), KEY.into()];
+    let mut town = players_town();
     let ws = town.start();
 
-    let token = player_token::sign(KEY, "test-player-1", unix_now() + 3600).unwrap();
+    let token =
+        player_token::sign(KEY, "player-alpha", "Test1", "test-town", unix_now() + 3600).unwrap();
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
-    let mut town = Town::new();
-    town.persistent = false;
-    town.setup = false;
-    town.args = vec!["--player-token-key".into(), KEY.into()];
+    let mut town = players_town();
     let ws = town.start();
 
     // Token that expired 1 hour ago
-    let token = player_token::sign(KEY, "test-player-1", unix_now().saturating_sub(3600)).unwrap();
+    let token = player_token::sign(
+        KEY,
+        "player-alpha",
+        "Test1",
+        "test-town",
+        unix_now().saturating_sub(3600),
+    )
+    .unwrap();
     let result = connect_with_player(&ws, &token);
     assert!(result.is_err(), "expired token should be rejected");
 }
 
 /// A malformed player token should be rejected.
 #[test]
 fn malformed_player_token_is_rejected() {
-    let mut town = Town::new();
-    town.persistent = false;
-    town.setup = false;
-    town.args = vec!["--player-token-key".into(), KEY.into()];
+    let mut town = players_town();
     let ws = town.start();
 
     let result = connect_with_player(&ws, "garbage");
     assert!(result.is_err(), "malformed token should be rejected");
 }
 
 /// When both player and session params are present, player takes precedence.
 /// A valid player token with a wrong session should still connect.
 #[test]
 fn player_token_takes_precedence_over_session() {
-    let mut town = Town::new();
-    town.persistent = false;
-    town.setup = false;
-    town.args = vec!["--player-token-key".into(), KEY.into()];
+    let mut town = players_town();
     let ws = town.start();
 
-    let token = player_token::sign(KEY, "test-player-precedence", unix_now() + 3600).unwrap();
+    let token =
+        player_token::sign(KEY, "player-alpha", "Test1", "test-town", unix_now() + 3600).unwrap();
     // Both params present; player should win even with wrong session
     let mut ws2 = connect_with_both(&ws, &token, "wrong-session")
         .expect("player token should take precedence");
 
     let settings = reply(
         &mut ws2,
         json!({"type":"get_world_settings"}),
         "world_settings",
     );
     assert!(settings["state"]["world_id"].is_string());
@@ -171,28 +465,25 @@ fn old_anonymous_path_unchanged_without_player_key() {
     let _settings = reply(
         &mut ws2,
         json!({"type":"get_world_settings"}),
         "world_settings",
     );
 }
 
 /// 附身归属写的是 token 里的玩家 id，不是 host 内部的连接编号。
 #[test]
 fn player_token_binds_possession_ownership_to_player_identity() {
-    let mut town = Town::new();
-    town.args = map_args(MAP_2D);
-    town.args.extend(["--player-token-key".into(), KEY.into()]);
+    let mut town = players_town();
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
@@ -206,31 +497,262 @@ fn player_token_binds_possession_ownership_to_player_identity() {
         .into_iter()
         .find(|member| member["id"] == resident)
         .expect("名册里应有被附身的居民");
     assert_eq!(
         member["controlled_by"], "player-alpha",
         "控制归属应为 token 里的玩家 id：{member}"
     );
     town.shutdown();
 }
 
-/// 玩家 A 的恢复凭据被玩家 B 的连接使用时应被拒绝；A 自己重连仍可接回。
 #[test]
-fn resume_token_belongs_to_the_player_who_held_the_control() {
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
+    assert!(player_token::verify(KEY, &invalid, "test-town", unix_now()).is_none());
+}
+
+fn players_town() -> Town {
     let mut town = Town::new();
     town.args = map_args(MAP_2D);
     town.args.extend(["--player-token-key".into(), KEY.into()]);
+    town.configure_members(
+        "test-town",
+        "player-alpha",
+        &[
+            "player-alpha",
+            "player-beta",
+            "player-observer",
+            "player-admin",
+        ],
+    );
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
+/// 玩家 A 的恢复凭据被玩家 B 的连接使用时应被拒绝；A 自己重连仍可接回。
+#[test]
+fn resume_token_belongs_to_the_player_who_held_the_control() {
+    let mut town = players_town();
     let mut host_ws = town.start();
     let resident = join_id(&mut host_ws, "tpl_a");
 
-    let alpha = player_token::sign(KEY, "player-alpha", unix_now() + 3600).unwrap();
-    let beta = player_token::sign(KEY, "player-beta", unix_now() + 3600).unwrap();
+    let alpha =
+        player_token::sign(KEY, "player-alpha", "Alpha", "test-town", unix_now() + 3600).unwrap();
+    let beta =
+        player_token::sign(KEY, "player-beta", "Beta", "test-town", unix_now() + 3600).unwrap();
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
index 4c433145..1514b728 100644
--- a/src/crates/host/tests/support/mod.rs
+++ b/src/crates/host/tests/support/mod.rs
@@ -152,20 +152,33 @@ impl Town {
         config["custom_library_path"] = json!(dir);
         self.write("config/application.json", config);
     }
 
     pub fn write(&self, relative: &str, value: Value) {
         let path = self.dir.join(relative);
         fs::create_dir_all(path.parent().unwrap()).unwrap();
         fs::write(path, serde_json::to_string_pretty(&value).unwrap()).unwrap();
     }
 
+    pub fn configure_members(&mut self, town: &str, owner: &str, players: &[&str]) {
+        self.args.extend(["--town-id".into(), town.into()]);
+        self.write(
+            "users.json",
+            json!({"users":players.iter().map(|id| json!({
+            "id":id, "admin": *id == "player-admin", "disabled":false
+        })).collect::<Vec<_>>()}),
+        );
+        self.write(&format!("towns/{town}/members.json"), json!({"owner":owner,
+            "members":players.iter().copied().filter(|id| *id != "player-admin").map(|id| json!({"user":id,"joined_at":0})).collect::<Vec<_>>()
+        }));
+    }
+
     pub fn save(&self) -> PathBuf {
         self.dir.join("state/world.json")
     }
 
     #[track_caller]
     pub fn start(&mut self) -> WebSocket<TcpStream> {
         self.try_start().unwrap_or_else(|e| panic!("{e}"))
     }
 
     /// 起进程并连上；进程在监听前退出时返回错误（启动阶段拒绝的用例用）。
@@ -179,20 +192,21 @@ impl Town {
         #[cfg(windows)]
         {
             use std::os::windows::process::CommandExt;
             // 验收会多次启动隔离世界，和桌面管理服务一样不为子进程弹控制台。
             command.creation_flags(0x0800_0000);
         }
         command
             .current_dir(&self.dir)
             .args(["--speed", "0", "--port", &port.to_string()])
             .args(&self.args)
+            .env("TOWN_ACCESS_ROOT", &self.dir)
             .env("AI_TOWN_HOME", self.dir.join("state"))
             .stdin(Stdio::piped())
             .stdout(Stdio::null())
             .stderr(Stdio::inherit());
         // Windows 没有 SIGTERM；夹具和桌面管理服务一样，关闭管道后等待 host 保存退出。
         #[cfg(windows)]
         command.arg("--stop-on-stdin-close");
         if let Some(delay) = &self.mock_delay {
             command.args(["--mock-llm", "--mock-delay", delay]);
         }
@@ -367,21 +381,21 @@ pub fn connect_again(ws: &WebSocket<TcpStream>) -> WebSocket<TcpStream> {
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
+    let token = host::player_token::sign(key, player, player, "test-town", expires).unwrap();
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
index a97ec885..acb148c2 100644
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
@@ -110,48 +111,39 @@ impl Hosts {
 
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
                 if record.closing.is_some() {
                     return Err(ApiError::bad("世界仍在保存关闭，请稍后重试关闭"));
                 }
                 record.used = Instant::now();
                 record.lease = lease.clone();
             }
             verify(&endpoint, id, &map.hash)?;
-            // Generate a player-specific endpoint for this user (no session param)
-            let expires = std::time::SystemTime::now()
-                .duration_since(std::time::UNIX_EPOCH)
-                .map(|d| d.as_secs())
-                .unwrap_or(0)
-                + 3600;
-            let player_token = host::player_token::sign(&self.player_token_key, player_id, expires)
-                .map_err(|e| ApiError::bad(e))?;
-            // Frontend endpoint uses only ?player= (no session)
-            let front_endpoint = browser_endpoint(host, port, &player_token);
+            let front_endpoint = self.player_endpoint(id, host, port, player)?;
             return info(
                 storage,
                 id,
                 &map.document,
                 &map.hash,
                 &endpoint,
                 &front_endpoint,
                 &lease,
             );
         }
@@ -188,20 +180,21 @@ impl Hosts {
                 &shutdown_token,
                 "--player-token-key",
                 &self.player_token_key,
                 "--stop-on-stdin-close",
             ]);
         if self.mock_llm {
             command.args(["--mock-llm", "--mock-delay", "0.01"]);
         }
         let mut child = host::process::no_console(&mut command)
             .current_dir(&self.app)
+            .env("TOWN_ACCESS_ROOT", &storage.root)
             .env("AI_TOWN_CONFIG", &self.config)
             .env("AI_TOWN_LOG_DIR", dir.join("logs"))
             .stdin(Stdio::piped())
             .stdout(log.try_clone()?)
             .stderr(log)
             .spawn()?;
         let stdin = child.stdin.take();
         let pid = child.id();
         let deadline = Instant::now() + START_TIMEOUT;
         let (endpoint, port, shutdown_port) = loop {
@@ -229,31 +222,21 @@ impl Hosts {
                                 format!("ws://127.0.0.1:{port}/?session={token}"),
                                 port,
                                 shutdown_port,
                             );
                         }
                     }
                 }
             }
             std::thread::sleep(Duration::from_millis(80));
         };
-        // Generate player token for frontend (no session param)
-        let expires = std::time::SystemTime::now()
-            .duration_since(std::time::UNIX_EPOCH)
-            .map(|d| d.as_secs())
-            .unwrap_or(0)
-            + 3600;
-        let player_token = host::player_token::sign(&self.player_token_key, player_id, expires)
-            .map_err(|e| ApiError::bad(e))?;
-        // Frontend endpoint uses only ?player= (no session);
-        // internal Record.endpoint keeps ?session= for management paths.
-        let front_endpoint = browser_endpoint(host, port, &player_token);
+        let front_endpoint = self.player_endpoint(id, host, port, player)?;
         self.running.lock().unwrap().insert(
             id.to_owned(),
             Record {
                 child,
                 _stdin: stdin,
                 shutdown_port,
                 shutdown_token,
                 closing: None,
                 port,
                 endpoint: endpoint.clone(),
@@ -271,20 +254,44 @@ impl Hosts {
                 &front_endpoint,
                 &lease,
             )
         });
         if opened.is_err() {
             let _ = self.close(id);
         }
         opened
     }
 
+    /// 令牌的 world_id 绑定成员所属的小镇。存档重置会更换 population.world_id，成员授权仍属于同一个镇。
+    fn player_endpoint(
+        &self,
+        id: &str,
+        host: &str,
+        port: u16,
+        player: &User,
+    ) -> Result<String, ApiError> {
+        let expires = std::time::SystemTime::now()
+            .duration_since(std::time::UNIX_EPOCH)
+            .map_err(|e| ApiError::bad(e.to_string()))?
+            .as_secs()
+            + 3600;
+        let token = host::player_token::sign(
+            &self.player_token_key,
+            &player.id,
+            &player.nickname,
+            id,
+            expires,
+        )
+        .map_err(ApiError::bad)?;
+        Ok(browser_endpoint(host, port, &token))
+    }
+
     /// 这次打开的凭证还是不是最新的
     pub fn holds(&self, id: &str, lease: &str) -> bool {
         self.running
             .lock()
             .unwrap()
             .get(id)
             .is_some_and(|r| r.lease == lease)
     }
 
     /// 内部管理地址与世界进程端口
diff --git a/src/crates/manager/src/routes.rs b/src/crates/manager/src/routes.rs
index 6b175e21..c6d8f810 100644
--- a/src/crates/manager/src/routes.rs
+++ b/src/crates/manager/src/routes.rs
@@ -281,26 +281,29 @@ fn api(app: &App, req: &Request, rest: &str, get: bool) -> Result<Response, ApiE
                 return Err(ApiError::new(403, "需要先加入这个世界"));
             }
             let automatic = body(req)?["automatic"].as_bool().unwrap_or(false);
             let _opening = app.opening();
             if app.stopping() {
                 return Err(ApiError::new(503, "应用正在退出"));
             }
             app.refuse_displaced(id, automatic)?;
             app.make_room(id)?;
             let _serial = app.town_lock(id);
-            ok(app.hosts.open(
+            let mut opened = app.hosts.open(
                 &app.storage,
                 id,
-                &user.id,
+                &user,
                 req.header("host").unwrap_or_default(),
-            )?)
+            )?;
+            opened["canManage"] = json!(app.members.can_manage(id, &user)?);
+            opened["admin"] = json!(user.admin);
+            ok(opened)
         }
         (false, "close") => {
             let lease = body(req)?["lease"].as_str().map(str::to_owned);
             require_manager(app, req, id)?;
             let _serial = app.town_lock(id);
             // 带着打开凭证来关：之后又有页面打开过这个小镇（比如刷新），旧页面晚到的关闭不算数
             let superseded =
                 lease.is_some_and(|lease| app.hosts.is_running(id) && !app.hosts.holds(id, &lease));
             if !superseded {
                 app.hosts.close(id)?;
diff --git a/src/crates/manager/tests/network.rs b/src/crates/manager/tests/network.rs
index c76c91e6..b69b5920 100644
--- a/src/crates/manager/tests/network.rs
+++ b/src/crates/manager/tests/network.rs
@@ -141,20 +141,47 @@ fn start_does_not_force_a_paused_world() {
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
+            token.split('.').nth(2),
+            Some(TOWN),
+            "令牌应绑定成员所属的小镇"
+        );
+        assert_eq!(body["canManage"], true);
+        assert_eq!(body["admin"], true);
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
index a15649c8..d98c48ec 100644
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
@@ -221,21 +222,21 @@ pub enum ClientMsg {
         providers: Vec<ProviderConfigMsg>,
         #[serde(default)]
         keys: Vec<ProviderKeyMsg>,
     },
     /// 设置一位村民的模型绑定；每位村民都必须有模型，不能改回未配置。
     SetResidentModel {
         request_id: String,
         resident: String,
         model: ModelChoice,
     },
-    /// 重启内置模型的服务，换上刚下好的新版（回 ConfigSaved，再广播 ModelConfig）
+    /// 重启内置模型的服务，换上刚下好的新版（回 ConfigSaved，再回当前 ModelConfig）
     RestartBuiltinModel {
         request_id: String,
     },
     /// 连接测试：与正式调用同一条 HTTP 通道；api_key 缺省用已存密钥
     TestModelConnection {
         request_id: String,
         provider: ProviderConfigMsg,
         model: String,
         #[serde(default, skip_serializing_if = "Option::is_none")]
         api_key: Option<String>,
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
index 3bb94979..630fb02b 100644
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
+pub use server_msg::{AgentTraceView, PlayerView, ServerMsg, WorldRole, WorldSettingsView};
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
index 238efcc6..e9c50044 100644
--- a/src/crates/protocol/src/server_msg.rs
+++ b/src/crates/protocol/src/server_msg.rs
@@ -2,20 +2,29 @@
 //! 请求编号，前端按编号配对；名册、事件、想法和其他状态变化广播给所有连接。
 //! 角色卡细节（ResidentDetail）和化身状态只发给在看、在控制的那条连接。
 use crate::{
     ActiveModelChoice, AgentLimits, AgentUsage, ChatEntry, ChatSummary, DiaryDay, JoinOutcome,
     JoinPreview, ModelChoice, NeedsTuning, NotebookDetail, NotebookView, PopulationView,
     ProviderView, RequestView, ResidentDetailView, ResidentTemplate, ResidentUsage, RosterLocale,
     TemplateCard, TemplateFields, UsageSummary, WorldHold,
 };
 use serde::Serialize;
 
+/// 管理服务世界中，本次握手查到的玩家身份。
+#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
+#[serde(rename_all = "snake_case")]
+pub enum WorldRole {
+    Admin,
+    Owner,
+    Member,
+}
+
 /// 运行世界的设定：世界观、模型与生理开关。线上按字段名字母序输出。
 #[derive(Debug, Clone, Serialize)]
 pub struct WorldSettingsView {
     /// 气候：温带或热带（不下雪、雷暴少）。随存档保存，缺省为温带。
     pub climate: crate::Climate,
     /// 开着的玩法（如 "tide"）；没开时不出现。随存档保存。
     #[serde(skip_serializing_if = "Option::is_none")]
     pub game_mode: Option<String>,
     pub max_chars: usize,
     /// 化身神力：化身能对够得着的人复活、治愈、补满。随存档保存，缺省为关。
@@ -48,31 +57,43 @@ pub struct AgentTraceView {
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
+        #[serde(skip_serializing_if = "Option::is_none")]
+        role: Option<WorldRole>,
+    },
+    Players {
+        players: Vec<PlayerView>,
     },
     AvatarState {
         #[serde(serialize_with = "crate::sorted")]
         state: crate::AvatarSession,
     },
     AvatarResult {
         request_id: String,
         ok: bool,
         code: crate::AvatarResultCode,
         message: String,
@@ -214,21 +235,23 @@ pub enum ServerMsg {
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
@@ -246,23 +269,27 @@ pub enum ServerMsg {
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
@@ -299,23 +326,27 @@ pub enum ServerMsg {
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
index 812842c0..dfee39c0 100644
--- a/src/crates/protocol/tests/wire/samples.rs
+++ b/src/crates/protocol/tests/wire/samples.rs
@@ -421,20 +421,27 @@ pub fn server_samples() -> Vec<ServerMsg> {
             world_id: "world-1".into(),
             ok: false,
             code: Some(WeatherCode::RevisionConflict),
             message: "请重新读取".into(),
             environment: Some(weather_view()),
         },
         ServerMsg::WorldIdentity {
             town_id: Some("default-town".into()),
             map_hash: "abc".into(),
             multiplayer: true,
+            role: Some(WorldRole::Owner),
+        },
+        ServerMsg::Players {
+            players: vec![PlayerView {
+                nickname: "玩家_甲".into(),
+                character_name: "阿甲".into(),
+            }],
         },
         ServerMsg::AvatarState {
             state: AvatarSession {
                 view: AvatarSight::Own(AvatarView::Unsupported { supported: false }),
                 world_id: "w1".into(),
                 speed: 1.0,
                 controlled: true,
                 occupied: true,
                 recent: None,
                 goals: None,
@@ -1733,20 +1740,21 @@ pub fn client_samples() -> Vec<ClientMsg> {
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
index b7315e5c..71bb138c 100644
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
-  - 世界内 WS 模型设置没有管理员校验：`GetModelConfig`、`SetModelConfig`、`RestartBuiltinModel`、`TestModelConnection` 由 host 直接分派（`crates/host/src/runtime.rs`），任何能进入世界的玩家都可以读写全局模型服务和密钥（`crates/host/src/settings.rs` 写 `providers_path`/`credentials_path`）。管理服务 HTTP 的 `/models` 已限制管理员，但这不覆盖世界内 WS；随上一条一并推迟到阶段 4 的 T4.3，公网部署前必须修。
-  - 控制者昵称与玩家列表：推迟到阶段 4 的 T4.2。
+  - T4.3 已为世界设置、开始/暂停和重置补齐即时房主与管理员校验，令牌按本镇成员授权域签发。
+  - T4.3 已将全局模型配置与测试、内置模型重启限制为服务器管理员和受信管理连接，配置回执在多人世界中单播。
+  - 控制者昵称与玩家列表已由阶段 4 的 T4.2 补齐。
   - 登录与加入接口限流：公网部署前补。
   - 会话不持久化：manager 重启后玩家需重新登录，未完成的控制交还 AI；已接受。
   - 删除用户与成员清理不是事务：账号删除成功后若个别世界清理失败会返回 500，残留成员需手工处理。
   - 全新世界完成开场设置后仍保持暂停：保存世界观或预制开局每一步都会把速度设为 0，需要玩家点左上角的开始；之后世界持续运转，再次打开沿用存档速度。
   - 普通用户的列表经 `joined()` 读取已加入世界的 `members.json`，单个文件损坏时列表失败；管理员路径已容错。
   - 前端没有 DOM 级自动化测试，登录、管理后台、邀请码入口靠手工验收。
   - 安全加固尚未完成：登录失败按 IP 锁定与可信代理真实 IP 由 T4.6 补；注册/加入的限流与失败退避、并发连接上限、Host 字符校验均未实现，安全响应头目前只有 `nosniff`。这些等整体开发完成后统一沟通与实施；公网部署前必须完成，当前只允许在可信局域网验收。
 
 ## 4. 阶段 3：新建角色
 
@@ -439,80 +439,91 @@ host 与 kernel：
 3. 关闭窗口，超过重连窗口后，该角色由 AI 继续生活。
 4. 重新登录并收回角色，控制权恢复。
 5. 让角色因饥饿或受伤死亡，确认收到通知，并且可以重新新建。
 
 ### 4.5 当前状态
 
 - T3.1-T3.5 与门禁修复已完成并提交：`ca406d2a` 到 `60a37721`，工作区干净。
 - 自动化验证：`cargo +1.88.0 test --locked --workspace` 全绿；`cargo +1.88.0 fmt --all -- --check` 通过；`corepack pnpm test` 57 通过 / 2 跳过；`corepack pnpm typecheck`、`corepack pnpm build` 通过（仅既有 chunk 体积提示）。
 - 阶段 3 手工验收（4.4）尚未执行；阶段 2 手工验收（3.4）也仍未执行。两者通过前不合并 main。
 - 本阶段已知/接受：
-  - 角色库当前只由服务器管理员在管理后台维护；房主的世界内角色库管理、世界内 WS 管理命令（开始/暂停、世界设置、`reset_world`）、模型设置与世界成员校验一并推迟到 T4.3。
+  - 全服角色库由服务器管理员在管理后台维护，T4.3 已确定这一范围。
   - 死亡释放是按需的：host 保留尸身，玩家下一次查看/新建角色时 manager 按居民状态释放绑定，不是死亡当拍立即清绑定；死亡通知沿用世界内既有死亡事件。
   - 无真实模型端到端测试；生成接口用固定回复模式覆盖，真实模型路径由既有 agent/host 测试与手工验收覆盖。
   - 管理服务启动的世界都带玩家身份，世界内旧「居民/村民库/邀请」入口统一改为「角色」面板；单独运行 host 的旧单机路径保持不变。
   - 前端只有纯逻辑测试，无 DOM/浏览器自动化；需要按 4.4 手工确认。
   - 名册为空时的提示文案仍提到「邀请」，多人世界实际打开角色面板，属文案遗留（不影响命令边界）。
   - 已存在的边缘问题：host 创建成功后 manager 写 `characters.json` 失败会留下无绑定居民（磁盘故障窗口）；角色库生成依赖模型可用性。
-  - 阶段 2 遗留的安全弱点仍在：世界连接只验 token 签名与过期，不校验世界成员；世界内模型设置没有管理员校验。公网部署前必须完成 T4.3 与整体安全加固。
+  - T4.3 已补齐世界连接的授权域与成员核验，以及世界内模型设置的管理员校验。整体公网加固另行安排。
 
 ## 5. 阶段 4：收尾
 
 ### 5.1 目标
 
 补齐登录页与登录失败锁定、旁观过滤、玩家列表、房主离场和手机端适配，完成长期运行验证。
 
 ### 5.2 任务
 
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
-- 实现：玩家 token 绑定 `world_id` 并在 host 校验世界成员，替代当前“有任意有效 token 即可连入”的临时边界。
-- 实现：房主/管理员管理角色库（若保留 spec 4.8 的房主管理需求）；否则同步修正 spec。
+- 实现：玩家 token 的 `world_id` 绑定稳定镇编号，host 按本镇成员与当前账号角色校验。存档世代 `population.world_id` 在重置时更新。
+- 角色库由服务器管理员统一维护。房主与玩家通过角色面板选用模板。多人普通镇由房主或管理员在首次世界观对话框中设置，预制镇沿用预制开局。管理员可在设置中心配置全局模型。
 - 验收：manager、host 测试。
 
 **T4.4 手机端适配**
 
-- 先写测试：角色选择、玩家列表在紧凑布局下可用。
-- 实现：按 `data-layout`、`data-input` 分支调整。
-- 验收：手机尺寸下手工验收。
+- 角色选择复用地图与整页切换及紧凑滚动布局。返回按钮与安卓返回键走同一关闭路径。长角色名在正文换行，控制条内的超长姓名显示省略号，给「状态」和「交还 AI」留出空间。
+- 在线玩家名单复用触屏 HUD、纵向滚动、长名字换行和空名单／断线隐藏行为。
+- 验证：整页切换回归和 375 × 667 触屏视口检查。真实手机与用户验收见 5.3。
 
 **T4.5 长期运行**
 
 - 连续运行 24 小时，多玩家反复进出、断线、重连。
 - 检查存档增长、模型调用量、内存和日志。
 - 验收：无数据损坏，费用在预期内。
 
 **T4.6 登录页与失败锁定**
 
 - 背景：当前登录层在前端启动页里，未登录仍能拿到 `index.html`、`game.html` 与静态资源；登录失败没有限流。用户要求补独立登录页、HTML 服务端拦截，以及同一 IP 连续失败 5 次锁定 99 天。
 - 先写测试：未登录访问 `/`、`/index.html`、`/game.html` 返回 302 到 `/login.html` 且带原地址；登录后可访问；已登录访问 `/login.html` 跳回首页；静态资源仍公开。同一 IP 连续 5 次失败后返回 429，此时正确口令也被拒绝；成功登录清零；锁定持久化，重启后仍生效；管理员可查看锁定列表并解锁。
 - 实现：新增独立 `login.html` 构建入口和登录/注册页；manager 的 HTML 路由按登录状态跳转；登录失败按 IP 记录到 `<root>/login-locks.json`（连续失败计数、锁定截止时间），成功登录清零并清理过期记录；锁定期间不执行口令哈希；`Request` 记录 TCP 对端地址，配置 `TOWN_TRUSTED_PROXY=1` 时只信任回环来源的 `X-Real-IP`；管理员 HTTP 接口 `/api/admin/locks` 查看与解锁。
 - 实现：管理后台 `frontend/town-2d/src/launcher/admin.ts` 增加「登录锁定」区：随管理后台加载 `GET /api/admin/locks`，逐行显示 IP、失败次数、锁定截止时间与「解锁」按钮；解锁走 `POST /api/admin/locks/unlock`，成功后刷新列表并提示；没有锁定时显示空提示。非管理员仍由服务端拒绝。
 - 约束：未锁定时仍返回统一的「昵称或口令错误」，不泄露账号是否存在；99 天锁定会连带共享 NAT 用户，先按确认的策略实现，管理员解锁兜底；注册、加入等接口的限流不在本任务范围。
 - 验收：manager 测试、前端测试与 typecheck/build、手工验证未登录跳转、5 次失败锁定和解锁。
 
+### 5.3 阶段 2–4 统一手工验收清单
+
+用户验收尚未进行。沿用 3.4 和 4.4 的操作，在可信局域网用隔离的测试存档验收。管理员、房主、普通成员各用独立会话，例如 Chrome、Edge 和手机。同一浏览器的普通窗口会共用登录会话。保留一个已登录的管理员会话用于解锁。死亡、重置和锁定都在测试环境操作。T4.5 的 24 小时运行另行讨论。
+
+1. **账号、邀请与权限。** 验证登录、凭注册码注册、凭邀请加入和小镇列表过滤。让普通成员、房主、管理员分别检查邀请、关闭及管理入口，普通成员越权请求应被拒绝。管理员撤销、重新指派房主后，原房主与新房主重连应得到各自的新权限。复核 3.4 的容量限制。
+2. **角色生命周期。** 管理员生成、编辑并保存模板。玩家在镇内创建、控制、交还及收回角色；关闭页面等过重连窗口，确认 AI 继续接管，重新进入可收回。角色死亡后确认收到提示并可重新选择。
+3. **登录与 IP 锁定。** 未登录直接打开首页和游戏页应跳到登录页，登录后回到原地址。同一 IP 连续输错 5 次后，正确口令也被拒绝；用保留的管理员会话查看并解锁，再确认该 IP 可登录。
+4. **共享世界。** 用不同身份查看在线名单与旁观视图，确认匿名旁观者不入名单、旁观者看不到角色的心里话。房主离开、关闭页面或手机切到后台时，另一名玩家确认世界继续运行，管理员仍可介入。普通成员能在「书与公告」阅读作品，从地图或背包查看道具；公共作品编辑、摆放和移除入口仅对有管理权的用户可见。
+5. **手机操作。** 用手机触屏打开角色页，滑动选择并创建角色，验证收回、交还和返回；用长昵称和长角色名确认角色页与在线名单可读、无横向溢出。展开、收起名单，检查无人控制和断线时隐藏，以及窄屏下权限入口与对应账号一致。
+
 ## 6. 回归与兼容
 
 - 全量 Rust 测试和前端测试在每个阶段结束时必须通过。
 - 旧单玩家存档必须能读取；旧存档读入后没有玩家控制归属，按单机模式继续使用。
 - 录像格式不改；多人录像包含所有广播，属于服务器侧数据。
 - 协议样本测试必须覆盖新增消息。
 
 ## 7. 文档一致性校验
 
 最终测试通过后，新开一个子 agent：
@@ -520,11 +531,11 @@ host 与 kernel：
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
index 9adf7425..c532a421 100644
--- a/src/docs/spec/2026-12-02-multiplayer-town-spec.md
+++ b/src/docs/spec/2026-12-02-multiplayer-town-spec.md
@@ -23,21 +23,21 @@
 | 旁观 | 不控制角色，只能看地图与公开事件 |
 | AI 接管 | 玩家离线或离开时，把角色交回模型驱动 |
 
 ## 3. 用户角色
 
 ### 3.1 房主
 
 - 由管理员按世界指派，默认是管理员本人。
 - 独占该世界的管理权。
 - 可以开始/暂停世界、修改世界设置、重置世界、删除存档。
-- 角色库当前由服务器管理员在启动页管理后台维护；房主在世界内管理角色库、以及世界内 WS 管理命令的权限校验，随阶段 4 的 T4.3 一并补齐。
+- 角色库由服务器管理员在启动页的管理后台统一维护，所有世界共用该库。
 - 可以分享世界邀请码邀请其他人加入。
 - 不能管理服务器用户；用户与口令由服务器管理员管理。
 
 ### 3.2 玩家
 
 - 用昵称和口令登录，服务器全局唯一。
 - 任一时刻只控制一个角色；新建角色每人最多一个，角色死亡前不能再新建。
 - 只能通过角色在世界里交流，没有全局聊天或私聊。
 
 ### 3.3 旁观者
@@ -132,45 +132,45 @@
 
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
-- 角色库当前由服务器管理员维护；房主在世界内管理角色库的界面与校验推迟到阶段 4 的 T4.3，届时若保留该需求会补充房主校验。
+- 角色库为服务器级资源。服务器管理员通过管理后台维护模板，普通房主通过角色面板使用可用模板。
 - 其他玩家只能扮演角色与旁观。
 - 前端对非房主隐藏管理入口，服务端必须独立校验。
-- 房主离场不影响世界继续运转，管理操作暂时无人可执行，管理员仍可介入。
+- 关闭页面、返回列表或将手机切到后台时，多人世界按原速度继续运转。房主离场后保留原指派，管理员仍可介入。
 - 阶段 2 已在管理服务的 HTTP 接口实现房主与管理员校验：关闭、删除世界、预制小镇的重置（自制世界没有重置接口）、查看与重置邀请码、指派与撤销房主；非房主调用返回 403。
-- 世界进程内的 WebSocket 管理命令尚未做房主校验：开始/暂停（`set_speed`）、世界设置（世界观、生理、陌生环境等）和 `reset_world` 都没有房主判断，`reset_world` 会直接清空共享世界。连接当前只验证玩家 token 的签名与过期，不校验世界成员：token 只含玩家 ID 与过期时间，管理服务所有世界共用一把 `player_token_key`，知道另一个世界随机端口的人可用任意有效 token 连入。这些推迟到阶段 4 的 T4.3，与房主离场一并按世界成员判断，阶段 3/4 或公网前补 world_id 绑定；在此之前只允许可信局域网使用。
-- 世界进程内的模型设置尚未做管理员校验：`GetModelConfig`、`SetModelConfig`、`RestartBuiltinModel`、`TestModelConnection` 由 host 直接分派（`crates/host/src/runtime.rs`），任何能进入世界的玩家都可以读写全局模型服务和密钥（`crates/host/src/settings.rs`）。管理服务 HTTP 的 `/models` 已限制管理员，但这不覆盖世界内 WS；随上一条一并推迟到阶段 4 的 T4.3，公网部署前必须修。
+- 世界进程在执行开始、暂停、修改世界设置、重置等管理命令前，读取管理服务原子写入的账号与本镇成员文件。该镇当前房主和启用的服务器管理员可以执行。
+- 世界内读取和保存模型配置、重启内置模型、测试模型连接，仅限服务器管理员和管理服务受信连接。配置回执单独发给请求方，世界设定的非敏感运行状态仍发给所有连接。
 - 阶段 3 已补的边界：多人世界下，带玩家身份的连接不能直接 `JoinResident`、保存/生成/归档角色库；`CreatePlayerCharacter` 与 `GetResidentStatus` 只接受管理服务的受信 session 连接（同时要求配置玩家 token 密钥与会话口令）。角色库的增删改只走管理服务的 `/api/admin/library`，要求服务器管理员。
-- 前端的 `canManage` 只控制邀请码、关闭、删除与预制小镇重置这些入口，世界面板的设置齿轮对所有人可见。
+- 游戏页依据管理服务返回的 `canManage` 和 `admin` 显示世界设置、开始/暂停以及模型管理入口。多人连接重连时核对握手角色，权限变化后重新打开页面。多人新镇由房主或管理员设置世界观，玩家在角色面板建角。预制小镇沿用预制开局。
 
 ### 4.9 模型与成本
 
 - 服务器统一配置一套模型密钥，所有 AI 居民和玩家角色共用。
 - 模型费用由服务器管理方承担，玩家不需要自带密钥，房主不需要为成本另外付费。
 - 需要基本的调用量监控或上限，避免无人时调用失控。
 
 ### 4.10 存档与兼容
 
 - 多人共享一份世界存档，沿用现有 `towns/<小镇 ID>/` 结构，不按玩家拆存档。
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
@@ -302,22 +303,22 @@ Nginx 反向代理
 - 登录失败按 IP 连续 5 次锁定 99 天，状态持久化，成功登录清零，管理员可查看并解锁；加入、注册等接口的限流与失败退避仍未实现，公网部署前必须补上。
 - 未登录访问首页、游戏页由服务端重定向到登录页；静态资源与登录页公开，业务数据接口和世界连接要求登录。
 - 反向代理后应设置 `TOWN_TRUSTED_PROXY=1`，且只信任回环来源的 `X-Real-IP`；未配置时按 TCP 对端地址识别来源，代理后所有用户会共用同一 IP，锁定会连带影响。
 - 锁定 99 天会连带共享 NAT、公司网络或校园网中的其他用户，需要管理员按实际滥用情况解锁；这是已确认的策略取舍。
 - `TOWN_ALLOWED_HOSTS` 的 Host 白名单是来源校验，不是访问控制。
 - 初始管理员口令通过环境变量注入，每次启动同步；口令不写入日志或接口返回。环境变量会长期保留口令，部署脚本和容器配置需要限制访问权限。
 - 由于每次启动会覆盖管理员口令，后台修改管理员口令不是持久操作，部署文档需要写明这一点。
 - 后续获得域名时可以切换到 HTTPS/WSS，不需要改动业务逻辑。
 - 会话使用 HttpOnly Cookie 或等价凭据，WebSocket 握手必须校验。
 - 管理接口在服务端校验管理员身份，不依赖前端隐藏。
-- 世界进程的 WebSocket 只校验玩家 token 的签名与过期，不校验该玩家是否属于这个世界；管理服务所有世界共用一把 `player_token_key`。知道另一个世界随机端口的人可用任意有效 token 连入，阶段 3/4 或公网前补 world_id 绑定与成员校验。
-- 世界进程内的模型设置（读取、修改、重启内置模型、测试连接）没有管理员校验，任何能进入世界的玩家都能读写全局模型服务和密钥；与上一项一并推迟到阶段 4 的 T4.3，公网部署前必须修。
+- 管理服务签发的玩家令牌覆盖账号编号、昵称、到期时间和成员所属世界。令牌的 `world_id` 为稳定的 `town_id`，host 核对本镇编号和有效成员资格，服务器管理员可进入所有镇。重置会更新存档世代 `population.world_id`，带该世代的旧写入会被拒绝，同镇成员关系继续有效。
+- 管理命令逐次按当前角色校验。已连接玩家每秒复核令牌有效期、账号状态、成员关系与角色，状态改变即断开，重连须重新通过握手。
 - 阶段 3 新增的边界：角色库写接口只走管理服务 `/api/admin/library`，服务端校验服务器管理员；多人世界下带玩家身份的连接不能直接创建居民或改角色库；`CreatePlayerCharacter` 与 `GetResidentStatus` 只接受管理服务的受信 session 连接，受信同时要求配置玩家 token 密钥与会话口令。角色库生成调用服务器统一的模型配置，密钥不经过前端。
 
 ## 7. 非目标（暂定）
 
 - 不支持玩家之间语音或视频。
 - 不做跨世界迁移或世界联邦。
 - 不做手机以外的第二套客户端形态。
 
 ## 8. 决策索引
 
@@ -388,12 +389,12 @@ Nginx 反向代理
 | 2026-12-02 | 用户管理：可删除账号，删除后角色交 AI |
 | 2026-12-02 | 邀请码：每个世界一个长期码，与注册码分开 |
 | 2026-12-02 | 玩家列表：显示在线玩家与控制的角色，观战者匿名 |
 | 2026-12-02 | 存档：共享一份世界存档；客户端沿用现有手机与桌面分支 |
 | 2026-12-02 | 部署：Nginx 反向代理，按公网 IP 访问，接受 HTTP 明文 |
 | 2026-12-02 | 管理员初始化：支持环境变量设置初始管理员用户名和口令 |
 | 2026-12-02 | 管理员口令：每次启动都用环境变量覆盖，后台修改不持久 |
 | 2026-12-02 | 世界：一台服务器暂定最多 10 个；世界只能由管理员创建 |
 | 2026-12-02 | 实施路径：先完善文档，暂不实施 |
 | 2026-12-03 | 阶段 2 实现完成；公网部署后置，先局域网验收 |
-| 2026-12-03 | 阶段 3 实现完成：角色库由管理服务复用 host 共享库并通过管理员 HTTP 维护；玩家新建角色由 manager 持久化绑定、host 用受信连接创建 resident；死亡释放按需进行、尸身保留；同一玩家按身份互斥控制。角色库暂只由服务器管理员管理，房主世界内管理随 T4.3 |
-| 2026-12-03 | 阶段 4 增加登录加固：独立登录页，未登录首页/游戏页服务端跳转；同一 IP 连续失败 5 次锁定 99 天，管理员可查看并解锁；反向代理用 `TOWN_TRUSTED_PROXY=1` 取 `X-Real-IP` |
\ No newline at end of file
+| 2026-12-03 | 阶段 3 实现角色库与受信建角。阶段 4 确定共享角色库由服务器管理员统一维护，并补齐世界管理与令牌授权。 |
+| 2026-12-03 | 阶段 4 增加登录加固：独立登录页，未登录首页/游戏页服务端跳转；同一 IP 连续失败 5 次锁定 99 天，管理员可查看并解锁；反向代理用 `TOWN_TRUSTED_PROXY=1` 取 `X-Real-IP` |
diff --git a/src/frontend/town-2d/src/map/hd2d/gameModes/frostlight.css b/src/frontend/town-2d/src/map/hd2d/gameModes/frostlight.css
index 09610f89..e819b68c 100644
--- a/src/frontend/town-2d/src/map/hd2d/gameModes/frostlight.css
+++ b/src/frontend/town-2d/src/map/hd2d/gameModes/frostlight.css
@@ -418,10 +418,14 @@
     right: 12px;
     width: calc(100% - 24px);
     max-height: calc(100% - 300px);
     overflow: auto;
   }
   .fl-hud .fl-reopen {
     top: 264px;
     right: 12px;
   }
 }
+
+[data-world-role='member'] .fl-panel {
+  display: none;
+}
diff --git a/src/frontend/town-shared/src/avatar/chat.ts b/src/frontend/town-shared/src/avatar/chat.ts
index e83af4ba..23cbee65 100644
--- a/src/frontend/town-shared/src/avatar/chat.ts
+++ b/src/frontend/town-shared/src/avatar/chat.ts
@@ -14,21 +14,21 @@ import { isTouch } from '../platform'
 // 交谈面板：收到的邀请、进行中的对话或同行、交谈里的提议、附近的人。发言输入框由控制器持有。
 
 type Execute = (c: AvatarCommand) => Promise<boolean>
 type Actor = NonNullable<AvatarState['actor']>
 
 interface Notices {
   holds: WorldHold[]
   results: ReadonlyMap<string, string>
   dismiss: (id: string) => void
   usage: () => void
-  settings: () => void
+  settings?: () => void
   localeName: (id: string) => string
   /** 约时间可选的见面地点 */
   places: { id: string; name: string }[]
   /** 世界时刻（分钟） */
   minutes: number
 }
 
 /** 一次重绘里各部分共用的东西 */
 interface ChatView {
   state: AvatarState
@@ -49,21 +49,21 @@ interface ChatView {
 /** 世界暂停时的说明；因额度或故障暂停时给出原因和去处 */
 function pauseNotice(notice: HTMLElement, notices: Notices) {
   notice.setAttribute('role', 'status')
   notice.append(
     el('strong', notices.holds.length ? '世界因故暂停，暂时无法交谈' : '世界已暂停，继续后可发言')
   )
   for (const hold of notices.holds) notice.append(el('p', `${hold.resident}：${hold.reason}`))
   if (notices.holds.length)
     notice.append(
       button('查看消耗', notices.usage),
-      button('前往设定（将离开化身）', notices.settings)
+      ...(notices.settings ? [button('前往设定（将离开化身）', notices.settings)] : [])
     )
 }
 
 /** 别人想和你亲近时卡片上的说法 */
 const TOUCH_WISH = { hold_hands: '牵你的手', lean: '靠着你', hug: '抱抱你' } as const
 
 /** 一张邀请卡：别人邀请我时回应，我邀请别人时等待或取消 */
 function inviteCard(v: ChatView, i: AvatarInteraction) {
   const { interact, nameOf } = v
   const card = v.block('avatar-invite')
diff --git a/src/frontend/town-shared/src/avatar/controller.ts b/src/frontend/town-shared/src/avatar/controller.ts
index 8071d92e..ba025e98 100644
--- a/src/frontend/town-shared/src/avatar/controller.ts
+++ b/src/frontend/town-shared/src/avatar/controller.ts
@@ -35,21 +35,23 @@ export interface AvatarDeps {
   places: { id: string; name: string }[]
   /** 「继续世界」恢复到的运行速度 */
   resumeSpeed: number
   sounds?: Pick<GameAudio, 'updateMovement' | 'playDescend'>
   /** 游戏界面 */
   game: boolean
   /** 游戏界面打开化身面板时收起右栏的居民卡 */
   collapseInfo: () => void
   /** 面板里「查看消耗」「设定」等链接 */
   openUsage: () => void
-  openSettings: () => void
+  canManage: boolean
+  admin: boolean
+  openSettings?: () => void
   /** 全镇暂停时操作条上的修复按钮，和地图上的提示卡同一个动作 */
   fixHold: (fix: HoldFix, provider: string) => void
   /** 本页扮演的玩家：URL 参数 player，缺省 local；租约令牌按它分开 */
   player: string
 }
 
 /** 脚步声跟着化身走动：控制中且在走时响，地面随位置变化 */
 function movementSound(
   sounds: AvatarDeps['sounds'],
   getState: () => AvatarState | null,
diff --git a/src/frontend/town-shared/src/avatar/panels.ts b/src/frontend/town-shared/src/avatar/panels.ts
index 17b21723..114f3973 100644
--- a/src/frontend/town-shared/src/avatar/panels.ts
+++ b/src/frontend/town-shared/src/avatar/panels.ts
@@ -115,29 +115,32 @@ export function createAvatarPanels(ui: AvatarUI, deps: AvatarDeps, actions: Avat
     if (!talk || walk) farewell = false
     const interact = (command: Parameters<typeof execute>[0] & { kind: 'interact' }) =>
       void execute(command)
     const say = (operation: 'leave', message: string) =>
       talk &&
       interact({
         kind: 'interact',
         revision: a.revision,
         command: { operation, interaction_id: talk.id, message },
       })
-    if (!state.speed && holds.length) {
+    if (!state.speed && !deps.canManage) {
+      items.push(el('span', '世界已暂停，等待房主或管理员继续'))
+    } else if (!state.speed && holds.length) {
       // 和地图上的提示卡同一个说法和修法；几种原因同时出现时先修第一种
       const [first] = groupHolds(holds)
       const fix = first.copy.actions[0]
       const go = actionButton(fix.label, undefined, () =>
         fixHold(fix.fix, first.holds[0].provider ?? '')
       )
       go.classList.add('main')
-      items.push(el('span', `已暂停：${first.copy.short}`), go)
+      items.push(el('span', `已暂停：${first.copy.short}`))
+      if (deps.admin || fix.fix === 'retry' || fix.fix === 'limits') items.push(go)
     } else if (!state.speed) {
       const resume = actionButton(
         state?.awaiting_arrival ? '等待到达 · 继续世界' : '继续世界',
         undefined,
         () => send({ type: 'set_speed', request_id: newId(), speed: resumeSpeed })
       )
       resume.classList.add('main')
       items.push(resume)
     } else if (state?.awaiting_arrival) {
       items.push(el('span', '等待村民到达，可随时交还 AI'))
diff --git a/src/frontend/town-shared/src/books.ts b/src/frontend/town-shared/src/books.ts
index 7b1c39fe..e9d2c575 100644
--- a/src/frontend/town-shared/src/books.ts
+++ b/src/frontend/town-shared/src/books.ts
@@ -31,20 +31,21 @@ function saveSeen(town: string, seen: Seen) {
   try {
     localStorage.setItem(SEEN_KEY + town, JSON.stringify(seen))
   } catch {
     // 存不下时只在这次打开里记着
   }
 }
 
 const counts = (p: PropView) => !!p.readable && !p.withdrawn && p.readable.origin.kind !== 'player'
 
 export function initBooks(deps: {
+  canManage: boolean
   send: (m: ClientMsg) => void
   /** 小镇编号：看过的作品按小镇分开记 */
   town: string
   game: boolean
   /** 正文里的「在地图上定位」（本页先关上） */
   locate: (id: string, locale: string) => void
 }) {
   let catalog: PropCatalog | null = null
   let world = ''
   let seen = new Set<string>()
@@ -52,20 +53,21 @@ export function initBooks(deps: {
   const fresh = new Set<string>()
   const watchers = new Set<(count: number) => void>()
   const lifecycle = observationPage(
     $('books-view'),
     $('obs-view'),
     () => deps.send({ type: 'get_props' }),
     null,
     deps.game
   )
   const content = createContentManager(deps.send, {
+    canManage: deps.canManage,
     locate: (id, locale) => {
       if (close()) deps.locate(id, locale)
     },
     isNew: (id) => fresh.has(id),
     seen(ids) {
       if (!lifecycle.isOpen() || ids.every((id) => seen.has(id))) return
       for (const id of ids) seen.add(id)
       saveSeen(deps.town, {
         world,
         ids: [...seen].filter((id) => catalog?.instances.some((p) => p.id === id)),
diff --git a/src/frontend/town-shared/src/characters/panel.ts b/src/frontend/town-shared/src/characters/panel.ts
index 4187c4e4..815808aa 100644
--- a/src/frontend/town-shared/src/characters/panel.ts
+++ b/src/frontend/town-shared/src/characters/panel.ts
@@ -39,21 +39,22 @@ async function charactersRequest<T>(path: string, body?: unknown): Promise<T> {
   }
   const data: { error?: string } | null = await response.json().catch(() => null)
   if (!response.ok) throw Error(data?.error ?? `小镇服务返回 ${response.status}`)
   if (!data) throw Error('小镇服务返回了无法解析的内容')
   return data as T
 }
 
 export function initCharactersPanel(deps: CharactersDeps) {
   const view = $('characters-view')
   const page = $('characters-page')
-  const lifecycle = observationPage(view, $('obs-view'), () => void load(), null, true)
+  const lifecycle = observationPage(view, $('obs-view'), () => void load(), null)
+  $('characters-back').onclick = close
   let binding: CharacterBinding | null = null
   let previous: CharacterBinding | null = null
   let templates: PlayerTemplate[] = []
   let life = new Map<string, string | undefined>()
   let deadRefreshed: string | null = null
   let loading = false
   let busy = false
   let status = { text: '', bad: false }
 
   async function load() {
@@ -189,21 +190,21 @@ export function initCharactersPanel(deps: CharactersDeps) {
       box.append(el('p', '角色库还没有可用的角色，请联系管理员添加。', 'dim'))
     } else {
       const cards = el('div', '', 'rv-cards')
       cards.append(...templates.map(templateCard))
       box.append(cards)
     }
     page.replaceChildren(box)
   }
 
   function close() {
-    lifecycle.close()
+    if (lifecycle.isOpen()) lifecycle.close()
   }
 
   const panel = {
     roster({ residents }: RosterFrame) {
       life = new Map(residents.map(({ member }) => [member.id, member.body?.life]))
       // 没有绑定时，死亡提示只在名册还标着 dead 时出现：名册更新后一起刷新
       if (!binding && previous && lifecycle.isOpen()) render()
       const known = binding ?? previous
       if (!lifecycle.isOpen() || !known || life.get(known.resident_id) !== 'dead') {
         deadRefreshed = null
diff --git a/src/frontend/town-shared/src/connection.ts b/src/frontend/town-shared/src/connection.ts
index fb297481..e4122fa3 100644
--- a/src/frontend/town-shared/src/connection.ts
+++ b/src/frontend/town-shared/src/connection.ts
@@ -52,21 +52,21 @@ const REOPEN_AFTER = 2
 
 /**
  * WebSocket 与保存回执。save 发出的命令带新的请求编号，同编号的 agent_saved、config_saved、
  * resident_appearance_saved 或 error 到达时交给登记的回调，不再往下分发；断线时未收到回执的保存全部以失败结束。
  * 断线后每 2 秒重连；给了 reopen 时，连续连不上就请它重新打开小镇（比如手机切到后台时世界进程被系统清掉），
  * 换它给的新地址接着连。
  */
 export function createConnection(
   url: string,
   events: ConnectionEvents,
-  identity?: { townId: string; mapHash: string },
+  identity?: { townId: string; mapHash: string; role?: string },
   reopen?: () => Promise<string>
 ) {
   let endpoint = url
   let ws: WebSocket | null = null
   let hadClose = false
   let online = false
   let failures = 0
   let stopped = false
   /** 被另一个页面挤掉后停着，等玩家点「回到这个小镇」 */
   let paused = false
@@ -165,20 +165,26 @@ export function createConnection(
         if (
           message.type !== 'world_identity' ||
           message.town_id !== identity.townId ||
           message.map_hash !== identity.mapHash
         ) {
           stopped = true
           ws?.close()
           events.local('地图与世界身份不一致，请返回小镇列表重新进入', true)
           return
         }
+        if (identity.role && message.role !== identity.role) {
+          stopped = true
+          ws?.close()
+          location.reload()
+          return
+        }
         verified = true
         joined()
         return
       }
       if (message.type === 'world_identity' || settle(message)) return
       events.message(message)
     }
   }
 
   return {
diff --git a/src/frontend/town-shared/src/gameShell.ts b/src/frontend/town-shared/src/gameShell.ts
index f0356bad..6b4e36b0 100644
--- a/src/frontend/town-shared/src/gameShell.ts
+++ b/src/frontend/town-shared/src/gameShell.ts
@@ -3,20 +3,21 @@
 // 静态图集先画（ws 断了图也在），Roster 流驱动活物层与各面板；人物身份只来自服务器名册。
 import './style.css'
 import { createGameAudio } from './audio/controller'
 import { createMusicPlayer } from './audio/player'
 import type { MusicWorld } from './audio/scene'
 import { createConnection, type ConnectionEvents, type GameConnection } from './connection'
 import { $, query } from './dom'
 import { initEvents } from './events'
 import type { GameMap } from './gameMap'
 import type { MapEntry, Topology } from './mapDocument'
+import { isMultiplayerEndpoint } from './characters/logic'
 import { installLayout } from './shell/layout'
 import { createPanels, type Panels } from './shell/panels'
 import { createReconnectHint } from './shell/reconnect'
 import { installFirstRun } from './shell/firstRun'
 import { createGameMenu } from './shell/menu'
 import { installMapButtons, showConnection } from './shell/topbar'
 import { reopenTown } from './townApi'
 import { installMobileChrome } from './mobile/chrome'
 import { createGuide, guideDone } from './mobile/guide'
 import { prefabOf } from './prefabs'
@@ -85,53 +86,71 @@ export function startGameShell(
       reconnect.displaced(message, async () => {
         const entry = await reopenTown(selectedMap.id, false)
         if (entry.mapHash !== selectedMap.mapHash) throw new Error('地图已变化')
         selectedMap.endpoint = entry.endpoint
         selectedMap.lease = entry.lease
         connection.resume(entry.endpoint)
       }),
     local: (text, warning) => events.pushLocal(text, warning),
   }
   // 重演录像时不连世界，连接换成录像（town-2d 的 replay/）
+  const multiplayer = isMultiplayerEndpoint(selectedMap.endpoint)
+  const admin = !multiplayer || selectedMap.admin === true
+  const canManage = !multiplayer || admin || selectedMap.canManage === true
+  const role = !multiplayer ? undefined : admin ? 'admin' : canManage ? 'owner' : 'member'
+  document.documentElement.dataset.worldRole = role ?? 'admin'
   const connection: GameConnection = options.connection
     ? options.connection(handlers)
     : createConnection(
         selectedMap.endpoint,
         handlers,
-        { townId: selectedMap.id, mapHash: selectedMap.mapHash },
+        { townId: selectedMap.id, mapHash: selectedMap.mapHash, role },
         // 世界进程不在了：请管理服务从存档重新打开，换新地址接着连；之后离开时用新的打开凭证关
         async () => {
           const entry = await reopenTown(selectedMap.id)
           if (entry.mapHash !== selectedMap.mapHash) throw new Error('地图已变化')
           selectedMap.endpoint = entry.endpoint
           selectedMap.lease = entry.lease
           return entry.endpoint
         }
       )
   const normalSpeed = options.normalSpeed ?? 1
   // 一句话建的小镇：世界观建议给首次对话框和开局向导，适合住进来的人给向导；内置地图自带的世界观同样用
   useTownCreation(selectedMap.id, selectedMap.creation, options.worldview)
-  const inputs = { normalSpeed, game, selectedMap, map, events, localeName, topology, replay }
+  const inputs = {
+    normalSpeed,
+    game,
+    selectedMap,
+    map,
+    events,
+    localeName,
+    topology,
+    replay,
+    admin,
+    canManage,
+    multiplayer,
+  }
   const panels = createPanels({
     ...inputs,
     send: connection.send,
     save: connection.save,
     audio,
   })
   installMapButtons(
     panels.open,
     panels.books.watch,
     panels.props.placing?.watch ?? null,
     listeners.signal
   )
   const tips = createTips(map)
-  bindGameModeControls($('map'), panels.worldSettings.controlGameMode, listeners.signal, replay)
+  if (canManage)
+    bindGameModeControls($('map'), panels.worldSettings.controlGameMode, listeners.signal, replay)
   panels.registry.add(tips.panel)
   wireMap(map, panels, tips.picked)
   systemBars('paper')
   // 开局向导：第一次进新世界时代替首次对话框，手机和电脑一样；「菜单 → 帮助」里重新打开
   const guide = createGuide({
     send: connection.send,
     save: connection.save,
     suggestions: selectedMap.creation?.residents ?? [],
     townName: selectedMap.name,
     description: selectedMap.creation?.description ?? '',
@@ -149,51 +168,62 @@ export function startGameShell(
     const at = map.getMemberPos(id)
     if (at) map.panTo(at[0], at[1])
     else if (tries > 0) setTimeout(() => lookAt(id, tries - 1), 100)
   }
   panels.registry.first(guide.panel)
   // 预制小镇（建镇说明里记着 prefab）：第一次进镇时出开局设置，代替开局向导
   const prefab = prefabOf(selectedMap.creation?.prefab)
   const prefabSetup = createPrefabSetup({
     send: connection.send,
     worldSettings: panels.worldSettings,
-    modelOptions: () => panels.models.options(),
+    modelOptions: () => {
+      if (admin) return panels.models.options()
+      const world = panels.worldSettings.state()
+      return world && !world.mock && world.provider && world.model
+        ? [{ provider: world.provider, model: world.model, name: world.provider }]
+        : []
+    },
     onFinish: (joined) => {
       tips.start()
       lookAt(joined[0])
     },
   })
   panels.registry.first(prefabSetup.panel)
   panels.models.subscribe(prefabSetup.refresh)
   // 回来的玩家（向导已走过）直接从手势提示开始；看过的提示不会再出
   if (guideDone()) tips.start()
-  installFirstRun(panels.worldSettings, () => {
-    // 重置后回到地图，向导走完正好看到新来的人。
-    if (panels.session.inSettings()) panels.session.exit()
-    if (prefab) prefabSetup.open(prefab)
-    else guide.open(guideDone() ? 2 : 0)
-  })
+  installFirstRun(
+    panels.worldSettings,
+    (page) => {
+      // 重置后回到地图，向导走完正好看到新来的人。
+      if (panels.session.inSettings()) panels.session.exit()
+      if (page === 'prefab' && prefab) prefabSetup.open(prefab)
+      else guide.open(guideDone() ? 2 : 0)
+    },
+    { canManage, multiplayer, prefab: !!prefab }
+  )
   const resetTips = () => {
     tips.reset()
     tips.start()
   }
   // 右上角「菜单」（手机在底部入口里）：世界观、居民、设定、消耗、帮助、选择小镇和声音
   const menu = createGameMenu({
     openTown: panels.town.open,
     openResidents: panels.open.residents,
-    help: { openGuide: () => guide.open(), resetTips },
+    help: { openGuide: multiplayer ? undefined : () => guide.open(), resetTips },
     onOpen: () => panels.avatar.stopMoving(),
   })
   const back = installBack(panels)
   const chrome = installMobileChrome({
     speeds: panels.speeds,
-    worldReady: () => panels.worldSettings.online() && !!panels.worldSettings.state()?.ready,
+    worldReady: () =>
+      !multiplayer && panels.worldSettings.online() && !!panels.worldSettings.state()?.ready,
     events,
     infoPanel: panels.infoPanel,
     chatHistory: panels.chatHistory,
     open: panels.open,
     watchBooks: panels.books.watch,
     menu,
     avatar: panels.avatar,
   })
   // 多人小镇的「居民」入口负责自己的角色，不再进世界内的村民管理
   if (panels.multiplayer) {
diff --git a/src/frontend/town-shared/src/info/tabs.ts b/src/frontend/town-shared/src/info/tabs.ts
index 2014eb00..6a6af8b5 100644
--- a/src/frontend/town-shared/src/info/tabs.ts
+++ b/src/frontend/town-shared/src/info/tabs.ts
@@ -34,40 +34,47 @@ export interface CardPageDeps {
   resident: ResidentContext
   send: (msg: ClientMsg) => void
   /** 发出保存命令；回执按请求编号回来，断线时以失败结束 */
   save: (command: SaveCommand, receipt: Receipt) => void
   onDirty: () => void
   /** 跳到右上角设定的某一页（「去配置这个服务」） */
   showPage: (id: string) => void
 }
 
 export interface CardEditorDeps {
+  canManage: boolean
+  admin: boolean
   send: (msg: ClientMsg) => void
   save: (command: SaveCommand, receipt: Receipt) => void
   /** 打开右上角的设定，停在某一页 */
   openSettings: (pageId: string) => void
   residentName: (id: string) => string | undefined
 }
 
 export function createCardTabs(
   panel: HTMLElement,
   deps: CardEditorDeps,
   hooks: {
     /** 卡片拉到最宽（不记成本机偏好），关掉回到原来的宽度 */
     setWide: (on: boolean) => void
     /** 卡片变宽后，镜头把选中的人挪进露出来的地图 */
     reveal: () => void
   }
 ) {
+  const allowed = (tab?: string) =>
+    tab === 'model' ? deps.admin : tab === 'status' || deps.canManage
   const tabButtons = [
     ...query(panel, '#info-tabs').querySelectorAll<HTMLButtonElement>('[data-tab]'),
-  ]
+  ].filter((b) => {
+    b.hidden = !allowed(b.dataset.tab)
+    return !b.hidden
+  })
   const host = query(panel, '#info-tab-page')
   const label = el('span')
   const edit = button('编辑', () => startEditing(), 'card-adjust')
   const caption = el('h3', '', 'card-caption card-tab-caption')
   caption.append(label, edit)
   const body = el('div', '', 'card-tab-body')
   const note = el('span', '', 'card-tab-note')
   const discardButton = button('放弃', () => discard())
   const saveButton = button('保存', () => current()?.save(), 'primary')
   const footer = el('div', '', 'card-tab-bar')
@@ -164,21 +171,21 @@ export function createCardTabs(
   }
   function discard() {
     const page = current()
     if (!page) return
     if (page.isDirty()) page.discard()
     if (tab === 'persona') editing = false
     panel.scrollTop = 0
     render()
   }
   function show(next: CardTab) {
-    if (next === tab) return
+    if (next === tab || !allowed(next)) return
     const wasWide = wide()
     tab = next
     editing = false
     panel.scrollTop = 0
     render()
     if (wide() && !wasWide) requestAnimationFrame(hooks.reveal)
   }
 
   tabButtons.forEach((b, i) => {
     b.onclick = () => {
diff --git a/src/frontend/town-shared/src/infoPanel.ts b/src/frontend/town-shared/src/infoPanel.ts
index 96c95ffd..0d2752f7 100644
--- a/src/frontend/town-shared/src/infoPanel.ts
+++ b/src/frontend/town-shared/src/infoPanel.ts
@@ -177,21 +177,21 @@ export function initInfoPanel(deps: InfoPanelDeps) {
     if (adjust.isOpen()) adjust.close()
     else if (current) adjust.open(current.needs ?? [])
     syncAdjust()
   }
   /** 世界的速度：「调整」只在暂停时能用 */
   let worldSpeed = 0
   /** 「调整」钮：活着的村民才有；世界在跑时灰着 */
   function syncAdjust() {
     const m = current
     const alive = !!m && m.kind === 'resident' && m.body?.life !== 'dead' && !!m.needs?.length
-    adjustBtn.hidden = !alive
+    adjustBtn.hidden = !alive || !deps.editor.canManage
     if (!alive && adjust.isOpen()) adjust.close()
     adjustBtn.disabled = worldSpeed > 0 && !adjust.isOpen()
     adjustBtn.title =
       worldSpeed > 0 ? '先暂停世界，再调身体数值' : `直接调${m?.name ?? ''}的饱腹、精力、水分和健康`
     adjustBtn.setAttribute('aria-expanded', String(adjust.isOpen()))
     adjust.setPaused(worldSpeed === 0)
   }
 
   function setCollapsed(collapsed: boolean) {
     panel.hidden = collapsed
@@ -327,21 +327,24 @@ export function initInfoPanel(deps: InfoPanelDeps) {
     const agent = m.resident_agent
     const wait = deps.waitLine(m)
     box.hidden = !agent || (!wait && !agentStopped(m))
     if (box.hidden || !agent) return
     const reason = agent.reason ? playerText(agent.reason) : agentStateLabels[agent.state]
     // 在等的东西没有可点的（比如内置模型正在下载）时不放按钮
     const action = wait
       ? wait.label
         ? { label: wait.label, run: wait.run }
         : null
-      : agent.state === 'budget' || agent.state === 'unconfigured' || speed === 0
+      : !deps.editor.canManage ||
+          agent.state === 'budget' ||
+          agent.state === 'unconfigured' ||
+          speed === 0
         ? null
         : { label: '继续行动', run: deps.onResumeAgents }
     query<HTMLElement>(box, 'span').textContent = wait ? wait.text : `${m.name}停下了：${reason}`
     const button = query<HTMLButtonElement>(box, 'button')
     button.hidden = !action
     if (action) {
       button.textContent = action.label
       button.onclick = action.run
     }
   }
diff --git a/src/frontend/town-shared/src/mapDocument.ts b/src/frontend/town-shared/src/mapDocument.ts
index 1f9bcbd6..22a88292 100644
--- a/src/frontend/town-shared/src/mapDocument.ts
+++ b/src/frontend/town-shared/src/mapDocument.ts
@@ -186,20 +186,22 @@ export interface MapEntry {
   available: boolean
   endpoint: string
   mapHash: string
   /** 这次打开的凭证：关闭时带上，之后又有页面打开过（比如刷新）就不会被旧页面关掉 */
   lease?: string
   worldId?: string
   running?: boolean
   deletable?: boolean
   /** 房主的用户编号；未指派为 null。旧的管理服务不带 */
   owner?: string | null
+  /** 打开世界时返回当前账号的服务器管理权限。 */
+  admin?: boolean
   /** 当前登录用户能管理这个世界（管理员或房主）；旧的管理服务不带 */
   canManage?: boolean
   origin?: string
   /** 存档停在哪（读存档）：第几天、住了几个人、世界分钟、天气，住着谁（按入住先后，最多 8 位）；
    *  还没开始过的小镇是 null。后三项旧的管理服务不带 */
   progress?: {
     day: number
     residents: number
     minutes?: number
     weather?: string
diff --git a/src/frontend/town-shared/src/mobile/style.css b/src/frontend/town-shared/src/mobile/style.css
index ce90c6ec..c32e4792 100644
--- a/src/frontend/town-shared/src/mobile/style.css
+++ b/src/frontend/town-shared/src/mobile/style.css
@@ -627,24 +627,28 @@ html[data-empty-town] .mobile-dock [data-dock='residents'] {
 }
 [data-input='touch'] .avatar-hud kbd,
 [data-input='touch'] .avatar-bag-btn,
 [data-input='touch'] .avatar-hud-hint {
   display: none;
 }
 [data-input='touch'] .avatar-mid {
   min-width: 0;
   overflow: hidden;
 }
-/* 名字下面一行放不下就省略，不压到旁边的按钮 */
+/* 姓名和下方一行放不下时省略，给右侧按钮留出空间。 */
 [data-input='touch'] .avatar-me > div {
   min-width: 0;
 }
+[data-input='touch'] .avatar-me b {
+  overflow: hidden;
+  text-overflow: ellipsis;
+}
 [data-input='touch'] .avatar-me small {
   max-width: none;
 }
 /* 暂停原因已写在名字下面和提示卡里，条上只留按钮 */
 [data-input='touch'] .avatar-mid > span:not(.avatar-busy) {
   display: none;
 }
 
 /* 开局向导开着时，地图上的暂停、快进提示和向导抢注意力 */
 body:has(.guide:not([hidden])) :is(.pause-hint, .fast-hint) {
diff --git a/src/frontend/town-shared/src/notices.ts b/src/frontend/town-shared/src/notices.ts
index c6e44928..0f921e03 100644
--- a/src/frontend/town-shared/src/notices.ts
+++ b/src/frontend/town-shared/src/notices.ts
@@ -25,21 +25,21 @@ interface Notice {
 /** 死亡卡上的「去复活」：现在能不能用（开着化身神力、能用化身），以及去复活这几个人中的一位 */
 interface Revive {
   ready: () => boolean
   go: (residentIds: string[]) => void
 }
 
 export function createNotices(
   host: HTMLElement,
   onView: (residentId: string) => void,
   /** 暂停卡上的修复按钮；provider 是受影响村民用的服务名 */
-  onFix: (fix: HoldFix, provider: string) => void,
+  onFix: ((fix: HoldFix, provider: string) => void) | undefined,
   revive?: Revive
 ) {
   const stack = el('div', '', 'town-notices')
   stack.setAttribute('role', 'alert')
   // 与地图内按钮一样隔离指针事件，点卡片不会拖动地图
   for (const type of ['pointerdown', 'dblclick', 'wheel'])
     stack.addEventListener(type, (event) => event.stopPropagation())
   host.append(stack)
   const shown: Notice[] = []
   const queue: Notice[] = []
@@ -67,23 +67,24 @@ export function createNotices(
     const names = [...new Set(n.items.map((e) => e.name))]
     body.append(
       el('strong', copy.title, 'notice-title'),
       el('div', `影响：${names.join('、')}`, 'notice-who'),
       el('div', copy.line, 'notice-line')
     )
     const details = n.items.map((e) => e.detail).filter((d): d is string => !!d)
     if (details.length) body.append(detailsOf([...new Set(details)].join('\n')))
     const actions = el('div', '', 'notice-actions')
     const provider = n.items[0].holdProvider ?? ''
-    copy.actions.forEach((a, i) =>
-      actions.append(button(a.label, () => onFix(a.fix, provider), i === 0 ? 'primary' : ''))
-    )
+    if (onFix)
+      copy.actions.forEach((a, i) =>
+        actions.append(button(a.label, () => onFix(a.fix, provider), i === 0 ? 'primary' : ''))
+      )
     actions.append(button('关闭', () => close(n), 'ui-btn ghost'))
     body.append(actions)
     box.append(body)
     return box
   }
 
   function render(n: Notice): HTMLElement {
     const first = n.items[0]
     if (first.hold) return renderHold(n)
     const who = residents.find((r) => r.id === first.actor)
diff --git a/src/frontend/town-shared/src/props/content.ts b/src/frontend/town-shared/src/props/content.ts
index cbefe191..30644866 100644
--- a/src/frontend/town-shared/src/props/content.ts
+++ b/src/frontend/town-shared/src/props/content.ts
@@ -21,29 +21,30 @@ import { onBack } from '../platform'
 import { ContentForm } from './contentForm'
 
 /** 只看一处：地图上点一摞书是这个地点的书，点公告栏是这块栏上的公告 */
 export interface ContentScope {
   kind: 'book' | 'bulletin'
   locale?: string
   board?: string
 }
 
 interface ContentHooks {
+  canManage: boolean
   /** 正文里的「在地图上定位」 */
   locate?: (id: string, locale: string) => void
   /** 列表里标「新」的作品 */
   isNew?: (id: string) => boolean
   /** 作品露在列表里或被点开：算看过 */
   seen?: (ids: string[]) => void
 }
 
-export function createContentManager(send: (m: ClientMsg) => void, hooks: ContentHooks = {}) {
+export function createContentManager(send: (m: ClientMsg) => void, hooks: ContentHooks) {
   const panel = new ContentPanel(send, hooks)
   return {
     el: panel.root,
     /** 回到作品列表，看全部 */
     list: () => panel.list(null),
     /** 回到作品列表，只看一处 */
     scope: (scope: ContentScope) => panel.list(scope),
     /** 点开一篇 */
     show: (id: string) => panel.show(id),
     discard: () => panel.discard(),
@@ -126,26 +127,27 @@ class ContentPanel {
       }
     )
     this.kind.set(this.filter)
     this.form = new ContentForm({
       save: () => this.save(),
       discard: () => this.discard(),
       catalog: () => this.catalog,
     })
     // 作品列表随后端的 props 广播自动更新（道具变化和保存成功后都会推），不需要刷新按钮
     const toolbar = el('div', '', 'props-controls content-toolbar')
-    toolbar.append(
-      button('新写一本书', () => this.start('book')),
-      button('张贴公告', () => this.start('bulletin')),
-      el('span', '', 'content-toolbar-gap'),
-      this.kind.el
-    )
+    if (hooks.canManage)
+      toolbar.append(
+        button('新写一本书', () => this.start('book')),
+        button('张贴公告', () => this.start('bulletin')),
+        el('span', '', 'content-toolbar-gap')
+      )
+    toolbar.append(this.kind.el)
     iconLabel(this.back, 'back', '全部作品')
     this.scopeLine.hidden = true
     this.root.append(
       toolbar,
       this.scopeLine,
       this.status,
       this.items,
       this.empty,
       this.back,
       this.detail,
@@ -344,21 +346,21 @@ class ContentPanel {
           t.kind === 'book' ? 'book' : 'status'
         ),
         'md'
       ),
       meta
     )
     detail.append(head, el('p', t.text, 'content-body'))
     const foot = el('div', '', 'cd-foot')
     const locate = this.hooks.locate
     if (locate) foot.append(button('在地图上定位', () => locate(d.board ?? d.id, d.locale)))
-    if (t.kind === 'bulletin' && !d.withdrawn)
+    if (this.hooks.canManage && t.kind === 'bulletin' && !d.withdrawn)
       foot.append(
         button('修订公告', () => this.start('revise')),
         button('撤下公告', () =>
           this.request({ operation: 'withdraw', id: d.id, expected_version: t.version }, 'save')
         )
       )
     if (foot.childElementCount) detail.append(foot)
   }
 
   /** 新写一本书、张贴公告，或修订选中的公告 */
diff --git a/src/frontend/town-shared/src/props/page.ts b/src/frontend/town-shared/src/props/page.ts
index 7550cbf7..4fcefc92 100644
--- a/src/frontend/town-shared/src/props/page.ts
+++ b/src/frontend/town-shared/src/props/page.ts
@@ -163,31 +163,32 @@ class PropsPage implements PropsView {
     // 卡片放进地图容器：不盖信息栏，宽度不够时随地图一起缩
     $('map').append(this.card.root)
     this.lifecycle = observationPage(
       this.page.root,
       $('obs-view'),
       () => deps.send({ type: 'get_props' }),
       2000,
       deps.game
     )
     this.say = announcer(this.page.status)
-    this.placing = deps.map
-      ? createPlacing({
-          map: deps.map,
-          catalog: () => this.state.catalog,
-          localeName: this.localeName,
-          refresh: () => deps.send({ type: 'get_props' }),
-          command: (kind, build, done) => this.sendWorldCommand(kind, build, done),
-          ask: (build) => this.ask(build),
-          openLibrary: () => this.openLibrary(),
-        })
-      : null
+    this.placing =
+      deps.canManage && deps.map
+        ? createPlacing({
+            map: deps.map,
+            catalog: () => this.state.catalog,
+            localeName: this.localeName,
+            refresh: () => deps.send({ type: 'get_props' }),
+            command: (kind, build, done) => this.sendWorldCommand(kind, build, done),
+            ask: (build) => this.ask(build),
+            openLibrary: () => this.openLibrary(),
+          })
+        : null
     this.bindEvents()
   }
 
   private bindEvents() {
     const { page, state, deps } = this
     page.importFile.onchange = async () => {
       try {
         const f = page.importFile.files?.[0]
         if (f) {
           const { definition, appearance } = await readPackage(f)
@@ -253,59 +254,77 @@ class PropsPage implements PropsView {
       const text = catalog ? '这件物品已不在小镇里。' : '正在读取…'
       if (this.cardSignature !== text) body.replaceChildren(el('p', text))
       this.cardSignature = text
       return
     }
     const definition = definitionOf(catalog, p)
     const signature = JSON.stringify([p, definition?.description, connected])
     if (signature === this.cardSignature) return
     this.cardSignature = signature
     // 镇上其他东西在道具浮窗里看：镜头飞到这件，浮窗列出镇上有什么；地图不支持时开整页
-    const all = button('镇上的道具', () => {
-      this.closeCard()
-      if (this.placing) this.placing.browse(p.id)
-      else this.open(p.id)
-    })
-    const buttons = [all]
-    if (p.readable) {
-      all.className = 'ui-btn ghost'
-      buttons.unshift(
+    const buttons: HTMLElement[] = []
+    if (p.readable || p.bulletin_board)
+      buttons.push(
         button(
-          '阅读全文',
+          p.readable ? '阅读全文' : '看上面的公告',
           () => {
             this.closeCard()
-            this.deps.read(p.id)
+            if (p.readable) this.deps.read(p.id)
+            else this.deps.openBoard(p.id)
           },
           'primary'
         )
       )
-    } else all.className = 'primary'
+    if (this.deps.canManage) {
+      buttons.push(
+        button(
+          '镇上的道具',
+          () => {
+            this.closeCard()
+            if (this.placing) this.placing.browse(p.id)
+            else this.open(p.id)
+          },
+          buttons.length ? 'ui-btn ghost' : 'primary'
+        )
+      )
+    } else if (p.on_map !== false) {
+      buttons.push(
+        button('在地图上定位', () => {
+          this.closeCard()
+          this.deps.onLocate(p.board ?? p.id, p.locale)
+        })
+      )
+    }
     body.replaceChildren()
     renderPropDetail(body, p, {
       localeName: this.localeName,
       personName: this.personName,
       connected,
       definition,
       needLabel: this.needLabel,
       size: 'card',
       buttons,
     })
   }
 
   /** 打开道具页；给了实例编号就清掉筛选，在当前地图里选中它 */
   /** 整页的道具库：改道具、导出道具包、导入（道具浮窗底部进） */
   openLibrary() {
     this.page.mode.value = 'library'
     this.open()
   }
 
   open(id?: string) {
+    if (!this.deps.canManage) {
+      if (id) this.openCard(id)
+      return
+    }
     const { page } = this
     this.closeCard()
     this.placing?.exit()
     // 上回删除的结果到这次打开已经过时了
     if (this.reported) this.announce('')
     if (id) {
       page.mode.value = 'world'
       page.search.value = ''
       page.location.value = ''
       page.purpose.value = ''
diff --git a/src/frontend/town-shared/src/props/pageState.ts b/src/frontend/town-shared/src/props/pageState.ts
index 5f48b50b..6bcce203 100644
--- a/src/frontend/town-shared/src/props/pageState.ts
+++ b/src/frontend/town-shared/src/props/pageState.ts
@@ -1,16 +1,17 @@
 // 道具页的状态：服务端给的道具目录、选中的一行、连接与等回执的命令，以及两个列表视图用到的页面部件和操作。
 import type { ClientMsg } from '../protocol'
 import type { Appearance, BodyNeed, Definition, PropCatalog, PropView } from './types'
 import type { PlacingMap } from './placing'
 
 export interface PropsDeps {
+  canManage: boolean
   send: (m: ClientMsg) => void
   /** 到「书与公告」页读这一篇 */
   read: (id: string) => void
   /** 到「书与公告」页看这块公告栏上的公告 */
   openBoard: (id: string) => void
   /** 摆道具用到的地图接口；没有就不提供摆道具 */
   map?: PlacingMap
   onLocate: (id: string, locale: string) => void
   onUpdate: (props: PropView[], spatial: PropCatalog['spatial']) => void
   /** 村民编号 → 名字（谁在用这件东西）；不认识的编号返回 undefined */
diff --git a/src/frontend/town-shared/src/protocol.ts b/src/frontend/town-shared/src/protocol.ts
index a411d26d..eb99a604 100644
--- a/src/frontend/town-shared/src/protocol.ts
+++ b/src/frontend/town-shared/src/protocol.ts
@@ -956,33 +956,45 @@ export interface PlaceGrid {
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
-  | { type: 'world_identity'; town_id: string | null; map_hash: string; multiplayer: boolean }
+  | {
+      type: 'world_identity'
+      town_id: string | null
+      map_hash: string
+      multiplayer: boolean
+      role?: 'admin' | 'owner' | 'member'
+    }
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
@@ -1156,20 +1168,21 @@ export interface IntentDraft {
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
diff --git a/src/frontend/town-shared/src/settings/nav.ts b/src/frontend/town-shared/src/settings/nav.ts
index 7dd0878a..4336ab58 100644
--- a/src/frontend/town-shared/src/settings/nav.ts
+++ b/src/frontend/town-shared/src/settings/nav.ts
@@ -26,21 +26,21 @@ export function createSettingsNav(
     b.dataset.page = p.id
     const badge = el('span', '', 'nav-badge')
     b.append(el('span', p.navLabel, 'nav-label'), badge)
     buttons.set(p.id, b)
     badges.set(p.id, badge)
     return b
   }
   const group = (label: string) => el('div', label, 'nav-group section-caption')
 
   root.replaceChildren(
-    group('模型'),
+    ...(sections.model.length ? [group('模型')] : []),
     ...sections.model.map(item),
     group('游戏'),
     ...sections.game.map(item)
   )
 
   return {
     mark(id: string) {
       for (const [pid, b] of buttons) b.classList.toggle('on', pid === id)
     },
     setDirty(ids: Set<string>) {
diff --git a/src/frontend/town-shared/src/settingsCenter.ts b/src/frontend/town-shared/src/settingsCenter.ts
index 1bd4f322..212f3ade 100644
--- a/src/frontend/town-shared/src/settingsCenter.ts
+++ b/src/frontend/town-shared/src/settingsCenter.ts
@@ -37,20 +37,22 @@ export interface SettingsPage {
   /** 发送保存消息（回执按请求编号回来；断线时以失败结束） */
   save(): void
   /** 放弃修改：重填已保存值 */
   discard(): void
   onShow?(): void
   onDisconnected?(): void
   handleMsg?(msg: ServerMsg): void
 }
 
 interface CenterDeps {
+  admin: boolean
+  canManage: boolean
   send: (obj: ClientMsg) => void
   onBack: () => void
   save: (command: SaveCommand, receipt: Receipt) => void
   /** 显示页的地图俯角要调用地图；没有俯角的地图不显示那一项 */
   map?: GameMap
   /** 游戏界面 */
   game: boolean
   /** 离开设定中心去「消耗」页；有未保存修改时先问 */
   openUsage: () => void
   /** 声音开关 */
@@ -82,55 +84,56 @@ export function initSettingsCenter(deps: CenterDeps) {
   }
 
   const pageDeps: PageDeps = {
     send: deps.send,
     save: deps.save,
     onDirty: refreshDirty,
     showPage: openPage,
     game: deps.game,
     openUsage: deps.openUsage,
   }
-  const providers = createProviderListPage({
-    ...pageDeps,
-    usersOf: (providerId) =>
-      residents.filter((r) => bindings.get(r.id)?.provider === providerId).map((r) => r.name),
-    onConfigured: (count, total) => nav?.setBadge('providers', `${count} / ${total}`),
-  })
+  const providers = deps.admin
+    ? createProviderListPage({
+        ...pageDeps,
+        usersOf: (providerId) =>
+          residents.filter((r) => bindings.get(r.id)?.provider === providerId).map((r) => r.name),
+        onConfigured: (count, total) => nav?.setBadge('providers', `${count} / ${total}`),
+      })
+    : null
   const pages: SettingsPage[] = [
-    providers,
-    createModelPage(pageDeps),
-    createLimitsPage(pageDeps, deps.townPrice),
+    ...(providers ? [providers, createModelPage(pageDeps)] : []),
+    ...(deps.canManage ? [createLimitsPage(pageDeps, deps.townPrice)] : []),
     createSoundPage(deps.game, deps.audio),
     createDisplayPage(deps.map, deps.game),
-    createTracePage(pageDeps),
+    ...(deps.admin ? [createTracePage(pageDeps)] : []),
   ]
   const inGroup = (group: SettingsPage['group']) => pages.filter((p) => p.group === group)
   nav = createSettingsNav(
     $('settings-nav'),
     { model: inGroup('model'), game: inGroup('game') },
     openPage
   )
-  providers.render()
+  providers?.render()
 
   let currentId = pages[0].id
   const pageOf = (id: string) => pages.find((p) => p.id === id)
   const visible = () => !$('settings-view').hidden
 
   /** 进设定时读一遍各村民的模型绑定，模型服务表上要写谁在用 */
   function requestBindings() {
     for (const r of residents)
       if (!bindings.has(r.id)) deps.send({ type: 'get_agent_config', resident: r.id })
   }
 
   function showPage(id: string) {
     // 别的页上「去配置此服务」：跳到模型服务页并点开那一行
-    if (id.startsWith('prov-')) {
+    if (providers && id.startsWith('prov-')) {
       providers.expand(id.slice('prov-'.length))
       id = providers.id
     }
     const p = pageOf(id)
     if (!p) return
     currentId = p.id
     // 子页 DOM 常驻，切换不销毁：未保存的编辑不会因换页被静默丢弃
     pageBox.replaceChildren(p.el)
     pageBox.scrollTop = 0
     nav?.mark(p.id)
@@ -165,21 +168,21 @@ export function initSettingsCenter(deps: CenterDeps) {
   }
 
   showPage(currentId)
 
   return {
     /** 人口登记变化：模型服务表上「谁在用」只算还在村里的人 */
     setResidents(list: { id: string; name: string }[]) {
       residents = list.map((r) => ({ id: r.id, name: r.name }))
       const present = new Set(residents.map((r) => r.id))
       for (const id of bindings.keys()) if (!present.has(id)) bindings.delete(id)
-      providers.render()
+      providers?.render()
       if (visible()) requestBindings()
     },
     showPage,
     refreshDirty,
     enter(pageId?: string) {
       requestBindings()
       showPage(pageId ?? currentId)
       // 从别处直接打开某页（花费上限、模型服务）就停在那一页，从「设定」进来先看目录
       setPane(pageId ? 'page' : 'nav')
     },
@@ -192,16 +195,16 @@ export function initSettingsCenter(deps: CenterDeps) {
       for (const p of pages) p.onDisconnected?.()
     },
     /** 名册也广播给各子页（调参页显示当前值） */
     roster({ msg }: RosterFrame) {
       for (const p of pages) p.handleMsg?.(msg)
     },
     /** 配置类消息广播给所有子页（保存回执由连接按请求编号直接交给发起的子页） */
     handleMsg(msg: ServerMsg) {
       if (msg.type === 'agent_config') {
         bindings.set(msg.resident_id, msg.model_binding ?? null)
-        providers.render()
+        providers?.render()
       }
       for (const p of pages) p.handleMsg?.(msg)
     },
   }
 }
diff --git a/src/frontend/town-shared/src/shell/firstRun.ts b/src/frontend/town-shared/src/shell/firstRun.ts
index 84a92c68..f230fe9c 100644
--- a/src/frontend/town-shared/src/shell/firstRun.ts
+++ b/src/frontend/town-shared/src/shell/firstRun.ts
@@ -1,15 +1,22 @@
 import type { WorldSettingsController } from '../worldSettings'
 
 /** 开局入口与世界设定共用一处生命周期，普通向导和预制设置都从这里打开。 */
-export function installFirstRun(worldSettings: WorldSettingsController, open: () => void) {
+export function installFirstRun(
+  worldSettings: WorldSettingsController,
+  open: (page: 'guide' | 'prefab') => void,
+  { multiplayer = false, canManage = true, prefab = false } = {}
+) {
   let openedWorld = ''
   worldSettings.setFirstRun(() => {
+    if (!canManage) return true
+    // 多人玩家通过角色面板建角，世界观用原有首次对话框。预制开局仍走它自己的事务。
+    if (multiplayer && !prefab) return false
     const world = worldSettings.state()?.world_id
     if (!world) return false
     if (openedWorld !== world) {
       openedWorld = world
-      open()
+      open(prefab ? 'prefab' : 'guide')
     }
     return true
   })
 }
diff --git a/src/frontend/town-shared/src/shell/help.ts b/src/frontend/town-shared/src/shell/help.ts
index 87693ef4..c3c1a065 100644
--- a/src/frontend/town-shared/src/shell/help.ts
+++ b/src/frontend/town-shared/src/shell/help.ts
@@ -10,41 +10,41 @@ const KEYS: [string, string][] = [
   ['右键上下拖动，或右下角的滑杆', '调整俯角'],
   ['W A S D，或点地面', '化身走路'],
   ['E', '和身边提示的人或东西互动'],
   ['Tab', '换一个互动对象'],
   ['B', '打开背包'],
   ['F', '对身边的人施展神力（先点左上角的「世界观」，在规则里打开化身神力）'],
 ]
 
 export function createMenuHelp(
   box: HTMLElement,
-  actions: { openGuide: () => void; resetTips: () => void },
+  actions: { openGuide?: () => void; resetTips: () => void },
   nav: {
     /** 回到菜单的格子 */
     back: () => void
     /** 关掉菜单（点了向导、提示之后） */
     close: () => void
   }
 ) {
   const backTo = (label: string, run: () => void) => {
     const b = button(label, run, 'menu-back')
     return b
   }
   const item = (label: string, run: () => void) =>
     button(label, () => {
       nav.close()
       run()
     })
   function list() {
     box.replaceChildren(
       backTo('← 菜单', nav.back),
-      item('重新看开局向导', actions.openGuide),
+      ...(actions.openGuide ? [item('重新看开局向导', actions.openGuide)] : []),
       item('重新显示新手提示', actions.resetTips),
       // 手机没有键盘，不列按键
       ...(isCompact() ? [] : [button('按键说明', keys)])
     )
     box.querySelector<HTMLButtonElement>('button:nth-child(2)')?.focus()
   }
   function keys() {
     const dl = el('dl')
     for (const [key, what] of KEYS) dl.append(el('dt', key), el('dd', what))
     box.replaceChildren(backTo('← 帮助', list), dl)
diff --git a/src/frontend/town-shared/src/shell/hud.css b/src/frontend/town-shared/src/shell/hud.css
index aea127c1..bcbbd7e8 100644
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
@@ -739,10 +776,24 @@ html:not([data-layout='compact']) .phone-note,
   #obs-view[data-feed-dock] .event-dock {
     grid-area: dock;
   }
   #obs-view[data-feed-dock] #event-collapse {
     grid-area: close;
   }
   #obs-view[data-feed-dock] #event-list {
     padding: 4px 16px 16px;
   }
 }
+
+/* 世界管理入口由管理服务的当前账号权限决定，角色和旁观入口始终可用。 */
+[data-world-role='member']
+  :is(
+    #town-button,
+    #menu-town,
+    #world-mode,
+    #open-settings,
+    #speeds,
+    #open-props,
+    [data-dock='props']
+  ) {
+  display: none;
+}
diff --git a/src/frontend/town-shared/src/shell/menu.ts b/src/frontend/town-shared/src/shell/menu.ts
index ef8d4ecd..dff19cc9 100644
--- a/src/frontend/town-shared/src/shell/menu.ts
+++ b/src/frontend/town-shared/src/shell/menu.ts
@@ -2,21 +2,21 @@
 // 格子写在 shell/plain.html 里；设定、消耗、选择小镇、声音的点击由各自的模块接（id 没变），这里只管开合和其余几格。
 // 电脑挂在菜单钮下面，手机从底部弹出（手机的菜单钮在底部入口里，见 mobile/chrome.ts）。打开不暂停世界。
 // Esc：面板、对话框、道具浮窗、化身先用掉它；什么都没开时打开菜单，开着时关上。
 import { $ } from '../dom'
 import { isCompact } from '../platform'
 import { createMenuHelp } from './help'
 
 export interface GameMenuDeps {
   openTown: () => void
   openResidents: () => void
-  help: { openGuide: () => void; resetTips: () => void }
+  help: { openGuide?: () => void; resetTips: () => void }
   /** 打开前停下化身：按着的方向键松开 */
   onOpen: () => void
 }
 
 /** 按下 Esc 那一刻有没有别的东西开着：开着的话 Esc 是关它的，不来开菜单 */
 function somethingOpen() {
   const active = document.activeElement
   return (
     !!document.querySelector(
       'dialog[open], .start-ask, .prop-card:not([hidden]), .page-view:not([hidden]), #props-view:not([hidden])'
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
index 6db441ea..83dae2fc 100644
--- a/src/frontend/town-shared/src/shell/panels.ts
+++ b/src/frontend/town-shared/src/shell/panels.ts
@@ -1,19 +1,18 @@
 // 地图页的各面板：建好后按顺序登记到外壳，外壳再按登记顺序分发消息、名册与连接事件。
 // 登记顺序决定同一条消息先给谁：名册要在各面板读之前整理好。
 import type { ResidentContext } from '../application'
 import { createAvatar } from '../avatar/controller'
 import { currentPlayerId } from '../avatar/playerId'
 import type { GameAudio } from '../audio/controller'
 import { initBooks } from '../books'
 import { initCharactersPanel } from '../characters/panel'
-import { isMultiplayerEndpoint } from '../characters/logic'
 import { ChatBubbles } from '../chat/bubbles'
 import { createChatHistory } from '../chat/history'
 import { unclaimedReceipt, type Receipt, type SaveCommand } from '../connection'
 import { initDiary } from '../diary'
 import { $ } from '../dom'
 import { installEmptyTown } from '../emptyTown'
 import type { EventsHandle } from '../events'
 import type { GameMap } from '../gameMap'
 import { initInfoPanel } from '../infoPanel'
 import { createResidentStrip } from '../info/strip'
@@ -32,42 +31,46 @@ import { initProps } from '../props/page'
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
+  multiplayer: boolean
+  admin: boolean
+  canManage: boolean
   normalSpeed: number
   /** 游戏界面；2D 地图用平铺界面 */
   game: boolean
   selectedMap: MapEntry
   map: GameMap
   events: EventsHandle
   localeName: (id: string) => string
   topology: Topology
   /** 重演录像：画面不连世界，这个页面没打开过小镇，离开时也不能去关（它可能正开在别的页面上跑） */
   replay: boolean
   send: (msg: ClientMsg) => void
   /** 发出保存命令，按请求编号收回执；断线时以失败结束 */
   save: (command: SaveCommand, receipt: Receipt) => void
   audio: GameAudio
 }
 
 export function createPanels(input: ShellInputs) {
-  const { map, events, localeName, send, selectedMap, game } = input
+  const { map, events, localeName, send, selectedMap, game, multiplayer, canManage, admin } = input
   const session = createSettingsSession(map, send, game, () => avatar.release())
   const chatHistory = createChatHistory(send, localeName, game, () => infoPanel.setCollapsed(false))
   // HD-2D 的台词使用独立聊天气泡
   const chatBubbles = game
     ? null
     : new ChatBubbles(map, $('map'), (actor, chat) => chatHistory.open(actor, chat))
   const worldSettings = createWorldSettings(
     send,
     selectedMap.name,
     session.forgetSpeed,
@@ -75,36 +78,34 @@ export function createPanels(input: ShellInputs) {
     townWorldview(selectedMap.id)
   )
   /** 名册里的居民（不含化身），每拍名册重建 */
   const observed = new Map<string, ResidentContext>()
   // 模型配置：首次对话框里的「还差一步」和点「开始」前的拦截都看它
   const models = createModelSession({
     send,
     save: input.save,
     residents: () => [...observed.keys()],
   })
-  worldSettings.setModels(models)
+  if (admin) worldSettings.setModels(models)
   const modelWait = installModelWait($('map'), {
     models,
     mock: () => !!worldSettings.state()?.mock,
   })
   // 内置模型的状态：等模型的提示条和开局向导都要看；被打断的下载接着下，开着自动更新就看有没有新版本。
-  // 游戏页拿不到当前账号，先照常问一次；接口是管理员专用的，普通玩家遇到 403 后由 builtin.ts 停掉后续轮询。
-  void autoUpdateBuiltin()
+  if (admin) void autoUpdateBuiltin()
   const selectedResident = (): ResidentContext | null =>
     observed.get(infoPanel.selected() ?? '') ?? null
   const withSelected = (action: (r: ResidentContext) => void) => () => {
     const r = selectedResident()
     if (r) action(r)
   }
   // 地图左上角的头像条：点头像和在地图上点人一样，先关掉道具卡，再选中并打开角色卡
-  const multiplayer = isMultiplayerEndpoint(input.selectedMap.endpoint)
   const strip = createResidentStrip({
     map,
     container: $('map'),
     dock: $('hud-left'),
     localeName,
     open: (id) => {
       props.closeCard()
       infoPanel.open(id)
     },
     invite: () => void open.residents(),
@@ -115,20 +116,22 @@ export function createPanels(input: ShellInputs) {
     avatarActive: () => avatar.active(),
     avatarResident: () => avatar.resident(),
   })
   const infoPanel = initInfoPanel({
     map,
     events,
     localeName,
     onPossess: (id) => void avatar.possess(id),
     // 页签里改人设、长相、模型：保存走连接的回执；「去配置这个服务」打开右上角的设定
     editor: {
+      canManage,
+      admin,
       send,
       save: input.save,
       openSettings: (pageId) => void session.enter(pageId),
       residentName: (id) => observed.get(id)?.name,
     },
     onOpenDiary: () => {
       // 没选中居民时用名册第一位：日记页左栏自带村民切换，不应弹名册
       const r = selectedResident() ?? [...observed.values()][0]
       if (r && !session.inSettings()) pages.diary.open(r)
     },
@@ -140,59 +143,63 @@ export function createPanels(input: ShellInputs) {
       send(id ? { type: 'watch_resident', resident: id } : { type: 'watch_resident' }),
     replay: input.replay,
     onSelectionChange: () => chatHistory.residentChanged(),
     onSelected: () => strip.select(),
     avatarActive: () => avatar.active(),
     avatarAvailable: () => avatar.available(),
     avatarResident: () => avatar.resident(),
     onOpenItem: (id) => props.open(id),
     // 点一次开始就会清掉所有居民的暂停原因；世界在运行时按原速度再选一次
     onResumeAgents: () => resumeAgents(),
-    waitLine: (m) => modelWait.line(m),
+    waitLine: (m) => (admin ? modelWait.line(m) : null),
     onTalk: (id) => void avatar.talkTo(id),
     miracleReady: () => avatar.miracleReady(),
     onMiracle: (id, kind) => void avatar.miracle(id, kind),
     onAdjustBody: (id, values, done) => {
       const world_id = worldSettings.state()?.world_id
       if (!world_id) return done(false, '还没读到世界设定')
       input.save({ type: 'set_resident_body', world_id, resident_id: id, values }, done)
     },
   })
   const resumeAgents = () => pages.speeds.choose(pages.speeds.current() || input.normalSpeed)
   /** 「在地图上定位」：先停止跟随，不然下一份名册就把镜头拉回跟着的人 */
   const locateProp = (id: string, locale: string) => {
     infoPanel.follow(false)
     map.locateProp(id, locale)
   }
   const books = initBooks({
+    canManage,
     send,
     town: selectedMap.id,
     game,
     locate: locateProp,
   })
   const props = initProps({
+    canManage,
     send,
     game,
     read: (id) => {
       props.close()
       books.read(id)
     },
     openBoard: (id) => {
       props.close()
       books.board(id)
     },
     onLocate: locateProp,
     onUpdate: (list, spatial) => map.setProps(list, spatial),
     map: map.placeSpotAt ? map : undefined,
     personName: (id) => observed.get(id)?.name,
   })
   const center = initSettingsCenter({
+    admin,
+    canManage,
     send,
     onBack: () => session.exit(),
     save: input.save,
     map,
     game,
     openUsage: () => {
       session.exit()
       if (!session.inSettings()) open.usage()
     },
     audio: input.audio,
@@ -239,43 +246,45 @@ export function createPanels(input: ShellInputs) {
     // 角色面板借用化身控制器收回和交还角色，不自己发 Avatar 协议
     avatar: {
       possess: (resident) => avatar.possess(resident),
       release: () => avatar.release(),
       resident: () => avatar.resident(),
     },
     // 消耗页算钱：村民按自己用的模型，不给编号时按小镇默认的模型
     price: (id) => priceOf(id ? modelWait.modelOf(id) : models.options()[0]),
   })
   // 点「开始」前：还没连模型先请玩家连上，连上了但有人没选模型就地问一句（modelWait.ts）
-  pages.speeds.setGate((go) => modelWait.gate(go))
+  if (admin) pages.speeds.setGate((go) => modelWait.gate(go))
   const avatar = createAvatar({
+    canManage,
+    admin,
     send,
     map,
     openHistory: (id) => chatHistory.open(id),
     localeName,
     places: input.topology.places.map((p) => ({ id: p.locale, name: p.name })),
     resumeSpeed: input.normalSpeed,
     sounds: input.audio,
     game,
     collapseInfo: () => {
       if (!infoPanel.isCollapsed()) infoPanel.collapse()
     },
     openUsage: () => open.usage(),
-    openSettings: () => void session.enter(),
+    openSettings: canManage ? () => void session.enter() : undefined,
     fixHold: (fix, provider) => fixHold(fix, provider),
     // 本页扮演的玩家：URL 参数 player（多人联机各带各的），缺省 local
     player: currentPlayerId(location.search),
   })
   const open = createOpeners({ avatar, pages, props, books, session })
   // 菜单里的「消耗」「设定」（shell/plain.html）
   $('open-usage').onclick = open.usage
-  $('open-settings').onclick = () => session.enter()
+  $('open-settings').onclick = canManage ? () => session.enter() : null
   const emptyTown = installEmptyTown($('map'), {
     ready: () => !!worldSettings.state()?.ready,
     create: open.newVillager,
     library: open.library,
     // 多人空镇不读世界内村民库、不发邀请命令：直接让玩家去角色面板新建角色
     requestLibrary: pages.multiplayer ? () => {} : pages.residents.requestLibrary,
     invite: pages.multiplayer ? async () => open.residents() : pages.residents.invite,
     modelOptions: () => models.options(),
     joinModel: pages.residents.joinModel,
     chooseModel: pages.residents.setJoinModel,
@@ -296,20 +305,21 @@ export function createPanels(input: ShellInputs) {
         return false
       return avatar.release()
     })
   // 信息栏按世界生理开关补画关掉的项
   worldSettings.subscribe(() => {
     const switches = worldSettings.state()?.physiology
     if (switches) infoPanel.onPhysiology(switches)
   })
   /** 全镇暂停卡上的修复按钮：换密钥、换服务直接打开连接弹层，连上就接着跑；额度和模型去设定 */
   async function fixHold(fix: HoldFix, provider: string) {
+    if (!canManage || (!admin && fix !== 'retry' && fix !== 'limits')) return
     const id = provider ? models.providerId(provider) : undefined
     if (fix === 'retry') return resumeAgents()
     if (fix === 'limits') return void session.enter('limits')
     if (fix === 'model') return void session.enter('providers')
     const result = await models.connect(
       fix === 'key'
         ? {
             title: `换个${provider ? ` ${provider} 的` : ''}密钥`,
             text: '旧的密钥用不了了。贴一个新的，测试通过后村民接着行动。',
             dismiss: '取消',
@@ -333,21 +343,21 @@ export function createPanels(input: ShellInputs) {
     resumeAgents()
   }
   // 重要事件提示卡：「查看」选中该村民并让镜头跟随；暂停卡的按钮直接去修；
   // 开着化身神力时死亡卡上的「去复活」：化身走到最近的一位身边复活他
   const notices = createNotices(
     $('map'),
     (id) => {
       infoPanel.select(id)
       infoPanel.follow(true)
     },
-    (fix, provider) => void fixHold(fix, provider),
+    admin ? (fix, provider) => void fixHold(fix, provider) : undefined,
     {
       ready: () => avatar.miracleReady(),
       go: (ids) => {
         const id = avatar.nearest(ids)
         if (id) avatar.miracle(id, 'revive')
       },
     }
   )
   events.onImportant((clock, important) => notices.show(clock, important))
   const parts = {
@@ -465,29 +475,30 @@ function createPages(
     },
   })
   const characters = initCharactersPanel({
     town: input.selectedMap.id,
     avatar: panels.avatar,
     onOverlayOpen: () => {
       infoPanel.collapse()
       panels.overlay(true)
     },
   })
-  const speeds = installSpeedBar(send, session.setSpeed, input.normalSpeed)
+  const speeds = installSpeedBar(send, session.setSpeed, input.normalSpeed, input.canManage)
   // HD-2D 暂停和自动快进时显示提示，空格开始运行
-  const pauseHint = game
-    ? null
-    : installPauseHint(
-        $('map'),
-        (speed) => (speed > 0 ? speeds.start() : (speeds.choose(speed), true)),
-        input.normalSpeed
-      )
+  const pauseHint =
+    game || !input.canManage
+      ? null
+      : installPauseHint(
+          $('map'),
+          (speed) => (speed > 0 ? speeds.start() : (speeds.choose(speed), true)),
+          input.normalSpeed
+        )
   return {
     diary,
     memory,
     usage,
     residents,
     characters,
     speeds,
     pauseHint,
     multiplayer,
   }
@@ -502,20 +513,21 @@ interface RegisteredParts {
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
@@ -575,58 +587,59 @@ function register(input: ShellInputs, p: RegisteredParts) {
       handleMsg(m: ServerMsg) {
         const selected = p.observed.get(p.infoPanel.selected() ?? '')
         if (m.type === 'agent_config' && m.resident_id === selected?.id)
           p.infoPanel.onTuning(m.tuning, m.health_marks)
       },
     },
   }
   registry.add(
     observedPanel,
     topbarPanel(p.speeds, p.pauseHint, () => p.avatar.active()),
-    p.modelWait.panel,
+    input.admin ? p.modelWait.panel : null,
     {
       roster: ({ msg, residents }) => {
         p.notices.syncHolds(msg.holds ?? [])
         const life = new Map(residents.map(({ member }) => [member.id, member.body?.life]))
         p.notices.syncLife((id) => life.get(id) === 'alive')
       },
     },
     p.session.panel,
     {
       roster: ({ msg, residents }) =>
         input.audio.roster(
           msg,
           residents.map(({ member }) => member)
         ),
       // 不拦消息：事件栏、提示卡照常收到
       handleMsg(m) {
         if (m.type === 'event' && m.alert?.kind === 'death') input.audio.death(!!m.alert.killed)
       },
       dispose: input.audio.dispose,
     },
-    createWeatherPanel(send, map, input.game),
+    createWeatherPanel(send, map, input.game, input.canManage),
     p.avatar,
-    { connected: () => send({ type: 'get_model_config' }) },
+    input.admin ? { connected: () => send({ type: 'get_model_config' }) } : null,
     p.chatHistory,
     mapPanel,
     p.worldSettings,
     p.town.panel,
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
diff --git a/src/frontend/town-shared/src/shell/topbar.ts b/src/frontend/town-shared/src/shell/topbar.ts
index d71869c0..6693aa76 100644
--- a/src/frontend/town-shared/src/shell/topbar.ts
+++ b/src/frontend/town-shared/src/shell/topbar.ts
@@ -21,37 +21,39 @@ const CONFIRM_MS = 3000
 /** 时钟牌旁边的开始/暂停钮。世界只有暂停和运行两档，运行时村民在画面上像散步（正常速度由服务端按地图比例定）；
  *  大家都在做一件还要好一阵的事、没人走动或说话时服务端自动快进（名册的 pace 比 speed 大），
  *  快进的提示挂在地图上（pauseHint.ts）。
  *  点了先在本地记住新速度：紧接着进设定时，记下的是新速度而不是上一拍名册里的。
  *  服务端要到处理完命令的那一拍才换速度，正在算的这一拍发出的名册还是旧速度：
  *  名册跟上之前不照它改回去，不然点一下会「暂停 → 开始 → 暂停」跳一下。 */
 export function installSpeedBar(
   send: (msg: ClientMsg) => void,
   onChoose: (speed: number) => void,
   /** 运行时的世界速度 */
-  normalSpeed: number
+  normalSpeed: number,
+  canManage: boolean
 ) {
   const toggle = button('', () => (marked ? choose(0) : start()), 'speed-toggle')
   // 暂停时绿底白色三角，运行时白底两道；只画图标，说法放在悬停提示和读屏文字里
   const icon = pixelIcon('play')
   toggle.append(icon)
   $('speeds').replaceChildren(toggle)
   function render(running: boolean) {
     setPixelIcon(icon, running ? 'pause' : 'play')
     toggle.setAttribute('aria-label', running ? '暂停' : '开始')
     toggle.title = running ? '暂停世界（空格）' : '开始运行（空格）；没人走动或说话时会自动快进'
     toggle.classList.toggle('go', !running)
   }
   // 名册来之前先画成暂停、不能点；世界设好并连上后由 worldSettings.ts 放开
   render(false)
   toggle.disabled = true
   function choose(speed: number) {
+    if (!canManage) return
     onChoose(speed)
     pending = { speed, until: performance.now() + CONFIRM_MS }
     mark(speed)
     send({ type: 'set_speed', request_id: newId(), speed })
   }
   /** 点了、名册还没跟上的速度 */
   let pending: { speed: number; until: number } | null = null
   /** 每份名册调用：返回此刻该显示的速度。点了还没生效时名册里的旧速度先不算 */
   function sync(speed: number) {
     if (pending && speed !== pending.speed && performance.now() < pending.until)
@@ -106,38 +108,42 @@ export type SpeedBar = ReturnType<typeof installSpeedBar>
  */
 export function installBackToMaps(
   selectedMap: MapEntry,
   events: EventsHandle,
   release: () => Promise<boolean>
 ) {
   const back = $('back-to-maps')
   if (!(back instanceof HTMLButtonElement)) return
   // 按钮上的小字写进度：「保存后离开」→「保存中…」
   const note = back.querySelector('small')
+  if (selectedMap.canManage !== undefined && note) {
+    note.textContent = '离开世界'
+    back.title = '回到选择小镇，世界继续运行'
+  }
   const idle = note?.textContent ?? ''
   let closed = false
   back.onclick = async () => {
     if (!(await release())) return
     back.disabled = true
-    if (note) note.textContent = '保存中…'
+    if (note) note.textContent = selectedMap.canManage !== undefined ? '离开中…' : '保存中…'
     try {
-      await closeTown(selectedMap.id, selectedMap.lease)
+      await closeTown(selectedMap)
       closed = true
       location.assign(`./?map=${encodeURIComponent(selectedMap.id)}`)
     } catch (error) {
       back.disabled = false
       if (note) note.textContent = idle
       events.pushLocal(`没能保存并关闭小镇：${(error as Error).message}`, true)
     }
   }
   window.addEventListener('pagehide', () => {
-    if (!closed) void closeTown(selectedMap.id, selectedMap.lease, true).catch(() => {})
+    if (!closed) void closeTown(selectedMap, true).catch(() => {})
   })
   window.addEventListener('pageshow', (event) => {
     if (event.persisted) location.reload()
   })
 }
 
 export function showConnection(online: boolean) {
   $('conn-text').hidden = online
   $('conn-text').textContent = online ? '' : '正在重新连接…'
   // 悬停只说连没连上，不显示连接地址
diff --git a/src/frontend/town-shared/src/style.css b/src/frontend/town-shared/src/style.css
index 8dc3d9a0..a0ebe148 100644
--- a/src/frontend/town-shared/src/style.css
+++ b/src/frontend/town-shared/src/style.css
@@ -105,30 +105,33 @@ select {
     #props-title
   ) {
   margin: 0;
   font-size: 16px;
   font-weight: 600;
 }
 /* 页头右侧的时间和操作靠 spacer 推到最右 */
 .page-topbar > .spacer {
   flex: 1;
 }
-/* 村民、消耗、书与公告页的正文：可滚动，内容居中，最宽 1200 像素 */
+/* 村民、角色、消耗、书与公告页的正文：可滚动，内容居中，最宽 1200 像素 */
 #residents-page,
 #characters-page,
 #usage-page,
 #books-page {
   flex: 1;
   min-width: 0;
   overflow-y: auto;
   padding: 16px max(24px, calc((100% - 1200px) / 2)) 32px;
 }
+#characters-page {
+  overflow-wrap: anywhere;
+}
 /* 面板内的小节标题 */
 .section-caption {
   font-size: 12px;
   color: var(--caption);
   margin: 16px 0 8px;
   font-weight: 600;
 }
 
 /* ---------- 地图页 ---------- */
 #obs-view {
diff --git a/src/frontend/town-shared/src/townApi.ts b/src/frontend/town-shared/src/townApi.ts
index 1ee0cab1..3ef3ed5c 100644
--- a/src/frontend/town-shared/src/townApi.ts
+++ b/src/frontend/town-shared/src/townApi.ts
@@ -1,11 +1,12 @@
 // 游戏页用到的小镇接口：世界进程没了时重新打开（换新地址接着连），离开时保存并关闭。
+import { isMultiplayerEndpoint } from './characters/logic.ts'
 import type { MapEntry } from './mapDocument'
 
 /** 自动重开时发现这个小镇是被另一个页面进的小镇挤掉的：不抢回来，由玩家决定回不回来 */
 export class TownDisplaced extends Error {}
 
 async function post<T>(id: string, action: string, body: unknown, keepalive = false): Promise<T> {
   const response = await fetch(`/api/towns/${encodeURIComponent(id)}/${action}`, {
     method: 'POST',
     headers: { 'Content-Type': 'application/json', 'X-Town-Client': '1' },
     body: JSON.stringify(body),
@@ -16,18 +17,15 @@ async function post<T>(id: string, action: string, body: unknown, keepalive = fa
   const message = data?.error ?? `小镇服务返回 ${response.status}`
   throw response.status === 409 && action === 'open' ? new TownDisplaced(message) : Error(message)
 }
 
 /** 重新打开小镇：世界进程不在了，管理服务就从存档把它拉起来。返回新的连接地址和打开凭证。
  *  automatic 是断线后自动重开：被另一个页面进的小镇挤掉时不抢回来，抛 TownDisplaced */
 export function reopenTown(id: string, automatic = true) {
   return post<MapEntry>(id, 'open', { automatic })
 }
 
-/**
- * 保存并关闭小镇（管理服务的 close 接口）。同时只运行一个小镇，退出就关；
- * keepalive 让关掉网页时发出的这一下也能送到。lease 是打开时拿到的凭证：刷新时旧页面的关闭
- * 可能比新页面的打开晚到，带着凭证，管理服务就知道这一下已经过时，不会关掉新页面刚打开的小镇。
- */
-export async function closeTown(id: string, lease?: string, keepalive = false): Promise<void> {
-  await post(id, 'close', { lease }, keepalive)
+/** 离开多人页面时共享世界继续运行。旧单机按打开凭证保存并关闭。 */
+export async function closeTown(entry: MapEntry, keepalive = false): Promise<void> {
+  if (isMultiplayerEndpoint(entry.endpoint)) return
+  await post(entry.id, 'close', { lease: entry.lease }, keepalive)
 }
diff --git a/src/frontend/town-shared/src/weather/panel.ts b/src/frontend/town-shared/src/weather/panel.ts
index 9f0e4064..db2ab2c9 100644
--- a/src/frontend/town-shared/src/weather/panel.ts
+++ b/src/frontend/town-shared/src/weather/panel.ts
@@ -24,21 +24,22 @@ function weatherIcon(kind: string, night: boolean): PixelName {
 function isNight(clock: string) {
   const hour = Number(/\s(\d{1,2}):\d{2}$/.exec(clock)?.[1] ?? 12)
   return hour >= 19 || hour < 5
 }
 
 /** 控件只提交草案；显示的天气始终来自服务器回执或名册。 */
 export function createWeatherPanel(
   send: (msg: ClientMsg) => void,
   map: GameMap,
   /** 游戏界面（3D 外壳，已不用）：和 2D 一样画像素天气图 */
-  _game: boolean
+  _game: boolean,
+  canManage: boolean
 ) {
   // 时钟牌最前面的天气图，点开换天气
   const trigger = document.createElement('button')
   trigger.type = 'button'
   trigger.className = 'weather-trigger'
   trigger.hidden = true
   trigger.setAttribute('aria-haspopup', 'dialog')
   const icon = pixelIcon('sun')
   trigger.append(icon)
   $('hud-clock').prepend(trigger)
@@ -50,20 +51,21 @@ export function createWeatherPanel(
     <fieldset data-controls><legend>设置世界天气</legend><label>固定为 <select data-kind aria-label="固定天气类型"></select></label>
     <div class="weather-actions"><button type="button" data-fixed>应用固定天气</button><button type="button" data-natural>恢复自然变化</button></div>
     <p class="weather-hint">自然模式每隔 45–90 个游戏分钟检查一次。暂停时停止推进；手动设置立即生效。</p></fieldset>
     <p data-status role="status" aria-live="polite"></p>
     <fieldset><legend>本机画面</legend><label><input type="checkbox" data-effects> 显示天气与昼夜效果</label>
     <label>粒子数量 <select data-quality aria-label="粒子数量"><option value="low">低</option><option value="medium">中</option><option value="high">高</option></select></label>
     <label><input type="checkbox" data-motion> 减少动态效果</label><label><input type="checkbox" data-flash> 显示轻微雷光</label>
     <p class="weather-hint">关闭效果只改变画面，居民仍能感知天气。系统的“减少动态效果”设置也会生效。</p></fieldset>`
   document.body.append(dialog)
   const get = <T extends Element>(name: string) => query<T>(dialog, `[data-${name}]`)
+  get<HTMLFieldSetElement>('controls').hidden = !canManage
   const kind = get<HTMLSelectElement>('kind')
   for (const [value, label] of Object.entries(weatherLabels)) kind.add(new Option(label, value))
   let view: WeatherView | undefined
   let night = false
   let worldId: string | undefined
   let online = false
   let ready = false
   let pending: Extract<ClientMsg, { type: 'set_weather' }> | undefined
   let timer: ReturnType<typeof setTimeout> | undefined
   const status = get<HTMLElement>('status')
@@ -115,21 +117,21 @@ export function createWeatherPanel(
         if (online && pending) {
           send(pending)
           status.textContent = '正在确认保存结果…'
           waitForReceipt()
         }
       }
       status.append(retry)
     }, 6000)
   }
   function submit(mode: 'fixed' | 'natural') {
-    if (!online || !ready || !view || pending) return
+    if (!canManage || !online || !ready || !view || pending) return
     pending = {
       type: 'set_weather',
       world_id: view.world_id,
       request_id: crypto.randomUUID(),
       expected_revision: view.revision,
       mode,
       ...(mode === 'fixed' && isWeatherKind(kind.value) ? { kind: kind.value } : {}),
     }
     status.textContent = '正在保存…'
     render()
diff --git a/src/frontend/town-shared/tests/characters.test.mjs b/src/frontend/town-shared/tests/characters.test.mjs
index 1e6a8299..0bb0fe78 100644
--- a/src/frontend/town-shared/tests/characters.test.mjs
+++ b/src/frontend/town-shared/tests/characters.test.mjs
@@ -1,13 +1,15 @@
 // 多人角色选择（T3.5）：可新建的角色过滤与排序、绑定状态、多人页判定。
 import test from 'node:test'
 import assert from 'node:assert/strict'
+import { closeTown } from '../src/townApi.ts'
+import { installFirstRun } from '../src/shell/firstRun.ts'
 import {
   availableTemplates,
   characterView,
   isMultiplayerEndpoint,
 } from '../src/characters/logic.ts'
 
 const template = (template_id, name, extra = {}) => ({
   template_id,
   version: 1,
   name,
@@ -64,10 +66,45 @@ test('绑定状态：活着的角色给控制操作，死亡后允许重新选
   })
   assert.deepEqual(characterView(null, {}), { kind: 'unbound', notice: '' })
 })
 
 test('多人页判定：浏览器连接地址带 player 参数才算多人', () => {
   assert.equal(isMultiplayerEndpoint('ws://127.0.0.1:5001/?player=token'), true)
   assert.equal(isMultiplayerEndpoint('ws://127.0.0.1:5001/'), false)
   assert.equal(isMultiplayerEndpoint('ws://127.0.0.1:5001/?session=trusted'), false)
   assert.equal(isMultiplayerEndpoint(''), false)
 })
+
+test('房主和成员离开多人世界时都不会关闭共享进程，旧单机继续保存关闭', async (t) => {
+  const calls = []
+  t.mock.method(globalThis, 'fetch', async (url, init) => {
+    calls.push([url, JSON.parse(init.body)])
+    return Response.json({ ok: true })
+  })
+  for (const canManage of [true, false]) {
+    await closeTown({ id: 'town', endpoint: 'ws://host/?player=t', canManage, lease: 'old' }, true)
+  }
+  assert.deepEqual(calls, [])
+  await closeTown({ id: 'town', endpoint: 'ws://localhost', lease: 'solo' })
+  assert.deepEqual(calls, [['/api/towns/town/close', { lease: 'solo' }]])
+})
+
+test('进入新镇时按权限和小镇类型选择开局入口', () => {
+  for (const [multiplayer, canManage, prefab, consumed, opened] of [
+    [true, false, false, true, []],
+    [true, false, true, true, []],
+    [true, true, false, false, []],
+    [true, true, true, true, ['prefab']],
+    [false, true, false, true, ['guide']],
+  ]) {
+    const calls = []
+    let first
+    installFirstRun(
+      { state: () => ({ world_id: 'epoch' }), setFirstRun: (f) => (first = f) },
+      (mode) => calls.push(mode),
+      { multiplayer, canManage, prefab }
+    )
+    assert.equal(first(), consumed)
+    first()
+    assert.deepEqual(calls, opened)
+  }
+})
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
diff --git a/src/frontend/town-shared/tests/prefab-setup.test.mjs b/src/frontend/town-shared/tests/prefab-setup.test.mjs
index d401d839..949681d9 100644
--- a/src/frontend/town-shared/tests/prefab-setup.test.mjs
+++ b/src/frontend/town-shared/tests/prefab-setup.test.mjs
@@ -16,33 +16,46 @@ const plain = (value) => JSON.parse(JSON.stringify(value))
 const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))
 async function until(predicate, description) {
   const deadline = Date.now() + 15000
   while (!predicate()) {
     if (Date.now() > deadline) throw Error(description())
     await sleep(20)
   }
 }
 
 // 只替换浏览器 DOM/画像，不替换开局、世界设定、选择控件或任何持久化规则。
-function page(prefab, endpoint, modelOptions = [], interruptKind, beforeCut, ordinary = false) {
+function browserDom(fetch) {
   class Element {
     children = []
     attributes = new Map()
     placeholders = new Map()
     dataset = {}
     style = { setProperty() {} }
     hidden = false
     disabled = false
     open = false
     className = ''
     textContent = ''
-    classList = { toggle() {}, add() {}, remove() {} }
+    classList = {
+      toggle() {},
+      add() {},
+      remove() {},
+      contains: (name) => this.className.split(' ').includes(name),
+    }
+    get childElementCount() {
+      return this.children.length
+    }
+    contains() {
+      return false
+    }
+    remove() {}
+    scrollIntoView() {}
     constructor(tag) {
       this.tag = tag
     }
     append(...children) {
       this.children.push(...children)
     }
     prepend(...children) {
       this.children.unshift(...children)
     }
     replaceChildren(...children) {
@@ -86,35 +99,48 @@ function page(prefab, endpoint, modelOptions = [], interruptKind, beforeCut, ord
       if (!this.placeholders.has(selector)) this.placeholders.set(selector, new Element(selector))
       return this.placeholders.get(selector)
     }
   }
   const body = new Element('body')
   const flags = new Element('div')
   flags.id = 'hud-flags'
   body.append(flags)
   const document = {
     body,
+    documentElement: new Element('html'),
+    addEventListener() {},
+    removeEventListener() {},
     createElement: (tag) => new Element(tag),
+    createTextNode: (text) => text,
     getElementById: (id) => body.querySelector(`#${id}`),
     querySelectorAll: (selector) => body.querySelectorAll(selector),
   }
   const timers = new Set()
   const modules = new Map()
   const storage = new Map()
   function load(relative) {
     const filename = path.resolve(root, 'frontend/town-shared/src', relative)
     if (modules.has(filename)) return modules.get(filename)
     const exports = {}
     modules.set(filename, exports)
     const scope = {
       exports,
       document,
+      fetch,
+      AbortController,
+      Option: Element,
+      window: {
+        addEventListener() {},
+        setInterval: () => 1,
+        clearInterval() {},
+        matchMedia: () => ({ matches: false }),
+      },
       localStorage: {
         getItem: (key) => storage.get(key),
         setItem: (key, value) => storage.set(key, value),
       },
       console,
       crypto: { randomUUID },
       setTimeout(callback, ms) {
         const timer = setTimeout(() => {
           timers.delete(timer)
           callback()
@@ -126,37 +152,143 @@ function page(prefab, endpoint, modelOptions = [], interruptKind, beforeCut, ord
         clearTimeout(timer)
         timers.delete(timer)
       },
       require(dependency) {
         if (dependency.endsWith('.css')) return {}
         if (dependency.endsWith('/portraits'))
           return { lookKey: () => '', portraitFor: () => '', templateKey: () => '' }
         if (dependency.endsWith('/game/icons'))
           return { iconLabel() {}, gameIcon: () => new Element('span') }
         if (dependency.endsWith('/platform'))
-          return { isTouch: () => false, isCompact: () => false }
+          return { isTouch: () => false, isCompact: () => false, onBack: () => () => {} }
         const resolved = path.relative(
           path.join(root, 'frontend/town-shared/src'),
           path.resolve(path.dirname(filename), dependency === '.' ? './index' : dependency)
         )
         return load(`${resolved}.ts`)
       },
     }
     vm.runInNewContext(
       ts.transpileModule(readFileSync(filename, 'utf8'), {
         compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
       }).outputText,
       scope,
       { filename }
     )
     return exports
   }
+  return { body, document, load, timers }
+}
+
+test('多人角色页可以返回地图，迟到的接管回执保留当前页面', async () => {
+  const template = {
+    template_id: 'tpl_mobile',
+    version: 1,
+    name: '小满',
+    intro: '小镇的新居民。',
+    tags: [],
+    appearance: { marker: 'dot', color: '#b4691e' },
+  }
+  const binding = {
+    resident_id: 'mobile-resident',
+    template_id: template.template_id,
+    name: template.name,
+    created_at: 1,
+  }
+  const possession = Promise.withResolvers()
+  let posted
+  let requestedResident
+  let controlledResident = null
+  const { body, document, load } = browserDom(async (url, request) => {
+    if (request.method === 'POST') {
+      posted = [url, JSON.parse(request.body)]
+      return Response.json({ binding })
+    }
+    return Response.json({ binding: null, templates: [template] })
+  })
+  for (const id of [
+    'obs-view',
+    'characters-view',
+    'characters-page',
+    'characters-back',
+    'usage-view',
+  ]) {
+    const element = document.createElement(id === 'characters-back' ? 'button' : 'div')
+    element.id = id
+    body.append(element)
+  }
+  const map = document.getElementById('obs-view')
+  const view = document.getElementById('characters-view')
+  const page = document.getElementById('characters-page')
+  const back = document.getElementById('characters-back')
+  const characters = load('characters/panel.ts').initCharactersPanel({
+    town: 'test-town',
+    avatar: {
+      resident: () => controlledResident,
+      async possess(id) {
+        requestedResident = id
+        const ok = await possession.promise
+        if (ok) controlledResident = id
+        return ok
+      },
+    },
+  })
+  characters.open()
+  assert.equal(view.hidden, false)
+  assert.equal(map.hidden, true)
+
+  back.onclick()
+  assert.equal(view.hidden, true)
+  assert.equal(map.hidden, false)
+
+  const usageView = document.getElementById('usage-view')
+  const usage = load('observationPage.ts').observationPage(usageView, map, () => {}, null)
+  characters.open()
+  const newCharacter = () =>
+    page.querySelectorAll('button').find((b) => b.textContent === '新建角色')
+  await until(newCharacter, () => '角色模板应已加载')
+  newCharacter().onclick()
+  await until(
+    () => requestedResident,
+    () => '建角成功后应请求接管'
+  )
+  assert.deepEqual(posted, [
+    '/api/towns/test-town/characters',
+    { template_id: 'tpl_mobile', template_version: 1 },
+  ])
+  assert.equal(requestedResident, binding.resident_id)
+
+  back.onclick()
+  usage.open()
+  assert.equal(map.hidden, true)
+  possession.resolve(true)
+  await until(
+    () => page.querySelectorAll('button').some((b) => b.textContent === '交还 AI' && !b.disabled),
+    () => '迟到的成功回执应更新角色状态'
+  )
+  assert.equal(controlledResident, binding.resident_id)
+  assert.equal(page.querySelector('h2').textContent, '你的角色：小满')
+  assert.equal(view.hidden, true)
+  assert.equal(usageView.hidden, false)
+  assert.equal(map.hidden, true)
+})
+
+function page(
+  prefab,
+  endpoint,
+  modelOptions = [],
+  interruptKind,
+  beforeCut,
+  ordinary = false,
+  access = {}
+) {
+  const { body, load, timers } = browserDom()
   const fixture = prefab ?? load('prefabs/swordholder.ts').swordholder
   const messages = []
   const sent = []
   let stopped = false
   let finished
   let interrupted
   let cutRequest
   let firstRuns = 0
   let socket
   const send = (message) => {
@@ -194,25 +326,29 @@ function page(prefab, endpoint, modelOptions = [], interruptKind, beforeCut, ord
     description: '',
     worldSettings,
     speeds: { current: () => 1, choose() {} },
     normalSpeed: 1,
     onFinish: (_started, joined) => {
       finished = plain(joined)
     },
   })
   const registry = load('shell/panel.ts').createPanelRegistry()
   registry.add(setup.panel, guide.panel, worldSettings)
-  load('shell/firstRun.ts').installFirstRun(worldSettings, () => {
-    firstRuns++
-    if (ordinary) guide.open(load('mobile/guide.ts').guideDone() ? 2 : 0)
-    else setup.open(fixture)
-  })
+  load('shell/firstRun.ts').installFirstRun(
+    worldSettings,
+    (route) => {
+      firstRuns++
+      if (route === 'guide') guide.open(load('mobile/guide.ts').guideDone() ? 2 : 0)
+      else setup.open(fixture)
+    },
+    { ...access, prefab: !ordinary }
+  )
   function deliver(message) {
     registry.dispatch(message)
   }
   function connect() {
     socket = new WebSocket(endpoint)
     socket.onopen = () => registry.connected()
     socket.onmessage = ({ data }) => {
       const message = JSON.parse(data)
       messages.push(message)
       if (stopped) return
@@ -622,20 +758,132 @@ test(
         Number(prefab.options.find((o) => o.label === '白天').initial)
       )
     } finally {
       p?.close()
       if (manager) assert.equal(await manager.stop(), 0, manager.output())
       await fs.rm(home, { recursive: true, force: true })
     }
   }
 )
 
+test('地图道具卡与物品栏详情按身份提供操作，书与公告共用同一管理权限', () => {
+  for (const canManage of [false, true]) {
+    const { body, document, load } = browserDom()
+    for (const id of ['map', 'obs-view']) {
+      const area = document.createElement('div')
+      area.id = id
+      body.append(area)
+    }
+    const sent = []
+    const props = load('props/page.ts').initProps({
+      canManage,
+      game: true,
+      map: {},
+      send: (m) => sent.push(m),
+      onUpdate() {},
+      onLocate() {},
+    })
+    const prop = { id: 'notice', name: '公告', locale: 'square', actions: [], on_map: true }
+    const catalog = {
+      world_id: 'w',
+      definitions: [],
+      instances: [prop],
+      locations: [],
+      capabilities: { needs: [] },
+    }
+    props.handleMsg({ type: 'props', catalog })
+    props.card(prop.id)
+    const buttons = (node) => node.querySelectorAll('button').map((b) => b.textContent)
+    const mapManagement = buttons(body.querySelector('.prop-card')).includes('镇上的道具')
+    const inventory = document.createElement('div')
+    load('info/inventory.ts')
+      .createInventoryView(inventory, props.open)
+      .render({
+        used: 1,
+        capacity: 1,
+        slots: [{ name: prop.name, quantity: 1, items: [prop.id], actions: [] }],
+      })
+    inventory.querySelector('button').onclick()
+    const fullPage = props.isOpen()
+    const removal = fullPage && buttons(body.querySelector('#props-view')).includes('移除这个道具')
+    const books = load('props/content.ts').createContentManager((m) => sent.push(m), { canManage })
+    books.handleMsg({ type: 'props', catalog })
+    books.show(prop.id)
+    const request = sent.at(-1)
+    assert.equal(request.command.operation, 'detail')
+    books.handleMsg({
+      type: 'prop_result',
+      request_id: request.request_id,
+      ok: true,
+      preview: {
+        id: prop.id,
+        locale: prop.locale,
+        versions: [],
+        withdrawn: false,
+        content: {
+          kind: 'bulletin',
+          author: '作者',
+          title: '告示',
+          text: '正在阅读',
+          origin: { kind: 'player' },
+          version: 1,
+        },
+      },
+    })
+    assert.equal(books.el.querySelector('.content-body').textContent, '正在阅读')
+    assert.equal(buttons(books.el).includes('修订公告'), canManage)
+    assert.equal(buttons(books.el).includes('撤下公告'), canManage)
+    assert.deepEqual(
+      {
+        mapManagement,
+        placing: Boolean(props.placing),
+        fullPage,
+        removal,
+        write: buttons(books.el).includes('新写一本书'),
+        post: buttons(books.el).includes('张贴公告'),
+      },
+      {
+        mapManagement: canManage,
+        placing: canManage,
+        fullPage: canManage,
+        removal: canManage,
+        write: canManage,
+        post: canManage,
+      }
+    )
+    if (!canManage) assert.equal(body.querySelector('.prop-card').hidden, false)
+  }
+})
+
+test('多人管理员与房主首次进入普通小镇可直接填写世界观，预制小镇保留开局入口', () => {
+  // 管理服务对管理员、房主都返回 canManage，开局只依赖这个本镇权限。
+  for (const ordinary of [true, false]) {
+    const p = page(undefined, undefined, [], undefined, undefined, ordinary, {
+      multiplayer: true,
+      canManage: true,
+    })
+    try {
+      p.connect()
+      p.deliver({
+        type: 'world_settings',
+        state: { world_id: 'first', revision: 0, ready: false, worldview: '' },
+      })
+      assert.equal(p.body.querySelector('#world-setup').open, ordinary)
+      assert.equal(p.firstRuns(), ordinary ? 0 : 1)
+      assert.equal(p.guide.isOpen(), false)
+      assert.ok(p.sent.every((m) => m.type !== 'get_model_config'))
+    } finally {
+      p.close()
+    }
+  }
+})
+
 test('普通向导完成、跳过和保存中重置都恢复入口，同世界重连保留当前步骤', async () => {
   const p = page(undefined, undefined, [], undefined, undefined, true)
   const settings = (world_id, ready = false) => ({
     type: 'world_settings',
     state: { world_id, revision: 0, ready, worldview: '' },
   })
   const existing = (world_id) =>
     p.deliver({
       type: 'population',
       population: { world_id, residents: [{ id: `${world_id}-resident` }], homes: [] },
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
