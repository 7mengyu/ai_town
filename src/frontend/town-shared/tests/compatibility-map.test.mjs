import test from 'node:test'
import assert from 'node:assert/strict'
import { existsSync, readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import vm from 'node:vm'

const require = createRequire(new URL('../../town-2d/package.json', import.meta.url))
const ts = require('typescript')
const map = (file) => new URL('../../town-2d/src/' + file, import.meta.url)
const compile = (source) =>
  ts.transpileModule(source, {
    compilerOptions: {
      target: ts.ScriptTarget.ES2022,
      module: ts.ModuleKind.CommonJS,
    },
  }).outputText
function methods(file, name, keys, globals = {}) {
  const ast = ts.createSourceFile(
    file.pathname,
    readFileSync(file, 'utf8'),
    ts.ScriptTarget.Latest,
    true
  )
  const type = ast.statements.find((n) => n.name?.text === name)
  const source = type.members
    .filter((m) => keys.includes(m.name?.getText(ast)))
    .map((m) => m.getText(ast))
    .join('\n')
  return vm.runInNewContext(compile('(class { ' + source + ' })'), globals).prototype
}
function node(tag, attrs = {}, content = '') {
  return {
    tag,
    attrs,
    content,
    children: [],
    style: {},
    setAttribute(k, v) {
      this.attrs[k] = v
    },
    append(...els) {
      this.children.push(...els)
    },
    prepend(el) {
      this.children.unshift(el)
    },
    replaceChildren(...els) {
      this.children = els
    },
    remove() {
      this.removed = true
    },
  }
}

test('兼容画质可存取，实际渲染参数沿用 low', () => {
  const settings = new Map()
  const quality = {}
  vm.runInNewContext(compile(readFileSync(new URL('../src/quality.ts', import.meta.url), 'utf8')), {
    exports: quality,
    require: () => ({ isTouch: () => false }),
    localStorage: { getItem: (k) => settings.get(k), setItem: (k, v) => settings.set(k, v) },
  })
  quality.saveQuality('compat')
  assert.equal(quality.storedQuality(), 'compat')
  assert.equal(quality.effectiveQuality('compat'), 'low')
  assert.equal(quality.qualityLabels.compat, '兼容')
})

test('兼容 CPU 人物帧和 Canvas 在换帧时才上传，贴图首行对应脚底', () => {
  const THREE = require('three')
  const people = methods(map('map/hd2d/villagers.ts'), 'Villagers', ['sprite'])
  const v = {
    mesh: new THREE.Mesh(),
    data: new Uint8Array([1, 2, 3, 4, 5, 6, 7, 8]),
    drawn: 'walk-right',
  }
  people.all = new Map([['a', v]])
  assert.equal(typeof people.sprite, 'function')
  const uploads = []
  const canvas = {
    style: {},
    getContext: () => ({
      createImageData: () => ({ data: new Uint8ClampedArray(8) }),
      putImageData: (img) => uploads.push([...img.data]),
    }),
  }
  const r = methods(map('map/residents.ts'), 'ResidentLayer', ['paintSprite'], {
    RIG_W: 1,
    RIG_H: 2,
    PIXEL: 6,
    VILLAGER_SCALE: 1,
    el: node,
    document: { createElement: () => canvas },
  })
  const group = node('g')
  r.positions = new Map([['a', [10, 20]]])
  r.villagers = new Map([['a', { g: group }]])
  r.paintSprite('a', people.sprite('a'))
  r.paintSprite('a', people.sprite('a'))
  assert.equal(group.children.length, 1)
  assert.deepEqual(uploads, [[5, 6, 7, 8, 1, 2, 3, 4]])
  v.drawn = 'walk-left'
  r.paintSprite('a', people.sprite('a'))
  assert.equal(uploads.length, 2)
})

test('玩家预测点也是姓名、身形点击组与气泡的位置，导演和化身共用地图帧', () => {
  const c = methods(map('render.ts'), 'TownMap', [
    'getDrawnPos',
    'setFrameHook',
    'beforeFrame',
    'followVillagers',
  ])
  const followed = []
  Object.assign(c, {
    flat: { villagers: { drawnAt: () => [21, 35] } },
    entries: [{ member: { id: 'me' } }],
    camera: { project: (p) => p },
    residents: { getMemberPos: () => [20, 30], follow: (id, p) => followed.push([id, ...p]) },
    bubbles: { follow: (id, p) => followed.push([id, ...p]) },
  })
  assert.deepEqual([...c.getDrawnPos('me')], [21, 35])
  c.followVillagers()
  assert.deepEqual(followed, [
    ['me', 1, 5],
    ['me', 1, 5],
  ])
  let frame = 0
  assert.equal(
    c.setFrameHook((t) => {
      frame = t
      return true
    }),
    true
  )
  c.beforeFrame(123)
  assert.equal(frame, 123)
})

test('地图以服务端米制圈和地点画危险区、预告、天线及炉位，结束后清空', () => {
  const file = map('map/hd2d/gameModes/flat.ts')
  assert.ok(existsSync(file), '缺少平面玩法表达')
  const exported = {}
  vm.runInNewContext(compile(readFileSync(file, 'utf8')), {
    exports: exported,
    require: () => ({ el: node }),
  })
  const g = node('g')
  const draw = (view) =>
    exported.drawFlatMode(g, view, 6, (locale) => (locale === 'plaza' ? { x: 27, z: 31 } : null))
  draw({
    kind: 'tide',
    phase: 'rising',
    edge: { center: [3, 4], radius: 5 },
    next: { center: [1, 2], radius: 2 },
  })
  const circles = g.children.filter((e) => e.tag === 'circle')
  assert.deepEqual(
    circles.map((e) => [e.attrs.cx, e.attrs.cy, e.attrs.r]),
    [
      [18, 24, 30],
      [6, 12, 12],
    ]
  )
  assert.ok(g.children.some((e) => e.tag === 'path' && e.attrs['fill-rule'] === 'evenodd'))
  draw({ kind: 'swordholder', antenna: 'plaza' })
  assert.ok(g.children.some((e) => e.tag === 'text' && e.content.includes('天线')))
  draw({ kind: 'frostlight', generator: 'plaza', stations: [{ name: '炉心', locale: 'plaza' }] })
  assert.ok(g.children.some((e) => e.tag === 'text' && e.content.includes('炉心')))
  draw({ kind: 'tide', phase: 'over' })
  assert.equal(g.children.length, 0)
  draw(null)
  assert.equal(g.children.length, 0)
})

test('手动立体档取消正在准备的兼容切换，兼容画面可切回立体', () => {
  const c = methods(map('render.ts'), 'TownMap', ['setRenderQuality'])
  const switches = []
  Object.assign(c, { renderQualityChoice: 'auto', switchRenderer: (flat) => switches.push(flat) })
  c.setRenderQuality('compat')
  c.flat = {}
  c.setRenderQuality('high')
  assert.deepEqual(switches, [true, false])
})

// CPU 实物测试使用项目安装的 Three 几何、贴图和人物 rig，只提供二维画布像素缓冲。
function loadCPU(entry, globals) {
  const modules = new Map()
  function load(url) {
    if (modules.has(url.href)) return modules.get(url.href)
    const out = {}
    modules.set(url.href, out)
    vm.runInNewContext(
      compile(readFileSync(url, 'utf8')),
      {
        ...globals,
        exports: out,
        require: (name) => {
          if (name.endsWith('.css')) return {}
          if (name === 'three') return require('three')
          const file = name.startsWith('town-shared/')
            ? new URL('../src/' + name.slice('town-shared/'.length) + '.ts', import.meta.url)
            : new URL(name + '.ts', url)
          return load(file)
        },
      },
      { filename: url.pathname }
    )
    return out
  }
  return load(entry)
}

test('二维 Canvas 环境使用真实 Villagers 像素、AvatarMotion 校正和 AI 缓冲步态', () => {
  let now = 0
  const globals = {
    performance: { now: () => now },
    document: {
      createElement() {
        return {
          getContext(kind) {
            assert.equal(kind, '2d')
            return {
              createImageData: (w, h) => ({ data: new Uint8ClampedArray(w * h * 4) }),
              putImageData() {},
            }
          },
        }
      },
    },
  }
  const { Villagers } = loadCPU(map('map/hd2d/villagers.ts'), globals)
  const { tiltOf } = loadCPU(map('map/hd2d/layout.ts'), globals)
  const { AvatarMotion } = loadCPU(map('map/avatarMotion.ts'), globals)
  const scene = new (require('three').Scene)()
  const v = new Villagers(scene, tiltOf(82))
  v.setLowQuality(true)
  const motion = new AvatarMotion(() => true)
  motion.sample({ space: 'field', position: [0, 0] }, 0)
  const town = methods(map('render.ts'), 'TownMap', ['liveMotion', 'setAvatarMotion'], globals)
  Object.assign(town, { motion, walkPoint: (at) => at.position.map((x) => x * 12) })
  v.setLiveMotion(town.liveMotion())
  const a = { id: 'me', look: 'a', visible: true, live: true, x: 0, y: 0 }
  const b = { id: 'ai', look: 'b', visible: true, x: 0, y: 0 }
  v.sync([a, b], true)
  town.setAvatarMotion([1, 0], 8)
  const sprites = new Set()
  const positions = []
  for (now = 16; now <= 480; now += 16) {
    if (now === 288) town.setAvatarMotion([1, 0], 8)
    if (now === 96) v.sync([a, { ...b, x: 40 }], true)
    if (now === 192) v.sync([a, { ...b, x: 80 }], true)
    v.step(now)
    assert.ok(Math.abs(v.drawnAt('me')[0] - now * 0.096) < 0.001)
    sprites.add(v.sprite('me').key)
    positions.push(v.drawnAt('ai')[0])
  }
  assert.ok(positions.some((x) => x > 0 && x < 40))
  assert.ok(new Set(positions).size > 4)
  assert.ok(sprites.size > 2)
  assert.ok(v.sprite('ai').data.some((x) => x > 0))
  town.setAvatarMotion([0, 0], 8)
  const before = v.drawnAt('me')[0]
  motion.sample({ space: 'field', position: [before / 12, 1] }, now)
  v.step(now + 16)
  assert.ok(v.drawnAt('me')[1] > 0 && v.drawnAt('me')[1] < 12)
  v.dispose()
  assert.equal(scene.children.length, 0)
})

test('异步换画面在换档与离页后丢弃过期地面，无 WebGL 只挂一个平面', async () => {
  const pending = []
  const mounts = []
  let webgl = false
  const globals = {
    AbortController,
    cancelAnimationFrame() {},
    console: { warn() {}, error() {} },
    prepareGround: () => new Promise((resolve) => pending.push(resolve)),
    paintGround: () => ({}),
    require: (name) =>
      name.endsWith('/flatScene')
        ? {
            FlatScene: class {
              constructor() {
                mounts.push('flat')
              }
              dispose() {
                mounts.push('dispose flat')
              }
            },
          }
        : {
            HdScene: class {
              constructor() {
                if (!webgl) throw Error('WebGL unavailable')
                mounts.push('hd')
              }
              setQualityChoice() {}
              dispose() {
                mounts.push('dispose hd')
              }
            },
          },
  }
  const c = methods(
    map('render.ts'),
    'TownMap',
    ['switchRenderer', 'setRenderQuality', 'restoreShot', 'dispose'],
    globals
  )
  Object.assign(c, {
    ground: {},
    svg: { parentElement: {}, classList: { remove() {} }, remove() {} },
    scene: { showTerrain: () => node('image') },
    camera: { shot: () => ({ center: [1, 2], width: 30 }), setShot() {}, dispose() {} },
    rooms: {},
    residents: { clearSprites() {}, dispose() {} },
    positions: { dispose() {} },
    markReady() {},
    abort: new AbortController(),
    peek: { stop() {}, pin() {} },
    followVillagers() {},
    attachHd() {},
    showFlat() {},
    loaded() {},
  })
  await c.switchRenderer(false)
  assert.deepEqual(mounts, ['flat'])
  webgl = true
  const toHD = c.switchRenderer(false)
  c.setRenderQuality('compat')
  pending.shift()({})
  await toHD
  assert.deepEqual(mounts, ['flat'])
  const restored = c.switchRenderer(false)
  pending.shift()({})
  await restored
  assert.deepEqual(mounts, ['flat', 'hd', 'dispose flat'])
  const toFlat = c.switchRenderer(true)
  c.dispose()
  pending.shift()({})
  await toFlat
  assert.deepEqual(mounts, ['flat', 'hd', 'dispose flat', 'dispose hd'])
})

test('平面图跟随行走者移动当前交互标签，未知地点仍提供玩法地点文字', () => {
  const c = methods(map('render.ts'), 'TownMap', [
    'setAvatarPrompts',
    'paintFlat',
    'getDrawnPos',
    'followVillagers',
  ])
  let drawn = [32, 48]
  const layer = node('g')
  layer.removeAttribute = (k) => delete layer.attrs[k]
  Object.assign(c, {
    flat: { villagers: { drawnAt: () => drawn } },
    entries: [],
    camera: { project: (p) => p },
    prompts: { layer, update: (prompts, position) => position(prompts[0]) },
    residents: { getMemberPos: () => [0, 0] },
  })
  c.setAvatarPrompts([{ kind: 'person', target: 'me', focused: true }])
  drawn = [42, 53]
  c.paintFlat()
  assert.equal(layer.attrs.transform, 'translate(10,5)')
  const api = {}
  vm.runInNewContext(compile(readFileSync(map('map/hd2d/gameModes/flat.ts'), 'utf8')), {
    exports: api,
    require: () => ({ el: node }),
  })
  assert.match(
    api.drawFlatMode(node('g'), { kind: 'swordholder', antenna: '失联区' }, 12, () => null),
    /天线.*失联区/
  )
})

test('从非零方位和俯角切平面保留地面取景，像素点击换算为同一室内寻路坐标', () => {
  class Point {
    constructor(x, y) {
      Object.assign(this, { x, y })
    }
    matrixTransform(m) {
      return new Point(this.x * m.a + m.e, this.y * m.d + m.f)
    }
  }
  const cameraType = methods(
    map('map/camera.ts'),
    'MapCamera',
    [
      'project',
      'unproject',
      'setYaw',
      'setVerticalScale',
      'shot',
      'setShot',
      'viewSize',
      'groundAt',
      'clientToView',
    ],
    { PIXEL: 6, DOMPoint: Point }
  ).constructor
  const camera = Object.assign(new cameraType(), {
    yaw: 0,
    yawSin: 0,
    yawCos: 1,
    vScale: 1,
    scale: 3,
    size: () => [300, 200],
    center: [252, 348],
    applyViewBox() {},
    stopZoomAnimation() {},
    setViewPresets() {},
    svg: {
      setAttribute() {},
      getScreenCTM() {
        return {
          inverse() {
            return { a: 2, d: 2, e: camera.center[0] - 300, f: camera.center[1] - 200 }
          },
        }
      },
    },
  })
  camera.setYaw(56)
  camera.setVerticalScale(0.54)
  const shot = camera.shot()
  const c = methods(
    map('render.ts'),
    'TownMap',
    ['showFlat', 'restoreShot', 'walkTargetAt', 'walkTarget', 'walkDirection'],
    { performance }
  )
  const noop = () => {}
  const motion = {}
  Object.assign(c, {
    flat: {
      villagers: { setLiveMotion: (m) => assert.equal(m, motion), setPicked: noop, step: noop },
      setGameMode: noop,
    },
    camera,
    svg: { classList: { remove: noop, add: noop } },
    groundLayer: { removeAttribute: noop },
    rooms: { clear: noop },
    peek: { pin: noop },
    scene: { props: new Map(), spaceAt: () => 'room', toLocal: (_, p) => [p[0] - 24, p[1] - 12] },
    residents: { setCovered: noop, setProjection: noop },
    coverProps: noop,
    applyMarkerScale: noop,
    standLabels: noop,
    setAvatarPrompts: noop,
    liveMotion: () => motion,
    refreshRooms: noop,
    paintFlat: noop,
    houseAt: () => null,
    avatarActive: true,
    walkUnit: 12,
  })
  c.showFlat(shot)
  assert.equal(camera.vScale, 1)
  assert.equal(camera.yaw, 0)
  const after = camera.shot()
  assert.ok(Math.hypot(after.center[0] - shot.center[0], after.center[1] - shot.center[1]) < 1e-9)
  assert.equal(after.width, shot.width)
  assert.deepEqual([...c.walkDirection([1, 0])], [1, 0])
  const target = c.walkTargetAt(camera.groundAt(150, 100))
  assert.equal(target.space, 'room')
  assert.ok(Math.abs(target.position[0] - 19) < 1e-9 && Math.abs(target.position[1] - 28) < 1e-9)
})

test('平面霜灯 HUD 使用真实玩法操作回执，名册刷新公告、工作徽章与人数', async () => {
  function element(tag) {
    return Object.assign(node(tag), {
      dataset: {},
      listeners: new Map(),
      classList: { toggle() {} },
      append(...els) {
        for (const e of els) {
          e.parentElement = this
          this.children.push(e)
        }
      },
      addEventListener(k, f) {
        this.listeners.set(k, f)
      },
      dispatchEvent(e) {
        this.listeners.get(e.type)?.(e)
        if (e.bubbles) this.parentElement?.dispatchEvent(e)
      },
    })
  }
  const globals = {
    document: { createElement: element },
    window: { matchMedia: () => ({ matches: false }) },
    CustomEvent,
  }
  const { FrostlightLook } = loadCPU(map('map/hd2d/gameModes/frostlight.ts'), globals)
  const controls = loadCPU(new URL('../src/gameModeControls.ts', import.meta.url), globals)
  const look = new FrostlightLook()
  const hud = element('section')
  const sent = []
  controls.bindGameModeControls(
    hud,
    (command, done) => {
      sent.push(command)
      done(true, '收到')
    },
    new AbortController().signal,
    false
  )
  look.mount(hud)
  look.setLowQuality(true)
  const view = {
    kind: 'frostlight',
    generator: 'plaza',
    phase: 'storm',
    until: 100,
    now: 20,
    heat: 1,
    fuel: 3,
    food: 4,
    materials: 2,
    policies: {},
    people: [{ id: 'a', name: '阿明', work: { kind: 'tend' } }],
    news: [{ text: '寒潮抵达' }],
  }
  look.apply(view, 12)
  assert.equal(look.root.hidden, false)
  assert.equal(look.history.children[0].textContent, '寒潮抵达')
  assert.equal(look.badges().get('a').name, 'frostlight-care')
  look.actions.find((a) => a.command.action === 'heat' && a.command.target === '2').node.onclick()
  await new Promise((resolve) => setImmediate(resolve))
  assert.equal(sent[0].target, '2')
  assert.match(look.fields.get('receipt').textContent, /收到/)
  look.apply({ ...view, people: [], news: [{ text: '居民撤离' }] }, 12)
  assert.equal(look.people.size, 0)
  assert.equal(look.history.children[0].textContent, '居民撤离')
  look.apply(null, 12)
  assert.equal(look.root.hidden, true)
})

test('兼容场景只续一个可见帧循环，名册和输入唤醒人物，静止只推进时钟和镜头', () => {
  const requests = new Map()
  let serial = 0
  let active = false
  const events = []
  const document = { hidden: false, createElement: node }
  const exported = {}
  vm.runInNewContext(compile(readFileSync(map('map/flatScene.ts'), 'utf8')), {
    exports: exported,
    document,
    requestAnimationFrame: (fn) => {
      requests.set(++serial, fn)
      return serial
    },
    cancelAnimationFrame: (id) => requests.delete(id),
    require: (name) =>
      ({
        three: { Scene: require('three').Scene },
        'town-shared/svg': { el: node },
        './hd2d/layout': { tiltOf: () => ({}) },
        './hd2d/villagers': {
          Villagers: class {
            active() {
              return active
            }
            step() {
              events.push('people')
            }
            advanceClock() {
              events.push('clock')
            }
            setLowQuality() {}
            setAir() {}
            dispose() {
              events.push('dispose')
            }
          },
        },
        './hd2d/gameModes': {
          gameModeLooks: () => [
            {
              step() {
                throw Error('平面调用了装饰时钟')
              },
            },
          ],
          landmarkSpot: () => () => null,
          mountModeLooks() {},
        },
      })[name],
  })
  const scene = new exported.FlatScene(
    {},
    {},
    { after() {} },
    { clientWidth: 800, clientHeight: 600, closest: () => null },
    () => events.push('paint'),
    () => events.push('camera')
  )
  const tick = () => {
    assert.equal(requests.size, 1)
    const [id, fn] = [...requests][0]
    requests.delete(id)
    fn(id * 16)
  }
  tick()
  tick()
  scene.requestDraw()
  scene.requestDraw()
  tick()
  active = true
  tick()
  document.hidden = true
  tick()
  scene.dispose()
  assert.deepEqual(events, [
    'people',
    'paint',
    'camera',
    'clock',
    'camera',
    'people',
    'paint',
    'camera',
    'people',
    'paint',
    'camera',
    'dispose',
  ])
  assert.equal(requests.size, 0)
})

test('重复静止名册推进时钟，只有人物、视口或语义改变才唤醒兼容绘制', () => {
  const frames = []
  const log = []
  const globals = {
    document: { hidden: false },
    requestAnimationFrame: (fn) => {
      frames.push(fn)
      return frames.length
    },
  }
  const flat = new (methods(
    map('map/flatScene.ts'),
    'FlatScene',
    ['loop', 'requestDraw'],
    globals
  ).constructor)()
  let movement = false
  let semantic = false
  let samples = 0
  const v = methods(map('map/hd2d/villagers.ts'), 'Villagers', ['setView'])
  Object.assign(v, {
    view: [-Infinity, -Infinity, Infinity, Infinity],
    sync(_, fresh) {
      if (fresh) samples++
      return semantic
    },
    active: () => movement,
    step: () => log.push('step'),
    advanceClock: () => log.push('clock'),
  })
  Object.assign(flat, {
    villagers: v,
    container: { clientWidth: 800, clientHeight: 500, closest: () => null },
    beforeFrame() {},
    paint: () => log.push('paint'),
  })
  const box = [0, 0, 800, 500]
  const town = methods(map('render.ts'), 'TownMap', ['refreshRooms', 'update'], {
    VILLAGER_HEIGHT: 120,
  })
  Object.assign(town, {
    flat,
    rosters: 2,
    residents: { update() {} },
    camera: { getViewBox: () => [...box] },
    syncFocus() {},
    villagerPlacements: () => [],
  })
  const next = () => {
    town.update([])
    flat.loop(samples * 100)
  }
  next()
  log.length = 0
  for (let i = 0; i < 10; i++) next()
  assert.equal(samples, 11)
  assert.deepEqual(log, Array(10).fill('clock'))
  movement = true
  next()
  movement = false
  box[0] += 20
  next()
  semantic = true
  next()
  assert.deepEqual(log.slice(10), ['step', 'paint', 'step', 'paint', 'step', 'paint'])
})

function switchHarness() {
  const noop = () => {}
  let fails = false
  let width = 200
  let resized
  const cameraLib = {}
  const globals = {
    performance,
    AbortController,
    cancelAnimationFrame: noop,
    window: { devicePixelRatio: 1 },
    ResizeObserver: class {
      constructor(cb) {
        resized = cb
      }
      observe() {}
    },
    require: (name) => (name === './grid' ? { PIXEL: 6 } : { isCompact: () => false }),
  }
  vm.runInNewContext(compile(readFileSync(map('map/camera.ts'), 'utf8')), {
    ...globals,
    exports: cameraLib,
  })
  const prototype = cameraLib.MapCamera.prototype
  prototype.installPanZoom = function (_, initial) {
    this.vb0 = this.vb = [...initial]
  }
  prototype.installZoomControls = function () {
    this.zoomValue = this.zoomInBtn = this.zoomOutBtn = {}
    this.zoomReadout = { classList: { toggle: noop } }
  }
  prototype.setViewPresets = noop
  const svg = {
    classList: { toggle: noop, remove: noop, add: noop },
    setAttribute: noop,
    parentElement: {},
  }
  const container = {
    clientWidth: 200,
    clientHeight: 200,
    getBoundingClientRect: () => ({ width, height: width }),
  }
  const camera = new cameraLib.MapCamera(svg, container, [0, 0, 1200, 1200], noop, noop)
  camera.resetView()
  const resources = new Set()
  const image = () => {
    const el = {
      remove() {
        resources.delete(el)
      },
    }
    resources.add(el)
    return el
  }
  class H {
    dispose() {
      this.disposed = true
    }
  }
  // FlatScene 的 DOM 与 RAF 使用可追踪的宿主资源，卸载仍执行真实 dispose。
  const flatLib = {}
  const flatGlobals = {
    ...globals,
    document: { createElement: () => Object.assign(image(), { append: noop }) },
    requestAnimationFrame: image,
    cancelAnimationFrame: (handle) => handle?.remove(),
    require: (name) =>
      ({
        three: { Scene: require('three').Scene },
        'town-shared/svg': { el: () => image() },
        './hd2d/layout': { tiltOf: () => ({}) },
        './hd2d/villagers': {
          Villagers: class {
            setLiveMotion() {}
            setPicked() {}
            setAir() {}
            setLowQuality() {}
            step() {}
            dispose() {}
            drawnAt() {
              return [10, 10]
            }
            sprite() {
              return { visible: true, key: 'idle', data: new Uint8Array(4) }
            }
          },
        },
        './hd2d/gameModes': {
          gameModeLooks: () => [],
          landmarkSpot: () => () => null,
          mountModeLooks: noop,
        },
      })[name],
  }
  flatGlobals.document.createElement = (tag) =>
    tag === 'span' ? node(tag) : Object.assign(image(), { append: noop })
  vm.runInNewContext(compile(readFileSync(map('map/flatScene.ts'), 'utf8')), {
    ...flatGlobals,
    exports: flatLib,
  })
  const F = flatLib.FlatScene
  let loads = 0
  const town = methods(
    map('render.ts'),
    'TownMap',
    [
      'switchRenderer',
      'showFlat',
      'paintFlat',
      'beforeFrame',
      'followWatched',
      'restoreShot',
      'startReady',
    ],
    {
      ...globals,
      console: { warn: noop, error: noop },
      prepareGround: async () => ({}),
      paintGround: () => ({}),
      require: (name) => (name.endsWith('/flatScene') ? { FlatScene: F } : { HdScene: H }),
    }
  )
  const old = new H()
  const group = node('g')
  group.removeAttribute = noop
  const residents = methods(
    map('map/residents.ts'),
    'ResidentLayer',
    ['paintSprite', 'clearSprites'],
    {
      RIG_W: 1,
      RIG_H: 1,
      PIXEL: 1,
      VILLAGER_SCALE: 1,
      el: node,
      document: {
        createElement: () => ({
          getContext: () =>
            fails
              ? null
              : { createImageData: () => ({ data: new Uint8ClampedArray(4) }), putImageData: noop },
        }),
      },
    }
  )
  Object.assign(residents, {
    villagers: new Map([['a', { g: group }]]),
    positions: new Map([['a', [10, 10]]]),
    setCovered: noop,
    setProjection: noop,
  })
  Object.assign(town, {
    camera,
    hd: old,
    ground: {},
    svg,
    scene: { showTerrain: image, props: new Map() },
    rooms: { clear: noop },
    peek: { pin: noop },
    groundLayer: { removeAttribute: noop, after: noop },
    residents,
    entries: [{ member: { id: 'a' } }],
    coverProps: noop,
    applyMarkerScale: noop,
    standLabels: noop,
    setAvatarPrompts: noop,
    followVillagers: noop,
    liveMotion: () => null,
    getDrawnPos: () => [10, 10],
    refreshRooms: noop,
    watched: { id: 'a', last: null, recentre: true },
    attachHd: noop,
    loaded: () => loads++,
    onRenderNotice: noop,
  })
  return {
    town,
    old,
    resources,
    group,
    camera,
    setFail: (v) => {
      fails = v
    },
    resize: () => {
      width += 30
      resized()
    },
    loads: () => loads,
  }
}

test('整图中仍跟随某人，双向切档后下一帧不抢镜头，resize仍重算整图', async () => {
  const { town, camera, resize } = switchHarness()
  const modes = []
  town.onRenderModeChange = () => modes.push(town.flat ? 'flat' : 'hd')
  for (const flat of [true, false]) {
    await town.switchRenderer(flat)
    assert.equal(camera.showingWhole, true)
    assert.equal(town.beforeFrame(100), false)
    resize()
    assert.equal(camera.showingWhole, true)
    assert.equal(camera.scale, camera.fitScale())
  }
  assert.deepEqual(modes, ['flat', 'hd'])
})

test('底图已挂载而首个人物 Canvas2D 失败，保留旧 HD、清除平面资源并可同档重试', async () => {
  const h = switchHarness()
  h.setFail(true)
  await h.town.switchRenderer(true)
  assert.equal(h.old.disposed, undefined)
  assert.equal(h.town.hd, h.old)
  assert.equal(h.town.flat, undefined)
  assert.equal(h.resources.size, 0)
  assert.equal(h.group.children.filter((e) => !e.removed).length, 0)
  assert.equal(h.loads(), 0)
  h.setFail(false)
  await h.town.switchRenderer(true)
  assert.ok(h.town.flat)
  assert.equal(h.old.disposed, true)
  assert.equal(h.loads(), 1)
})

test('静止化身收到不同的权威落点仍会重画，重复相同落点继续空闲', () => {
  const globals = {
    performance: { now: () => 100 },
    document: {
      createElement: () => ({
        getContext: () => ({
          createImageData: (w, h) => ({ data: new Uint8ClampedArray(w * h * 4) }),
          putImageData() {},
        }),
      }),
    },
  }
  const { Villagers } = loadCPU(map('map/hd2d/villagers.ts'), globals)
  const { tiltOf } = loadCPU(map('map/hd2d/layout.ts'), globals)
  const v = new Villagers(new (require('three').Scene)(), tiltOf(82))
  v.setLowQuality(true)
  const me = { id: 'me', look: 'a', visible: true, live: true, x: 0, y: 0 }
  let x = 0
  v.setLiveMotion({ at: () => [x, 0], active: () => false, walking: () => false })
  v.sync([me], true)
  v.step(100)
  assert.equal(v.sync([me], true), false)
  x = 600
  assert.equal(v.active(), false)
  assert.equal(v.sync([{ ...me, x }], true), true)
  v.step(116)
  assert.deepEqual([...v.drawnAt('me')], [600, 0])
  assert.equal(v.sync([{ ...me, x }], true), false)
  v.dispose()
})

test('首屏平面初始化失败让 ready 报错，同档重试建立新的就绪承诺', async () => {
  const h = switchHarness()
  h.town.hd = undefined
  h.setFail(true)
  const first = (h.town.ready = h.town.startReady())
  const failed = assert.rejects(first, /人物画布/)
  await h.town.switchRenderer(true)
  await failed
  assert.equal(h.loads(), 0)
  assert.equal(h.resources.size, 0)
  h.setFail(false)
  h.town.loaded = () => h.town.markReady()
  const retry = h.town.switchRenderer(true)
  assert.notEqual(first, h.town.ready)
  await retry
  await h.town.ready
  assert.ok(h.town.flat)
})
