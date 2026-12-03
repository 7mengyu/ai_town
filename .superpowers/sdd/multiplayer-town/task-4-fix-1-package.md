# T4.4 fix round 1
Base: 2cf211f070ba480dd8ed9ccafb88e90440f053af
Head: 41f5a968d9b410e1dd2401bf013b001a35019677
1a3fec29 防止迟到的角色回执抢占当前页面
 src/frontend/town-shared/src/characters/panel.ts   |  2 +-
 .../town-shared/tests/prefab-setup.test.mjs        | 83 ++++++++++++++++++++--
 2 files changed, 77 insertions(+), 8 deletions(-)
diff --git a/src/frontend/town-shared/src/characters/panel.ts b/src/frontend/town-shared/src/characters/panel.ts
index c607413e..815808aa 100644
--- a/src/frontend/town-shared/src/characters/panel.ts
+++ b/src/frontend/town-shared/src/characters/panel.ts
@@ -190,21 +190,21 @@ export function initCharactersPanel(deps: CharactersDeps) {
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
diff --git a/src/frontend/town-shared/tests/prefab-setup.test.mjs b/src/frontend/town-shared/tests/prefab-setup.test.mjs
index 0dc43590..949681d9 100644
--- a/src/frontend/town-shared/tests/prefab-setup.test.mjs
+++ b/src/frontend/town-shared/tests/prefab-setup.test.mjs
@@ -172,42 +172,111 @@ function browserDom(fetch) {
         compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
       }).outputText,
       scope,
       { filename }
     )
     return exports
   }
   return { body, document, load, timers }
 }
 
-test('多人角色页在地图与角色选择间切换', () => {
-  const { body, document, load } = browserDom(async () =>
-    Response.json({ binding: null, templates: [] })
-  )
-  for (const id of ['obs-view', 'characters-view', 'characters-page', 'characters-back']) {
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
     const element = document.createElement(id === 'characters-back' ? 'button' : 'div')
     element.id = id
     body.append(element)
   }
   const map = document.getElementById('obs-view')
   const view = document.getElementById('characters-view')
+  const page = document.getElementById('characters-page')
+  const back = document.getElementById('characters-back')
   const characters = load('characters/panel.ts').initCharactersPanel({
     town: 'test-town',
-    avatar: { resident: () => null },
+    avatar: {
+      resident: () => controlledResident,
+      async possess(id) {
+        requestedResident = id
+        const ok = await possession.promise
+        if (ok) controlledResident = id
+        return ok
+      },
+    },
   })
   characters.open()
   assert.equal(view.hidden, false)
   assert.equal(map.hidden, true)
 
-  document.getElementById('characters-back').onclick?.()
+  back.onclick()
   assert.equal(view.hidden, true)
   assert.equal(map.hidden, false)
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
 })
 
 function page(
   prefab,
   endpoint,
   modelOptions = [],
   interruptKind,
   beforeCut,
   ordinary = false,
   access = {}
