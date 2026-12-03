# 最终修复与文档一致性输入
Base: 69a92845107f8e1658571b412f828e8f5cb12492
Head: d294a3be320876847f5db22d8b22044f892d498d
d294a3be 修复多人角色隐私、局域网控制与共享世界运行边界
 src/README.md                                      |  18 +--
 src/crates/host/src/avatar/command.rs              |   3 +
 src/crates/host/src/avatar/mod.rs                  |   4 +
 src/crates/host/src/network.rs                     |   8 +-
 src/crates/host/src/resident_detail.rs             |  20 ++-
 src/crates/host/src/runtime.rs                     |  12 +-
 src/crates/host/src/runtime/tests.rs               |  46 +++++-
 src/crates/host/src/settings.rs                    |  39 ++++-
 src/crates/host/tests/player_token.rs              | 132 +++++++++++++++-
 src/crates/host/tests/visibility.rs                |   2 +-
 src/crates/manager/src/hosts.rs                    |  29 +---
 src/crates/manager/src/lib.rs                      |  45 +-----
 src/crates/manager/src/routes.rs                   |   4 +-
 src/crates/manager/src/storage.rs                  |   9 --
 src/docs/README.md                                 |  14 +-
 src/docs/plans/2026-12-02-multiplayer-town-plan.md |  20 +--
 src/docs/spec/2026-12-02-multiplayer-town-spec.md  |  10 +-
 src/frontend/town-2d/src/replay/source.ts          |   1 -
 src/frontend/town-2d/src/weather.ts                |   3 +-
 src/frontend/town-shared/src/avatar/commands.ts    |   3 +-
 src/frontend/town-shared/src/avatar/controller.ts  |  24 ++-
 src/frontend/town-shared/src/avatar/entry.ts       |  16 +-
 src/frontend/town-shared/src/characters/panel.ts   |  10 +-
 src/frontend/town-shared/src/connection.ts         |  26 +---
 src/frontend/town-shared/src/gameShell.ts          |  11 +-
 src/frontend/town-shared/src/mobile/chrome.ts      |   3 +-
 src/frontend/town-shared/src/shell/panels.ts       |   1 +
 src/frontend/town-shared/src/shell/reconnect.ts    |  31 +---
 src/frontend/town-shared/src/shell/topbar.ts       |   3 +-
 src/frontend/town-shared/src/townApi.ts            |  20 ++-
 src/frontend/town-shared/src/weather/panel.ts      |   3 +-
 .../town-shared/tests/prefab-setup.test.mjs        | 173 +++++++++++++++++++--
 src/scripts/tests/accounts.test.mjs                |  12 +-
 src/scripts/tests/avatar-runtime.test.mjs          |  22 +--
 src/scripts/tests/support.mjs                      |  12 +-
 src/scripts/tests/towns.test.mjs                   |  75 ++-------
 36 files changed, 572 insertions(+), 292 deletions(-)
diff --git a/src/README.md b/src/README.md
index 259e66a8..969ecdca 100644
--- a/src/README.md
+++ b/src/README.md
@@ -175,24 +175,24 @@ _荒岛生存：雷暴天，小岛上的村民待在公园里。_
 ![化身与村民的真实对话](assets/readme/avatar-chat.jpg)
 
 _以上三张为 2026-10-19 在 macOS 的 Chrome 中运行新版源码时截取的画面，使用独立演示存档和本地模型。_
 
 ## 怎么开始
 
-第一次进入小镇，向导会带你选模型、邀请居民、填写世界观，然后开始运行。可以先用自带的小镇和默认居民。
+先登录。管理员生成注册码，玩家注册后凭世界邀请码加入。普通多人镇首次由房主或管理员填写世界观，预制镇按开局设置操作。完成后由房主或管理员点「开始」，其他成员可在等待期间旁观。
 
-- **观察：** 左键拖动平移、滚轮缩放；按住右键左右拖动环绕小镇，上下拖动调整俯角。点击「街景」或「俯视」恢复预设方向。点居民，脚下会冒出「说话」「跟随」「附身」「资料」；鼠标在房子上停一下会掀开屋顶看屋里，点屋顶让它一直开着。空格暂停或继续，没人走动或说话时会自动快进。电脑上点左下角「全部动态」后可以点「贴左」「贴右」，动态贴着窗口边成从顶到底的一整列，地图让到旁边；拖那条边调宽，双击还原，下次打开还是这样摆。
-- **化身：** 点底部正中的「进入化身」（手机点底部入口的「化身」）；点地图走过去，点房子走进门，也可用 WASD 移动、按住 Shift 跑，E 互动，B 打开背包。使用药箱、复苏石这类能给别人用的东西时，在背包里选对谁用。
-- **化身神力：** 点地图左上角的「世界观」，在「规则」里打开后，化身可以复活、治愈、补满身边的人，按 F 或点操作条上的「神力」；也可以在死亡提示卡、村民脚下的按钮和角色卡上点，化身会自己走过去。在场的村民会看到是谁做的。默认关闭。
+- **观察：** 左键拖动平移、滚轮缩放；按住右键左右拖动环绕小镇，上下拖动调整俯角。点击「街景」或「俯视」恢复预设方向。点居民，脚下会冒出「说话」「跟随」「附身」「资料」；鼠标在房子上停一下会掀开屋顶看屋里，点屋顶让它一直开着。房主或管理员可用空格暂停或继续，没人走动或说话时会自动快进。电脑上点左下角「全部动态」后可以点「贴左」「贴右」，动态贴着窗口边成从顶到底的一整列，地图让到旁边；拖那条边调宽，双击还原，下次打开还是这样摆。
+- **进入角色。** 在多人地图点底部角色入口，从角色库新建自己的角色或收回控制，也可点空闲居民的「附身」。电脑可用 WASD 移动、Shift 跑、E 互动、B 打开背包，手机可用摇杆或点地图。
+- **单独运行 host 的单机化身神力。** 点地图左上角的「世界观」，在「规则」里打开后，化身可以复活、治愈、补满身边的人，按 F 或点操作条上的「神力」；也可以在死亡提示卡、村民脚下的按钮和角色卡上点，化身会自己走过去。在场的村民会看到是谁做的。默认关闭。
 - **结伴同行与约定：** 和居民交谈时点「跟我来」「你带路」（操作条的「告辞」里也有），对方答应就一起走：你带路时步子放慢，他跟在身后；他带路时化身自动跟着走，自己走动就不再跟，操作条上能再打开「自动跟随」。到了地方同行自动结束。交谈里也能约时间地点见面，到点前双方都会收到提醒。居民之间同样会约着一起走、约见面，看得见谁往哪儿去了，到了地方会「查看四周」核实听来的说法。
-- **道具：** 点底部正中的「道具」（手机点底部入口的「道具」）打开道具浮窗，先按地点看镇上有什么，点一件镜头飞过去看它在哪。要放新东西，点地图上亮着的地方或地点头上的「往这里放」：拉近后亮格子能放，指到哪里绿框就落在哪里，放不了的地方会说为什么；点一下定下位置，再点浮窗里要放的东西，指着一件时绿框换成它的大小。可以接着放、撤销刚放的，也能移除已有的。改道具、导出道具包在浮窗底下的「道具库」。
+- **道具：** 点底部正中的「道具」（手机点底部入口的「道具」）打开道具浮窗，先按地点看镇上有什么，点一件镜头飞过去看它在哪。房主或管理员要放新东西，点地图上亮着的地方或地点头上的「往这里放」：拉近后亮格子能放，指到哪里绿框就落在哪里，放不了的地方会说为什么；点一下定下位置，再点浮窗里要放的东西，指着一件时绿框换成它的大小。可以接着放、撤销刚放的，也能移除已有的。改道具、导出道具包在浮窗底下的「道具库」。
 - **玩法：** 选择小镇页里的「大逃杀荒岛」「月影村狼人杀」「三体 · 执剑人之夜」和「霜灯镇 · 风暴前夜」是带玩法的内置小镇：选中后在开局设置里挑人数和规则，点「开始这一局」。大逃杀的潮水四天里收五圈、最后一圈公布时来船；狼人杀由法官主持白天发言投票、夜里各身份行动；执剑人之夜是威慑纪元 62 年选新执剑人的一天，傍晚罗辑说一句、程心和维德演说、选民表态后投票，19:00 交接，交接后水滴来袭，新执剑人十分钟里按或不按；霜灯镇由六名居民共同筹备物资，玩家管理供热和法令，撑过暴风雪，详见下方游玩说明。旁观时地图上会显示对应玩法的状态、倒计时和操作入口。
-- **设置：** 这一局的世界观、规则（村民初来乍到、村民生理、化身神力）和录像开关点地图左上角的「世界观」修改，重置世界也在那里。村民的人设、长相和用哪个模型在他的角色卡里改：点「资料」打开角色卡，翻到「人设」「长相」「模型」页签，村民页每行的「档案」也直达这里。其余入口在右上角的「菜单」里（手机在底部入口最右边，电脑上也可以按 Esc 打开）：居民、设定、消耗、帮助、选择小镇和音乐、音效开关；「设定」管模型服务、默认模型、花费上限、声音和显示，「设定 → 显示」可以改画质、失焦模糊、地图俯角和文字大小。点时钟牌上的天气图可以切换天气。
-- **保存：** 在「菜单」里点「选择小镇」时保存并关闭当前小镇。个人地图、居民、记忆和日志保存在本机用户目录，不会写回仓库。
+- **设置。** 房主和管理员可在「世界观」调整本镇规则、录像或重置世界，点时钟牌上的天气图调整天气。服务器管理员可配置模型服务和居民模型。普通成员可以看公开状态、物品与作品，用当前控制的角色在所在处所的公告栏署名发帖。
+- **保存与关闭。** 返回选镇、关闭页面或手机切到后台后，世界仍按原速度运行，在线模型可能继续计费。房主或管理员可以在选镇页显式关闭自己的镇。存档、居民记忆和录像保存在服务器用户目录。
 - **音乐：** 选镇页和游戏页都有常驻曲名入口，点开播放器可上一首、下一首、从曲库选曲、开关播放并调节音乐音量。手动选曲会循环播放，天气和剧情不会抢曲；点「恢复自动」回到随场景变化的配乐。音量记在当前设备，也能在「设定 → 声音与按键」调整。
-- **多人联机：** 管理员在首页「管理 → 角色库」维护全服角色库，可以一句话让模型生成后再微调保存；玩家登录并加入世界后，在「角色」面板从角色库新建自己的角色。断线或离开后角色由 AI 继续生活，重连后可以收回；角色死亡后尸身留在世界，玩家可以重新新建。管理服务启动的世界都使用角色面板，旧的「邀请 / 村民库」入口不再出现。
+- **多人联机：** 管理员在首页「管理 → 角色库」维护全服角色库，可以一句话让模型生成后再微调保存；玩家登录并加入世界后，在「角色」面板从角色库新建自己的角色。断线或离开后角色由 AI 继续生活，重连后可以收回；角色死亡后尸身留在世界，玩家可以重新新建。管理服务启动的世界都使用角色面板，在线名单显示正在控制居民的玩家昵称和角色名。旁观者可看公开事件与角色动作，个人心声和笔记只对当前在线控制者开放。
 
 ### 霜灯镇 · 风暴前夜
 
 在选择小镇页进入「霜灯镇 · 风暴前夜」。这是参考《Frostpunk》资源取舍设计的独立合作生存玩法，使用单独的环形雪镇：中央霜灯炉、三道同心环路、六条辐射道路，外围煤场、粮站与工坊通过道路连回热源。不会改造或覆盖已有小镇。
 
 #### 开始第一局
@@ -259,13 +259,13 @@ _以上三张为 2026-10-19 在 macOS 的 Chrome 中运行新版源码时截取
 回暖、补粮和改善民心会逐渐降低对应累计值，**不是恢复一瞬间就清零**。结束时还有一次结算：避难所低于 −12°C，或剩余严寒累计达到 60 分钟，仍会判为失温；希望不超过 15% 或不满达到 90%，仍会判为营地离心。
 
 通过以上条件后，若**全员存活且在场、避难所至少 0°C、希望至少 45%、食物至少 2**，获得「暖灯迎来黎明」；否则为「微光中的幸存者」。结局卡显示生还人数、总贡献与希望，可点「收起」，再用「查看结局」打开。
 
 #### 保存、重开与常见问题
 
-- **保存继续：** 建议通过「菜单 → 选择小镇」离开，等待保存并关闭当前世界后，下次选同一座霜灯镇继续。直接关闭浏览器标签只会尽力请求保存与关镇；管理服务和 Ollama 仍需另行停止。
+- **保存继续。** 离开多人霜灯镇后，服务器仍会推进已经开始的世界，也可能继续调用模型。需停止这一局时，由房主或管理员在选镇页关闭该镇。下次打开从存档继续。
 - **重新挑战：** 在选镇页选中霜灯镇，点「重新开始」。确认后会清除这座镇当前一局的居民、记忆和进度，再进入开局设置；想留纪念或备份时，先保留原存档。
 - **居民不移动：** 先确认已开始运行、没有暂停，模型服务可用且居民选择了正确模型；再看值守记录与居民状态。运输要走路，劳动阶段会停留，任务太晚、站点耗尽或材料不足也会被拒绝。模型报错时先暂停并恢复服务，再继续，避免在没有人补给时让游戏时间推进。错误动作仍会校验拒绝，小模型不保证每次决策都成功。
 - **库存没涨：** 要等居民完成劳动并返回炉前交付，途中取消不会获得产出；同时全镇仍在消耗燃料和食物，所以库存净增量可能小于单次运输量。
 - **温度突然变低：** 查看是否换了阶段、燃料耗尽或过载跳闸；补燃料以后记得重新点火。抗寒看「避难所」温度，而不是只看外界温度或暖圈大小。
 - **镜头与音乐：** 右键拖动旋转并调整俯角，「街景 / 俯视」切回预设；景深与边缘雾化沿用原客户端。点常驻曲名打开「小镇电台」，可切歌、选曲和调节音量。手选曲会循环；想听随准备、寒潮、暴风雪和结局变化的配乐，点「恢复自动」。
 
diff --git a/src/crates/host/src/avatar/command.rs b/src/crates/host/src/avatar/command.rs
index 7c3ba183..11c250ab 100644
--- a/src/crates/host/src/avatar/command.rs
+++ b/src/crates/host/src/avatar/command.rs
@@ -360,12 +360,15 @@ impl Runtime {
     fn enter(
         &mut self,
         connection: u64,
         name: &str,
         appearance: &Appearance,
     ) -> Result<(), AvatarFailure> {
+        if self.connection_players.contains_key(&connection) {
+            return Err(AvatarFailure::Rejected("请在角色页选择居民进入小镇".into()));
+        }
         if let Some(holder) = self.avatar_control.holder_of(kernel::avatar::ID) {
             return if holder == connection {
                 Ok(())
             } else {
                 Err(AvatarFailure::Occupied("化身正在另一页面使用".into()))
             };
diff --git a/src/crates/host/src/avatar/mod.rs b/src/crates/host/src/avatar/mod.rs
index 84e77db4..025b39f5 100644
--- a/src/crates/host/src/avatar/mod.rs
+++ b/src/crates/host/src/avatar/mod.rs
@@ -108,12 +108,16 @@ impl Controls {
     /// 角色操作要求本连接此刻持有在线租约。
     pub(crate) fn online_actor_of(&self, connection: u64) -> Option<&str> {
         self.get(connection)
             .filter(|c| c.lease.held_by(connection))
             .map(|c| c.actor.as_str())
     }
+    /// 单机和受信内部读取不受控制租约限制；玩家只能读当前在线持有的居民。
+    pub(crate) fn can_read_private(&self, player: Option<u64>, resident: &str) -> bool {
+        player.is_none_or(|id| self.online_actor_of(id) == Some(resident))
+    }
     pub(super) fn get_mut(&mut self, connection: u64) -> Option<&mut Control> {
         self.map.get_mut(&connection)
     }
     /// 目标被哪个连接控制（含恢复窗口）。
     pub(super) fn holder_of(&self, actor: &str) -> Option<u64> {
         self.map
diff --git a/src/crates/host/src/network.rs b/src/crates/host/src/network.rs
index faf738b5..417d3972 100644
--- a/src/crates/host/src/network.rs
+++ b/src/crates/host/src/network.rs
@@ -32,12 +32,13 @@ const READ_WAIT: Duration = Duration::from_millis(5);
 const HANDSHAKE_WAIT: Duration = Duration::from_secs(5);
 /// 每个连接最多攒这么多条还没交给模拟循环的方向输入（客户端 0.1 秒一条，模拟循环 0.1 秒取一次）。
 const INPUT_QUEUE: usize = 32;
 
 pub(crate) struct Peer {
     sender: SyncSender<String>,
+    player: bool,
     /// 同一个套接字的副本：积压超限时从这里关闭，连接线程的读写随即失败退出。
     socket: TcpStream,
     /// 还没交给模拟循环的方向输入和到达的时刻，按先后排：化身按到达时刻换方向（见 avatar/tick.rs）。
     inputs: Vec<(Instant, ClientMsg)>,
 }
 
@@ -145,12 +146,13 @@ pub(crate) fn listen(
                 };
                 let (tx, rx) = sync_channel::<String>(OUTBOUND_QUEUE);
                 peers.lock().unwrap().insert(
                     id,
                     Peer {
                         sender: tx,
+                        player: player.is_some(),
                         socket,
                         inputs: Vec::new(),
                     },
                 );
                 serve_connection(
                     ws,
@@ -409,13 +411,17 @@ pub(crate) fn broadcast(clients: &Clients, msg: &ServerMsg) {
 pub(crate) fn broadcast_roster(clients: &Clients, controls: &Controls, roster: &ServerMsg) {
     let full_json = encode(roster);
     // 录像记录完整名册，所有人都保留 thought
     clients.tape.record(roster, &full_json);
     // 每条连接收到裁剪后的名册
     clients.peers.lock().unwrap().retain(|id, peer| {
-        let actor = controls.actor_of(*id);
+        let actor = if peer.player {
+            controls.online_actor_of(*id)
+        } else {
+            controls.actor_of(*id)
+        };
         let filtered = filter_roster(roster, actor);
         peer.deliver(*id, encode(&filtered))
     });
 }
 
 /// 裁剪名册的 thought 字段：allowed_actor 为 None 时去掉所有人的 thought；
diff --git a/src/crates/host/src/resident_detail.rs b/src/crates/host/src/resident_detail.rs
index 88283cae..38a9830d 100644
--- a/src/crates/host/src/resident_detail.rs
+++ b/src/crates/host/src/resident_detail.rs
@@ -10,12 +10,13 @@ use std::collections::BTreeMap;
 
 /// 各连接在看谁。不存档；连接断开时清掉，页面重连后自己再说一遍。
 #[derive(Default)]
 pub(crate) struct Watchers(BTreeMap<u64, Watch>);
 
 struct Watch {
+    player: Option<u64>,
     resident: String,
     /// 上次发给这条连接的细节；还没发过是 None，发过「这位没有细节」是 Some(None)。
     sent: Option<Option<ResidentDetailView>>,
 }
 
 impl Watchers {
@@ -25,17 +26,23 @@ impl Watchers {
     }
 }
 
 impl Runtime {
     /// 这条连接改看这一位（重复说同一位会再发一份完整的）；不带编号是不看了。
     /// 镇上没有的编号不记，直接回一份没有细节的。
-    pub(crate) fn watch_resident(&mut self, connection: u64, resident: Option<String>) -> Outcome {
+    pub(crate) fn watch_resident(
+        &mut self,
+        connection: u64,
+        player: Option<u64>,
+        resident: Option<String>,
+    ) -> Outcome {
         self.watchers.forget(connection);
         match resident {
             Some(resident) if self.population.residents.contains_key(&resident) => {
                 let watch = Watch {
+                    player,
                     resident,
                     sent: None,
                 };
                 self.watchers.0.insert(connection, watch);
                 // 第一份由这一拍的 publish_details 发出：命令都在同一拍的推进之前处理
                 Outcome::none()
@@ -48,13 +55,22 @@ impl Runtime {
         }
     }
 
     /// 每拍在名册之后：在看的连接各比一次，和上次发的不一样才发。
     pub(crate) fn publish_details(&mut self, clients: &Clients) {
         for (connection, watch) in &mut self.watchers.0 {
-            let detail = self.driver.runtime.detail(&self.world, &watch.resident);
+            let mut detail = self.driver.runtime.detail(&self.world, &watch.resident);
+            if !self
+                .avatar_control
+                .can_read_private(watch.player, &watch.resident)
+            {
+                if let Some(view) = &mut detail {
+                    view.goals.clear();
+                    view.memories.clear();
+                }
+            }
             if watch.sent.as_ref() == Some(&detail) {
                 continue;
             }
             send_to(
                 clients,
                 *connection,
diff --git a/src/crates/host/src/runtime.rs b/src/crates/host/src/runtime.rs
index 0ad367cb..ec26029c 100644
--- a/src/crates/host/src/runtime.rs
+++ b/src/crates/host/src/runtime.rs
@@ -141,12 +141,15 @@ impl Runtime {
             }
             send_to(clients, connection, message);
         };
         for (to, mut message) in outcome.messages {
             match to {
                 To::Sender => reply(&mut message),
+                To::All if matches!(message, ServerMsg::Roster { .. }) => {
+                    broadcast_roster(clients, &self.avatar_control, &message)
+                }
                 To::All => broadcast(clients, &message),
             }
         }
         if outcome.persist {
             if let Err(error) = self.checkpoint(true) {
                 reply(&mut error_msg(kept_in_memory(&error)));
@@ -461,12 +464,13 @@ impl Runtime {
         msg: ClientMsg,
         connection: u64,
         trusted: bool,
         clients: &Clients,
     ) -> Outcome {
         use ClientMsg::*;
+        let player = (self.multiplayer && !trusted).then_some(connection);
         match msg {
             SetWeather {
                 request_id,
                 expected_revision,
                 mode,
                 kind,
@@ -696,29 +700,29 @@ impl Runtime {
                     api_key,
                 },
                 connection,
                 clients,
             ),
             GetAgentConfig { resident } => self.agent_config(resident.as_deref()),
-            WatchResident { resident } => self.watch_resident(connection, resident),
+            WatchResident { resident } => self.watch_resident(connection, player, resident),
             SetPersona {
                 request_id,
                 resident,
                 text,
             } => self.set_persona(request_id, &resident, text),
-            GetDiary { resident } => self.diary(resident.as_deref()),
+            GetDiary { resident } => self.diary(player, resident.as_deref()),
             GetNotebook {
                 resident,
                 request_id,
                 query,
-            } => self.notebook(resident, request_id, &query),
+            } => self.notebook(player, resident, request_id, &query),
             GetNotebookDetail {
                 resident,
                 request_id,
                 query,
-            } => self.notebook_detail(resident, request_id, &query),
+            } => self.notebook_detail(player, resident, request_id, &query),
             GetAgentLimits => Outcome::reply(self.driver.limits_view(&self.world)),
             GetUsage => Outcome::reply(self.driver.usage_view(&self.world)),
             SetAgentLimits { request_id, limits } => self.set_agent_limits(request_id, limits),
             GetAgentTrace => Outcome::reply(self.agent_trace_msg()),
             SetAgentTrace {
                 request_id,
diff --git a/src/crates/host/src/runtime/tests.rs b/src/crates/host/src/runtime/tests.rs
index 746483f7..fc21268e 100644
--- a/src/crates/host/src/runtime/tests.rs
+++ b/src/crates/host/src/runtime/tests.rs
@@ -60,12 +60,37 @@ fn multiplayer_runtime() -> Runtime {
     let setup = load_map(&app, document.to_string(), &document, &props.catalog).unwrap();
     let mut runtime = build_runtime(&app, &args, setup, props, (&map, &hash)).unwrap();
     runtime.world_settings.worldview = "居民在小镇自由生活。".into();
     runtime
 }
 
+#[test]
+fn public_diary_projection_omits_personal_entries() {
+    let mut runtime = multiplayer_runtime();
+    let id = "synthetic-resident";
+    runtime
+        .world
+        .admit(kernel::population::Admission {
+            id,
+            name: "夹具",
+            home: Some("home_1"),
+            entry: None,
+        })
+        .unwrap();
+    runtime.population = crate::startup::migrate_population(&runtime.world, None, "");
+    runtime
+        .world
+        .note_thought(id, "fixture", "fixture")
+        .unwrap();
+    let output = runtime.diary(Some(7), Some(id));
+    let protocol::ServerMsg::Diary { days, .. } = &output.messages[0].1 else {
+        panic!("夹具应生成日记");
+    };
+    assert_eq!(days[0].thoughts.len(), 0);
+}
+
 fn connect(port: u16, query: &str) -> WebSocket<TcpStream> {
     let addr = ("127.0.0.1", port);
     let stream = TcpStream::connect(addr).unwrap();
     stream.set_read_timeout(Some(WAIT)).unwrap();
     tungstenite::client(format!("ws://127.0.0.1:{port}/{query}"), stream)
         .unwrap()
@@ -119,13 +144,32 @@ fn same_tick_player_list_query_receives_final_empty_list() {
         json!({"type":"avatar","world_id":world_id,"request_id":"enter","command":{
             "kind":"enter","name":"阿甲","appearance":{"marker":"我","color":"#387963"}}}),
     );
     let entered = messages(&mut player)
         .find(|msg| msg["type"] == "avatar_result")
         .unwrap();
-    assert_eq!(entered["ok"], true, "{entered}");
+    assert_eq!(entered["ok"], false, "多人角色入口应引导选择居民");
+    command(
+        &mut runtime,
+        &mut spectator,
+        json!({"type":"join_resident","world_id":world_id,"op_id":"member-fixture","template_id":"tpl_a","template_version":1,"name":"阿甲","home":null}),
+    );
+    let joined = messages(&mut spectator)
+        .find(|msg| msg["type"] == "resident_joined" || msg["type"] == "join_result")
+        .unwrap();
+    assert_eq!(joined["outcome"]["ok"], true, "{joined}");
+    command(
+        &mut runtime,
+        &mut player,
+        json!({"type":"avatar","world_id":world_id,"request_id":"control","command":{
+            "kind":"possess","resident":joined["outcome"]["resident_id"]}}),
+    );
+    let held = messages(&mut player)
+        .find(|msg| msg["type"] == "avatar_result")
+        .unwrap();
+    assert_eq!(held["ok"], true, "{held}");
     command(&mut runtime, &mut spectator, json!({"type":"get_players"}));
     let queried = messages(&mut spectator)
         .find(|msg| msg["type"] == "players")
         .unwrap();
     assert_eq!(
         queried["players"],
diff --git a/src/crates/host/src/settings.rs b/src/crates/host/src/settings.rs
index 36a37fb6..703b5110 100644
--- a/src/crates/host/src/settings.rs
+++ b/src/crates/host/src/settings.rs
@@ -207,26 +207,52 @@ impl Runtime {
     }
 
     pub(crate) fn agent_config(&mut self, resident: Option<&str>) -> Outcome {
         self.read_resident(resident, |rt, id| rt.agent_config_msg(id))
     }
 
-    pub(crate) fn diary(&mut self, resident: Option<&str>) -> Outcome {
-        self.read_resident(resident, |rt, id| ServerMsg::Diary {
-            resident: rt.population.residents[id].name.clone(),
-            days: rt.world.diary(id),
+    pub(crate) fn diary(&mut self, player: Option<u64>, resident: Option<&str>) -> Outcome {
+        self.read_resident(resident, |rt, id| {
+            let mut days = rt.world.diary(id);
+            if !rt.avatar_control.can_read_private(player, id) {
+                for day in &mut days {
+                    day.thoughts.clear();
+                    day.summary = None;
+                }
+            }
+            ServerMsg::Diary {
+                resident: rt.population.residents[id].name.clone(),
+                days,
+            }
         })
     }
 
+    fn notebook_resident(
+        &self,
+        player: Option<u64>,
+        resident: &str,
+    ) -> Result<&host::population::Registration, HostError> {
+        let registration = self.population.find(Some(resident))?;
+        if self
+            .avatar_control
+            .can_read_private(player, &registration.id)
+        {
+            Ok(registration)
+        } else {
+            Err(HostError::Rejected("只能读取当前控制角色的私人笔记".into()))
+        }
+    }
+
     pub(crate) fn notebook(
         &mut self,
+        player: Option<u64>,
         resident: String,
         request_id: String,
         query: &NotebookQuery,
     ) -> Outcome {
-        let result = self.population.find(Some(&resident)).and_then(|r| {
+        let result = self.notebook_resident(player, &resident).and_then(|r| {
             Ok(self
                 .driver
                 .runtime
                 .notebook_view(&self.world, &r.id, query)?)
         });
         let (notebook, error) = match result {
@@ -240,17 +266,18 @@ impl Runtime {
             error,
         })
     }
 
     pub(crate) fn notebook_detail(
         &mut self,
+        player: Option<u64>,
         resident: String,
         request_id: String,
         query: &NotebookDetailQuery,
     ) -> Outcome {
-        let result = self.population.find(Some(&resident)).and_then(|r| {
+        let result = self.notebook_resident(player, &resident).and_then(|r| {
             Ok(self
                 .driver
                 .runtime
                 .notebook_detail(&self.world, &r.id, query)?)
         });
         let (detail, error) = match result {
diff --git a/src/crates/host/tests/player_token.rs b/src/crates/host/tests/player_token.rs
index 8919b701..0529f420 100644
--- a/src/crates/host/tests/player_token.rs
+++ b/src/crates/host/tests/player_token.rs
@@ -194,20 +194,15 @@ fn managed_content_keeps_public_reads_and_posts_bound_to_a_controlled_actor() {
         content(&mut member, detail.clone())["preview"]["content"]["text"],
         "明天见"
     );
     assert_eq!(read_json(&town.save())["world"]["contents"], saved);
     assert_eq!(content(&mut owner, revise)["ok"], true);
 
-    let entered = command(
-        &mut member,
-        &baseline,
-        1,
-        json!({"kind":"enter","name":"小明","appearance":{"marker":"明","color":"#387963"}}),
-    );
-    assert_eq!(entered["ok"], true, "{entered}");
-    let actor = &entered["state"]["actor"];
+    let resident = join_id(&mut internal, "tpl_a");
+    let held = possess(&mut member, &resident);
+    let actor = &held["actor"];
     assert_eq!(actor["locus"]["locale"], "square");
     assert_eq!(
         content(&mut member, other.clone())["ok"],
         false,
         "不可冒用他人署名"
     );
@@ -247,12 +242,133 @@ fn managed_content_keeps_public_reads_and_posts_bound_to_a_controlled_actor() {
         false,
         "离线租约不能贴公告"
     );
     assert_eq!(read_json(&town.save())["world"]["contents"], saved);
 }
 
+#[test]
+fn managed_settings_publish_the_same_private_roster_as_ticks() {
+    let mut town = players_town();
+    let mut internal = town.start();
+    let resident = join_id(&mut internal, "tpl_a");
+    let other = join_id(&mut internal, "tpl_b");
+    town.shutdown();
+    drop(internal);
+    let mut save = read_json(&town.save());
+    let journal = &mut save["world"]["actors"][&resident]["journal"];
+    let thought = json!({"at":0.0,"text":"夹具心声","line":"夹具心声","trigger_info":protocol::TriggerInfo::text("测试")});
+    journal["thought"] = thought.clone();
+    journal["thoughts_today"] = json!([thought]);
+    journal["today"] = json!([{"at":0.0,"text":"走进广场"}]);
+    save["world"]["actors"][&other]["journal"]["thought"] = thought;
+    save["resident_agent"]["runtime"]["sessions"][&resident]["goals"]["g:fixture"] = json!({
+        "id":"g:fixture","title":"夹具目标","condition":{"kind":"action","verb":"去","locale":"square"},
+        "status":"active","next_steps":[],"commitment":"","reason":"夹具理由","created_at":0.0,"updated_at":0.0,"evidence":[]
+    });
+    fs::write(town.save(), serde_json::to_vec(&save).unwrap()).unwrap();
+
+    let mut internal = town.start();
+    let mut owner = connect_with_player(&internal, ALPHA).unwrap();
+    let mut player = connect_with_player(&internal, BETA).unwrap();
+    possess(&mut player, &resident);
+    let settings = reply(
+        &mut owner,
+        json!({"type":"get_world_settings"}),
+        "world_settings",
+    );
+    let result = reply(
+        &mut owner,
+        json!({"type":"set_worldview","request_id":"privacy","world_id":settings["state"]["world_id"],
+        "expected_revision":settings["state"]["revision"],"text":"新的世界观"}),
+        "world_settings_saved",
+    );
+    assert_eq!(result["ok"], true);
+    let roster = until(&mut owner, |m| m["type"] == "roster");
+    assert!(
+        members(&roster).iter().all(|m| m.get("thought").is_none()),
+        "管理回执后的名册应使用旁观视图"
+    );
+    let own = until(&mut player, |m| m["type"] == "roster");
+    let visible: Vec<_> = members(&own)
+        .into_iter()
+        .filter(|m| m.get("thought").is_some())
+        .collect();
+    assert_eq!(visible.len(), 1);
+    assert_eq!(visible[0]["id"], resident);
+    assert_eq!(visible[0]["thought"]["text"], "夹具心声");
+    let diary = json!({"type":"get_diary","resident":"阿甲"});
+    let own_days = reply(&mut player, diary.clone(), "diary");
+    assert_eq!(own_days["days"][0]["thoughts"][0]["text"], "夹具心声");
+    assert_eq!(
+        reply(&mut internal, diary.clone(), "diary")["days"],
+        own_days["days"]
+    );
+    let read = json!({"type":"get_notebook","resident":resident,"request_id":"notebook","query":{"category":"goals"}});
+    let book = reply(&mut player, read.clone(), "notebook");
+    let item = &book["notebook"]["entries"][0];
+    assert_eq!(item["title"], "夹具目标");
+    let read_detail = json!({"type":"get_notebook_detail","resident":resident,"request_id":"detail",
+        "query":{"key": item["key"],"version":item["version"],"section":"text"}});
+    assert!(reply(&mut player, read_detail.clone(), "notebook_detail")["detail"].is_object());
+    send(
+        &mut player,
+        json!({"type":"watch_resident","resident":resident}),
+    );
+    let detail = until(&mut player, |m| m["type"] == "resident_detail");
+    assert_eq!(detail["detail"]["goals"][0]["title"], "夹具目标");
+
+    let public = reply(&mut owner, diary.clone(), "diary");
+    assert_eq!(public["days"][0]["receipts"][0]["text"], "走进广场");
+    assert_eq!(public["days"][0]["thoughts"], json!([]));
+    // 保持页面和订阅打开，等心跳过期；名册、日记、笔记和已发过的详情都跟随在线控制变更。
+    let deadline = Instant::now() + Duration::from_secs(25);
+    let cleared = loop {
+        let frame = until(&mut player, |m| {
+            m["type"] == "resident_detail" || m["type"] == "roster"
+        });
+        if frame["type"] == "resident_detail" && frame["detail"]["goals"] == json!([]) {
+            break frame;
+        }
+        assert!(Instant::now() < deadline, "租约到期应刷新已打开的详情");
+    };
+    assert!(cleared["detail"]["interactions"].is_array());
+    let after = until(&mut player, |m| m["type"] == "roster");
+    assert!(members(&after).iter().all(|m| m.get("thought").is_none()));
+    assert_eq!(reply(&mut player, diary, "diary")["days"], public["days"]);
+    let denied = reply(&mut player, read, "notebook");
+    assert!(denied["notebook"].is_null() && denied["error"].is_string());
+    let denied = reply(&mut player, read_detail, "notebook_detail");
+    assert!(denied["detail"].is_null() && denied["error"].is_string());
+    let reel = reply(
+        &mut internal,
+        json!({"type":"get_recordings"}),
+        "recordings",
+    )["live"]
+        .as_str()
+        .unwrap()
+        .to_owned();
+    town.shutdown();
+    let lines = crate::visibility::reel_lines(&town.save().with_file_name("recordings").join(reel));
+    let key = lines.iter().find(|line| line["k"].is_object()).unwrap();
+    assert_eq!(
+        members(&key["k"])
+            .iter()
+            .filter(|m| m.get("thought").is_some())
+            .count(),
+        2
+    );
+    assert_eq!(
+        lines
+            .iter()
+            .filter(|line| line["m"]["state"]["worldview"] == "新的世界观")
+            .count(),
+        1
+    );
+    assert!(lines.iter().all(|line| line["m"]["type"] != "players"));
+}
+
 #[test]
 fn managed_models_are_admin_only_and_replies_stay_private() {
     let mut town = players_town();
     let internal = town.start();
     let mut owner = connect_with_player(&internal, ALPHA).unwrap();
     let mut admin = connect_player(&internal, KEY, "player-admin");
diff --git a/src/crates/host/tests/visibility.rs b/src/crates/host/tests/visibility.rs
index 55c08cf8..857fcba5 100644
--- a/src/crates/host/tests/visibility.rs
+++ b/src/crates/host/tests/visibility.rs
@@ -202,13 +202,13 @@ fn recording_preserves_full_roster_with_thoughts() {
     );
 
     town.shutdown();
 }
 
 /// 从录像目录读取全部行
-fn reel_lines(dir: &std::path::Path) -> Vec<Value> {
+pub(super) fn reel_lines(dir: &std::path::Path) -> Vec<Value> {
     let mut lines = Vec::new();
     for entry in fs::read_dir(dir).unwrap().flatten() {
         let path = entry.path();
         let name = path.file_name().unwrap().to_string_lossy();
         if !name.ends_with(".jsonl") && !name.ends_with(".jsonl.gz") {
             continue;
diff --git a/src/crates/manager/src/hosts.rs b/src/crates/manager/src/hosts.rs
index acb148c2..8f36d8d9 100644
--- a/src/crates/manager/src/hosts.rs
+++ b/src/crates/manager/src/hosts.rs
@@ -23,14 +23,12 @@ struct Record {
     shutdown_token: String,
     closing: Option<Closing>,
     /// 世界进程实际监听的端口：给浏览器的地址要用它。
     port: u16,
     /// 内部管理连接用的地址（固定 127.0.0.1，带 session）。
     endpoint: String,
-    /// 最近一次有人进这个小镇的时间：跑满了先关最久没进过的
-    used: Instant,
     /// 最近一次打开的凭证：每次打开都换一个，关闭时拿它核对，刷新后旧页面晚到的关闭就不算数
     lease: String,
 }
 
 struct Closing {
     stream: TcpStream,
@@ -94,27 +92,15 @@ impl Hosts {
             .map(|record| alive(&mut record.child))
             .filter(|alive| *alive)
             .count()
             >= self.max_running
     }
 
-    /// 除了 except 之外最久没人进过的运行中小镇
-    pub fn least_recent(&self, except: &str) -> Option<String> {
-        let mut running = self.running.lock().unwrap();
-        running
-            .iter_mut()
-            .filter_map(|(id, record)| {
-                (id.as_str() != except && alive(&mut record.child)).then_some((id, record))
-            })
-            .min_by_key(|(_, record)| record.used)
-            .map(|(id, _)| id.clone())
-    }
-
     /// 打开小镇：已在运行就核对身份后直接返回，否则启动 host 并等它写就绪文件。
     /// 调用方把各次打开排成一个接一个（App::opening），正在启动的小镇不在 running 里，
-    /// 并排着启动的话这里的名额检查拦不住；同一小镇的开关也由调用方串行，跑满时由调用方先腾出位置。
+    /// 并排着启动的话这里的名额检查拦不住；同一小镇的开关也由调用方串行。
     /// `player_id` 是当前登录用户，用于签发玩家专属 token；`host` 是发起请求的 Host 头，
     /// 决定返回给浏览器的世界地址用哪个主机名。
     pub fn open(
         &self,
         storage: &Storage,
         id: &str,
@@ -129,13 +115,12 @@ impl Hosts {
         if let Some((endpoint, port)) = existing {
             let lease = crate::token();
             if let Some(record) = self.running.lock().unwrap().get_mut(id) {
                 if record.closing.is_some() {
                     return Err(ApiError::bad("世界仍在保存关闭，请稍后重试关闭"));
                 }
-                record.used = Instant::now();
                 record.lease = lease.clone();
             }
             verify(&endpoint, id, &map.hash)?;
             let front_endpoint = self.player_endpoint(id, host, port, player)?;
             return info(
                 storage,
@@ -145,16 +130,19 @@ impl Hosts {
                 &endpoint,
                 &front_endpoint,
                 &lease,
             );
         }
         if self.full() {
-            return Err(ApiError::bad(format!(
-                "同时运行的小镇已达 {} 个，请关闭其他小镇",
-                self.max_running
-            )));
+            return Err(ApiError::new(
+                409,
+                format!(
+                    "同时运行的小镇已达 {} 个，请联系房主或管理员关闭一个世界后再试",
+                    self.max_running
+                ),
+            ));
         }
         let dir = storage.town(id)?;
         let ready = dir.join("host-ready.json");
         let token = crate::token();
         let shutdown_token = crate::token();
         let lease = crate::token();
@@ -237,13 +225,12 @@ impl Hosts {
                 _stdin: stdin,
                 shutdown_port,
                 shutdown_token,
                 closing: None,
                 port,
                 endpoint: endpoint.clone(),
-                used: Instant::now(),
                 lease: lease.clone(),
             },
         );
         let opened = verify(&endpoint, id, &map.hash).and_then(|_| {
             info(
                 storage,
diff --git a/src/crates/manager/src/lib.rs b/src/crates/manager/src/lib.rs
index b5d7f985..0b1c13c2 100644
--- a/src/crates/manager/src/lib.rs
+++ b/src/crates/manager/src/lib.rs
@@ -48,13 +48,13 @@ pub struct Options {
     pub stop_on_stdin_close: bool,
     /// TOWN_TRUSTED_PROXY=1 时信任回环来源的 X-Real-IP
     pub trusted_proxy: bool,
 }
 
 const USAGE: &str = "town-manager --root <数据目录> --app <应用数据目录> --web <前端构建目录> \
---host-bin <host> [--port 0] [--ready-file 路径] [--session-secret 口令] [--max-running 1] \
+--host-bin <host> [--port 0] [--ready-file 路径] [--session-secret 口令] [--max-running 数量] \
 [--mock-llm] [--stop-on-stdin-close]";
 
 impl Options {
     pub fn parse(args: impl Iterator<Item = String>) -> Result<Self, String> {
         let mut values: HashMap<String, String> = HashMap::new();
         let mut flags = Vec::new();
@@ -100,14 +100,13 @@ impl Options {
                 })
                 .unwrap_or_default(),
             ready_file: values
                 .get("--ready-file")
                 .map(|p| std::path::absolute(p).unwrap_or_else(|_| PathBuf::from(p))),
             session_secret: values.get("--session-secret").cloned(),
-            // 同时只运行一个小镇：退出就保存关闭，进另一个小镇时先关掉还开着的那个
-            max_running: number("--max-running", 1)?.max(1),
+            max_running: number("--max-running", storage::MAX_WORLDS)?.max(1),
             mock_llm: flags.iter().any(|f| f == "--mock-llm"),
             stop_on_stdin_close: flags.iter().any(|f| f == "--stop-on-stdin-close"),
             trusted_proxy: env_value("TOWN_TRUSTED_PROXY").is_some_and(|v| v == "1"),
         })
     }
 }
@@ -134,61 +133,24 @@ pub struct App {
     characters: characters::Characters,
     /// 用户目录里的应用配置（模型服务、密钥、道具库路径），建镇时读
     config: std::path::PathBuf,
     drafts: creation::Drafts,
     /// 内置模型的下载线程
     downloads: builtin::Downloads,
-    /// 被挤掉的小镇 → 挤掉它的小镇：另一个页面进了别的小镇时，这个页面断线后不自动抢回来
-    displaced: std::sync::Mutex<std::collections::BTreeMap<String, String>>,
     /// 打开小镇一个接一个地办，见 opening()
     opening: Mutex<()>,
     /// 登录失败按 IP 锁定（见 login_guard.rs）
     pub login_guard: login_guard::LoginGuard,
 }
 
 impl App {
     fn stopping(&self) -> bool {
         host::process::stopping()
     }
 
-    /// 要进的小镇没在运行、而同时运行的小镇已经跑满：先保存并关掉最久没人进过的，腾出位置。
-    /// 手机上只跑一个小镇，进另一个就等于换过去，不用玩家自己去关。
-    fn make_room(&self, id: &str) -> Result<(), ApiError> {
-        while !self.hosts.is_running(id) && self.hosts.full() {
-            let Some(oldest) = self.hosts.least_recent(id) else {
-                break;
-            };
-            let _serial = self.town_lock(&oldest);
-            self.hosts.close(&oldest)?;
-            self.displaced
-                .lock()
-                .unwrap()
-                .insert(oldest.clone(), id.to_owned());
-        }
-        self.displaced.lock().unwrap().remove(id);
-        Ok(())
-    }
-
-    /// 页面断线后自动重开（automatic）：这个小镇是被另一个页面进的小镇挤掉的、那个还开着，
-    /// 就不抢回来，告诉页面原因；不然两个页面会来回互相挤。在 opening() 里查，
-    /// 挤掉它的那次打开要是还没办完，会先等它办完。
-    fn refuse_displaced(&self, id: &str, automatic: bool) -> Result<(), ApiError> {
-        let by = self.displaced.lock().unwrap().get(id).cloned();
-        match by {
-            Some(by) if automatic && self.hosts.is_running(&by) => {
-                let name = self.storage.name(&by);
-                Err(ApiError::new(
-                    409,
-                    format!("另一个页面打开了「{name}」，同一时间只能运行一个小镇"),
-                ))
-            }
-            _ => Ok(()),
-        }
-    }
-
-    /// 打开小镇一个接一个地办，查名额、腾位置、启动世界连成一步，办完（成功或失败）才轮到下一个。
+    /// 打开小镇一个接一个地办，查名额、启动世界连成一步，办完（成功或失败）才轮到下一个。
     /// 世界启动要好几秒，这段时间里它还不算在运行：两个小镇同时打开时，要是各办各的，两边都以为
     /// 还有空位，就会超过同时运行的上限。同一个小镇的开关另有 town_lock。
     fn opening(&self) -> MutexGuard<'_, ()> {
         // 守着的没有数据，前一个请求中途出错退出也不影响后面的
         self.opening.lock().unwrap_or_else(|e| e.into_inner())
     }
@@ -335,13 +297,12 @@ fn serve(options: Options, storage: Storage) -> Result<(), String> {
         members,
         library,
         characters,
         config,
         drafts: creation::Drafts::default(),
         downloads: builtin::Downloads::default(),
-        displaced: Default::default(),
         opening: Mutex::new(()),
         login_guard,
     });
     while !host::process::stopping() {
         match listener.accept() {
             Ok((stream, _)) => {
diff --git a/src/crates/manager/src/routes.rs b/src/crates/manager/src/routes.rs
index c6d8f810..8d958db2 100644
--- a/src/crates/manager/src/routes.rs
+++ b/src/crates/manager/src/routes.rs
@@ -277,19 +277,17 @@ fn api(app: &App, req: &Request, rest: &str, get: bool) -> Result<Response, ApiE
         (false, "open") => {
             let user = app.auth.current(req)?;
             // 成员校验放在启动世界之前：没加入的玩家不能把别人的世界开起来
             if !app.members.can_view(id, &user)? {
                 return Err(ApiError::new(403, "需要先加入这个世界"));
             }
-            let automatic = body(req)?["automatic"].as_bool().unwrap_or(false);
+            body(req)?;
             let _opening = app.opening();
             if app.stopping() {
                 return Err(ApiError::new(503, "应用正在退出"));
             }
-            app.refuse_displaced(id, automatic)?;
-            app.make_room(id)?;
             let _serial = app.town_lock(id);
             let mut opened = app.hosts.open(
                 &app.storage,
                 id,
                 &user,
                 req.header("host").unwrap_or_default(),
diff --git a/src/crates/manager/src/storage.rs b/src/crates/manager/src/storage.rs
index 9da4a5b5..bfc98d55 100644
--- a/src/crates/manager/src/storage.rs
+++ b/src/crates/manager/src/storage.rs
@@ -309,21 +309,12 @@ impl Storage {
             .filter(|d| !d.is_empty())
             .map(str::to_owned)
             .unwrap_or_else(|| text("description"));
         (text("name"), description, creation)
     }
 
-    /// 小镇显示的名字；地图读不出时用编号。
-    pub fn name(&self, id: &str) -> String {
-        self.map(id)
-            .map(|map| self.labels(id, &map.document).0)
-            .ok()
-            .filter(|name| !name.is_empty())
-            .unwrap_or_else(|| id.to_owned())
-    }
-
     /// 内置小镇：随应用发的（BUILTIN_TOWNS），和预制玩法的 prefab-<编号>（第一次选中时生成，只能重新开始）
     pub fn can_delete(&self, id: &str) -> bool {
         builtin_map(id).is_none() && !id.starts_with("prefab-")
     }
 
     /// reset：重新开始预制小镇，允许删掉内置的 prefab-<编号>
diff --git a/src/docs/README.md b/src/docs/README.md
index 15ba8715..15d7f0ce 100644
--- a/src/docs/README.md
+++ b/src/docs/README.md
@@ -14,23 +14,27 @@ corepack pnpm preview   # http://127.0.0.1:5174
 ```
 
 开发时用 `corepack pnpm dev`。两种方式都启动 Rust 管理服务 `target/debug/town-manager`（`crates/manager`，安装包里也是它），由它按需启动各小镇的世界进程：dev 另起 Vite 热更新页面，`/api/towns` 由 Vite 代理到管理服务（默认端口 8788）；preview 由管理服务直接发构建好的页面，会检查构建摘要，前端源码变更后需重新构建。改了 Rust 代码要重新 `cargo build` 再重启。`AI_TOWN_HOME` 指定数据目录，`TOWN_MANAGER_PORT` 换管理服务端口，`TOWN_HOST_BINARY` 换世界进程（跑长局用 release 版），`TOWN_MANAGER_BINARY` 换管理服务（在没编 Rust 的工作区里用别处编好的），`TOWN_MOCK_LLM=1` 让世界用固定回复模型。`/api/towns/health` 的 `source` 字段可确认实际运行的工作区。
 
 首次启动前设置管理员：`TOWN_ADMIN_USER`、`TOWN_ADMIN_PASSWORD` 每次启动都会同步管理员，昵称不存在则创建，已存在则更新口令并保持为可用管理员；两个变量都设置才生效，口令不写入日志。还没有任何账号时先设这两个变量，管理员登录后在管理后台生成注册码，玩家凭注册码注册（邀请制）。在后台修改的管理员口令会在下次启动时被环境变量覆盖，要长期生效需同时改环境变量。
 
-局域网联机：管理服务默认只监听本机。让同一局域网的设备访问时，启动前设 `TOWN_BIND=0.0.0.0`、`TOWN_ALLOWED_HOSTS=<IP>:<端口>`，再用 `http://<IP>:<端口>` 打开。`TOWN_ALLOWED_HOSTS` 填浏览器地址栏实际使用的 `<IP>:<端口>`，逗号分隔；本机地址始终允许，`*` 允许任意 Host，只应在明确信任反向代理时使用。preview 的页面和接口都在 5174；dev 的页面在 Vite 端口（默认 5174），管理服务在 `TOWN_MANAGER_PORT`（默认 8788），且 dev 页面默认只监听本机，建议局域网验收用 preview。世界进程会跟着监听局域网，返回给页面的世界地址使用访问时的主机名。需要在系统防火墙放行 5174 以及世界进程的随机端口（按 host 程序放行），不能只放行管理端口，并且只在可信局域网内这样用：页面和世界连接都是明文 HTTP/WebSocket。首次进入新世界要先完成开场设置（世界观）并点开始，之后世界持续运转；再次打开沿用存档速度。
+局域网联机：管理服务默认只监听本机。让同一局域网的设备访问时，启动前设 `TOWN_BIND=0.0.0.0`、`TOWN_ALLOWED_HOSTS=<IP>:<端口>`，再用 `http://<IP>:<端口>` 打开。`TOWN_ALLOWED_HOSTS` 填浏览器地址栏实际使用的 `<IP>:<端口>`，逗号分隔；本机地址始终允许，`*` 允许任意 Host，只应在明确信任反向代理时使用。preview 的页面和接口都在 5174；dev 的页面在 Vite 端口（默认 5174），管理服务在 `TOWN_MANAGER_PORT`（默认 8788），且 dev 页面默认只监听本机，建议局域网验收用 preview。世界进程会跟着监听局域网，返回给页面的世界地址使用访问时的主机名。需要在系统防火墙放行 5174 以及世界进程的随机端口（按 host 程序放行），不能只放行管理端口，并且只在可信局域网内这样用：页面和世界连接都是明文 HTTP/WebSocket。普通新镇由房主或管理员填写世界观，预制镇继续预制开局，然后由房主或管理员点开始，之后世界持续运转；再次打开沿用存档速度。
 
-多人角色：管理员在启动页「管理 → 角色库」维护全服角色库，可以一句话让模型生成后再微调保存；玩家登录并加入世界后，在「角色」面板从角色库新建自己的角色。断线或离开后角色由 AI 继续生活，重连后可以收回；角色死亡后尸身留在世界，玩家可以重新新建。管理服务启动的世界都使用角色面板，旧的「邀请 / 村民库」入口不再出现在多人世界；单独运行 host 的单机路径保持不变。
+多人角色：管理员在启动页「管理 → 角色库」维护全服角色库，可以一句话让模型生成后再微调保存；玩家登录并加入世界后，在「角色」面板从角色库新建自己的角色。断线或离开后角色由 AI 继续生活，重连后可以收回；角色死亡后尸身留在世界，玩家可以重新新建。管理服务启动的世界都使用角色面板，旧的「邀请 / 村民库」入口不再出现在多人世界；在线名单显示持有在线控制权的玩家昵称和角色名。单独运行 host 时仍可进入单机游客化身。多人镇返回列表、关页或手机切后台后继续按原速度运行，可能继续产生模型费用。并发运行槽默认 10 个，可用 `--max-running` 调整。满槽时仍可进入正在运行的镇，新开镇需等房主或管理员在列表显式关闭一座镇。
 
 建镇时生成器（`scripts/mapgen`）在页面的工作线程里运行，管理服务只理解描述、校验成品地图并保存；生成器因此不能依赖 Node 专有接口。
 
 ## 安全
 
 阶段 2 只在可信局域网内验收；公网部署前必须另行完成安全加固与评估。已实现的基础防护：口令用 Argon2id 加盐慢哈希存储；会话用 HttpOnly、SameSite=Lax 的 Cookie；写接口要求自定义请求头并校验 JSON 内容类型，跨站表单带不上；注册码与邀请码随机生成；玩家 token 带签名与过期时间；管理接口在服务端校验管理员或房主身份；阶段 3 的角色库写接口只允许管理员，玩家身份连接不能直接创建居民或修改角色库，受信建角/角色状态查询只接受管理服务内部会话。
 
-登录、注册、加入接口的限流与失败退避，并发连接上限，可信代理下的真实 IP，Host 字符校验都尚未实现，等整体开发完成后统一处理。安全响应头目前只有 `X-Content-Type-Options: nosniff`，缺 `X-Frame-Options` 等。`TOWN_ALLOWED_HOSTS` 是来源校验，不是访问控制。世界进程内的设置、重置（包括会清空共享世界的 `reset_world`）和模型设置没有房主或管理员校验；世界连接只验证玩家 token 的签名与过期，不校验该玩家是否属于这个世界（管理服务所有世界共用一把 `player_token_key`）。因此当前只允许在可信局域网内验收，这些与房主/管理员权限一起推迟到阶段 4 的 T4.3，公网部署前必须修。详细评估与具体方案留到整体开发完成后统一沟通，不在此展开。
+玩家凭据格式为 `玩家ID.昵称UTF8十六进制.稳定镇ID.到期Unix秒.签名`。host 握手和已连接玩家复核账号与本镇成员关系，世界管理写入逐次确认房主或管理员身份，模型配置仅服务器管理员可读写。
+
+同一 IP 连续登录失败 5 次会锁定 99 天，状态写入数据目录。成功登录清零。管理员可用保留的已登录会话在「管理 → 登录锁定」解锁。共享 NAT 用户可能受同一锁定影响。默认使用 TCP 对端地址；仅在可信回环代理覆盖客户端传入的 `X-Real-IP` 并写入真实来源时启用 `TOWN_TRUSTED_PROXY=1`。管理服务重启后需要重新登录。
+
+当前验收限可信局域网。注册和加入的限流、并发连接上限、Host 字符校验及更完整的安全响应头仍待公网加固。目前仅有 `X-Content-Type-Options: nosniff`，Host 白名单只检查访问来源。
 
 ## 内置模型
 
 用村民真实请求微调的小模型，玩家在请村民和「使用模型」里直接选「内置模型」，不填地址和密钥。它只给村民过日子用，一句话建镇和写人设仍走在线模型。模型训练在仓库外进行；这里只放接入代码：llama.cpp 的 `llama-server` 由世界进程按需启动，题面按训练时的模板逐字渲染（`crates/agent/src/builtin.rs`）。
 
 推理程序随安装包带，模型文件不带：发布在魔搭（发布处见 `crates/host/src/application.rs` 的 `BUILTIN_SOURCE`），游戏第一次用时下载到用户数据目录的 `builtin-model/`，之后按 `manifest.json` 自动更新——下载、续传、核对和换上都在 `crates/host/src/builtin_store.rs`，管理服务直接调它。游戏只取格式号（`builtin.rs` 的 `FORMAT`）和自己一样的版本；题面模板、工具定义的写法或推理程序改得旧模型用不了时，把格式号加一。
@@ -78,13 +82,13 @@ node scripts/windows/build-local-launcher.mjs
 ```
 
 构建使用 Windows 自带 .NET Framework 的 C# 编译器；运行需要 Node.js 22.18+、`target/debug/host.exe`、`target/debug/town-manager.exe` 和已安装的前端依赖。双击后隐藏启动 Ollama 与 5174 端口的小镇服务，等待就绪后打开默认浏览器；前端构建过期时自动重新构建。端口被其他项目或不同存档的服务占用时会报错，不会强制终止进程。此入口使用浏览器，不依赖 WebView2。
 
 本机设置位于被忽略的 `.local/windows-launcher.json`，字段为 `ollamaExe`、`modelDir`、`model`、`dataDir`，路径可相对项目根目录。默认从 `%LOCALAPPDATA%\Programs\Ollama` 或 `PATH` 查找已安装的 Ollama，沿用它的模型目录（包括 `OLLAMA_MODELS` 环境变量）；便携安装可用前两个字段指定路径。默认模型名 `qwen3.5:2b`，存档 `.local/run-data`；不会下载模型或修改居民的模型绑定。可用环境变量 `AI_TOWN_NODE` 指定 `node.exe`。
 
-启动日志和状态位于 `.local/launcher/`。开发验收可运行 `AI小镇启动.exe --headless --no-browser`，检查退出码、`status.json` 和服务健康接口。启动器退出后后台服务继续运行；结束游玩时先返回「选择小镇」保存并关闭世界。EXE 是本机源码入口，不能脱离项目目录使用，源码更新后可用上面的命令重新生成。
+启动日志和状态位于 `.local/launcher/`。开发验收可运行 `AI小镇启动.exe --headless --no-browser`，检查退出码、`status.json` 和服务健康接口。启动器退出后后台服务继续运行；结束游玩后，如要停止后台推进和模型调用，请由房主或管理员在选镇页显式关闭世界。EXE 是本机源码入口，不能脱离项目目录使用，源码更新后可用上面的命令重新生成。
 
 ### 完整 Windows 应用包
 
 **Windows 尚未实机测试。以下是构建方式和设计目标，不代表已验证兼容性。启动、WebView2、内置模型、存档和中文路径都仍需 Windows 实机验证。**
 
 可以在 Mac 上交叉编译。应用壳（`windows/`，Rust + WebView2）和 mac 版一样启动管理服务与世界进程，在窗口里打开同一套页面。产物是 zip，解压后双击「AI小镇.exe」，不用安装；目标平台是 64 位 Windows 10、11，画面靠系统的 WebView2 运行时（没有时提示去下载）。数据目录 `%LOCALAPPDATA%\MyAiTown`（可用 `AI_TOWN_HOME` 改），服务日志在它下面的 `logs\`。需要 `rustup target add x86_64-pc-windows-gnu --toolchain 1.88.0` 和 `brew install mingw-w64`。
@@ -110,13 +114,13 @@ console.log({
 ```
 
 隐私策略可能隐藏 renderer 信息；`requestedPowerPreference` 只说明请求值，不证明实际显卡。应结合任务管理器的进程与显卡名称核实，并在真正具有集显和独显的 Windows 电脑上做切换前后的对照。
 
 ## 录像与拍素材
 
-「世界观」面板「规则」下面的录像开关（缺省开）开着时，世界进程把发给页面的名册和事件录进小镇目录的 `recordings/`，每打开一次世界一卷，什么也没发生的卷不留。重演时不开世界、不调模型，同一段拍几遍都一样：
+「世界观」面板「规则」下面的录像开关（缺省开）开着时，世界进程把发给页面的名册和事件录进小镇目录的 `recordings/`。服务器录像保留完整居民名册和心声，逐连接裁剪后的副本、在线玩家名单及私人查询回执不进录像。每打开一次世界一卷，什么也没发生的卷不留。重演时不开世界、不调模型，同一段拍几遍都一样：
 
 ```sh
 node scripts/replay/script.mjs <小镇> --reels                   # 录下的几卷
 node scripts/replay/script.mjs <小镇> --who 林晚 --grep 帮忙     # 读成剧本，找片段
 node scripts/replay/shoot.mjs 镜头单.json --draft               # 小样：1280×720、30 帧
 node scripts/replay/shoot.mjs 镜头单.json                       # 成片：缺省 3840×2160、60 帧
diff --git a/src/docs/plans/2026-12-02-multiplayer-town-plan.md b/src/docs/plans/2026-12-02-multiplayer-town-plan.md
index 71bb138c..ac1403ad 100644
--- a/src/docs/plans/2026-12-02-multiplayer-town-plan.md
+++ b/src/docs/plans/2026-12-02-multiplayer-town-plan.md
@@ -311,13 +311,13 @@ host：
 
 **T2.4 玩家 token 与世界连接**
 
 - 先写测试：host 握手拒绝无效或过期 token；有效 token 绑定玩家 ID。
 - 实现：token 签发与验证、endpoint 生成、前端连接参数。
 - 验收：host 测试、端到端测试。
-- 阶段 2 用 HMAC-SHA256 签发 `玩家.过期时间.签名` 格式的 token，握手验证后绑定玩家 ID。阶段 2 的修订清理了 `Peer.player` 冗余字段和连接映射，完整比较签名字节。T4.2 增加受签名保护的昵称，当前格式为 `玩家.昵称十六进制.过期时间.签名`。
+- 当前玩家凭据使用 HMAC-SHA256 对 `玩家ID.昵称UTF8十六进制.稳定镇ID.到期Unix秒` 签名，最后一段为签名十六进制。host 同时核对账号和本镇成员身份，重置存档不改变镇编号。
 
 **T2.5 监听地址与反向代理**
 
 - 先写测试：监听地址配置生效；本机来源校验可配置为局域网或反向代理来源。
 - 实现：`bind` 可配置、`routes.rs` 的来源校验策略。
 - 交付：局域网访问说明；Nginx 反向代理与 HTTP 明文风险说明留到公网部署时启用。
@@ -326,47 +326,47 @@ host：
 
 **T2.6 容量限制**
 
 - 先写测试：世界总数超过 10 时拒绝创建；单世界超过 6 名玩家时拒绝加入。
 - 实现：管理服务的世界数量检查、单世界玩家上限。
 - 验收：manager 与 host 测试通过。
-- 补充：指派房主同样不能突破单世界 6 人上限。
+- 指派房主同样受单世界 6 人上限约束。并发运行槽默认与有效世界总数上限同为 10，支持 `--max-running` 调小。满槽时新开镇返回冲突，原有运行世界继续；由房主或管理员显式关闭后释放名额。
 
 **T2.7 前端登录与列表过滤**
 
 - 先写测试：未登录访问世界列表被拒；登录后只看到已加入的世界；进入世界校验成员身份。
 - 实现：登录/注册页面、管理后台入口、世界列表按成员过滤、`open` 校验成员、非管理员隐藏建镇入口、去掉进镇前的 `pauseWorld`。
 - 验收：前端测试、typecheck、manager 测试。
-- 补充：管理后台含用户管理、注册码与邀请码入口；列表返回 `owner`、`canManage`、`running`，前端按 `canManage` 显示邀请码、关闭、删除与预制小镇重置。世界面板的设置齿轮和世界内重置不在 `canManage` 范围内，世界内的成员都能打开或调用；WS 连接只校验 token，不校验世界成员，见 3.5。删除用户同时清理成员关系与房主身份，该清理不是事务。门禁修复 R1、R1b、R2 进一步补齐房主权限、默认与撤销房主、模型设置仅管理员、世界冷启动不强制暂停，以及恢复控制时校验玩家身份。
+- 管理后台提供用户管理、注册和世界邀请。列表按当前身份返回 `owner`、`canManage`、`running`，世界内管理写入由 host 即时校验。服务器管理员管理模型，房主可管理自己世界的运行和设置。删除账号与成员清理仍有非事务窗口。
 
 ### 3.4 手工验收
 
 1. 首次启动前设 `TOWN_ADMIN_USER`、`TOWN_ADMIN_PASSWORD`，并设 `TOWN_BIND=0.0.0.0`、`TOWN_ALLOWED_HOSTS=<主机局域网IP>:5174`；用管理员账号登录。系统防火墙要放行 5174 和世界进程的随机端口（按 host 程序放行），不能只放行管理端口。
 2. 管理员生成注册码；创建世界（默认房主为管理员，自动生成邀请码）；在管理后台查看邀请码。
 3. 局域网另一台设备用 `http://<主机IP>:5174` 打开（preview），用注册码注册，凭邀请码加入，进入世界。
 4. 非管理员看不到建镇入口，直接调用建镇接口被拒（403）。
-5. 启动器里普通成员看不到邀请码、关闭、删除、预制小镇重置入口，直接调用这些 HTTP 接口被拒（403）；房主（非管理员）可以查看/重置自己世界的邀请码。世界面板的设置与重置不校验房主，见 3.5。
+5. 启动器里普通成员看不到邀请码、关闭、删除、预制小镇重置入口，直接调用这些 HTTP 接口被拒（403）；房主（非管理员）可以查看/重置自己世界的邀请码。世界内设置与重置同样仅对本镇房主和服务器管理员开放。
 6. 管理员重置某玩家口令，玩家用新口令登录。
 7. 同一世界已有 6 名成员（含房主）时，第 7 名玩家加入被拒；服务器世界总数已达 10 个（含 3 个内置小镇）时，再创建新世界被拒。
 8. 管理员撤销某世界房主后 owner 为空、成员仍在；重新指派恢复。
 
 ### 3.5 当前状态
 
 - T2.1-T2.7 已完成并提交（`4117ab56` 到 `b7c01c98`）：T2.1 用户与登录、T2.2 邀请码与成员关系、T2.3 世界创建权限、T2.4 玩家 token、T2.5 监听与来源校验、T2.6 容量限制、T2.7 前端登录与列表过滤。
 - 阶段 2 门禁已执行：只读核对发现的问题由 R1、R1b、R2 修复并提交。T2.1-T2.7 的自动化测试随各任务提交完成；本次只同步文档，未重新执行全量测试，统一手工验收时一并复核。
 - 已确认接受、阶段 2 不修的遗留：
   - T4.3 已为世界设置、开始/暂停和重置补齐即时房主与管理员校验，令牌按本镇成员授权域签发。
   - T4.3 已将全局模型配置与测试、内置模型重启限制为服务器管理员和受信管理连接，配置回执在多人世界中单播。
   - 控制者昵称与玩家列表已由阶段 4 的 T4.2 补齐。
-  - 登录与加入接口限流：公网部署前补。
+  - 注册与加入接口的限流和失败退避仍待公网部署前补齐。
   - 会话不持久化：manager 重启后玩家需重新登录，未完成的控制交还 AI；已接受。
   - 删除用户与成员清理不是事务：账号删除成功后若个别世界清理失败会返回 500，残留成员需手工处理。
   - 全新世界完成开场设置后仍保持暂停：保存世界观或预制开局每一步都会把速度设为 0，需要玩家点左上角的开始；之后世界持续运转，再次打开沿用存档速度。
   - 普通用户的列表经 `joined()` 读取已加入世界的 `members.json`，单个文件损坏时列表失败；管理员路径已容错。
   - 前端没有 DOM 级自动化测试，登录、管理后台、邀请码入口靠手工验收。
-  - 安全加固尚未完成：登录失败按 IP 锁定与可信代理真实 IP 由 T4.6 补；注册/加入的限流与失败退避、并发连接上限、Host 字符校验均未实现，安全响应头目前只有 `nosniff`。这些等整体开发完成后统一沟通与实施；公网部署前必须完成，当前只允许在可信局域网验收。
+  - T4.6 已实现同一 IP 连续失败 5 次锁定 99 天、可信回环代理真实 IP 与管理员会话解锁。注册/加入限流、并发连接上限、Host 字符校验与安全响应头仍需公网部署前加固，目前限可信局域网验收。
 
 ## 4. 阶段 3：新建角色
 
 ### 4.1 目标
 
 管理员维护角色库；玩家可以新建一个角色，角色交给 AI 生活，断线或离开后继续由 AI 驱动；角色死亡后可以重新选择。
@@ -491,40 +491,42 @@ host 与 kernel：
 - 角色选择复用地图与整页切换及紧凑滚动布局。返回按钮与安卓返回键走同一关闭路径。长角色名在正文换行，控制条内的超长姓名显示省略号，给「状态」和「交还 AI」留出空间。
 - 在线玩家名单复用触屏 HUD、纵向滚动、长名字换行和空名单／断线隐藏行为。
 - 验证：整页切换回归和 375 × 667 触屏视口检查。真实手机与用户验收见 5.3。
 
 **T4.5 长期运行**
 
+本轮不执行，以下为保留的测试标准。后续测试由用户自行安排。
+
 - 连续运行 24 小时，多玩家反复进出、断线、重连。
 - 检查存档增长、模型调用量、内存和日志。
 - 验收：无数据损坏，费用在预期内。
 
 **T4.6 登录页与失败锁定**
 
-- 背景：当前登录层在前端启动页里，未登录仍能拿到 `index.html`、`game.html` 与静态资源；登录失败没有限流。用户要求补独立登录页、HTML 服务端拦截，以及同一 IP 连续失败 5 次锁定 99 天。
+- 实施前的背景：当时登录层在前端启动页里，未登录仍能拿到 `index.html`、`game.html` 与静态资源；登录失败没有限流。用户要求补独立登录页、HTML 服务端拦截，以及同一 IP 连续失败 5 次锁定 99 天。
 - 先写测试：未登录访问 `/`、`/index.html`、`/game.html` 返回 302 到 `/login.html` 且带原地址；登录后可访问；已登录访问 `/login.html` 跳回首页；静态资源仍公开。同一 IP 连续 5 次失败后返回 429，此时正确口令也被拒绝；成功登录清零；锁定持久化，重启后仍生效；管理员可查看锁定列表并解锁。
 - 实现：新增独立 `login.html` 构建入口和登录/注册页；manager 的 HTML 路由按登录状态跳转；登录失败按 IP 记录到 `<root>/login-locks.json`（连续失败计数、锁定截止时间），成功登录清零并清理过期记录；锁定期间不执行口令哈希；`Request` 记录 TCP 对端地址，配置 `TOWN_TRUSTED_PROXY=1` 时只信任回环来源的 `X-Real-IP`；管理员 HTTP 接口 `/api/admin/locks` 查看与解锁。
 - 实现：管理后台 `frontend/town-2d/src/launcher/admin.ts` 增加「登录锁定」区：随管理后台加载 `GET /api/admin/locks`，逐行显示 IP、失败次数、锁定截止时间与「解锁」按钮；解锁走 `POST /api/admin/locks/unlock`，成功后刷新列表并提示；没有锁定时显示空提示。非管理员仍由服务端拒绝。
 - 约束：未锁定时仍返回统一的「昵称或口令错误」，不泄露账号是否存在；99 天锁定会连带共享 NAT 用户，先按确认的策略实现，管理员解锁兜底；注册、加入等接口的限流不在本任务范围。
 - 验收：manager 测试、前端测试与 typecheck/build、手工验证未登录跳转、5 次失败锁定和解锁。
 
 ### 5.3 阶段 2–4 统一手工验收清单
 
-用户验收尚未进行。沿用 3.4 和 4.4 的操作，在可信局域网用隔离的测试存档验收。管理员、房主、普通成员各用独立会话，例如 Chrome、Edge 和手机。同一浏览器的普通窗口会共用登录会话。保留一个已登录的管理员会话用于解锁。死亡、重置和锁定都在测试环境操作。T4.5 的 24 小时运行另行讨论。
+用户验收尚未进行。沿用 3.4 和 4.4 的操作，在可信局域网用隔离的测试存档验收。管理员、房主、普通成员各用独立会话，例如 Chrome、Edge 和手机。同一浏览器的普通窗口会共用登录会话。保留一个已登录的管理员会话用于解锁。死亡、重置和锁定都在测试环境操作。本轮不执行 T4.5。后续手工测试由用户自行安排。
 
 1. **账号、邀请与权限。** 验证登录、凭注册码注册、凭邀请加入和小镇列表过滤。让普通成员、房主、管理员分别检查邀请、关闭及管理入口，普通成员越权请求应被拒绝。管理员撤销、重新指派房主后，原房主与新房主重连应得到各自的新权限。复核 3.4 的容量限制。
 2. **角色生命周期。** 管理员生成、编辑并保存模板。玩家在镇内创建、控制、交还及收回角色；关闭页面等过重连窗口，确认 AI 继续接管，重新进入可收回。角色死亡后确认收到提示并可重新选择。
 3. **登录与 IP 锁定。** 未登录直接打开首页和游戏页应跳到登录页，登录后回到原地址。同一 IP 连续输错 5 次后，正确口令也被拒绝；用保留的管理员会话查看并解锁，再确认该 IP 可登录。
 4. **共享世界。** 用不同身份查看在线名单与旁观视图，确认匿名旁观者不入名单、旁观者看不到角色的心里话。房主离开、关闭页面或手机切到后台时，另一名玩家确认世界继续运行，管理员仍可介入。普通成员能在「书与公告」阅读作品，从地图或背包查看道具；公共作品编辑、摆放和移除入口仅对有管理权的用户可见。
 5. **手机操作。** 用手机触屏打开角色页，滑动选择并创建角色，验证收回、交还和返回；用长昵称和长角色名确认角色页与在线名单可读、无横向溢出。展开、收起名单，检查无人控制和断线时隐藏，以及窄屏下权限入口与对应账号一致。
 
 ## 6. 回归与兼容
 
 - 全量 Rust 测试和前端测试在每个阶段结束时必须通过。
 - 旧单玩家存档必须能读取；旧存档读入后没有玩家控制归属，按单机模式继续使用。
-- 录像格式不改；多人录像包含所有广播，属于服务器侧数据。
+- 录像格式不改；多人录像保留完整居民名册与世界事件，在线玩家名单和按连接发送的私人回执不进录像，属于服务器侧数据。
 - 协议样本测试必须覆盖新增消息。
 
 ## 7. 文档一致性校验
 
 最终测试通过后，新开一个子 agent：
 
diff --git a/src/docs/spec/2026-12-02-multiplayer-town-spec.md b/src/docs/spec/2026-12-02-multiplayer-town-spec.md
index c532a421..5a6caec1 100644
--- a/src/docs/spec/2026-12-02-multiplayer-town-spec.md
+++ b/src/docs/spec/2026-12-02-multiplayer-town-spec.md
@@ -135,38 +135,40 @@
 - 玩家与 AI 居民、AI 居民之间继续使用现有交谈机制。
 
 ### 4.6 旁观与可见性
 
 - 没有角色的玩家可以留在世界里旁观。
 - 旁观只能看到地图和公开事件，看不到任何角色的心里话。
-- 可见性按"是否控制角色"区分，由服务端过滤，不能只靠前端隐藏。
+- host 按在线租约裁剪每份居民名册及个人记录。日记执行记录、动作结果和互动可公开，心声、日记自述、笔记、目标和记忆仅供当前控制者读取。服务器录像保留完整名册，在线玩家名单不进录像。
 - 世界地图的「在线玩家」面板显示当前在线并持有控制权的玩家昵称和角色名。host 按玩家 ID 去重。
 - 观战者和管理服务内部连接保持匿名。名单为空时隐藏面板。
 
 ### 4.7 断线与重连
 
 - 断线后立即从名单移除，保留 30 秒重连窗口。窗口内凭恢复凭据接回原角色后重新列出。
 - 超过窗口后，附身的居民和新建角色都交给 AI 接管，继续在世界里生活。
 - 玩家重连后收回控制，需要中断 AI 当前动作并交还控制权。
+- 入镇凭据自然到期时，仍有权限的已登录玩家可续签；登录会话失效返回登录，成员资格撤销则返回选镇。
 - 离线期间角色可能自己作决定、受伤甚至死亡，玩家需要接受这一规则。
 
 ### 4.8 管理权限
 
 - 服务器级管理员：至少一个初始管理员，由部署配置产生，用户名和口令可通过环境变量设置；可以管理用户、重置口令、设置世界的房主。
 - 管理员可以授予或撤销其他用户的管理员身份。
 - 房主由管理员按世界指派，默认是管理员本人；房主是某个世界的管理角色。
-- 房主独占该世界的管理权：开始/暂停世界、修改世界设置、重置世界、删除存档。
+- 该镇房主和启用的服务器管理员可以管理世界，包括开始/暂停世界、修改世界设置、重置世界、删除存档。
 - 角色库为服务器级资源。服务器管理员通过管理后台维护模板，普通房主通过角色面板使用可用模板。
 - 其他玩家只能扮演角色与旁观。
 - 前端对非房主隐藏管理入口，服务端必须独立校验。
+- 运行槽默认 10 个，可调整；满槽时拒绝新开镇，已有世界继续运行。由该镇房主或服务器管理员在列表显式关闭后释放运行槽。
 - 关闭页面、返回列表或将手机切到后台时，多人世界按原速度继续运转。房主离场后保留原指派，管理员仍可介入。
 - 阶段 2 已在管理服务的 HTTP 接口实现房主与管理员校验：关闭、删除世界、预制小镇的重置（自制世界没有重置接口）、查看与重置邀请码、指派与撤销房主；非房主调用返回 403。
 - 世界进程在执行开始、暂停、修改世界设置、重置等管理命令前，读取管理服务原子写入的账号与本镇成员文件。该镇当前房主和启用的服务器管理员可以执行。
 - 世界内读取和保存模型配置、重启内置模型、测试模型连接，仅限服务器管理员和管理服务受信连接。配置回执单独发给请求方，世界设定的非敏感运行状态仍发给所有连接。
 - 阶段 3 已补的边界：多人世界下，带玩家身份的连接不能直接 `JoinResident`、保存/生成/归档角色库；`CreatePlayerCharacter` 与 `GetResidentStatus` 只接受管理服务的受信 session 连接（同时要求配置玩家 token 密钥与会话口令）。角色库的增删改只走管理服务的 `/api/admin/library`，要求服务器管理员。
-- 游戏页依据管理服务返回的 `canManage` 和 `admin` 显示世界设置、开始/暂停以及模型管理入口。多人连接重连时核对握手角色，权限变化后重新打开页面。多人新镇由房主或管理员设置世界观，玩家在角色面板建角。预制小镇沿用预制开局。
+- 游戏页依据管理服务返回的 `canManage` 和 `admin` 显示世界设置、开始/暂停以及模型管理入口。多人连接重连时核对握手角色，权限变化后重新打开页面。多人新镇由房主或管理员设置世界观，玩家在角色面板建角或附身居民，管理服务启动的世界不开放单机游客化身。预制小镇沿用预制开局。
 
 ### 4.9 模型与成本
 
 - 服务器统一配置一套模型密钥，所有 AI 居民和玩家角色共用。
 - 模型费用由服务器管理方承担，玩家不需要自带密钥，房主不需要为成本另外付费。
 - 需要基本的调用量监控或上限，避免无人时调用失控。
@@ -299,13 +301,13 @@ Nginx 反向代理
 - 明文带来的风险：口令、会话令牌和世界内容在公网上可被窃听或篡改。已实现的基础缓解：
   - 口令使用 Argon2id 加盐慢哈希存储，泄露的存档不含明文口令。
   - 会话使用 HttpOnly、SameSite=Lax 的 Cookie，写接口要求自定义请求头，跨站表单带不上。
   - 注册采用邀请制，世界加入需要邀请码，减少暴露面。
 - 登录失败按 IP 连续 5 次锁定 99 天，状态持久化，成功登录清零，管理员可查看并解锁；加入、注册等接口的限流与失败退避仍未实现，公网部署前必须补上。
 - 未登录访问首页、游戏页由服务端重定向到登录页；静态资源与登录页公开，业务数据接口和世界连接要求登录。
-- 反向代理后应设置 `TOWN_TRUSTED_PROXY=1`，且只信任回环来源的 `X-Real-IP`；未配置时按 TCP 对端地址识别来源，代理后所有用户会共用同一 IP，锁定会连带影响。
+- 反向代理后应设置 `TOWN_TRUSTED_PROXY=1`，且代理须覆盖来访者发送的 `X-Real-IP`，manager 只信任回环来源的该头部；未配置时按 TCP 对端地址识别来源，代理后所有用户会共用同一 IP，锁定会连带影响。
 - 锁定 99 天会连带共享 NAT、公司网络或校园网中的其他用户，需要管理员按实际滥用情况解锁；这是已确认的策略取舍。
 - `TOWN_ALLOWED_HOSTS` 的 Host 白名单是来源校验，不是访问控制。
 - 初始管理员口令通过环境变量注入，每次启动同步；口令不写入日志或接口返回。环境变量会长期保留口令，部署脚本和容器配置需要限制访问权限。
 - 由于每次启动会覆盖管理员口令，后台修改管理员口令不是持久操作，部署文档需要写明这一点。
 - 后续获得域名时可以切换到 HTTPS/WSS，不需要改动业务逻辑。
 - 会话使用 HttpOnly Cookie 或等价凭据，WebSocket 握手必须校验。
diff --git a/src/frontend/town-2d/src/replay/source.ts b/src/frontend/town-2d/src/replay/source.ts
index 392e3c37..d7bc2a98 100644
--- a/src/frontend/town-2d/src/replay/source.ts
+++ b/src/frontend/town-2d/src/replay/source.ts
@@ -88,13 +88,12 @@ export function createReplaySource(segments: string[], events: Events) {
           source.seek(start)
         },
         send() {},
         save(_: unknown, receipt: Receipt) {
           receipt(false, '这是录像，改不了世界')
         },
-        resume() {},
         disconnect() {},
       }
     },
   }
   return source
 }
diff --git a/src/frontend/town-2d/src/weather.ts b/src/frontend/town-2d/src/weather.ts
index 939d3678..947c7cd1 100644
--- a/src/frontend/town-2d/src/weather.ts
+++ b/src/frontend/town-2d/src/weather.ts
@@ -1,6 +1,7 @@
+import { newId } from 'town-shared/ids'
 import type { Atlas } from 'town-shared/mapDocument'
 import type { ServerMsg } from 'town-shared/protocol'
 import { el } from 'town-shared/svg'
 import { OUTDOOR_SPACE, roomRect } from './map/grid'
 import { WEATHER_LEVELS } from './map/weatherLevels'
 import {
@@ -45,13 +46,13 @@ export class WeatherLayer {
   constructor(
     private svg: SVGSVGElement,
     atlas: Atlas
   ) {
     const W = atlas.canvas.width,
       H = atlas.canvas.height
-    const id = `weather-mask-${crypto.randomUUID()}`
+    const id = `weather-mask-${newId()}`
     const mask = el('mask', {
       id,
       maskUnits: 'userSpaceOnUse',
       x: -200,
       y: -200,
       width: W + 400,
diff --git a/src/frontend/town-shared/src/avatar/commands.ts b/src/frontend/town-shared/src/avatar/commands.ts
index d749cd81..b986f259 100644
--- a/src/frontend/town-shared/src/avatar/commands.ts
+++ b/src/frontend/town-shared/src/avatar/commands.ts
@@ -1,6 +1,7 @@
+import { nextRequestId } from '../ids'
 import type { ClientMsg } from '../protocol'
 import type { AvatarCommand, AvatarState } from './types'
 /** One connection owns request receipts, timeout and mutation admission. */
 export function createAvatarCommands({
   context,
   nextSequence,
@@ -29,13 +30,13 @@ export function createAvatarCommands({
     const mutation = !['view', 'heartbeat'].includes(command.kind)
     if (mutation && pendingMutation) return false
     if (mutation) {
       stopMoving()
       pendingMutation = true
     }
-    const request_id = crypto.randomUUID()
+    const request_id = nextRequestId()
     const result = new Promise<boolean>((finish) => {
       const timer = window.setTimeout(() => {
         pending.delete(request_id)
         showToast('尚未收到结果，请先检查连接；不会自动重复执行。', true)
         finish(false)
       }, 8000)
diff --git a/src/frontend/town-shared/src/avatar/controller.ts b/src/frontend/town-shared/src/avatar/controller.ts
index ba025e98..f49fba23 100644
--- a/src/frontend/town-shared/src/avatar/controller.ts
+++ b/src/frontend/town-shared/src/avatar/controller.ts
@@ -41,12 +41,13 @@ export interface AvatarDeps {
   /** 游戏界面打开化身面板时收起右栏的居民卡 */
   collapseInfo: () => void
   /** 面板里「查看消耗」「设定」等链接 */
   openUsage: () => void
   canManage: boolean
   admin: boolean
+  openCharacters?: () => void
   openSettings?: () => void
   /** 全镇暂停时操作条上的修复按钮，和地图上的提示卡同一个动作 */
   fixHold: (fix: HoldFix, provider: string) => void
   /** 本页扮演的玩家：URL 参数 player，缺省 local；租约令牌按它分开 */
   player: string
 }
@@ -484,13 +485,14 @@ class AvatarController {
     return true
   }
 
   openDialog() {
     // 多控制者：别的页面在控制不影响本页进入，冲突由服务端回执说明
     if (!this.online) return
-    this.ui.entry.open(this.state?.actor)
+    if (this.deps.openCharacters) this.deps.openCharacters()
+    else this.ui.entry.open(this.state?.actor)
   }
 
   private closeDialog() {
     this.ui.entry.close()
     this.pendingTalk = null
     this.pendingMiracle = null
@@ -512,18 +514,15 @@ class AvatarController {
       return false
     }
     if (state && !state.supported) {
       ui.showToast('后端尚未开放这张地图的接管能力', true)
       return false
     }
-    // 名册说这个村民被别的页面控制：不再发命令，直接说明
-    if (this.claimOf(resident) === 'other') {
-      ui.showToast('该村民由其他玩家控制', true)
+    // 已知被占用时先保留自己的控制，服务端回执给出当前控制者昵称。
+    if (state?.controlled && this.claimOf(resident) !== 'other' && !(await this.leave()))
       return false
-    }
-    if (this.state?.controlled && !(await this.leave())) return false
     return this.execute({ kind: 'possess', resident })
   }
 
   select(kind: 'chat' | 'bag', id?: string) {
     if (!this.owned()) return false
     // 点了谁，E 就对准谁：走近后身边先出现的往往是道具
@@ -543,12 +542,16 @@ class AvatarController {
   }
 
   /** 进入化身：来过的直接回到上次的位置，第一次先选样子。进不去（断线、地图不支持）返回 false */
   private enterFirst() {
     const { state } = this
     if (!this.online || !this.map.avatarSupported || !state?.supported) return false
+    if (this.deps.openCharacters) {
+      this.deps.openCharacters()
+      return false
+    }
     const actor = state.actor
     if (actor)
       void this.execute({
         kind: 'enter',
         name: actor.name,
         appearance: { marker: '我', color: actor.appearance.color },
@@ -560,12 +563,13 @@ class AvatarController {
   /** 神力的入口（地图上的钮、角色卡、死亡卡）该不该出现：世界开着神力，这张地图能用化身，
    *  没在附身（附身就是那个村民，村民不会神力） */
   miracleReady() {
     const s = this.state
     return (
       this.online &&
+      !this.deps.openCharacters &&
       this.miraclesOn &&
       !!this.map.avatarSupported &&
       !!s?.supported &&
       s.mode !== 'possession'
     )
   }
@@ -736,13 +740,19 @@ class AvatarController {
     const controlled = controlling
     map.setAvatarState?.(state ? { ...state, controlled } : null)
     map.setAvatarActive?.(controlling)
     // 手机布局据此收起底部入口和最新事件那一行
     document.documentElement.classList.toggle('avatar-controlling', controlling)
     const online = this.online
-    ui.entry.render({ supported: !ui.root.hidden, controlling, online, actor: a })
+    ui.entry.render({
+      managed: !!this.deps.openCharacters,
+      supported: !ui.root.hidden,
+      controlling,
+      online,
+      actor: a,
+    })
     ui.hud.hidden = !controlling
     if (this.deps.game) document.body.classList.toggle('player-mode', controlling)
     if (!controlling) ui.menu.hidden = true
     ui.miracleBtn.hidden = !controlling || !state?.miracles
     if (ui.miracleBtn.hidden) ui.miracles.hidden = true
     if (controlling) {
diff --git a/src/frontend/town-shared/src/avatar/entry.ts b/src/frontend/town-shared/src/avatar/entry.ts
index 2f3e4633..75dbfd28 100644
--- a/src/frontend/town-shared/src/avatar/entry.ts
+++ b/src/frontend/town-shared/src/avatar/entry.ts
@@ -155,28 +155,34 @@ export function createAvatarEntry(
       }
     },
     /** 入口按钮跟着控制与连接状态变；进入控制后对话框自动关掉。
      *  supported：这个世界开放了化身控制。别的页面控制着角色不再禁用这里：
      *  多控制者各进各的，冲突由服务端回执说明。 */
     render(view: {
+      managed: boolean
       supported: boolean
       controlling: boolean
       online: boolean
       actor?: Actor | null
     }) {
       if (view.controlling && !backdrop.hidden) backdrop.hidden = true
       // 格子不在化身界面里（在底部那一排），这个世界不开放化身时自己藏起来
       pill.pill.hidden = !view.supported || view.controlling || !backdrop.hidden
       pill.pill.disabled = !view.online
       pill.text.textContent = !view.online
         ? '等小镇连上…'
-        : view.actor
-          ? '继续化身'
-          : '进入化身'
-      pill.pill.title =
-        view.actor && view.online ? `回到小镇，继续扮演${view.actor.name}` : ENTRY_TITLE
+        : view.managed
+          ? '选择角色'
+          : view.actor
+            ? '继续化身'
+            : '进入化身'
+      pill.pill.title = view.managed
+        ? '选择或收回自己的角色'
+        : view.actor && view.online
+          ? `回到小镇，继续扮演${view.actor.name}`
+          : ENTRY_TITLE
       const next = view.supported && !pill.pill.disabled
       if (next !== available) {
         available = next
         for (const listener of listeners) listener(next)
       }
       choice.paintDot(pill.dot, view.actor?.appearance.color ?? picker.value)
diff --git a/src/frontend/town-shared/src/characters/panel.ts b/src/frontend/town-shared/src/characters/panel.ts
index 815808aa..776ddd7b 100644
--- a/src/frontend/town-shared/src/characters/panel.ts
+++ b/src/frontend/town-shared/src/characters/panel.ts
@@ -51,17 +51,18 @@ export function initCharactersPanel(deps: CharactersDeps) {
   let binding: CharacterBinding | null = null
   let previous: CharacterBinding | null = null
   let templates: PlayerTemplate[] = []
   let life = new Map<string, string | undefined>()
   let deadRefreshed: string | null = null
   let loading = false
+  let opening = 0
   let busy = false
   let status = { text: '', bad: false }
 
   async function load() {
-    if (loading) return
+    if (loading || busy) return
     loading = true
     status = { text: '读取角色中…', bad: false }
     render()
     try {
       const result = await charactersRequest<CharacterOptions>(
         `/api/towns/${encodeURIComponent(deps.town)}/characters`
@@ -77,12 +78,13 @@ export function initCharactersPanel(deps: CharactersDeps) {
       render()
     }
   }
 
   async function create(template: PlayerTemplate) {
     if (busy) return
+    const started = opening
     busy = true
     status = { text: '正在创建角色…', bad: false }
     render()
     try {
       const result = await charactersRequest<{ binding: CharacterBinding }>(
         `/api/towns/${encodeURIComponent(deps.town)}/characters`,
@@ -91,14 +93,13 @@ export function initCharactersPanel(deps: CharactersDeps) {
       binding = result.binding
       previous = result.binding
       deadRefreshed = null
       const controlled = await deps.avatar.possess(result.binding.resident_id)
       if (controlled) {
         status = { text: '', bad: false }
-        busy = false
-        close()
+        if (opening === started) close()
         return
       }
       status = { text: '角色建好了，但没能收回控制；请点「收回角色」再试', bad: true }
     } catch (error) {
       status = { text: errorText(error), bad: true }
     } finally {
@@ -134,13 +135,13 @@ export function initCharactersPanel(deps: CharactersDeps) {
       el('strong', template.name)
     )
     card.append(head, el('p', template.intro))
     if (template.tags.length) card.append(el('p', template.tags.join(' · '), 'dim'))
     const actions = el('div', '', 'row')
     const go = button('新建角色', () => void create(template), 'primary')
-    go.disabled = busy
+    go.disabled = busy || loading
     actions.append(go)
     card.append(actions)
     return card
   }
 
   function render() {
@@ -224,12 +225,13 @@ export function initCharactersPanel(deps: CharactersDeps) {
     },
   }
 
   return {
     panel,
     open() {
+      opening++
       deps.onOverlayOpen?.()
       lifecycle.open()
     },
     close,
     isOpen: lifecycle.isOpen,
   }
diff --git a/src/frontend/town-shared/src/connection.ts b/src/frontend/town-shared/src/connection.ts
index e4122fa3..0a647916 100644
--- a/src/frontend/town-shared/src/connection.ts
+++ b/src/frontend/town-shared/src/connection.ts
@@ -1,9 +1,9 @@
 import type { ClientMsg, ServerMsg } from './protocol'
 import { newId } from './ids'
-import { TownDisplaced } from './townApi'
+import { TownRequestError } from './townApi'
 
 /** 保存结果：成功与否和说明 */
 export type Receipt = (ok: boolean, message: string) => void
 /** 联合类型逐个去掉字段 */
 type DistributiveOmit<T, K extends PropertyKey> = T extends unknown ? Omit<T, K> : never
 /** 回执是 agent_saved、config_saved 或 resident_appearance_saved 的命令（调身体也回 agent_saved）；请求编号由连接填写 */
@@ -28,23 +28,22 @@ export interface ConnectionEvents {
   message(msg: ServerMsg): void
   connected(recovered: boolean): void
   /** 连着的时候断了；之后重连不上不再重复通知 */
   disconnected(): void
   /** 连不上，正在请管理服务重新打开小镇 */
   reopening?(): void
-  /** 这个小镇被另一个页面进的小镇挤掉了：不再自动重连，等玩家决定（resume 接着连） */
-  displaced?(message: string): void
+  /** 会话失效、已无成员资格或运行槽满，等待玩家重新选择。 */
+  unavailable?(status: number, message: string): void
   local(text: string, warning?: boolean): void
 }
 
 /** 外壳要的连接：WebSocket 那个（createConnection），重演录像时换成录像（town-2d 的 replay/source.ts） */
 export interface GameConnection {
   connect(): void
   send(command: ClientMsg): void
   save(command: SaveCommand, receipt: Receipt): void
-  resume(next: string): void
   disconnect(): void
 }
 
 /** 断线时还没有回执的保存：服务器可能已经处理，也可能没有收到 */
 const UNCONFIRMED = '小镇的连接断了，没收到保存结果；连上后请确认是否已保存'
 /** 连续连不上这么多次，就当世界进程已经不在了 */
@@ -65,14 +64,12 @@ export function createConnection(
   let endpoint = url
   let ws: WebSocket | null = null
   let hadClose = false
   let online = false
   let failures = 0
   let stopped = false
-  /** 被另一个页面挤掉后停着，等玩家点「回到这个小镇」 */
-  let paused = false
   let verified = !identity
   let reconnectTimer: ReturnType<typeof setTimeout> | undefined
   const pending = new Map<string, Receipt>()
   const isOpen = () => verified && ws !== null && ws.readyState === WebSocket.OPEN
   const send = (command: ClientMsg) => {
     if (ws && isOpen()) ws.send(JSON.stringify(command))
@@ -113,27 +110,28 @@ export function createConnection(
     online = true
     failures = 0
     events.connected(hadClose)
     hadClose = false
   }
   function retry() {
-    if (stopped || paused) return
+    if (stopped) return
     failures++
     if (!reopen || failures % REOPEN_AFTER !== 0) {
       reconnectTimer = setTimeout(connect, 2000)
       return
     }
     events.reopening?.()
     reopen()
       .then((next) => (endpoint = next))
       .then(
         () => (reconnectTimer = setTimeout(connect, 1000)),
         (error) => {
-          if (error instanceof TownDisplaced) {
-            paused = true
-            events.displaced?.(error.message)
+          if (stopped) return
+          if (error instanceof TownRequestError && [401, 403, 409].includes(error.status)) {
+            stopped = true
+            events.unavailable?.(error.status, error.message)
             return
           }
           // 管理服务也没回应：过一会儿接着试
           reconnectTimer = setTimeout(connect, 1000)
         }
       )
@@ -188,20 +186,12 @@ export function createConnection(
   }
 
   return {
     connect,
     send,
     save,
-    /** 被挤掉后玩家选了回来：用新的地址接着连 */
-    resume(next: string) {
-      paused = false
-      failures = 0
-      endpoint = next
-      clearTimeout(reconnectTimer)
-      connect()
-    },
     disconnect() {
       stopped = true
       clearTimeout(reconnectTimer)
       failPending()
       if (ws) {
         ws.onopen = null
diff --git a/src/frontend/town-shared/src/gameShell.ts b/src/frontend/town-shared/src/gameShell.ts
index 6b4e36b0..78014714 100644
--- a/src/frontend/town-shared/src/gameShell.ts
+++ b/src/frontend/town-shared/src/gameShell.ts
@@ -78,21 +78,13 @@ export function startGameShell(
       showConnection(false)
       reconnect.lost()
       events.pushLocal('小镇的连接断了，正在重新连接')
       panels.registry.disconnected()
     },
     reopening: () => reconnect.reopening(),
-    // 另一个页面进了别的小镇：说清原因，玩家点「回到这个小镇」才重新打开（会挤掉那边）
-    displaced: (message) =>
-      reconnect.displaced(message, async () => {
-        const entry = await reopenTown(selectedMap.id, false)
-        if (entry.mapHash !== selectedMap.mapHash) throw new Error('地图已变化')
-        selectedMap.endpoint = entry.endpoint
-        selectedMap.lease = entry.lease
-        connection.resume(entry.endpoint)
-      }),
+    unavailable: reconnect.unavailable,
     local: (text, warning) => events.pushLocal(text, warning),
   }
   // 重演录像时不连世界，连接换成录像（town-2d 的 replay/）
   const multiplayer = isMultiplayerEndpoint(selectedMap.endpoint)
   const admin = !multiplayer || selectedMap.admin === true
   const canManage = !multiplayer || admin || selectedMap.canManage === true
@@ -211,12 +203,13 @@ export function startGameShell(
     openResidents: panels.open.residents,
     help: { openGuide: multiplayer ? undefined : () => guide.open(), resetTips },
     onOpen: () => panels.avatar.stopMoving(),
   })
   const back = installBack(panels)
   const chrome = installMobileChrome({
+    multiplayer,
     speeds: panels.speeds,
     worldReady: () =>
       !multiplayer && panels.worldSettings.online() && !!panels.worldSettings.state()?.ready,
     events,
     infoPanel: panels.infoPanel,
     chatHistory: panels.chatHistory,
diff --git a/src/frontend/town-shared/src/mobile/chrome.ts b/src/frontend/town-shared/src/mobile/chrome.ts
index 421bdb7a..8a53d961 100644
--- a/src/frontend/town-shared/src/mobile/chrome.ts
+++ b/src/frontend/town-shared/src/mobile/chrome.ts
@@ -9,12 +9,13 @@ import { pixelIcon, type PixelName } from '../game/pixel'
 import { isCompact, onBack, onLifecycle } from '../platform'
 import type { SpeedBar } from '../shell/topbar'
 import { bottomSheet, type Snap } from './sheet'
 import './style.css'
 
 interface ChromeDeps {
+  multiplayer: boolean
   speeds: SpeedBar
   /** 世界观已设好、连接正常：切回前台时才恢复速度 */
   worldReady: () => boolean
   events: EventsHandle
   infoPanel: {
     collapse(): void
@@ -71,13 +72,13 @@ export function installMobileChrome(d: ChromeDeps) {
     else {
       d.infoPanel.collapse()
       d.events.expand()
     }
     syncDock()
   })
-  const avatarBtn = entry('avatar', 'avatar', '化身', () => {
+  const avatarBtn = entry('avatar', 'avatar', d.multiplayer ? '选角' : '化身', () => {
     closePopover()
     // 进入对话框在地图中间，先收起压在它上面的村民卡和事件列表
     d.infoPanel.collapse()
     d.events.collapse()
     syncDock()
     d.avatar.openEntry()
diff --git a/src/frontend/town-shared/src/shell/panels.ts b/src/frontend/town-shared/src/shell/panels.ts
index 83dae2fc..f2548590 100644
--- a/src/frontend/town-shared/src/shell/panels.ts
+++ b/src/frontend/town-shared/src/shell/panels.ts
@@ -252,12 +252,13 @@ export function createPanels(input: ShellInputs) {
     // 消耗页算钱：村民按自己用的模型，不给编号时按小镇默认的模型
     price: (id) => priceOf(id ? modelWait.modelOf(id) : models.options()[0]),
   })
   // 点「开始」前：还没连模型先请玩家连上，连上了但有人没选模型就地问一句（modelWait.ts）
   if (admin) pages.speeds.setGate((go) => modelWait.gate(go))
   const avatar = createAvatar({
+    openCharacters: multiplayer ? pages.characters.open : undefined,
     canManage,
     admin,
     send,
     map,
     openHistory: (id) => chatHistory.open(id),
     localeName,
diff --git a/src/frontend/town-shared/src/shell/reconnect.ts b/src/frontend/town-shared/src/shell/reconnect.ts
index c1b618c9..440d7f3c 100644
--- a/src/frontend/town-shared/src/shell/reconnect.ts
+++ b/src/frontend/town-shared/src/shell/reconnect.ts
@@ -31,47 +31,26 @@ export function createReconnectHint(map: HTMLElement) {
     },
     back() {
       document.documentElement.toggleAttribute('data-offline', false)
       say(reopened ? '已重新连上小镇，世界从刚才的存档接着来' : '已重新连上小镇', '')
       timer = window.setTimeout(() => (hint.hidden = true), BACK_SHOWN)
     },
-    /** 另一个页面进了别的小镇，这里先停了：说清原因，回不回来由玩家决定 */
-    displaced(message: string, comeBack: () => Promise<void>) {
+    unavailable(statusCode: number, message: string) {
       window.clearTimeout(timer)
       hint.hidden = true
       $('conn-text').textContent = '已停下'
       const card = el('div', '', 'displaced-card')
       card.setAttribute('role', 'alertdialog')
       // 卡片上的按下不能漏给地图，否则会被当成拖动的起点，按钮点不动
       for (const type of ['pointerdown', 'dblclick', 'wheel'])
         card.addEventListener(type, (e) => e.stopPropagation())
-      const status = el('p', '', 'dim')
-      const back = button(
-        '回到这个小镇',
-        () => {
-          back.disabled = true
-          status.textContent = '正在打开…'
-          comeBack().then(
-            () => card.remove(),
-            (error: Error) => {
-              back.disabled = false
-              status.textContent = error.message
-            }
-          )
-        },
-        'primary'
-      )
-      const home = button('选择小镇', () => location.assign('./'))
-      const actions = el('div', '', 'displaced-actions')
-      actions.append(back, home)
-      card.append(
-        el('b', '这个小镇先停了'),
-        el('p', `${message}。回到这里会把那边的小镇存好关掉。`),
-        actions,
-        status
+      const login = statusCode === 401
+      const home = button(login ? '重新登录' : '返回选镇', () =>
+        location.assign(login ? './login.html' : './')
       )
+      card.append(el('b', login ? '请重新登录' : '暂时不能进入这个小镇'), el('p', message), home)
       // 挂在页面最上层：开局向导开着时也看得到；模态对话框在最顶层，先收起来
       for (const dialog of document.querySelectorAll<HTMLDialogElement>('dialog[open]'))
         dialog.close()
       document.body.append(card)
     },
   }
diff --git a/src/frontend/town-shared/src/shell/topbar.ts b/src/frontend/town-shared/src/shell/topbar.ts
index 6693aa76..5d80405f 100644
--- a/src/frontend/town-shared/src/shell/topbar.ts
+++ b/src/frontend/town-shared/src/shell/topbar.ts
@@ -100,14 +100,13 @@ export function installSpeedBar(
     },
   }
 }
 export type SpeedBar = ReturnType<typeof installSpeedBar>
 
 /**
- * 菜单里的「选择小镇」：先交还化身控制，再保存并关闭小镇，然后离开。同时只运行一个小镇，退出就关；
- * 直接关掉网页也发一下关闭（刷新页面时新页面会重新打开它），从浏览器的后退缓存回来就重新载入。
+ * 返回选镇先交还控制。多人世界在页面离开后继续运行；旧单机按凭证保存关闭。
  */
 export function installBackToMaps(
   selectedMap: MapEntry,
   events: EventsHandle,
   release: () => Promise<boolean>
 ) {
diff --git a/src/frontend/town-shared/src/townApi.ts b/src/frontend/town-shared/src/townApi.ts
index 3ef3ed5c..05f18a8e 100644
--- a/src/frontend/town-shared/src/townApi.ts
+++ b/src/frontend/town-shared/src/townApi.ts
@@ -1,30 +1,36 @@
-// 游戏页用到的小镇接口：世界进程没了时重新打开（换新地址接着连），离开时保存并关闭。
+// 游戏页用到的小镇接口：世界进程没了时重新打开（换新地址接着连），多人离开页面后继续运行。
 import { isMultiplayerEndpoint } from './characters/logic.ts'
 import type { MapEntry } from './mapDocument'
 
-/** 自动重开时发现这个小镇是被另一个页面进的小镇挤掉的：不抢回来，由玩家决定回不回来 */
-export class TownDisplaced extends Error {}
+export class TownRequestError extends Error {
+  readonly status: number
+
+  constructor(status: number, message: string) {
+    super(message)
+    this.status = status
+  }
+}
 
 async function post<T>(id: string, action: string, body: unknown, keepalive = false): Promise<T> {
   const response = await fetch(`/api/towns/${encodeURIComponent(id)}/${action}`, {
     method: 'POST',
     headers: { 'Content-Type': 'application/json', 'X-Town-Client': '1' },
     body: JSON.stringify(body),
     keepalive,
   })
   const data = await response.json().catch(() => null)
   if (response.ok) return data as T
   const message = data?.error ?? `小镇服务返回 ${response.status}`
-  throw response.status === 409 && action === 'open' ? new TownDisplaced(message) : Error(message)
+  throw new TownRequestError(response.status, message)
 }
 
 /** 重新打开小镇：世界进程不在了，管理服务就从存档把它拉起来。返回新的连接地址和打开凭证。
- *  automatic 是断线后自动重开：被另一个页面进的小镇挤掉时不抢回来，抛 TownDisplaced */
-export function reopenTown(id: string, automatic = true) {
-  return post<MapEntry>(id, 'open', { automatic })
+ */
+export function reopenTown(id: string) {
+  return post<MapEntry>(id, 'open', {})
 }
 
 /** 离开多人页面时共享世界继续运行。旧单机按打开凭证保存并关闭。 */
 export async function closeTown(entry: MapEntry, keepalive = false): Promise<void> {
   if (isMultiplayerEndpoint(entry.endpoint)) return
   await post(entry.id, 'close', { lease: entry.lease }, keepalive)
diff --git a/src/frontend/town-shared/src/weather/panel.ts b/src/frontend/town-shared/src/weather/panel.ts
index db2ab2c9..221bf646 100644
--- a/src/frontend/town-shared/src/weather/panel.ts
+++ b/src/frontend/town-shared/src/weather/panel.ts
@@ -1,6 +1,7 @@
+import { nextRequestId } from '../ids'
 import type { GameMap } from '../gameMap'
 import type { ClientMsg, ServerMsg } from '../protocol'
 import {
   isWeatherKind,
   weatherLabels,
   weatherQuality,
@@ -125,13 +126,13 @@ export function createWeatherPanel(
   }
   function submit(mode: 'fixed' | 'natural') {
     if (!canManage || !online || !ready || !view || pending) return
     pending = {
       type: 'set_weather',
       world_id: view.world_id,
-      request_id: crypto.randomUUID(),
+      request_id: nextRequestId(),
       expected_revision: view.revision,
       mode,
       ...(mode === 'fixed' && isWeatherKind(kind.value) ? { kind: kind.value } : {}),
     }
     status.textContent = '正在保存…'
     render()
diff --git a/src/frontend/town-shared/tests/prefab-setup.test.mjs b/src/frontend/town-shared/tests/prefab-setup.test.mjs
index 949681d9..0256cb47 100644
--- a/src/frontend/town-shared/tests/prefab-setup.test.mjs
+++ b/src/frontend/town-shared/tests/prefab-setup.test.mjs
@@ -20,13 +20,13 @@ async function until(predicate, description) {
     if (Date.now() > deadline) throw Error(description())
     await sleep(20)
   }
 }
 
 // 只替换浏览器 DOM/画像，不替换开局、世界设定、选择控件或任何持久化规则。
-function browserDom(fetch) {
+function browserDom(fetch, crypto = { randomUUID }, globals = {}) {
   class Element {
     children = []
     attributes = new Map()
     placeholders = new Map()
     dataset = {}
     style = { setProperty() {} }
@@ -49,12 +49,15 @@ function browserDom(fetch) {
     }
     remove() {}
     scrollIntoView() {}
     constructor(tag) {
       this.tag = tag
     }
+    add(option) {
+      this.append(option)
+    }
     append(...children) {
       this.children.push(...children)
     }
     prepend(...children) {
       this.children.unshift(...children)
     }
@@ -67,12 +70,13 @@ function browserDom(fetch) {
     getAttribute(name) {
       return this.attributes.get(name)
     }
     toggleAttribute() {}
     addEventListener() {}
     after() {}
+    blur() {}
     focus() {}
     select() {}
     showModal() {
       this.open = true
     }
     close() {
@@ -106,12 +110,13 @@ function browserDom(fetch) {
   body.append(flags)
   const document = {
     body,
     documentElement: new Element('html'),
     addEventListener() {},
     removeEventListener() {},
+    createElementNS: (_, tag) => new Element(tag),
     createElement: (tag) => new Element(tag),
     createTextNode: (text) => text,
     getElementById: (id) => body.querySelector(`#${id}`),
     querySelectorAll: (selector) => body.querySelectorAll(selector),
   }
   const timers = new Set()
@@ -125,24 +130,33 @@ function browserDom(fetch) {
     const scope = {
       exports,
       document,
       fetch,
       AbortController,
       Option: Element,
+      cancelAnimationFrame() {},
+      ResizeObserver: class {
+        observe() {}
+      },
+      HTMLInputElement: Element,
+      HTMLSelectElement: Element,
+      HTMLElement: Element,
       window: {
+        setTimeout,
+        clearTimeout,
         addEventListener() {},
         setInterval: () => 1,
         clearInterval() {},
         matchMedia: () => ({ matches: false }),
       },
       localStorage: {
         getItem: (key) => storage.get(key),
         setItem: (key, value) => storage.set(key, value),
       },
       console,
-      crypto: { randomUUID },
+      crypto,
       setTimeout(callback, ms) {
         const timer = setTimeout(() => {
           timers.delete(timer)
           callback()
         }, ms)
         timers.add(timer)
@@ -161,14 +175,15 @@ function browserDom(fetch) {
         if (dependency.endsWith('/platform'))
           return { isTouch: () => false, isCompact: () => false, onBack: () => () => {} }
         const resolved = path.relative(
           path.join(root, 'frontend/town-shared/src'),
           path.resolve(path.dirname(filename), dependency === '.' ? './index' : dependency)
         )
-        return load(`${resolved}.ts`)
+        return load(resolved.endsWith('.ts') ? resolved : `${resolved}.ts`)
       },
+      ...globals,
     }
     vm.runInNewContext(
       ts.transpileModule(readFileSync(filename, 'utf8'), {
         compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
       }).outputText,
       scope,
@@ -176,13 +191,150 @@ function browserDom(fetch) {
     )
     return exports
   }
   return { body, document, load, timers }
 }
 
-test('多人角色页可以返回地图，迟到的接管回执保留当前页面', async () => {
+test('局域网 HTTP 页面可以连续接管和交还角色', async () => {
+  const { load } = browserDom(undefined, {})
+  const receipts = []
+  const commands = load('avatar/commands.ts').createAvatarCommands({
+    context: () => ({ online: true, world: 'town', state: null }),
+    nextSequence: () => receipts.length + 1,
+    stopMoving() {},
+    showToast: assert.fail,
+    send(message) {
+      receipts.push(message.request_id)
+      commands.settle(message.request_id, true)
+    },
+  })
+  assert.equal(await commands.execute({ kind: 'possess', resident: 'resident' }), true)
+  assert.equal(await commands.execute({ kind: 'leave' }), true)
+  assert.equal(new Set(receipts).size, 2)
+})
+
+test('局域网 HTTP 天气面板能确认修改并继续提交', () => {
+  const { body, document, load } = browserDom(undefined, {})
+  const clock = document.createElement('div')
+  clock.id = 'hud-clock'
+  body.append(clock)
+  const sent = []
+  const panel = load('weather/panel.ts').createWeatherPanel(
+    (m) => sent.push(m),
+    { weatherSupported: true },
+    false,
+    true
+  )
+  const environment = { world_id: 'town', revision: 1, kind: 'clear', mode: 'natural' }
+  panel.connected()
+  panel.handleMsg({ type: 'world_settings', state: { world_id: 'town', ready: true } })
+  panel.handleMsg({ type: 'roster', clock: 'D1 08:00', environment })
+  const dialog = body.querySelector('dialog')
+  dialog.querySelector('[data-kind]').value = 'snow'
+  dialog.querySelector('[data-fixed]').onclick()
+  assert.equal(sent[0].kind, 'snow')
+  panel.handleMsg({
+    type: 'weather_saved',
+    request_id: sent[0].request_id,
+    world_id: 'town',
+    environment: { ...environment, kind: 'snow', revision: 2 },
+    message: '天气已保存',
+  })
+  dialog.querySelector('[data-natural]').onclick()
+  assert.equal(sent[1].expected_revision, 2)
+  assert.notEqual(sent[1].request_id, sent[0].request_id)
+  panel.dispose()
+})
+
+test('从地图接管已占用的居民时显示在线控制者昵称', async () => {
+  const { body, document, load } = browserDom()
+  const map = document.createElement('div')
+  map.id = 'map'
+  body.append(map)
+  const state = { world_id: 'town', supported: true, controlled: false, actor: null }
+  const avatar = load('avatar/controller.ts').createAvatar({
+    map: { avatarSupported: true },
+    player: 'me',
+    places: [],
+    send(message) {
+      if (message.type !== 'avatar') return
+      const occupied = message.command.kind === 'possess'
+      avatar.handleMsg({
+        type: 'avatar_result',
+        request_id: message.request_id,
+        state,
+        ok: !occupied,
+        code: occupied ? 'occupied' : 'ok',
+        message: occupied ? '该村民正由 小满 控制' : '',
+      })
+    },
+  })
+  avatar.connected()
+  avatar.handleMsg({ type: 'world_settings', state })
+  avatar.handleMsg({
+    type: 'roster',
+    sim_minutes: 0,
+    locales: [{ members: [{ id: 'resident', controlled_by: 'another' }] }],
+  })
+  assert.equal(await avatar.possess('resident'), false)
+  assert.match(map.querySelector('.avatar-toast').textContent, /小满/)
+})
+
+test('重连时保留临时重试和合法续签，访问撤销后给出明确去向', async () => {
+  for (const status of [401, 403, 503]) {
+    const timers = []
+    const sockets = []
+    const notices = []
+    const { load } = browserDom(
+      async () => Response.json({ error: '测试回执' }, { status }),
+      {},
+      {
+        setTimeout(callback) {
+          timers.push(callback)
+        },
+        WebSocket: class {
+          constructor(url) {
+            this.url = url
+            sockets.push(this)
+          }
+        },
+      }
+    )
+    const reopen = load('townApi.ts').reopenTown
+    let renewed = false
+    const connection = load('connection.ts').createConnection(
+      'old',
+      {
+        unavailable: (code) => notices.push(code),
+      },
+      undefined,
+      () => (renewed ? Promise.resolve('renewed') : reopen('town').then((t) => t.endpoint))
+    )
+    connection.connect()
+    sockets.at(-1).onclose()
+    timers.shift()()
+    sockets.at(-1).onclose()
+    await new Promise(setImmediate)
+    if (status === 503) {
+      assert.equal(timers.length, 1)
+      renewed = true
+      timers.shift()()
+      sockets.at(-1).onclose()
+      timers.shift()()
+      sockets.at(-1).onclose()
+      await new Promise(setImmediate)
+      timers.shift()()
+      assert.equal(sockets.at(-1).url, 'renewed')
+    } else {
+      assert.deepEqual(notices, [status])
+      assert.equal(timers.length, 0)
+    }
+  }
+})
+
+async function checkLatePossession(reopen) {
   const template = {
     template_id: 'tpl_mobile',
     version: 1,
     name: '小满',
     intro: '小镇的新居民。',
     tags: [],
@@ -200,13 +352,13 @@ test('多人角色页可以返回地图，迟到的接管回执保留当前页
   let controlledResident = null
   const { body, document, load } = browserDom(async (url, request) => {
     if (request.method === 'POST') {
       posted = [url, JSON.parse(request.body)]
       return Response.json({ binding })
     }
-    return Response.json({ binding: null, templates: [template] })
+    return Response.json({ binding: posted ? binding : null, templates: [template] })
   })
   for (const id of [
     'obs-view',
     'characters-view',
     'characters-page',
     'characters-back',
@@ -255,25 +407,28 @@ test('多人角色页可以返回地图，迟到的接管回执保留当前页
     '/api/towns/test-town/characters',
     { template_id: 'tpl_mobile', template_version: 1 },
   ])
   assert.equal(requestedResident, binding.resident_id)
 
   back.onclick()
-  usage.open()
+  if (reopen) characters.open()
+  else usage.open()
   assert.equal(map.hidden, true)
   possession.resolve(true)
   await until(
     () => page.querySelectorAll('button').some((b) => b.textContent === '交还 AI' && !b.disabled),
     () => '迟到的成功回执应更新角色状态'
   )
   assert.equal(controlledResident, binding.resident_id)
   assert.equal(page.querySelector('h2').textContent, '你的角色：小满')
-  assert.equal(view.hidden, true)
-  assert.equal(usageView.hidden, false)
+  assert.equal(view.hidden, !reopen)
+  if (!reopen) assert.equal(usageView.hidden, false)
   assert.equal(map.hidden, true)
-})
+}
+test('迟到的接管回执保留消耗页', () => checkLatePossession(false))
+test('迟到的接管回执保留重新打开的角色页', () => checkLatePossession(true))
 
 function page(
   prefab,
   endpoint,
   modelOptions = [],
   interruptKind,
diff --git a/src/scripts/tests/accounts.test.mjs b/src/scripts/tests/accounts.test.mjs
index 3d2e76a6..b06da998 100644
--- a/src/scripts/tests/accounts.test.mjs
+++ b/src/scripts/tests/accounts.test.mjs
@@ -28,13 +28,13 @@ async function call(origin, route, { method = 'GET', body, cookie } = {}) {
 }
 
 test('players log in to see only the worlds they joined', async () => {
   const root = await fs.mkdtemp(path.join(os.tmpdir(), 'town-accounts-'))
   let m
   try {
-    m = await startManager(root)
+    m = await startManager(root, { maxRunning: 1 })
     // 没登录：世界列表被拒
     const anonymous = await call(m.origin, '/api/towns')
     assert.equal(anonymous.status, 401)
     assert.equal(anonymous.data.error, '请先登录')
 
     // 管理员登录后生成注册码
@@ -75,12 +75,22 @@ test('players log in to see only the worlds they joined', async () => {
     assert.equal(joined.data.world_id, 'default-town')
     const visible = (await call(m.origin, '/api/towns', { cookie: player })).data.towns
     assert.deepEqual(
       visible.map((town) => town.id),
       ['default-town']
     )
+    // A 镇已由管理员打开，另一账号合法打开自己的 B 镇时也不能挤掉 A。
+    await m.api('/spring-valley/open', {})
+    const open = () =>
+      call(m.origin, '/api/towns/default-town/open', { method: 'POST', cookie: player, body: {} })
+    const full = await open()
+    assert.equal(full.status, 409, '运行槽已满应明确拒绝新的冷启动')
+    assert.equal((await m.api('')).towns.find((town) => town.id === 'spring-valley').running, true)
+    assert.ok((await m.api('/spring-valley/open', {})).endpoint)
+    await m.api('/spring-valley/close', {})
+    assert.equal((await open()).status, 200)
     // 管理员指派房主后，房主在列表里看到 canManage，并能自己查看、重置邀请码
     const assigned = await call(m.origin, '/api/admin/towns/default-town/owner', {
       method: 'POST',
       body: { user_id: registered.data.id },
       cookie: admin,
     })
diff --git a/src/scripts/tests/avatar-runtime.test.mjs b/src/scripts/tests/avatar-runtime.test.mjs
index 6bab06c4..ad9ecf4f 100644
--- a/src/scripts/tests/avatar-runtime.test.mjs
+++ b/src/scripts/tests/avatar-runtime.test.mjs
@@ -2,13 +2,13 @@ import test from 'node:test'
 import assert from 'node:assert/strict'
 import fs from 'node:fs/promises'
 import os from 'node:os'
 import path from 'node:path'
 import { APPEARANCE_SET } from '../mapgen/budget.mjs'
 import { walkingHarness } from './avatar-input-support.mjs'
-import { createTown, startManager } from './support.mjs'
+import { createCharacter, createTown, startManager } from './support.mjs'
 
 test('rotated view maps WASD and stick input to world directions while click routes stay in world space', () => {
   const sent = []
   let turned = true
   const map = {
     avatarSupported: true,
@@ -119,24 +119,22 @@ test('actual WASD input adapter drives a generated world and saves its stopped p
             text: '独立的化身移动验收场景。',
           },
           (v) => v.type === 'world_settings_saved'
         )
       ).ok
     )
+    const { templates } = await m.api(`/${saved.id}/characters`)
+    const { resident_id } = await createCharacter(m, saved.id, templates[0].template_id)
     const entered = await request(
       {
         type: 'avatar',
         world_id: settings.world_id,
         request_id: 'enter',
         epoch: '',
         sequence: 1,
-        command: {
-          kind: 'enter',
-          name: '验收玩家',
-          appearance: { marker: '我', color: '#387963' },
-        },
+        command: { kind: 'possess', resident: resident_id },
       },
       (v) => v.type === 'avatar_result'
     )
     assert.ok(entered.ok, JSON.stringify(entered))
     const s = entered.state,
       origin = s.actor.locus.at.position
@@ -180,32 +178,36 @@ test('actual WASD input adapter drives a generated world and saves its stopped p
     input.event(input.document, 'compositionstart')
     input.event(input.window, 'keydown', { code: 'KeyD' })
     input.frame()
     await new Promise((r) => setTimeout(r, 400))
     const after = await wait((v) => v.type === 'avatar_state')
     assert.deepEqual(after.state.actor.locus.at.position, p)
+    await request(
+      { type: 'set_speed', request_id: 'pause', speed: 0 },
+      (v) => v.type === 'roster' && v.speed === 0
+    )
     const leave = await request(
       {
         type: 'avatar',
         world_id: s.world_id,
         request_id: 'leave',
         epoch: s.epoch,
         sequence: 2,
         command: { kind: 'leave' },
       },
       (v) => v.type === 'avatar_result' && v.request_id === 'leave'
     )
     assert.ok(leave.ok)
-    assert.equal(leave.state.actor.present, false)
+    assert.equal(leave.state.controlled, false)
     input.abort.abort()
     ws.close()
     await m.api(`/${saved.id}/close`, {})
     const disk = JSON.parse(await fs.readFile(path.join(root, 'towns', saved.id, 'world.json')))
-    assert.equal(disk.world.actors.player_avatar.locus.at.kind, 'offstage')
-    assert.deepEqual(disk.world.actors.player_avatar.avatar.last_locus.at.position, p)
-    assert.equal(Object.keys(disk.population.residents).length, 0)
+    assert.deepEqual(disk.world.actors[resident_id].locus.at.position, p)
+    assert.ok(disk.population.residents[resident_id])
+    assert.equal(disk.world.actors[resident_id].possession ?? null, null)
   } finally {
     input?.abort.abort()
     ws?.close()
     await m.stop()
     await fs.rm(root, { recursive: true, force: true })
   }
diff --git a/src/scripts/tests/support.mjs b/src/scripts/tests/support.mjs
index 18f5bda5..ae651b94 100644
--- a/src/scripts/tests/support.mjs
+++ b/src/scripts/tests/support.mjs
@@ -55,13 +55,13 @@ function cookieOf(response, name) {
  */
 export async function startManager(
   home,
   {
     app = root,
     web = path.join(root, 'frontend/town-2d/dist'),
-    maxRunning = 1,
+    maxRunning,
     mock = true,
     managerBinary = binary('town-manager'),
     hostBinary = binary('host'),
   } = {}
 ) {
   await fs.mkdir(path.join(home, 'config'), { recursive: true })
@@ -73,13 +73,17 @@ export async function startManager(
   const ready = path.join(home, 'manager-ready.json')
   await fs.rm(ready, { force: true })
   const child = spawn(
     managerBinary,
     [
       ...['--root', home, '--app', app, '--web', web, '--host-bin', hostBinary],
-      ...['--port', '0', '--ready-file', ready, '--max-running', String(maxRunning)],
+      '--port',
+      '0',
+      '--ready-file',
+      ready,
+      ...(maxRunning === undefined ? [] : ['--max-running', String(maxRunning)]),
       ...(mock ? ['--mock-llm'] : []),
       '--stop-on-stdin-close',
     ],
     {
       stdio: ['pipe', 'pipe', 'pipe'],
       windowsHide: true,
@@ -117,15 +121,13 @@ export async function startManager(
   if (!cookie) throw Error('测试管理员登录没有拿到 town_user Cookie')
   async function api(route, body) {
     const r = await fetch(`${origin}/api/towns${route}`, {
       method: body === undefined ? 'GET' : 'POST',
       headers: {
         ...(cookie ? { cookie: `town_user=${cookie}` } : {}),
-        ...(body === undefined
-          ? {}
-          : { 'content-type': 'application/json', 'x-town-client': '1' }),
+        ...(body === undefined ? {} : { 'content-type': 'application/json', 'x-town-client': '1' }),
       },
       body: body === undefined ? undefined : JSON.stringify(body),
     })
     const data = await r.json()
     if (!r.ok) throw Error(data.error)
     return data
diff --git a/src/scripts/tests/towns.test.mjs b/src/scripts/tests/towns.test.mjs
index a74a4efb..a995de2a 100644
--- a/src/scripts/tests/towns.test.mjs
+++ b/src/scripts/tests/towns.test.mjs
@@ -1,7 +1,7 @@
-// 管理服务（crates/manager）带着真的世界进程：小镇的保存、打开、互相隔离、重启后接着来、删除，和只开一个小镇的规矩。
+// 管理服务（crates/manager）带着真的世界进程：小镇的保存、打开、互相隔离、重启后接着来、删除，以及并发运行上限。
 // 建镇要求、预览改名、建镇说明的校验在 crates/manager/tests/http.rs，不在这里重复。
 import test from 'node:test'
 import assert from 'node:assert/strict'
 import fs from 'node:fs/promises'
 import os from 'node:os'
 import path from 'node:path'
@@ -56,14 +56,14 @@ test('saved towns open in isolated worlds, come back after a restart, and are de
     )
     const oldSave = '{"legacy":"preserve resident memories"}'
     await fs.writeFile(path.join(retired, 'map.json'), oldMap)
     await fs.writeFile(path.join(retired, 'world.json'), oldSave)
     // 访达复制文件夹的默认名：编号不合规的目录不进列表，也不挡住别的小镇
     await fs.mkdir(path.join(root, 'towns/default-town 2'))
-    // 这一段同时开两个小镇，验证两个世界互相隔离；产品里同时只运行一个
-    m = await startManager(root, { maxRunning: 2 })
+    // 以管理服务默认配置同时开两个隔离的世界。
+    m = await startManager(root)
     const { api } = m
     // 随应用发的内置小镇第一次运行就都在，排在最前；旧 3D 存档不进列表
     assert.deepEqual(
       (await api('')).towns.map((t) => [t.id, t.deletable]),
       BUILTIN_TOWNS.map((id) => [id, false])
     )
@@ -260,69 +260,26 @@ test('the built-in town shows the shipped name while its stored map stays untouc
     assert.equal(await fs.readFile(path.join(dir, 'map.json'), 'utf8'), stored)
   } finally {
     await m?.stop()
     await fs.rm(root, { recursive: true, force: true })
   }
 })
-test('only one town runs at a time: entering another town closes the open one, the displaced page does not take it back by itself, a stale close from a reloaded page does not, two towns opened at once leave one running', async () => {
-  // 上次没正常退出、小镇还开着时，进另一个小镇不能报「请关闭其他小镇」，而是先把开着的那个存档关掉再换过去
+test('满槽时并发开镇只有一个成功，旧页面的关闭凭证不能关掉重新打开的镇', async () => {
   const root = await fs.mkdtemp(path.join(os.tmpdir(), 'town-manager-limit-'))
   let m
   try {
-    m = await startManager(root)
-    const { api } = m
-    const settings = async (town) =>
-      (
-        await worldQuery(
-          town.endpoint,
-          { type: 'get_world_settings' },
-          (msg) => msg.type === 'world_settings'
-        )
-      ).state
-    const town = await createTown(m, spec)
-    const first = await api('/default-town/open', {})
-    const state = await settings(first)
-    const saved = await worldQuery(
-      first.endpoint,
-      {
-        type: 'set_worldview',
-        request_id: 'before-switch',
-        world_id: state.world_id,
-        expected_revision: state.revision,
-        text: '换走之前写下的世界观',
-      },
-      (msg) => msg.type === 'world_settings_saved'
-    )
-    assert.equal(saved.ok, true)
-    await api(`/${town.id}/open`, {})
-    // 只看这两个小镇（别的内置小镇一直没开）
-    const running = async () =>
-      Object.fromEntries(
-        (await api('')).towns
-          .filter((t) => t.id === 'default-town' || t.id === town.id)
-          .map((t) => [t.id, t.running])
-      )
-    assert.deepEqual(await running(), { 'default-town': false, [town.id]: true })
-    // 被挤掉的页面断线后自动重开：不抢回来（不然两个页面来回互挤），告诉它是另一个页面进了别的小镇
-    await assert.rejects(api('/default-town/open', { automatic: true }), /另一个页面打开了/)
-    assert.deepEqual(await running(), { 'default-town': false, [town.id]: true })
-    // 换回默认小镇：刚才那个被关掉，默认小镇从存档里接着来
-    const back = await api('/default-town/open', {})
-    assert.deepEqual(await running(), { 'default-town': true, [town.id]: false })
-    assert.equal((await settings(back)).worldview, '换走之前写下的世界观')
-    // 刷新：新页面先打开，旧页面离开时的关闭后到。旧凭证的关闭不算数，新页面的小镇照常开着
-    const reloaded = await api('/default-town/open', {})
-    assert.notEqual(reloaded.lease, back.lease)
-    assert.equal((await api('/default-town/close', { lease: back.lease })).closed, false)
-    assert.equal((await running())['default-town'], true)
-    assert.equal((await api('/default-town/close', { lease: reloaded.lease })).closed, true)
-    assert.equal((await running())['default-town'], false)
-    // 两个页面同时进两个小镇：正在启动的也占着名额，两个请求一个接一个地办，后办的把先开的关掉
-    await Promise.all([api('/default-town/open', {}), api(`/${town.id}/open`, {})])
-    const open = Object.entries(await running()).filter(([, on]) => on)
-    assert.equal(open.length, 1, JSON.stringify(open))
+    m = await startManager(root, { maxRunning: 1 })
+    const ids = ['default-town', 'spring-valley']
+    const results = await Promise.allSettled(ids.map((id) => m.api(`/${id}/open`, {})))
+    assert.equal(results.filter((r) => r.status === 'fulfilled').length, 1)
+    const first = results.find((r) => r.status === 'fulfilled').value
+    const reloaded = await m.api(`/${first.id}/open`, {})
+    assert.notEqual(reloaded.lease, first.lease)
+    assert.equal((await m.api(`/${first.id}/close`, { lease: first.lease })).closed, false)
+    assert.equal((await m.api('')).towns.find((t) => t.id === first.id).running, true)
+    assert.equal((await m.api(`/${first.id}/close`, { lease: reloaded.lease })).closed, true)
   } finally {
     await m?.stop()
     await fs.rm(root, { recursive: true, force: true })
   }
 })
 // 关闭回归只用隔离目录和固定回复模型；用真实磁盘故障走 HTTP → manager → host → 存档。
@@ -375,19 +332,19 @@ async function waitGone(pid) {
 
 test('safe close: failed saves preserve the same live world, block switching, and retry saves the latest progress', async () => {
   const root = await fs.mkdtemp(path.join(os.tmpdir(), 'town-safe-close-'))
   let m
   let tmp
   try {
-    m = await startManager(root)
+    m = await startManager(root, { maxRunning: 1 })
     const { town, file, pid, previous } = await advancingTown(m, root)
     tmp = file + '.tmp'
     await fs.mkdir(tmp)
     const before = await roster(town)
     await assert.rejects(m.api('/default-town/close', { lease: town.lease }), /保存失败.*仍在运行/)
-    await assert.rejects(m.api('/spring-valley/open', {}), /保存失败.*仍在运行/)
+    await assert.rejects(m.api('/spring-valley/open', {}), /同时运行的小镇已达/)
     const towns = (await m.api('')).towns
     assert.equal(towns.find((t) => t.id === 'default-town').running, true)
     assert.equal(towns.find((t) => t.id === 'spring-valley').running, false)
     assert.equal(alive(pid), true)
     const reopened = await m.api('/default-town/open', { automatic: true })
     assert.equal(endpointHost(reopened.endpoint), endpointHost(town.endpoint))
