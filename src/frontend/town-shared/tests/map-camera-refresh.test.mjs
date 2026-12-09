import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import vm from 'node:vm'

const require = createRequire(new URL('../../town-2d/package.json', import.meta.url))
const ts = require('typescript')
const render = ts.createSourceFile(
  'render.ts',
  readFileSync(new URL('../../town-2d/src/render.ts', import.meta.url), 'utf8'),
  ts.ScriptTarget.Latest,
  true
)
const town = render.statements.find((n) => ts.isClassDeclaration(n) && n.name.text === 'TownMap')
let onZoom
function findCamera(node) {
  if (ts.isNewExpression(node) && node.expression.getText(render) === 'MapCamera')
    onZoom = node.arguments[3].getText(render)
  ts.forEachChild(node, findCamera)
}
findCamera(town)
const refresh = town.members.find((n) => n.name?.getText(render) === 'refreshRooms').getText(render)
const markerScale = town.members
  .find((n) => n.name?.getText(render) === 'applyMarkerScale')
  .getText(render)
const placesInView = town.members
  .find((n) => n.name?.getText(render) === 'placesInView')
  .getText(render)
const source = ts.transpileModule(
  `class Refresh { ${refresh}; ${markerScale}; ${placesInView} }; function cameraCallback() { return ${onZoom} }; globalThis.Refresh = Refresh; globalThis.cameraCallback = cameraCallback`,
  { compilerOptions: { target: ts.ScriptTarget.ES2022 } }
).outputText
const roomExports = {}
vm.runInNewContext(
  ts.transpileModule(
    readFileSync(new URL('../../town-2d/src/map/rooms.ts', import.meta.url), 'utf8'),
    { compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 } }
  ).outputText,
  { exports: roomExports, require: () => ({ OUTDOOR_SPACE: 'town_outdoor' }) }
)
const context = { VILLAGER_HEIGHT: 180 }
vm.runInNewContext(source, context)
function map() {
  const state = {
    markers: 0,
    residents: [],
    props: 0,
    peekChecks: 0,
    covers: 0,
    center: [200, 0],
  }
  const rooms = new roomExports.RoomCovers(([x]) => (x < 100 ? 'house' : 'town_outdoor'))
  const m = Object.assign(new context.Refresh(), {
    zoom: 2,
    entries: [],
    selectedId: null,
    directorFocus: null,
    placing: false,
    peek: { peeked: null, pinned: null },
    rooms,
    camera: {
      getViewBox: () => [state.center[0] - 10, -10, 20, 20],
      unproject: (p) => p,
      project: (p) => p,
    },
    residents: {
      setCovered: () => state.covers++,
      getMemberAnchor: () => [20, 0],
    },
    hd: {
      houses: [{ id: 'house' }],
      setVillagers: (placements, fresh) => state.residents.push({ placements, fresh }),
      setOpenRooms() {},
      setProps: () => {
        state.props++
        return []
      },
    },
    bubbles: { setZoom() {} },
    applyMarkerScale: () => state.markers++,
    checkPeek: () => state.peekChecks++,
    villagerPlacements: (covered) => [{ id: 'resident', visible: !covered([20, 0]) }],
    coverProps: () => [],
    anchorProps() {},
  })
  return { m, state, pan: context.cameraCallback.call(m) }
}

test('镜头平移不重复计算标记比例或居民放置，缩放仍刷新标记', () => {
  const { m, state, pan } = map()
  m.refreshRooms()
  pan(2)
  pan(2)
  assert.equal(state.markers, 0)
  assert.equal(state.residents.length, 1)
  assert.equal(state.covers, 1)
  assert.equal(state.peekChecks, 2)
  pan(2.5)
  assert.equal(state.markers, 1)
})

test('近景平移继续掀屋顶、等待盖严后隐藏居民，新名册及非镜头更新仍同步', () => {
  const { m, state, pan } = map()
  m.refreshRooms()
  assert.equal(state.residents.at(-1).placements[0].visible, false)
  state.center = [20, 0]
  pan(2)
  assert.equal(state.residents.at(-1).placements[0].visible, true)
  assert.equal(state.props, 2)
  const opened = state.residents.length
  pan(2)
  assert.equal(state.residents.length, opened)
  m.refreshRooms(true)
  assert.equal(state.residents.at(-1).fresh, true)
  assert.equal(state.residents.length, opened + 1)
  // 选择、附身、population、道具等既有调用仍可同步人物输入，即使覆盖未变。
  m.refreshRooms()
  assert.equal(state.residents.length, opened + 2)
  state.center = [200, 0]
  pan(2)
  assert.equal(state.residents.at(-1).placements[0].visible, true)
  assert.equal(m.rooms.closed(['house']), true)
  m.refreshRooms()
  assert.equal(state.residents.at(-1).placements[0].visible, false)
})

test('现有容器resize入口在整图倍率不变时仍按实际屏幕比例更新标记', () => {
  const { m, state, pan } = map()
  let resized
  const cameraExports = {}
  vm.runInNewContext(
    ts.transpileModule(
      readFileSync(new URL('../../town-2d/src/map/camera.ts', import.meta.url), 'utf8'),
      { compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 } }
    ).outputText,
    {
      exports: cameraExports,
      require: (name) => (name === './grid' ? { PIXEL: 6 } : { isCompact: () => false }),
      AbortController,
      window: { devicePixelRatio: 1 },
      ResizeObserver: class {
        constructor(callback) {
          resized = callback
        }
        observe() {}
      },
    }
  )
  const { MapCamera } = cameraExports
  // 仅跳过输入绑定和缩放按钮DOM；实际尺寸、fitScale、viewBox、resize回调均走生产代码。
  MapCamera.prototype.installZoomControls = function () {
    this.zoomValue = this.zoomInBtn = this.zoomOutBtn = {}
    this.zoomReadout = { classList: { toggle() {} } }
  }
  MapCamera.prototype.installPanZoom = function (_, initial) {
    this.vb = [...initial]
    this.vb0 = [...initial]
  }
  let width = 200
  let screenReads = 0
  const styles = new Map()
  const container = {
    get clientWidth() {
      return width
    },
    get clientHeight() {
      return width
    },
    getBoundingClientRect: () => ({ width, height: width }),
  }
  const svg = {
    classList: { toggle() {} },
    setAttribute() {},
    getScreenCTM: () => {
      screenReads++
      return { a: width / 1200 }
    },
    style: { setProperty: (key, value) => styles.set(key, value) },
  }
  const camera = new MapCamera(svg, container, [0, 0, 1200, 1200], pan, () => {})
  Object.assign(m, {
    camera,
    svg,
    zoom: 1,
    applyMarkerScale: context.Refresh.prototype.applyMarkerScale,
    placeDestination() {},
    prompts: { setScale() {} },
  })
  Object.assign(m.residents, { setView() {} })
  m.applyMarkerScale()
  assert.equal(Number(styles.get('--marker-scale')), 1)
  resized()
  width = 400
  resized()
  assert.equal(camera.zoom, 1)
  assert.equal(m.zoom, 1)
  assert.ok(Math.abs(Number(styles.get('--marker-scale')) - 8 / 9) < 0.0001)
  const readsAfterResize = screenReads
  camera.applyViewBox()
  assert.equal(screenReads, readsAfterResize, '随后平移仍不能读CTM或重算标记比例')
})

test('摆道具固定倍率跨地点平移会更新可见格子，沿用细节状态且不读取CTM', () => {
  const { m, state, pan } = map()
  const overlayExports = {}
  vm.runInNewContext(
    ts.transpileModule(
      readFileSync(new URL('../../town-2d/src/map/placeOverlay.ts', import.meta.url), 'utf8'),
      { compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 } }
    ).outputText,
    { exports: overlayExports, require: () => ({}) }
  )
  let path = ''
  const overlay = Object.assign(Object.create(overlayExports.PlaceOverlay.prototype), {
    visibleKey: null,
    cellPaths: new Map([
      ['A', 'M190 -10h20v20h-20Z'],
      ['B', 'M390 -10h20v20h-20Z'],
    ]),
    free: {
      setAttribute: (_, value) => {
        path = value
      },
    },
  })
  Object.assign(m, {
    placing: true,
    placeDetailOn: true,
    placeOverlay: overlay,
    placeGrids: new Map([
      ['A', {}],
      ['B', {}],
    ]),
    spatial: {
      svg_units_per_metre: 1,
      floors: [
        { id: 'A', bounds: { x: 190, y: -10, w: 20, h: 20 } },
        { id: 'B', bounds: { x: 390, y: -10, w: 20, h: 20 } },
      ],
    },
    svg: { getScreenCTM: () => assert.fail('固定倍率平移不应读取CTM') },
    placeCellPixels: () => assert.fail('固定倍率平移应复用placeDetailOn'),
  })
  overlay.setVisible(m.placesInView())
  assert.equal(path, 'M190 -10h20v20h-20Z')
  state.center = [400, 0]
  pan(2)
  assert.equal(path, 'M390 -10h20v20h-20Z')
  assert.equal(state.markers, 0)
  m.placeDetailOn = false
  state.center = [200, 0]
  pan(2)
  assert.equal(path, '', '细节状态关闭时平移仍隐藏全部格子')
})
