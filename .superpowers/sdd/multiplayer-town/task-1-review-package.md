## commits
8b77f0e8 T4.1 鏃佽鍙鎬ц繃婊わ細鍚嶅唽鎸夎繛鎺ヨ鍓?thought锛屽綍鍍忎繚鐣欏畬鏁村悕鍐?

## stat
 src/crates/host/src/avatar/command.rs |   2 +-
 src/crates/host/src/avatar/mod.rs     |   5 +
 src/crates/host/src/network.rs        |  64 +++++++++-
 src/crates/host/src/recording.rs      |   4 +
 src/crates/host/src/runtime.rs        |   4 +-
 src/crates/host/tests/host.rs         |   1 +
 src/crates/host/tests/visibility.rs   | 232 ++++++++++++++++++++++++++++++++++
 7 files changed, 308 insertions(+), 4 deletions(-)

## diff
diff --git a/src/crates/host/src/avatar/command.rs b/src/crates/host/src/avatar/command.rs
index 45b9decd..48644af4 100644
--- a/src/crates/host/src/avatar/command.rs
+++ b/src/crates/host/src/avatar/command.rs
@@ -130,21 +130,21 @@ impl Runtime {
             connection,
             &ServerMsg::AvatarResult {
                 request_id: request.request_id,
                 ok,
                 code,
                 message,
                 state: self.avatar_session(connection),
             },
         );
         if ok && !quiet {
-            network::broadcast(clients, &self.roster());
+            network::broadcast_roster(clients, &self.avatar_control, &self.roster());
         }
     }
 
     /// 涓栫晫銆佸氨缁€佹帶鍒朵唬娆′笌鍘婚噸妫€鏌ラ兘杩囦簡锛屾墠杩涗簨鍔°€傛垚鍔熸椂杩斿洖缁欑帺瀹剁湅鐨勮鏄庯紙澶氭暟涓虹┖锛夈€?     fn run_avatar_command(
         &mut self,
         connection: u64,
         request: &AvatarRequest,
     ) -> Result<String, Rejection> {
         let AvatarRequest {
diff --git a/src/crates/host/src/avatar/mod.rs b/src/crates/host/src/avatar/mod.rs
index 11e9120c..b75392d6 100644
--- a/src/crates/host/src/avatar/mod.rs
+++ b/src/crates/host/src/avatar/mod.rs
@@ -93,20 +93,25 @@ impl Control {
 }
 
 impl Controls {
     /// 鏈変汉鍦ㄦ帶鍒跺寲韬垨闄勮韩鐨勬潙姘戯紙鍚柇绾垮悗鐨勬仮澶嶇獥鍙ｏ級銆?     pub(crate) fn held(&self) -> bool {
         !self.map.is_empty()
     }
     pub(super) fn get(&self, connection: u64) -> Option<&Control> {
         self.map.get(&connection)
     }
+    /// 杩欎釜杩炴帴褰撳墠鎺у埗鐨勮鑹茬紪鍙凤紙灞呮皯缂栧彿鎴栧寲韬級锛涙湭鎺у埗鏃惰繑鍥?None銆?+    /// 鐢ㄤ簬鎸夎繛鎺ヨ鍓悕鍐?thought 鐨勫彲瑙佹€с€?+    pub(crate) fn actor_of(&self, connection: u64) -> Option<&str> {
+        self.map.get(&connection).map(|c| c.actor.as_str())
+    }
     pub(super) fn get_mut(&mut self, connection: u64) -> Option<&mut Control> {
         self.map.get_mut(&connection)
     }
     /// 鐩爣琚摢涓繛鎺ユ帶鍒讹紙鍚仮澶嶇獥鍙ｏ級銆?     pub(super) fn holder_of(&self, actor: &str) -> Option<u64> {
         self.map
             .values()
             .find(|c| c.actor == actor)
             .map(|c| c.lease.connection)
     }
diff --git a/src/crates/host/src/network.rs b/src/crates/host/src/network.rs
index fd5e7938..1921ba5d 100644
--- a/src/crates/host/src/network.rs
+++ b/src/crates/host/src/network.rs
@@ -1,14 +1,15 @@
 //! WebSocket 浼氳瘽涓庡箍鎾€傚彧浼犺緭娑堟伅锛屼笉璇诲彇鎴栦慨鏀硅繍琛岄厤缃€?+use crate::avatar::Controls;
 use host::{recording::Tape, HostError};
 use kernel::World;
-use protocol::{ClientMsg, EventInfo, ServerMsg};
+use protocol::{ClientMsg, EventInfo, RosterLocale, ServerMsg};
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
@@ -349,10 +350,71 @@ pub(crate) fn broadcast_event(clients: &Clients, world: &World, text: String, in
 
 pub(crate) fn broadcast(clients: &Clients, msg: &ServerMsg) {
     let json = encode(msg);
     clients
         .peers
         .lock()
         .unwrap()
         .retain(|id, peer| peer.deliver(*id, json.clone()));
     clients.tape.record(msg, &json);
 }
+
+/// 骞挎挱鍚嶅唽锛屾寜杩炴帴瑁佸壀 thought锛氭梺瑙傝繛鎺ワ紙鏈帶鍒惰鑹诧級鍘绘帀鎵€鏈変汉鐨?thought锛?+/// 鎺у埗鑰呭彧鐪嬪緱鍒拌嚜宸辨帶鍒剁殑閭ｄ綅鎴愬憳鐨?thought銆傚綍鍍忎繚鐣欏畬鏁村悕鍐岋紙鏈鍓級銆?+pub(crate) fn broadcast_roster(clients: &Clients, controls: &Controls, roster: &ServerMsg) {
+    let full_json = encode(roster);
+    // 褰曞儚璁板綍瀹屾暣鍚嶅唽锛屾墍鏈変汉閮戒繚鐣?thought
+    clients.tape.record(roster, &full_json);
+    // 姣忔潯杩炴帴鏀跺埌瑁佸壀鍚庣殑鍚嶅唽
+    clients.peers.lock().unwrap().retain(|id, peer| {
+        let actor = controls.actor_of(*id);
+        let filtered = filter_roster(roster, actor);
+        peer.deliver(*id, encode(&filtered))
+    });
+}
+
+/// 瑁佸壀鍚嶅唽鐨?thought 瀛楁锛歛llowed_actor 涓?None 鏃跺幓鎺夋墍鏈変汉鐨?thought锛?+/// 涓?Some(actor) 鏃跺彧淇濈暀璇?actor 鐨?thought锛屽叾浠栨垚鍛樼殑鍘绘帀銆?+fn filter_roster(roster: &ServerMsg, allowed_actor: Option<&str>) -> ServerMsg {
+    let ServerMsg::Roster {
+        environment,
+        game_mode,
+        sim_minutes,
+        clock,
+        speed,
+        pace,
+        period,
+        holds,
+        locales,
+    } = roster
+    else {
+        return roster.clone();
+    };
+    let locales: Vec<RosterLocale> = locales
+        .iter()
+        .map(|locale| RosterLocale {
+            locale: locale.locale.clone(),
+            members: locale
+                .members
+                .iter()
+                .map(|member| {
+                    let mut m = member.clone();
+                    if !allowed_actor.is_some_and(|actor| actor == member.id) {
+                        m.thought = None;
+                    }
+                    m
+                })
+                .collect(),
+        })
+        .collect();
+    ServerMsg::Roster {
+        environment: environment.clone(),
+        game_mode: game_mode.clone(),
+        sim_minutes: *sim_minutes,
+        clock: clock.clone(),
+        speed: *speed,
+        pace: *pace,
+        period: period.clone(),
+        holds: holds.clone(),
+        locales,
+    }
+}
diff --git a/src/crates/host/src/recording.rs b/src/crates/host/src/recording.rs
index d8ac5ac5..b3c311f5 100644
--- a/src/crates/host/src/recording.rs
+++ b/src/crates/host/src/recording.rs
@@ -8,20 +8,24 @@
 //! 姣忚涓€鏉?JSON锛宍t` 鏄杩欎竴鍗峰紑澶寸殑姣鏁帮細
 //! - `{"t","m":娑堟伅}`锛氬悕鍐屼互澶栫殑骞挎挱鍘熸牱鐓ф妱锛堜簨浠躲€佷笘鐣岃瀹氥€侀亾鍏枫€佷汉鍙ｂ€︹€︼級锛? //! - `{"t","k":鍚嶅唽}`锛氬畬鏁村悕鍐屻€傝繖涓€鍗风殑绗竴浠姐€佹瘡娈靛紑澶达紝浠ュ強鍚嶅唽鍙樹簡鑰岀涓婁竴浠藉畬鏁寸殑宸茶繃 10 绉掓椂鍐欙紱
 //!   鍚嶅唽閲屾瘡涓汉鍙甫鐢婚潰姣忔媿瑕佺敤鐨?Agent 鐘舵€侊紝瑙掕壊鍗＄粏鑺傦紙鐩爣銆佸姩浣滅粨鏋溿€佷簰鍔ㄣ€佽鐫€鐨勪簨锛変笉鏄箍鎾紝涓嶅綍锛? //! - `{"t","d":鍙樺寲}`锛氬悕鍐屽彧璁拌窡涓婁竴浠戒笉鍚岀殑鍦版柟锛歚s` 鍙樹簡鐨勯《灞傚瓧娈碉紝`u` 娌′簡鐨勯《灞傚瓧娈碉紝
 //!   `m` 鎸変汉璁板彉浜嗭紙鎴栨柊鏉ョ殑浜虹殑鍏ㄩ儴锛夊瓧娈碉紝`x` 鎸変汉璁版病浜嗙殑瀛楁锛宍o` 澶勬墍鍜屼汉鐨勫厛鍚庯紙鍙樹簡鎵嶈锛夛紱
 //!   `b` 鎸変汉璁拌韩浣擄紙body锛夐噷鍙樹簡鐨勫湴鏂癸細`s` 鍙樹簡鐨勯」銆乣u` 娌′簡鐨勯」銆乣h` 缁忓巻鍒楄〃鏈熬鏂版坊鐨勫嚑鏉°€? //!   鐥呬汉鐨勮韩浣撴瘡鎷嶉兘鍦ㄥ彉锛岀粡鍘嗗垪琛ㄨ秺绉秺闀匡紝鏁翠唤閲嶅啓浼氳褰曞儚鏆存定锛屾墍浠ヨ韩浣撳崟鐙線涓嬫媶涓€灞傘€? //!   璺熶笂涓€浠戒竴鏍风殑鍚嶅唽涓嶅啓锛岄噸婕旀椂涓婁竴浠戒竴鐩存湁鏁堛€? //!
+//! 鍙鎬ц鏄庯細骞挎挱鏃跺悕鍐岀殑 thought 瀛楁鎸夎繛鎺ヨ鍓紙鏃佽鑰呯湅涓嶅埌浠讳綍 thought锛屾帶鍒惰€呭彧鐪嬪埌鑷繁
+//! 瑙掕壊鐨?thought锛涜 network.rs 鐨?broadcast_roster锛夛紝浣嗗綍鍍忚褰曠殑鏄鍓墠鐨勫畬鏁村悕鍐屸€斺€?+//! tape.record 鍦?broadcast_roster 涓厛浜庤鍓墽琛岋紝閲嶆紨鏃跺彲浠ョ湅鍒版墍鏈変汉鐨勫畬鏁村績澹般€?+//!
 //! 姣忔寮€澶村厛鎶勪竴閬嶆渶杩戠殑涓栫晫璁惧畾銆侀亾鍏峰拰浜哄彛锛屽啀鍐欎竴浠藉畬鏁村悕鍐岋紝鎵€浠ユ瘡涓€娈甸兘鑳藉崟鐙嬁鏉ラ噸婕斻€? //! 鍦板浘鎸夋憳瑕佸彟瀛樹竴浠藉湪 `recordings/maps/`锛屼互鍚庢敼浜嗗浘锛屾棫褰曞儚鐓ф牱鑳芥斁銆? use crate::HostError;
 use flate2::{write::GzEncoder, Compression};
 use protocol::{ReelView, ServerMsg};
 use serde::{Deserialize, Serialize};
 use serde_json::{Map, Value};
 use std::collections::{BTreeMap, BTreeSet};
 use std::fs::{self, File};
 use std::io::{self, BufWriter, Write};
diff --git a/src/crates/host/src/runtime.rs b/src/crates/host/src/runtime.rs
index acc1bbd8..e6557bde 100644
--- a/src/crates/host/src/runtime.rs
+++ b/src/crates/host/src/runtime.rs
@@ -1,16 +1,16 @@
 //! 搴旂敤鐨勫懡浠ゅ垎娲句笌鍗曟媿椤哄簭銆備繚鎸佸懡浠?鈫?鎺ㄨ繘 鈫?妯″瀷缁撴灉 鈫?roster 鈫?瑙掕壊鍗＄粏鑺傜殑鏃跺簭銆? //! 瀹㈡埛绔懡浠や笉鑳借杩涚▼閫€鍑猴細瀛樼洏澶辫触鍙洖閿欒鍥炴墽骞跺啓鏃ュ織锛屽唴瀛樼姸鎬佷繚鐣欙紝涓嬫妫€鏌ョ偣閲嶈瘯銆? //! 鍛戒护鍜屼簨鍔″綋鍦哄瓨鐩橈紱涓栫晫鑷繁寰€鍓嶈蛋鐨勮繘搴︼紙鍚ā鍨嬪洖澶嶏級鍒扮偣鎵嶅瓨锛屽啓鐩樺湪鍚庡彴绾跨▼銆? use crate::{
     join::JoinRequest,
-    network::{broadcast, broadcast_event, send_to, Clients},
+    network::{broadcast, broadcast_event, broadcast_roster, send_to, Clients},
     resident_driver::ResidentDriver,
     settings::Settings,
     startup::WorldSetup,
     transaction::Abort,
 };
 use agent::AgentError;
 use host::{
     library::Library, population::Population, tasks::TaskPool, world_settings::valid_speed,
     HostError,
 };
@@ -704,21 +704,21 @@ impl Runtime {
             requests,
             &self.population,
             &self.settings,
             clients,
         ) {
             eprintln!("[host] {error}");
         }
         if inventory_before != self.world.inventory().revision() {
             broadcast(clients, &self.props_message());
         }
-        broadcast(clients, &self.roster());
+        broadcast_roster(clients, &self.avatar_control, &self.roster());
         self.publish_details(clients);
         self.avatar_publish(clients);
         self.report_tape(clients);
     }
 
     /// 杩欎竴鎷嶇殑鎺ㄨ繘閫熷害銆傚钩鏃舵寜姝ｅ父閫熷害璧帮紝璧拌矾銆佷氦璋堥兘鐪嬪緱娓咃紱鍙湁澶у閮藉湪鍋氫竴浠惰繕瑕佸ソ涓€闃电殑浜?     /// 锛堥兘鐫′簡銆侀兘鍦ㄥ共娲伙級鏃舵墠蹇繘锛氭瘡鎷嶅姞蹇竴鐐癸紝鏈€澶氭瘡绉掍竴灏忔椂锛岀鏈€杩戜竴涓汉鍋氬畬瓒婅繎瓒婃參锛?     /// 鍒扮偣鏃舵濂藉洖鍒版甯搁€熷害锛屾帴鐫€鍑洪棬鐨勪汉涓嶄細涓€闂€岃繃銆?     /// 鏈変汉瑕佸仛鍐冲畾銆佺帺瀹跺湪鎺у埗鍖栬韩鎴栨湁浜哄€掍笅鏃朵笉蹇繘锛屽洖澶嶄篃灏变笉浼氬洜涓轰笘鐣岃窇寰楀お蹇€岃繃鏃讹紱
     /// 鏈変汉杩樻病鏈夎兘鐢ㄧ殑妯″瀷鏃朵篃涓嶅揩杩涖€?diff --git a/src/crates/host/tests/host.rs b/src/crates/host/tests/host.rs
index 9453b958..4fdbb66c 100644
--- a/src/crates/host/tests/host.rs
+++ b/src/crates/host/tests/host.rs
@@ -9,13 +9,14 @@ mod commands;
 mod content;
 mod multiplayer;
 mod network;
 mod persistence;
 mod player_token;
 mod population;
 mod possession;
 mod recording;
 mod resident_files;
 mod resident_host;
+mod visibility;
 mod world_settings;
 
 mod weather;
diff --git a/src/crates/host/tests/visibility.rs b/src/crates/host/tests/visibility.rs
new file mode 100644
index 00000000..55c08cf8
--- /dev/null
+++ b/src/crates/host/tests/visibility.rs
@@ -0,0 +1,232 @@
+//! 鏃佽鍙鎬ц繃婊わ細鍚嶅唽鎸夎繛鎺ヨ鍓?thought锛屽綍鍍忎繚鐣欏畬鏁村悕鍐屻€?+use crate::{
+    avatar::{command, state},
+    support::*,
+};
+use flate2::read::GzDecoder;
+use serde_json::{json, Value};
+use std::{cell::Cell, fs, io::Read};
+
+/// 鏃佽杩炴帴鏀跺埌鐨勫悕鍐屼腑鎵€鏈夋垚鍛樼殑 thought 閮藉凡鍘绘帀銆?+#[test]
+fn spectator_roster_has_no_thought() {
+    let mut town = Town::new();
+    town.args = map_args(MAP_2D);
+    let mut ws_a = town.start();
+    let resident_a = join_id(&mut ws_a, "tpl_a");
+    join_id(&mut ws_a, "tpl_b");
+    // ws_b 鍙梺瑙傦紝涓嶉檮韬?+    let mut ws_b = connect_again(&ws_a);
+
+    // 涓栫晫璧拌捣鏉ワ紝璁╁眳姘戜骇鐢熷績澹?+    send(
+        &mut ws_a,
+        json!({"type":"set_speed","request_id":"go","speed":5}),
+    );
+    until(&mut ws_a, |m| {
+        m["type"] == "roster" && m["speed"].as_f64().unwrap_or(0.0) > 0.0
+    });
+
+    // ws_a 闄勮韩涓€浣嶅眳姘?+    let base_a = state(&mut ws_a);
+    let entered = command(
+        &mut ws_a,
+        &base_a,
+        1,
+        json!({"kind":"possess","resident":resident_a}),
+    );
+    assert_eq!(entered["ok"], true, "{entered}");
+
+    // 绛夊鏀跺嚑浠藉悕鍐岋紝纭繚蹇冨０鏈夋満浼氬嚭鐜?+    let rosters_seen = Cell::new(0);
+    received_until(&mut ws_b, |m| {
+        rosters_seen.set(rosters_seen.get() + usize::from(m["type"] == "roster"));
+        rosters_seen.get() >= 10
+    });
+
+    // 鏃佽杩炴帴鐨勬渶鍚庝竴浠藉悕鍐岋細閬嶅巻鎵€鏈夊鎵€鎵€鏈夋垚鍛橈紝thought 蹇呴』涓虹┖
+    let last = until(&mut ws_b, |m| m["type"] == "roster");
+    for member in members(&last) {
+        assert!(
+            member.get("thought").is_none(),
+            "鏃佽鑰呬笉搴旂湅鍒?thought锛屼絾 {id} 甯︿簡: {thought}",
+            id = member["id"],
+            thought = member.get("thought").unwrap_or(&Value::Null)
+        );
+    }
+
+    town.shutdown();
+}
+
+/// 鎺у埗鑰呮敹鍒扮殑鍚嶅唽涓彧鏈夎嚜宸辨帶鍒剁殑閭ｄ綅鎴愬憳鐨?thought 瀛樺湪銆?+#[test]
+fn controller_sees_only_own_thought() {
+    let mut town = Town::new();
+    town.args = map_args(MAP_2D);
+    let mut ws_a = town.start();
+    let resident_a = join_id(&mut ws_a, "tpl_a");
+    join_id(&mut ws_a, "tpl_b");
+
+    send(
+        &mut ws_a,
+        json!({"type":"set_speed","request_id":"go","speed":5}),
+    );
+    until(&mut ws_a, |m| {
+        m["type"] == "roster" && m["speed"].as_f64().unwrap_or(0.0) > 0.0
+    });
+
+    let base_a = state(&mut ws_a);
+    let entered = command(
+        &mut ws_a,
+        &base_a,
+        1,
+        json!({"kind":"possess","resident":resident_a}),
+    );
+    assert_eq!(entered["ok"], true, "{entered}");
+
+    // 绛夊鏀跺嚑浠藉悕鍐?+    let rosters_seen = Cell::new(0);
+    received_until(&mut ws_a, |m| {
+        rosters_seen.set(rosters_seen.get() + usize::from(m["type"] == "roster"));
+        rosters_seen.get() >= 15
+    });
+
+    // 鎺у埗杩炴帴鐨勬渶鍚庝竴浠藉悕鍐岋細鍙湁鑷繁鎺у埗鐨勬垚鍛樹繚鐣?thought
+    let last = until(&mut ws_a, |m| m["type"] == "roster");
+    for member in members(&last) {
+        if member["id"] == resident_a {
+            // 鑷繁鎺у埗鐨勬垚鍛樺彲鑳芥湁 thought锛堟ā鎷?LLM 涓嶄竴瀹氭瘡鎷嶄骇鍑猴級
+        } else {
+            assert!(
+                member.get("thought").is_none(),
+                "鎺у埗鑰呬笉搴旂湅鍒?{id} 鐨?thought锛屼絾甯︿簡: {thought}",
+                id = member["id"],
+                thought = member.get("thought").unwrap_or(&Value::Null)
+            );
+        }
+    }
+
+    town.shutdown();
+}
+
+/// 褰曞儚鏂囦欢淇濈暀瀹屾暣鍚嶅唽锛堝惈鎵€鏈?thought锛屾湭瑁佸壀锛夈€?+#[test]
+fn recording_preserves_full_roster_with_thoughts() {
+    let mut town = Town::new();
+    town.args = map_args(MAP_2D);
+    let mut ws = town.start();
+    let resident_a = join_id(&mut ws, "tpl_a");
+    join_id(&mut ws, "tpl_b");
+
+    let world_id = reply(&mut ws, json!({"type":"get_population"}), "population")["population"]
+        ["world_id"]
+        .clone();
+    // 鎵撳紑褰曞儚
+    send(
+        &mut ws,
+        json!({"type":"set_recording","request_id":"rec-on","world_id":world_id,"enabled":true}),
+    );
+    until(&mut ws, |m| m["type"] == "world_settings_saved");
+
+    send(
+        &mut ws,
+        json!({"type":"set_speed","request_id":"go","speed":5}),
+    );
+    until(&mut ws, |m| {
+        m["type"] == "roster" && m["speed"].as_f64().unwrap_or(0.0) > 0.0
+    });
+
+    let base = state(&mut ws);
+    let entered = command(
+        &mut ws,
+        &base,
+        1,
+        json!({"kind":"possess","resident":resident_a}),
+    );
+    assert_eq!(entered["ok"], true, "{entered}");
+
+    // 璺戜竴娈垫椂闂?+    let rosters_seen = Cell::new(0);
+    received_until(&mut ws, |m| {
+        rosters_seen.set(rosters_seen.get() + usize::from(m["type"] == "roster"));
+        rosters_seen.get() >= 20
+    });
+
+    // 鍏虫帀褰曞儚
+    send(
+        &mut ws,
+        json!({"type":"set_recording","request_id":"rec-off","world_id":world_id,"enabled":false}),
+    );
+    received_until(&mut ws, |m| m["type"] == "world_settings_saved");
+
+    // 绛夊瓨鐩?+    town.saved(|v| v["world_settings"]["recording"] == false);
+
+    // 鏌ュ綍鍍忓垪琛?+    let list = reply(&mut ws, json!({"type":"get_recordings"}), "recordings");
+    let reels = list["reels"].as_array().unwrap();
+    assert!(!reels.is_empty(), "搴旇鑷冲皯鏈変竴鍗峰綍鍍?);
+    let reel_id = reels[0]["id"].as_str().unwrap();
+
+    // 璇诲綍鍍忔枃浠讹紝妫€鏌ュ悕鍐岄噷鐨?thought 瀛楁鏈瑁佸壀
+    let recordings = town.save().with_file_name("recordings");
+    let reel_dir = recordings.join(reel_id);
+    let lines = reel_lines(&reel_dir);
+    let mut found_roster_with_thought = false;
+    for line in &lines {
+        // 瀹屾暣鍚嶅唽 (k) 鎴栧彉鍔?(d) 涓煡鎵?thought
+        if line["k"].is_object() {
+            // 瀹屾暣鍚嶅唽锛氶亶鍘?members
+            for member in members(&line["k"]) {
+                if member.get("thought").is_some() {
+                    found_roster_with_thought = true;
+                    break;
+                }
+            }
+        } else if let Some(m_obj) = line["d"].get("m").and_then(|v| v.as_object()) {
+            // 鍙樺姩涓殑鎴愬憳: 妫€鏌ユ槸鍚︽湁 thought 瀛楁
+            for (_id, member) in m_obj {
+                if member.get("thought").is_some() {
+                    found_roster_with_thought = true;
+                    break;
+                }
+            }
+        }
+        if found_roster_with_thought {
+            break;
+        }
+    }
+    assert!(
+        found_roster_with_thought,
+        "褰曞儚涓簲淇濈暀鏈鍓殑瀹屾暣鍚嶅唽锛堝惈 thought锛夛紝浣嗘湭鎵惧埌浠讳綍甯?thought 鐨勬垚鍛?
+    );
+
+    town.shutdown();
+}
+
+/// 浠庡綍鍍忕洰褰曡鍙栧叏閮ㄨ
+fn reel_lines(dir: &std::path::Path) -> Vec<Value> {
+    let mut lines = Vec::new();
+    for entry in fs::read_dir(dir).unwrap().flatten() {
+        let path = entry.path();
+        let name = path.file_name().unwrap().to_string_lossy();
+        if !name.ends_with(".jsonl") && !name.ends_with(".jsonl.gz") {
+            continue;
+        }
+        let text = if name.ends_with(".gz") {
+            let file = fs::File::open(&path).unwrap();
+            let mut decoder = GzDecoder::new(file);
+            let mut buf = Vec::new();
+            decoder.read_to_end(&mut buf).unwrap();
+            buf
+        } else {
+            fs::read(&path).unwrap()
+        };
+        for line in text.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
+            if let Ok(v) = serde_json::from_slice::<Value>(line) {
+                lines.push(v);
+            }
+        }
+    }
+    lines
+}
