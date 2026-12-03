# T4.3 fix round 1
Base: f99feba45ce043c1fe2190ee52082abb897725b8
Head: ff18aee910fd5e3b8ab30f12423435969c3b1514
ff18aee9 收紧共享作品写入和道具管理入口
 src/crates/host/src/runtime.rs                     |  43 ++++++-
 src/crates/host/tests/player_token.rs              |  85 +++++++++++++
 src/frontend/town-shared/src/books.ts              |   2 +
 src/frontend/town-shared/src/props/content.ts      |  18 +--
 src/frontend/town-shared/src/props/page.ts         |  65 ++++++----
 src/frontend/town-shared/src/props/pageState.ts    |   1 +
 src/frontend/town-shared/src/shell/panels.ts       |   2 +
 .../town-shared/tests/prefab-setup.test.mjs        | 141 +++++++++++++++++++--
 8 files changed, 313 insertions(+), 44 deletions(-)
diff --git a/src/crates/host/src/runtime.rs b/src/crates/host/src/runtime.rs
index 6ffa4a93..8f43e784 100644
--- a/src/crates/host/src/runtime.rs
+++ b/src/crates/host/src/runtime.rs
@@ -210,21 +210,28 @@ impl Runtime {
             | ClientMsg::SetStrangers { .. }
             | ClientMsg::SetGameMode { .. }
             | ClientMsg::GameModeControl { .. }
             | ClientMsg::SetAgentLimits { .. }
             | ClientMsg::SetResidentAppearance { .. }
             | ClientMsg::SetResidentBody { .. }
             | ClientMsg::SetPersona { .. }
             | ClientMsg::SaveProp { .. }
             | ClientMsg::DeleteProp { .. }
             | ClientMsg::PlaceProp { .. }
-            | ClientMsg::RemoveProp { .. } => false,
+            | ClientMsg::RemoveProp { .. }
+            | ClientMsg::Content {
+                command:
+                    ContentCommand::Create { .. }
+                    | ContentCommand::Revise { .. }
+                    | ContentCommand::Withdraw { .. },
+                ..
+            } => false,
             ClientMsg::JoinResident { .. }
             | ClientMsg::SaveResidentTemplate { .. }
             | ClientMsg::GenerateResidentTemplate { .. }
             | ClientMsg::ArchiveResidentTemplate { .. } => {
                 return Some(self.rejection(msg, PLAYER_LIBRARY_MESSAGE))
             }
             ClientMsg::CreatePlayerCharacter { .. } => {
                 return Some(self.rejection(msg, "只有管理服务可以新建角色"))
             }
             ClientMsg::GetResidentStatus { .. } => {
@@ -233,21 +240,24 @@ impl Runtime {
             ClientMsg::Avatar { .. }
             | ClientMsg::AvatarInput { .. }
             | ClientMsg::GetChatHistory { .. }
             | ClientMsg::GetWorldSettings
             | ClientMsg::GetPlayers
             | ClientMsg::GetRecordings
             | ClientMsg::GetProps
             | ClientMsg::ValidateProp { .. }
             | ClientMsg::GetPlacementGrid { .. }
             | ClientMsg::PreviewPlacement { .. }
-            | ClientMsg::Content { .. }
+            | ClientMsg::Content {
+                command: ContentCommand::Detail { .. },
+                ..
+            }
             | ClientMsg::GetAgentConfig { .. }
             | ClientMsg::WatchResident { .. }
             | ClientMsg::GetPopulation
             | ClientMsg::GetUsage
             | ClientMsg::GetResidentLibrary { .. }
             | ClientMsg::GetResidentTemplate { .. }
             | ClientMsg::PreviewTemplatePersona { .. }
             | ClientMsg::PreviewResidentJoin { .. }
             | ClientMsg::GetResidentJoinResult { .. }
             | ClientMsg::GetDiary { .. }
@@ -257,20 +267,49 @@ impl Runtime {
             | ClientMsg::GetAgentTrace => return None,
         };
         let role = self
             .access
             .as_ref()
             .zip(self.connection_players.get(&connection))
             .and_then(|(access, player)| access.role(player));
         if role == Some(Role::Admin) || (!admin_only && role == Some(Role::Owner)) {
             return None;
         }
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
+                .actor_of(connection)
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
         Some(self.rejection(
             msg,
             if admin_only {
                 "需要服务器管理员权限"
             } else {
                 "需要房主或管理员权限"
             },
         ))
     }
 
diff --git a/src/crates/host/tests/player_token.rs b/src/crates/host/tests/player_token.rs
index 29daa862..3ecd5499 100644
--- a/src/crates/host/tests/player_token.rs
+++ b/src/crates/host/tests/player_token.rs
@@ -138,20 +138,105 @@ fn managed_world_commands_follow_current_owner_even_when_owner_leaves() {
     town.write(
         "towns/test-town/members.json",
         json!({"owner":"player-beta","members":[{"user":"player-alpha"},{"user":"player-beta"}]}),
     );
     assert_eq!(
         reply(&mut old_owner, command, "world_settings_saved")["ok"],
         false
     );
 }
 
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
+    let posted = content(&mut member, other);
+    assert_eq!(posted["ok"], true, "{posted}");
+    assert_eq!(posted["preview"]["content"]["author"], actor["name"]);
+}
+
 #[test]
 fn managed_models_are_admin_only_and_replies_stay_private() {
     let mut town = players_town();
     let internal = town.start();
     let mut owner = connect_with_player(&internal, ALPHA).unwrap();
     let mut admin = connect_player(&internal, KEY, "player-admin");
     assert_eq!(
         reply(
             &mut admin,
             json!({"type":"get_model_config"}),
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
diff --git a/src/frontend/town-shared/src/shell/panels.ts b/src/frontend/town-shared/src/shell/panels.ts
index e4323954..83dae2fc 100644
--- a/src/frontend/town-shared/src/shell/panels.ts
+++ b/src/frontend/town-shared/src/shell/panels.ts
@@ -160,26 +160,28 @@ export function createPanels(input: ShellInputs) {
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
diff --git a/src/frontend/town-shared/tests/prefab-setup.test.mjs b/src/frontend/town-shared/tests/prefab-setup.test.mjs
index 1e197261..ea5f1592 100644
--- a/src/frontend/town-shared/tests/prefab-setup.test.mjs
+++ b/src/frontend/town-shared/tests/prefab-setup.test.mjs
@@ -16,41 +16,46 @@ const plain = (value) => JSON.parse(JSON.stringify(value))
 const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))
 async function until(predicate, description) {
   const deadline = Date.now() + 15000
   while (!predicate()) {
     if (Date.now() > deadline) throw Error(description())
     await sleep(20)
   }
 }
 
 // 只替换浏览器 DOM/画像，不替换开局、世界设定、选择控件或任何持久化规则。
-function page(
-  prefab,
-  endpoint,
-  modelOptions = [],
-  interruptKind,
-  beforeCut,
-  ordinary = false,
-  access = {}
-) {
+function browserDom() {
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
@@ -94,35 +99,47 @@ function page(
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
@@ -134,37 +151,50 @@ function page(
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
@@ -634,20 +664,109 @@ test(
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
 test('多人管理员与房主首次进入普通小镇可直接填写世界观，预制小镇保留开局入口', () => {
   // 管理服务对管理员、房主都返回 canManage，开局只依赖这个本镇权限。
   for (const ordinary of [true, false]) {
     const p = page(undefined, undefined, [], undefined, undefined, ordinary, {
       multiplayer: true,
       canManage: true,
     })
     try {
       p.connect()
       p.deliver({
