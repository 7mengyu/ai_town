import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import vm from 'node:vm'

const require = createRequire(new URL('../../town-2d/package.json', import.meta.url))
const ts = require('typescript')
const base = new URL('../../town-2d/src/map/', import.meta.url)
const cache = new Map()
function load(url) {
  if (cache.has(url.href)) return cache.get(url.href)
  const exports = {}
  cache.set(url.href, exports)
  vm.runInNewContext(
    ts.transpileModule(readFileSync(url, 'utf8'), {
      compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
    }).outputText,
    {
      exports,
      require(name) {
        if (['./upright', './residentGroups', './labelLayout'].includes(name))
          return load(new URL(`${name}.ts`, url))
        return {}
      },
    }
  )
  return exports
}
const { ResidentLayer } = load(new URL('residents.ts', base))
const { ResidentGroups } = load(new URL('residentGroups.ts', base))
const source = ts.createSourceFile(
  'render.ts',
  readFileSync(new URL('../render.ts', base), 'utf8'),
  ts.ScriptTarget.Latest,
  true
)
const town = source.statements.find((n) => ts.isClassDeclaration(n) && n.name.text === 'TownMap')
const marker = town.members
  .find((n) => n.name?.getText(source) === 'applyMarkerScale')
  .getText(source)
let onZoom
function findCamera(node) {
  if (ts.isNewExpression(node) && node.expression.getText(source) === 'MapCamera')
    onZoom = node.arguments[3].getText(source)
  ts.forEachChild(node, findCamera)
}
findCamera(town)
const context = { VILLAGER_HEIGHT: 180 }
vm.runInNewContext(
  ts.transpileModule(
    `class Markers { ${marker} }; globalThis.Markers = Markers; globalThis.cameraCallback = function () { return ${onZoom} }`,
    { compilerOptions: { target: ts.ScriptTarget.ES2022 } }
  ).outputText,
  context
)

function groups(readScreen) {
  return Object.assign(Object.create(ResidentGroups.prototype), {
    layer: { querySelectorAll: () => [], getScreenCTM: readScreen },
    groups: new Map(),
    listed: [],
    describe: (id) => ({ id, name: id, status: '', place: 'town' }),
    // 标签绘制是DOM边界；分组、比例与可见成员集合仍使用真实实现。
    drawLabel: () => ({ x: 0, y: 0, width: 0, height: 0 }),
  })
}

test('暂停名册时缩放只布局一次并共享写前CTM，scale钳住仍按新屏幕比例布局', () => {
  let matrix = { a: 0.2, d: 0.1 }
  let dirty = false
  let screenReads = 0
  let layerReads = 0
  let updates = 0
  const group = groups(() => assert.fail('分组应复用本轮屏幕度量'))
  const layer = {
    getScreenCTM() {
      layerReads++
      assert.equal(dirty, false, '不能在CSS写入后再次读取CTM')
      return matrix
    },
    querySelectorAll: () => [],
    lastChild: group.layer,
  }
  const residents = Object.assign(Object.create(ResidentLayer.prototype), {
    layer,
    groups: group,
    lastEntries: [],
    villagers: new Map(),
    positions: new Map(),
    anchors: new Map(),
    details: new Map(),
    markerScale: 1,
    upright: 1,
    project: (point) => point,
    bubbles: { tickBubbles() {} },
  })
  const update = residents.update.bind(residents)
  residents.update = (...args) => {
    updates++
    return update(...args)
  }
  const styles = new Map()
  const map = Object.assign(new context.Markers(), {
    zoom: 2,
    hd: {},
    residents,
    svg: {
      classList: { toggle() {} },
      getScreenCTM: () => {
        screenReads++
        dirty = false
        return matrix
      },
      style: {
        setProperty: (key, value) => {
          dirty = true
          styles.set(key, value)
        },
      },
    },
    bubbles: { setZoom() {} },
    prompts: { setScale() {} },
    anchorProps() {},
    placeDestination() {},
    refreshRooms() {},
    checkPeek() {},
  })
  const zoom = context.cameraCallback.call(map)
  zoom(2.1)
  assert.equal(updates, 1)
  assert.equal(screenReads, 1)
  assert.equal(layerReads, 0)
  assert.equal(Number(styles.get('--marker-scale')), 1)
  matrix = { a: 0.25, d: 0.125 }
  zoom(2.2)
  assert.equal(updates, 2, 'scale仍为1时也要按改变的屏幕间距重新分组')
  assert.equal(screenReads, 2)
  assert.equal(layerReads, 0)
  assert.equal(Number(styles.get('--marker-scale')), 1)
  map.applyMarkerScale()
  assert.equal(updates, 2, '重复相同视图输入不应布局')
  dirty = false
  const fresh = []
  residents.update(fresh)
  assert.equal(residents.lastEntries, fresh)
  assert.equal(layerReads, 1, '非镜头名册入口自行读取一次当前比例，再向分组共享')
})

test('居民分组使用共享屏幕比例，固定markerScale时拉近仍能拆开分组', () => {
  const group = groups(() => assert.fail('已有屏幕度量时不能读DOM'))
  const boxes = [
    { id: 'A', x: 0, y: 0, width: 50, height: 20 },
    { id: 'B', x: 120, y: 0, width: 50, height: 20 },
  ]
  const far = group.update(boxes, 2, { a: 0.25, d: 0.125 })
  assert.deepEqual([...far.grouped].sort(), ['A', 'B'])
  const near = group.update(boxes, 2, { a: 0.5, d: 0.25 })
  assert.equal(near.grouped.size, 0)
})
