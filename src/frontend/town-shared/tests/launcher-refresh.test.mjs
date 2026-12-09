import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import vm from 'node:vm'

const require = createRequire(new URL('../package.json', import.meta.url))
const ts = require('typescript')
const file = ts.createSourceFile(
  'page.ts',
  readFileSync(new URL('../../town-2d/src/launcher/page.ts', import.meta.url), 'utf8'),
  ts.ScriptTarget.Latest,
  true
)
// 执行页面真实的列表读取与渲染调度，替换地图场景和DOM边界，避免创建WebGL。
const pieces = file.statements.filter(
  (node) =>
    (ts.isFunctionDeclaration(node) && node.name?.text === 'refresh') ||
    (ts.isVariableStatement(node) &&
      node.declarationList.declarations.some(
        (declaration) => declaration.name.getText(file) === 'mapListRevision'
      ))
)
const source = ts.transpileModule(pieces.map((node) => node.getText(file)).join('\n'), {
  compilerOptions: { target: ts.ScriptTarget.ES2022 },
}).outputText
const deferred = () => {
  let resolve, reject
  const promise = new Promise((yes, no) => {
    resolve = yes
    reject = no
  })
  return { promise, resolve, reject }
}
function page() {
  const reads = [deferred(), deferred()]
  let nextRead = 0
  const elements = new Map()
  const element = (id) => {
    if (!elements.has(id))
      elements.set(id, {
        hidden: true,
        textContent: '',
        replaceChildren(...children) {
          this.children = children
        },
      })
    return elements.get(id)
  }
  const selections = []
  const context = {
    maps: [],
    listMaps: () => reads[nextRead++].promise,
    $: element,
    mapOption: (map) => map,
    mapGroup: (name, cards) => ({ name, cards }),
    isBuiltinTown: () => true,
    prefabRow: () => [],
    PREFABS: [],
    admin: true,
    byPinyin: new Intl.Collator('zh-CN'),
    syncInsets() {},
    location: { search: '?map=east-town' },
    URLSearchParams,
    select: async (map) => {
      selections.push(map)
      element('selection-status').textContent = `${map.id}:${map.progress.day}`
    },
    errorText: (error) => error.message,
  }
  vm.runInNewContext(source + '\nglobalThis.runRefresh = refresh', context)
  return { context, reads, element, selections }
}
const town = (day) => [{ id: 'east-town', name: '东镇', origin: 'builtin', progress: { day } }]

test('选镇页并发刷新只采用最新读取，迟到成功不能重画旧进度', async () => {
  const p = page()
  const old = p.context.runRefresh()
  const current = p.context.runRefresh()
  p.reads[1].resolve(town(1))
  assert.equal(await current, true)
  p.reads[0].resolve(town(18))
  assert.equal(await old, false)
  assert.equal(p.context.maps[0].progress.day, 1)
  assert.equal(p.selections.length, 1)
  assert.equal(p.element('selection-status').textContent, 'east-town:1')
})

test('选镇页旧读取失败不覆盖新读取成功后的状态与重试按钮', async () => {
  const p = page()
  const old = p.context.runRefresh()
  const current = p.context.runRefresh()
  p.reads[1].resolve(town(1))
  await current
  p.reads[0].reject(Error('旧请求断开'))
  assert.equal(await old, false)
  assert.equal(p.element('selection-status').textContent, 'east-town:1')
  assert.equal(p.element('pause-retry').hidden, true)
  assert.equal(p.selections.length, 1)
})
