# T4.4 review package
Base: 7a96994b0c45192808be6f37338289cb866fec29
Head: 2cf211f070ba480dd8ed9ccafb88e90440f053af
87c1a834 修复手机端角色页和触屏控制条
 src/docs/plans/2026-12-02-multiplayer-town-plan.md | 16 ++++++++++---
 src/frontend/town-shared/src/characters/panel.ts   |  3 ++-
 src/frontend/town-shared/src/mobile/style.css      |  6 ++++-
 src/frontend/town-shared/src/style.css             |  5 +++-
 .../town-shared/tests/prefab-setup.test.mjs        | 27 +++++++++++++++++++++-
 5 files changed, 50 insertions(+), 7 deletions(-)
diff --git a/src/docs/plans/2026-12-02-multiplayer-town-plan.md b/src/docs/plans/2026-12-02-multiplayer-town-plan.md
index 9f277d74..71bb138c 100644
--- a/src/docs/plans/2026-12-02-multiplayer-town-plan.md
+++ b/src/docs/plans/2026-12-02-multiplayer-town-plan.md
@@ -481,39 +481,49 @@ host 与 kernel：
 **T4.3 房主离场与权限收口**
 
 - 先写测试：房主离线后管理操作被拒，管理员仍可介入；非房主无法调用世界内管理命令。
 - 实现：房主判断按世界成员，不按连接；世界内 WS 的 `set_speed`、世界设置、`reset_world`、模型设置按管理员/房主校验。
 - 实现：玩家 token 的 `world_id` 绑定稳定镇编号，host 按本镇成员与当前账号角色校验。存档世代 `population.world_id` 在重置时更新。
 - 角色库由服务器管理员统一维护。房主与玩家通过角色面板选用模板。多人普通镇由房主或管理员在首次世界观对话框中设置，预制镇沿用预制开局。管理员可在设置中心配置全局模型。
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
diff --git a/src/frontend/town-shared/src/characters/panel.ts b/src/frontend/town-shared/src/characters/panel.ts
index 4187c4e4..c607413e 100644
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
diff --git a/src/frontend/town-shared/tests/prefab-setup.test.mjs b/src/frontend/town-shared/tests/prefab-setup.test.mjs
index ea5f1592..0dc43590 100644
--- a/src/frontend/town-shared/tests/prefab-setup.test.mjs
+++ b/src/frontend/town-shared/tests/prefab-setup.test.mjs
@@ -16,21 +16,21 @@ const plain = (value) => JSON.parse(JSON.stringify(value))
 const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))
 async function until(predicate, description) {
   const deadline = Date.now() + 15000
   while (!predicate()) {
     if (Date.now() > deadline) throw Error(description())
     await sleep(20)
   }
 }
 
 // 只替换浏览器 DOM/画像，不替换开局、世界设定、选择控件或任何持久化规则。
-function browserDom() {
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
@@ -118,20 +118,21 @@ function browserDom() {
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
       AbortController,
       Option: Element,
       window: {
         addEventListener() {},
         setInterval: () => 1,
         clearInterval() {},
         matchMedia: () => ({ matches: false }),
       },
       localStorage: {
         getItem: (key) => storage.get(key),
@@ -171,20 +172,44 @@ function browserDom() {
         compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
       }).outputText,
       scope,
       { filename }
     )
     return exports
   }
   return { body, document, load, timers }
 }
 
+test('多人角色页在地图与角色选择间切换', () => {
+  const { body, document, load } = browserDom(async () =>
+    Response.json({ binding: null, templates: [] })
+  )
+  for (const id of ['obs-view', 'characters-view', 'characters-page', 'characters-back']) {
+    const element = document.createElement(id === 'characters-back' ? 'button' : 'div')
+    element.id = id
+    body.append(element)
+  }
+  const map = document.getElementById('obs-view')
+  const view = document.getElementById('characters-view')
+  const characters = load('characters/panel.ts').initCharactersPanel({
+    town: 'test-town',
+    avatar: { resident: () => null },
+  })
+  characters.open()
+  assert.equal(view.hidden, false)
+  assert.equal(map.hidden, true)
+
+  document.getElementById('characters-back').onclick?.()
+  assert.equal(view.hidden, true)
+  assert.equal(map.hidden, false)
+})
+
 function page(
   prefab,
   endpoint,
   modelOptions = [],
   interruptKind,
   beforeCut,
   ordinary = false,
   access = {}
 ) {
   const { body, load, timers } = browserDom()
