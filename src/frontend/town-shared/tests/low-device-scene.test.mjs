import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import vm from 'node:vm'

const require = createRequire(new URL('../../town-2d/package.json', import.meta.url))
const ts = require('typescript')
const THREE = require('three')
const sceneUrl = new URL('../../town-2d/src/map/hd2d/scene.ts', import.meta.url)
const compile = (source) => ts.transpileModule(source, {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS },
}).outputText
function parse(url) {
  return ts.createSourceFile(url.pathname, readFileSync(url, 'utf8'), ts.ScriptTarget.Latest, true)
}
function members(url, className, names) {
  const source = parse(url)
  const type = source.statements.find((node) => ts.isClassDeclaration(node) && node.name.text === className)
  return names.map((name) => type.members.find((node) => node.name?.getText(source) === name).getText(source)).join('\n')
}

const quality = {}
vm.runInNewContext(compile(readFileSync(new URL('../src/quality.ts', import.meta.url), 'utf8')), {
  exports: quality,
  require: () => ({ isTouch: () => false }),
})
const source = members(sceneUrl, 'HdScene', [
  'loop', 'tick', 'draw', 'setOpenRooms', 'stepRooms', 'setQuality', 'resize', 'request', 'enableBlurPasses',
  'addGlow', 'modelsOf', 'capture', 'grab', 'pauseQualitySampling', 'setQualityChoice', 'syncView', 'readView',
])
const movement = members(new URL('./villagers.ts', sceneUrl), 'Villagers', [
  'active', 'advanceClock', 'step',
])
const context = {
  DISSOLVE_MS: 160, MOTION_MS: 1000 / 60 - 2, BEAT_MS: 30, devicePixelRatio: 2,
  PIXEL: 6, VILLAGER_SCALE: 2, VILLAGER_HEIGHT: 24, CAMERA_DISTANCE_PER_VIEW_HEIGHT: 2.17, MAX_CAMERA_DISTANCE: 3600,
  document: { hidden: false, querySelector: () => null }, performance: { now: () => 100 }, requestAnimationFrame: () => 1,
  ...quality, ...loadHdModule('./glsl.ts'), villagerLight: { uShape: {} }, THREE,
  ...loadHdModule('./perf.ts'),
  onStandee: (sprite, x, y, _, tilt) => sprite.position.set(x, tilt.pitch, y),
}
vm.runInNewContext(compile(`class Scene { ${source} } class Residents { ${movement} }
  Object.assign(globalThis, { Scene, Residents })`), context)

function scene() {
  const calls = []
  const record = (name, value) => (...args) => {
    calls.push([name, ...args]); return value
  }
  let ratio = 1
  const renderer = {
    shadowMap: { enabled: true },
    domElement: { width: 2560, height: 1440 },
    getPixelRatio: () => ratio,
    setPixelRatio: (value) => { ratio = value },
    setSize: record('size'),
    setDrawingBufferSize: (w, h, value) => { ratio = value; calls.push(['size', w, h]) },
    render: record('main'),
  }
  const residents = Object.assign(new context.Residents(), {
    all: new Map(), setAir() {}, setLowQuality() {}, advanceClock() {}, pending: () => false,
    step: record('residents'), lanterns: () => [], umbrellas: () => [],
  })
  const m = Object.assign(new context.Scene(), {
    container: { clientWidth: 2560, clientHeight: 1440, closest: () => null },
    scene: { fog: {}, traverse() {} }, camera: {}, fog: {}, renderer,
    quality: 'high', depthBlur: 'cinema', lastDraw: 100, lastTick: 100, reduceMotion: { matches: false },
    weather: { step: record('weather', { light: false, changed: true }), setLowQuality() {} },
    lightmap: { setCarried() {}, render: record('lightmap'), setOpenRooms() {}, setLowQuality() {} },
    villagers: residents, seaTime: {}, volumetric: { uniforms: { time: {} }, setDetail() {} },
    fauna: { step: record('fauna'), setEnabled() {}, setTilt() {} }, motes: { step: record('motes'), points: {} },
    smoke: { step: record('smoke'), setTilt() {}, group: {} }, sprays: [{ step: record('spray'), points: {} }],
    horizon: { step: record('horizon'), setLowQuality() {} },
    steam: { step: record('steam'), setTilt() {}, mesh: {} }, petals: { step: record('petals'), points: {} },
    beams: [], flares: [], flipbooks: [], looks: [], upright: [], glows: [], modelGlows: new Set(),
    finish: { uniforms: { seed: {}, grain: {}, aberration: {} } },
    composer: { render: record('composer'), setPixelRatio() {}, setSize: record('composer size') },
    sceneDepth: { setSamples: record('samples') }, reflection: { setScale() {} },
    bloom: {}, bokeh: {}, tiltShift: [{ uniforms: { res: { value: { set() {} } } } }],
    grass: { setDensity: record('grass'), setTilt() {} }, trail: {},
    readView() {}, syncView() {}, applyLight() {}, updateTiltShift() {}, stepFocus() {}, flare() {},
    reveals: new Map([['house', { amount: { value: 0 }, moving: false, open: false }]]),
    houseGroups: new Map([['house', { visible: true }]]), rooms: new Map([['house', { visible: false }]]),
    onRoomsClosed: (ids) => calls.push(['closed', ...ids]),
    autoQuality: { sample() {}, pause() {}, reset() {} },
    gpu: { on: false },
  })
  return { m, calls }
}

function withSlowAutoScene(check) {
  const { m } = scene()
  const events = []
  const samples = []
  let now = 100
  const oldNow = context.performance.now
  context.performance.now = () => now
  m.renderer.getContext = () => ({
    getExtension: () => null,
    RENDERER: 1,
    getParameter: () => 'WebKit WebGL',
  })
  m.gpu = new context.GpuTimer(m.renderer)
  m.renderer.render = m.composer.render = () => { now += 5 }
  m.autoQuality = new context.AutoQuality()
  const sample = m.autoQuality.sample.bind(m.autoQuality)
  m.autoQuality.sample = (quality, t, cpu, interval) => {
    samples.push([quality, cpu, interval])
    return sample(quality, t, cpu, interval)
  }
  m.onNotice = () => { events.push(m.quality) }
  m.onCompatibilityRequired = () => { events.push('compatibility') }
  const run = (from, to, beforeFrame) => {
    for (let t = from; t <= to; t += 100) {
      now = t
      beforeFrame?.(t)
      m.loop(t)
    }
  }
  try {
    m.setQualityChoice('auto')
    check({ m, run, events, samples })
  } finally {
    context.performance.now = oldNow
  }
}

function viewControls(m) {
  let box = '0 0 800 450'
  Object.assign(m, {
    svg: { getAttribute: (name) => name === 'viewBox' ? box : null },
    camera: new THREE.OrthographicCamera(),
    viewTarget: new THREE.Vector3(),
    dissolveCell: {},
    tilt: { sin: 1, cos: 0, yawSin: 0, yawCos: 1 },
    seaPath: { uPathFrom: { value: new THREE.Vector2() }, uPathFade: {} },
    waterInView: () => false,
    readView: context.Scene.prototype.readView,
    syncView: context.Scene.prototype.syncView,
  })
  m.villagers.setTexelPx = m.villagers.setView = () => {}
  m.weather.setView = m.horizon.setView = m.volumetric.setView = () => {}
  m.motes.setScale = m.petals.setScale = m.sprays[0].setScale = m.grass.setScale = m.fauna.setScale = () => {}
  m.reflection.uniforms = { uReflStreak: { value: new THREE.Vector2() } }
  m.syncView()
  return (x, width = 800) => {
    box = `${x} 0 ${width} 450`
    m.syncView()
  }
}

test('普通 AI 持续走动时高、中档都按实际帧距逐档降低', () => {
  withSlowAutoScene(({ m, run, events, samples }) => {
    const resident = {
      path: [{ t: 100, x: 0, y: 0 }, { t: 40_100, x: 400, y: 0 }], at: [0, 0], walked: 0,
    }
    Object.assign(m.villagers, {
      low: false, last: 100, latest: 40_100, play: 100, rate: 1,
      advanceClock: context.Residents.prototype.advanceClock,
      step: context.Residents.prototype.step,
      moveTo: (v, x, y) => { v.at = [x, y] },
      face() {}, footfall() {}, frame() {}, stepSpot() {}, stepBeam() {}, turnToward() {}, lookAround() {},
    })
    m.villagers.all.set('resident', resident)
    run(200, 35_000)
    assert.ok(resident.at[0] > 300)
    assert.deepEqual(events, ['mid', 'low', 'compatibility'])
    for (const level of ['high', 'mid', 'low']) {
      assert.ok(samples.some(([quality, cpu, interval]) => quality === level && cpu === 5 && interval === 100))
    }
    resident.path = [{ t: 40_100, x: resident.at[0], y: resident.at[1] }]
    run(35_100, 35_200, () => m.request())
    assert.deepEqual(samples.at(-1), ['low', 5, undefined])
  })
})

test('连续拖动和滚轮缩放从实际 SVG 视口绘制的帧距逐档降低', () => {
  withSlowAutoScene(({ m, run, events, samples }) => {
    const setView = viewControls(m)
    // 模拟拖动和滚轮缩放后的 viewBox MutationObserver。
    run(200, 35_000, (t) => {
      if (t <= 8_000) setView(t / 100)
      else setView(80, 800 + (t - 8_000) / 100)
    })
    assert.deepEqual(events, ['mid', 'low', 'compatibility'])
    for (const level of ['high', 'mid', 'low']) {
      assert.ok(samples.some(([quality, cpu, interval]) => quality === level && cpu === 5 && interval === 100))
    }
  })
})

test('背景节拍、孤立视口变更和同步补画之间不计运动帧距', () => {
  withSlowAutoScene(({ m, run, events, samples }) => {
    const setView = viewControls(m)
    m.copy = () => ({})
    run(200, 8_000, (t) => {
      if (t % 1_000 === 0) setView(t / 100)
      if (t % 1_000 === 200) m.request()
    })
    assert.deepEqual(events, [])
    assert.ok(samples.every(([, cpu, interval]) => cpu === 5 && interval === undefined))
    run(8_100, 8_200, (t) => setView(t / 100))
    assert.deepEqual(samples.at(-1), ['high', 5, 100])
    const count = samples.length
    m.resize()
    m.capture(256, 256, () => {})
    assert.equal(samples.length, count)
    run(8_300, 8_300, () => setView(83))
    assert.deepEqual(samples.at(-1), ['high', 5, undefined])
  })
})

test('低档按需空闲后连续慢帧先预热 3 秒，再观察完整的严重窗口', () => {
  withSlowAutoScene(({ m, run, events, samples }) => {
    const setView = viewControls(m)
    m.setQuality('low')
    run(200, 500)
    assert.equal(samples.length, 1)
    run(1000, 5900, (t) => setView(t / 100))
    assert.deepEqual(events, [])
    run(6000, 6000, () => setView(60))
    assert.deepEqual(events, ['compatibility'])
  })
})

test('切到低档时清除完整档的 GPU 通道历史与待处理查询', () => {
  const { m } = scene()
  const deleted = []
  let query = 0
  let ready = true
  const gl = {
    getExtension: () => ({ TIME_ELAPSED_EXT: 1, GPU_DISJOINT_EXT: 2 }),
    getParameter: () => false,
    QUERY_RESULT_AVAILABLE: 3,
    QUERY_RESULT: 4,
    createQuery: () => ++query,
    beginQuery() {},
    endQuery() {},
    getQueryParameter: (_, parameter) => parameter === 3 ? ready : 5e6,
    deleteQuery: (q) => { deleted.push(q) },
  }
  m.renderer.getContext = () => gl
  m.gpu = new context.GpuTimer(m.renderer)
  m.gpu.on = true
  m.overlay = { reset() {} }
  m.gpu.time('泛光', () => {})
  m.gpu.endFrame()
  assert.equal(m.gpu.average(1), 5)
  ready = false
  m.gpu.time('体积光', () => {})
  m.gpu.endFrame()
  m.gpu.on = false
  m.setQuality('low')
  assert.equal(m.gpu.samples.size, 0)
  assert.equal(m.gpu.average(1), undefined)
  assert.deepEqual(deleted, [1, 2])
})

test('低档画布按实际容器限制 DPR、宽高和总像素', () => {
  const { m } = scene()
  m.setQuality('low')
  assert.equal(m.renderer.getPixelRatio(), 0.5)
  assert.equal(quality.renderPixelRatio('low', 1440, 1440, 2), 2 / 3)
  assert.equal(quality.renderPixelRatio('low', 640, 360, 2), 1)
  assert.equal(quality.renderPixelRatio('mid', 2560, 1440, 2), 1.5)
  assert.equal(quality.renderPixelRatio('high', 2560, 1440, 3), 2)
})

test('低档静止停止环境计算，只在请求时直接画主场景，回到高档恢复特效', () => {
  const { m, calls } = scene()
  m.setQuality('low')
  assert.equal(m.renderer.shadowMap.enabled, false)
  assert.equal(m.scene.fog, null)
  assert.equal(m.motes.points.visible, false)
  assert.equal(m.steam.mesh.visible, false)
  assert.ok(calls.some(([name, n]) => name === 'samples' && n === 0))
  assert.ok(!calls.some(([name]) => name === 'composer size'))
  calls.length = 0
  m.loop(140)
  m.loop(180)
  assert.deepEqual(calls, [])
  m.request()
  m.loop(197)
  assert.deepEqual(calls, [['residents', 197], ['main', m.scene, m.camera]])

  m.setQuality('high')
  assert.equal(m.renderer.shadowMap.enabled, true)
  assert.equal(m.scene.fog, m.fog)
  assert.equal(m.motes.points.visible, true)
  assert.equal(m.steam.mesh.visible, true)
  assert.equal(m.reflection.enabled, true)
  assert.equal(m.bokeh.enabled, true)
  calls.length = 0
  m.loop(240)
  assert.ok(calls.some(([name]) => name === 'weather'))
  assert.ok(calls.some(([name]) => name === 'lightmap'))
  assert.ok(calls.some(([name]) => name === 'composer'))
})

test('AI 插值缓冲还有路径时和玩家走同一个快帧入口', () => {
  const { m, calls } = scene()
  m.quality = 'low'
  const villager = { path: [{ t: 100, x: 0, y: 0 }, { t: 200, x: 50, y: 0 }], at: [0, 0], walked: 0 }
  Object.assign(m.villagers, {
    low: true, last: 100, latest: 200, play: 100, rate: 1,
    advanceClock: context.Residents.prototype.advanceClock,
    step: context.Residents.prototype.step,
    moveTo: (v, x, y) => { v.at = [x, y] },
    face() {}, footfall() {}, frame() {}, stepSpot() {},
  })
  m.villagers.all.set('resident', villager)
  m.loop(117)
  assert.deepEqual(villager.at, [8.5, 0])
  assert.deepEqual(calls, [['main', m.scene, m.camera]])
})

test('场景计时只记录 loop 的可见画面，连续运动才记帧间隔', () => {
  const { m } = scene()
  const samples = []
  m.autoQuality.sample = (quality, _, cpu, interval) => { samples.push([quality, cpu, interval]) }
  let now = 100
  const oldNow = context.performance.now
  context.performance.now = () => now
  const main = m.renderer.render
  m.renderer.render = (...args) => { main(...args); now += 12 }
  m.beforeDraw = () => m.cameraMoving
  m.copy = () => ({})
  const loop = (t) => { now = t; m.loop(t) }
  try {
    m.setQuality('low')
    m.request()
    loop(117)
    loop(150)
    m.request()
    loop(200)
    m.cameraMoving = true
    loop(217)
    loop(225) // 120Hz 的主动限帧
    loop(234)
    now = 252
    m.resize()
    m.grab(256)
    m.capture(256, 256, () => {})
    m.cameraMoving = true
    loop(330)
    m.cameraMoving = false
    m.setQuality('high')
    loop(380)
    loop(450) // 背景节拍间隔不记作卡顿
    assert.deepEqual(samples, [
      ['low', 12, undefined], ['low', 12, undefined],
      ['low', 12, undefined], ['low', 12, 17], ['low', 12, undefined],
      ['high', 0, undefined], ['high', 0, undefined],
    ])
  } finally {
    context.performance.now = oldNow
  }
})

test('手动档切换回自动时从当前 WebGL 后端起步，低档慢窗口只通知一次', () => {
  const { m } = scene()
  let renderer = 'ANGLE (NVIDIA GeForce)'
  let rendererReads = 0
  m.renderer.getContext = () => ({
    getExtension: () => null,
    RENDERER: 1,
    getParameter: () => { rendererReads++; return renderer },
  })
  m.autoQuality = new context.AutoQuality()
  let now = 100
  let requests = 0
  m.onCompatibilityRequired = () => { requests++ }
  const oldNow = context.performance.now
  context.performance.now = () => now
  m.renderer.render = () => { now += 120 }
  m.beforeDraw = () => true
  const run = (from, to) => {
    m.cameraMoving = true
    for (let t = from; t <= to; t += 500) {
      now = t
      m.loop(t)
    }
  }
  try {
    m.setQualityChoice('auto')
    assert.equal(m.quality, 'high')
    m.setQualityChoice('low')
    run(500, 8000)
    assert.equal(requests, 0)
    assert.equal(rendererReads, 1)
    renderer = 'Microsoft Basic Render Driver'
    m.setQualityChoice('auto')
    assert.equal(m.quality, 'low')
    assert.equal(rendererReads, 2)
    run(8500, 12500)
    assert.equal(requests, 0)
    run(13000, 21000)
    assert.equal(requests, 1)
  } finally {
    context.performance.now = oldNow
  }
})

test('隐藏标签、零高和 hidden 祖先暂停画质采样，预览模态框关闭后恢复', () => {
  const { m } = scene()
  const samples = []
  let paused = 0
  let ancestorHidden = false
  let modal = false
  m.autoQuality.sample = () => { samples.push(m.quality) }
  m.autoQuality.pause = () => { paused++ }
  m.container.closest = (selector) => selector === '[hidden]' ? ancestorHidden : true
  const oldQuery = context.document.querySelector
  context.document.querySelector = () => modal
  try {
    m.loop(140)
    context.document.hidden = true
    m.loop(180)
    context.document.hidden = false
    m.container.clientHeight = 0
    m.loop(220)
    m.container.clientHeight = 1440
    ancestorHidden = true
    m.loop(260)
    ancestorHidden = false
    modal = true
    m.loop(300)
    assert.deepEqual(samples, ['high'])
    assert.equal(paused, 4)
    modal = false
    m.loop(340)
    assert.deepEqual(samples, ['high', 'high'])
  } finally {
    context.document.hidden = false
    context.document.querySelector = oldQuery
  }
})

test('低档屋顶立即开合并通知室内人物隐藏，高档仍渐变', () => {
  const { m, calls } = scene()
  m.quality = 'low'
  m.setOpenRooms(new Set(['house']))
  assert.equal(m.houseGroups.get('house').visible, false)
  assert.equal(m.rooms.get('house').visible, true)
  m.setOpenRooms(new Set())
  assert.equal(m.houseGroups.get('house').visible, true)
  assert.equal(m.rooms.get('house').visible, false)
  assert.deepEqual(calls, [['closed', 'house']])
  m.quality = 'high'
  m.setOpenRooms(new Set(['house']))
  m.stepRooms(180)
  assert.equal(m.reveals.get('house').amount.value, 0.5)
})

test('低档人物走路保留朝向、选中和玩法标记，只上传颜色贴图', () => {
  const context = { PIXEL: 6, VILLAGER_SCALE: 2, STRIDE: 2, frameKey: () => 'frame', bodyOf: () => ({}) }
  const frame = members(new URL('./villagers.ts', sceneUrl), 'Villagers', ['frame'])
  vm.runInNewContext(compile(`globalThis.Residents = class { ${frame} }`), context)
  const badge = { kind: 'flare' }
  const m = Object.assign(new context.Residents(), {
    low: true, view: [-10, -10, 10, 10], texelPx: 3, climate: {}, picked: 'a',
    sway: () => 1, sky: true, wearOf: () => ({ umbrella: true }), moodNow: () => 'happy',
    signNow: () => undefined, quirkNow: () => undefined, badges: new Map([['a', badge]]),
  })
  const v = {
    id: 'a', mesh: { visible: true, position: { x: 0, z: 0 } },
    at: [0, 0], offset: [0, 0], moving: true, dir: 'left', walked: 4, cue: {},
    map: new THREE.DataTexture(), normalMap: new THREE.DataTexture(),
    acting: { frame: (moment) => { v.moment = moment; return moment } },
    rig: { draw: (_, colors, normals) => { colors[0] = 255; if (normals) normals[0] = 255 } },
    data: new Uint8Array(4), normals: new Uint8Array(4),
  }
  m.frame(v, 100)
  assert.deepEqual([v.moment.dir, v.moment.stride, v.moment.pick, v.moment.badge], ['left', 2, 'pick', badge])
  assert.equal(v.moment.lively, false)
  assert.equal(v.data[0], 255)
  assert.equal(v.normals[0], 0)
  assert.equal(v.map.version, 1)
  assert.equal(v.normalMap.version, 0)
})

test('低档炉子保留热区标记并停掉火焰、动态灯和蒸汽', () => {
  const url = new URL('./gameModes/frostlightFurnace.ts', sceneUrl)
  const source = members(url, 'FrostlightFurnace', ['set', 'step'])
  const context = { window: { matchMedia: () => ({ matches: false }) } }
  vm.runInNewContext(compile(`globalThis.Furnace = class { ${source} }`), context)
  const m = Object.assign(new context.Furnace(), {
    low: true, group: new THREE.Group(), flames: new THREE.Group(), halo: new THREE.Object3D(),
    ring: new THREE.Object3D(), steam: [new THREE.Mesh()], lamp: new THREE.PointLight(),
    fire: new THREE.MeshBasicMaterial(), glow: new THREE.MeshBasicMaterial(),
  })
  m.set({ heat: 3, fuel: 2 }, { x: 30, z: 40 })
  assert.deepEqual(m.group.position.toArray(), [30, 0, 40])
  assert.equal(m.ring.visible, true)
  assert.ok(m.ring.scale.x > 1)
  assert.equal(m.flames.visible, false)
  assert.equal(m.steam[0].visible, false)
  assert.equal(m.lamp.visible, false)
  assert.equal(m.step(10), false)
})

test('低档水滴按警报进度更新位置且静止，结局后立即清除', () => {
  const url = new URL('./gameModes/swordholderDrop.ts', sceneUrl)
  const source = members(url, 'Droplet', ['set', 'step', 'along'])
  const file = parse(url)
  const reach = file.statements
    .filter((node) => ts.isVariableStatement(node) && ['REACH', 'reach'].includes(node.declarationList.declarations[0].name.getText(file)))
    .map((node) => node.getText(file)).join('\n')
  const context = {}
  vm.runInNewContext(compile(`${reach}\nglobalThis.Drop = class { ${source} }`), context)
  const m = Object.assign(new context.Drop(), {
    low: true, aimed: true, state: { kind: 'none' }, group: new THREE.Group(),
    start: new THREE.Vector3(0, 0, 0), target: new THREE.Vector3(100, 0, 0),
    drop: new THREE.Sprite(), halo: new THREE.Sprite(), flash: new THREE.Sprite(),
    trail: [new THREE.Sprite()], rings: [], puffs: [new THREE.Sprite()],
  })
  m.set({ kind: 'coming', progress: 0.25, fresh: false })
  assert.ok(Math.abs(m.drop.position.x - 52.03125) < 1e-5)
  assert.equal(m.drop.visible, true)
  assert.equal(m.puffs[0].visible, false)
  assert.equal(m.step(10), false)
  m.set({ kind: 'failed', fresh: true })
  assert.equal(m.group.visible, false)
})

test('低档隐藏灯的光晕，低档新建和改变显隐的道具在高档按当前状态恢复', () => {
  const modelUrl = new URL('./propModels.ts', sceneUrl)
  const modelMethods = members(modelUrl, 'PropModels', ['sync', 'setLowQuality', 'setTilt', 'lights'])
  vm.runInNewContext(compile(`globalThis.PropModels = class {
    ${modelMethods}
    constructor(hooks) { this.hooks = hooks; this.all = new Map(); this.group = new THREE.Group() }
    build(p) { return { group: new THREE.Group(), lamps: [{ at: new THREE.Vector3(p.x, 0, p.y),
      reach: 4, color: new THREE.Color(1, 1, 1), on: 0, sprite: this.hooks.glow(p.x, 0, p.y, 4, 0) }] } }
    applyPicked() {}
    remove(id) { this.all.delete(id) }
  }`), context)
  const { m } = scene()
  Object.assign(m, {
    scene: new THREE.Scene(), flat: new THREE.Group(), tilt: { pitch: 1 }, lightSources: [],
    props: {}, weather: { setLowQuality() {}, shade() {} },
    lightmap: { setLowQuality() {}, shade() {}, level: () => 1, setSources() {} },
  })
  const lamp = m.addGlow(new THREE.Texture(), 10, 20, 0, 4, 0)
  const models = m.modelsOf()
  const existing = { id: 'existing', x: 10, y: 20, visible: true }
  models.sync([existing])
  const toggled = models.all.get(existing.id).lamps[0].sprite
  for (const place of m.upright) place(m.tilt)
  m.setQuality('low')
  assert.equal(toggled.visible, false)
  const p = { id: 'prop', x: 30, y: 40, visible: true }
  const q = { id: 'hidden', x: 50, y: 60, visible: false }
  models.sync([{ ...existing, visible: false }, p, q])
  const prop = models.all.get(p.id).lamps[0].sprite
  const hidden = models.all.get(q.id).lamps[0].sprite
  assert.equal(lamp.visible, false)
  assert.equal(prop.visible, false)
  assert.equal(hidden.visible, false)
  m.tilt = { pitch: 2 }
  for (const place of m.upright) place(m.tilt)
  assert.equal(lamp.position.y, 1)
  assert.equal(prop.position.y, 0)
  m.setQuality('high')
  assert.equal(lamp.visible, true)
  assert.equal(prop.visible, true)
  assert.equal(hidden.visible, false)
  assert.equal(toggled.visible, false)
  assert.equal(prop.position.y, 2)
})

function loadHdModule(file) {
  const exports = {}
  vm.runInNewContext(compile(readFileSync(new URL(file, sceneUrl), 'utf8')), {
    exports,
    require: (name) => name === 'three' ? THREE : { PIXEL: 6, MARGIN: 12 },
  })
  return exports
}

test('墙 AO 只在完整材质中绑定，低档仍运行其他材质改写', () => {
  const { wallAo } = loadHdModule('./ao.ts')
  const wall = new THREE.MeshLambertMaterial()
  wall.onBeforeCompile = (shader) => { shader.uniforms.base = { value: 1 } }
  wallAo(wall, 32)
  const compileWall = () => {
    const shader = { uniforms: {}, vertexShader: THREE.ShaderLib.lambert.vertexShader,
      fragmentShader: THREE.ShaderLib.lambert.fragmentShader }
    wall.onBeforeCompile(shader)
    return shader.uniforms
  }
  assert.equal(compileWall().uWallTop.value, 32)
  wall.defines = { TOWN_LOW: 1 }
  assert.equal(compileWall().uWallTop, undefined)
  assert.equal(compileWall().base.value, 1)
  delete wall.defines.TOWN_LOW
  assert.equal(compileWall().uWallTop.value, 32)
})

test('低档新增人物和屋顶显隐不启用脚底投影，高档恢复在人物最新位置', () => {
  const url = new URL('./villagers.ts', sceneUrl)
  const methods = members(url, 'Villagers', ['setLowQuality', 'sync', 'create', 'moveTo', 'face', 'stepSpot'])
  const context = {
    THREE, performance: { now: () => 100 }, RIG_W: 2, RIG_H: 2, VILLAGER_SCALE: 1, REFLECTION_SKIP: 1,
    Acting: class {}, STEP: 10, TURN_HOLD_MS: 10, PIXEL: 6, JUMP: 400,
    owns: () => ({}), pixelFilter: (v) => v, standee: () => new THREE.Mesh(), shadeVillager() {},
    stand: (m, x, y) => m.position.set(x, 0, y),
  }
  vm.runInNewContext(compile(`globalThis.Residents = class { ${methods} }`), context)
  const m = Object.assign(new context.Residents(), {
    all: new Map(), prints: [], heard: new Map(), rigs: new Map([['look', {}]]), latest: 0,
    scene: new THREE.Scene(), tilt: { yawCos: 1, yawSin: 0 }, lift: () => 5,
    contactGeometry: new THREE.PlaneGeometry(), contactMaterial: new THREE.MeshBasicMaterial(),
    cue() {}, frame() {}, picked: 'visible', spot: new THREE.Mesh(),
  })
  const old = { id: 'old', look: 'look', x: 5, y: 7, visible: true }
  const added = { id: 'visible', look: 'look', x: 20, y: 30, visible: true }
  m.sync([old])
  const shadow = m.all.get(old.id).contact
  m.setLowQuality(true)
  assert.equal(shadow.visible, false)
  m.sync([old, added])
  const latest = m.all.get(added.id)
  assert.equal(latest.contact.visible, false)
  m.sync([{ ...old, visible: false }, { ...added, visible: false }])
  m.sync([{ ...old, visible: false }, added])
  m.moveTo(latest, 40, 50)
  assert.deepEqual(latest.contact.position.toArray(), [0, 0, 0])
  m.stepSpot(100)
  assert.equal(m.spot.visible, true)
  m.setLowQuality(false)
  assert.equal(shadow.visible, false)
  assert.equal(latest.contact.visible, true)
  assert.deepEqual(latest.contact.position.toArray(), [40, 5.35, 50])
})

test('低档更新光源不替换实例缓冲，高档应用最后一份光源', () => {
  const { LightMap } = loadHdModule('./lightmap.ts')
  const m = new LightMap(4, 4, [])
  const lamp = { kind: 'lamp', x: 4, y: 5, reach: 4, color: new THREE.Color(1, 1, 1), on: 0.1 }
  m.setSources([lamp])
  const before = m.geometry.getAttribute('iRect')
  m.setLowQuality(true)
  m.setLit(1)
  m.setSources([])
  m.setSources([{ ...lamp, x: 20 }])
  assert.equal(m.geometry.getAttribute('iRect'), before)
  m.setLowQuality(false)
  assert.equal(m.geometry.instanceCount, 1)
  assert.deepEqual([...m.geometry.getAttribute('iRect').array], [16, 1, 24, 9])
  assert.equal(m.geometry.getAttribute('iParams').getW(0), 1)
  m.dispose()
})
