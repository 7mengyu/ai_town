# T4.3 fix round 2
Base: ff18aee910fd5e3b8ab30f12423435969c3b1514
Head: c238200dbace793ebcb002d22074f0a73919a4b9
c238200d 角色张贴公告时核验在线控制租约
 src/crates/host/src/avatar/mod.rs     |  6 ++++++
 src/crates/host/src/runtime.rs        |  2 +-
 src/crates/host/tests/player_token.rs | 22 +++++++++++++++++++++-
 3 files changed, 28 insertions(+), 2 deletions(-)
diff --git a/src/crates/host/src/avatar/mod.rs b/src/crates/host/src/avatar/mod.rs
index 113c7876..84e77db4 100644
--- a/src/crates/host/src/avatar/mod.rs
+++ b/src/crates/host/src/avatar/mod.rs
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
diff --git a/src/crates/host/src/runtime.rs b/src/crates/host/src/runtime.rs
index 8f43e784..0ad367cb 100644
--- a/src/crates/host/src/runtime.rs
+++ b/src/crates/host/src/runtime.rs
@@ -284,21 +284,21 @@ impl Runtime {
                         locale,
                         board: Some(_),
                         ..
                     },
                 ..
             },
         ) = (role, msg)
         {
             let actor = self
                 .avatar_control
-                .actor_of(connection)
+                .online_actor_of(connection)
                 .and_then(|id| self.world.actor(id));
             if actor.is_some_and(|a| {
                 a.present()
                     && a.player_controlled()
                     && !a.needs.body.dead
                     && a.name == *author
                     && a.locus.locale == *locale
             }) {
                 return None;
             }
diff --git a/src/crates/host/tests/player_token.rs b/src/crates/host/tests/player_token.rs
index 3ecd5499..8919b701 100644
--- a/src/crates/host/tests/player_token.rs
+++ b/src/crates/host/tests/player_token.rs
@@ -218,23 +218,43 @@ fn managed_content_keeps_public_reads_and_posts_bound_to_a_controlled_actor() {
     remote["board"] = json!("bed_home_1");
     assert_eq!(content(&mut member, remote.clone())["ok"], false);
     assert_eq!(
         content(&mut owner, remote)["ok"],
         true,
         "远处公告栏本身有效"
     );
     let mut book = other.clone();
     book.as_object_mut().unwrap().remove("board");
     assert_eq!(content(&mut member, book)["ok"], false);
-    let posted = content(&mut member, other);
+    let posted = content(&mut member, other.clone());
     assert_eq!(posted["ok"], true, "{posted}");
     assert_eq!(posted["preview"]["content"]["author"], actor["name"]);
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
 }
 
 #[test]
 fn managed_models_are_admin_only_and_replies_stay_private() {
     let mut town = players_town();
     let internal = town.start();
     let mut owner = connect_with_player(&internal, ALPHA).unwrap();
     let mut admin = connect_player(&internal, KEY, "player-admin");
     assert_eq!(
         reply(
