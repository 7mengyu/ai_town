# T4.2 fix round 1
Base: 999fc58103da27a4f8867ac762f261c6a692d856
Head: a7b920de66139976b48a6a1d8c4fac6876655f61
a7b920de 修复同拍查询导致玩家名单残留
 src/crates/host/src/main.rs          |   2 +-
 src/crates/host/src/runtime.rs       |  21 +++--
 src/crates/host/src/runtime/tests.rs | 143 +++++++++++++++++++++++++++++++++++
 3 files changed, 158 insertions(+), 8 deletions(-)
diff --git a/src/crates/host/src/main.rs b/src/crates/host/src/main.rs
index 464466c7..f06b1cf8 100644
--- a/src/crates/host/src/main.rs
+++ b/src/crates/host/src/main.rs
@@ -246,21 +246,21 @@ fn build_runtime(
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
-        published_players: Vec::new(),
+        published_players: Some(Vec::new()),
         multiplayer: args.player_token_key.is_some(),
     })
 }
 
 /// 按存档恢复村民会话；上次退出时玩家附身的村民交还给 AI。
 fn start_driver(
     world: &mut World,
     population: &Population,
     world_settings: &WorldSettings,
     args: &Args,
diff --git a/src/crates/host/src/runtime.rs b/src/crates/host/src/runtime.rs
index d8d014d0..9266c49b 100644
--- a/src/crates/host/src/runtime.rs
+++ b/src/crates/host/src/runtime.rs
@@ -1,13 +1,16 @@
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
@@ -40,22 +43,22 @@ pub(crate) struct Runtime {
     /// 上一次存盘是否失败；只在状态变化时写日志，避免每秒刷屏。
     pub save_failed: bool,
     /// 录像：广播都过它一遍（见 host::recording）；和网络层共用一份
     pub tape: host::recording::Tape,
     /// 开新一卷录像要的小镇目录与地图；世界不存档时为空
     pub reels: Option<crate::recording_commands::ReelSource>,
     /// 各连接在看哪位村民的角色卡细节（见 resident_detail.rs）
     pub watchers: crate::resident_detail::Watchers,
     /// 连接编号 -> 玩家身份（由 player token 握手时绑定）
     pub(crate) connection_players: BTreeMap<u64, PlayerIdentity>,
-    /// 上次广播的在线玩家，名单变化时才推送。
-    pub(crate) published_players: Vec<PlayerView>,
+    /// 上次广播的在线玩家。查询回了不同名单时设成 None，拍末再广播最终名单。
+    pub(crate) published_players: Option<Vec<PlayerView>>,
     /// 多人联机：host 配了玩家 token 密钥；玩家连接不能直接改角色库或新建居民
     pub multiplayer: bool,
 }
 
 /// 一条消息发给谁。
 #[derive(Debug, Clone, Copy, PartialEq, Eq)]
 pub(crate) enum To {
     /// 发出命令的连接：命令的回执、查询结果与错误。
     Sender,
     /// 所有连接：命令改动后的世界与设定状态。
@@ -351,23 +354,27 @@ impl Runtime {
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
-            GetPlayers => Outcome::reply(ServerMsg::Players {
-                players: self.players_view(),
-            }),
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
@@ -716,22 +723,22 @@ impl Runtime {
             eprintln!("[host] {error}");
         }
         if inventory_before != self.world.inventory().revision() {
             broadcast(clients, &self.props_message());
         }
         broadcast_roster(clients, &self.avatar_control, &self.roster());
         self.publish_details(clients);
         self.avatar_publish(clients);
         if self.multiplayer {
             let players = self.players_view();
-            if players != self.published_players {
-                self.published_players.clone_from(&players);
+            if self.published_players.as_ref() != Some(&players) {
+                self.published_players = Some(players.clone());
                 broadcast(clients, &ServerMsg::Players { players });
             }
         }
         self.report_tape(clients);
     }
 
     /// 这一拍的推进速度。平时按正常速度走，走路、交谈都看得清；只有大家都在做一件还要好一阵的事
     /// （都睡了、都在干活）时才快进：每拍加快一点，最多每秒一小时，离最近一个人做完越近越慢，
     /// 到点时正好回到正常速度，接着出门的人不会一闪而过。
     /// 有人要做决定、玩家在控制化身或有人倒下时不快进，回复也就不会因为世界跑得太快而过时；
diff --git a/src/crates/host/src/runtime/tests.rs b/src/crates/host/src/runtime/tests.rs
new file mode 100644
index 00000000..6a8f23c9
--- /dev/null
+++ b/src/crates/host/src/runtime/tests.rs
@@ -0,0 +1,143 @@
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
+    let (clients, events, port) = network::listen(
+        "127.0.0.1",
+        0,
+        None,
+        None,
+        Some(KEY.into()),
+        runtime.tape.clone(),
+    )
+    .unwrap();
+    let token = player_token::sign(KEY, "alpha", "玩家_甲", u64::MAX).unwrap();
+    let mut player = connect(port, &format!("?player={token}"));
+    let mut spectator = connect(port, "");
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
+    assert_eq!(pushes, [json!({"type":"players","players":[]})]);
+}
