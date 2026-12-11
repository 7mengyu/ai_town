import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import vm from 'node:vm'

const require = createRequire(new URL('../../town-2d/package.json', import.meta.url))
const ts = require('typescript')
const THREE = require('three')
const hd = new URL('../../town-2d/src/map/hd2d/', import.meta.url)
function source(file, names) {
  const code = readFileSync(new URL(file, hd), 'utf8')
  const ast = ts.createSourceFile(file, code, ts.ScriptTarget.Latest, true)
  return ast.statements
    .filter((n) => names.includes(n.name?.text))
    .map((n) => n.getText(ast))
    .join('\n')
}
function load(code, globals) {
  const exports = {}
  const js = ts.transpileModule(code.replaceAll('import.meta.env.DEV', 'false'), {
    compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS },
  }).outputText
  vm.runInNewContext(js, { ...globals, exports })
  return exports
}
function harness() {
  const nodes = new Set(),
    frames = new Set(),
    observers = new Set(),
    resources = new Set(),
    contexts = new Set(),
    listeners = new Set()
  const element = (tag) => ({
    tag,
    style: {},
    remove() {
      nodes.delete(this)
    },
  })
  const container = { append: (n) => nodes.add(n), insertBefore: (n) => nodes.add(n) }
  let failure = 'none',
    seq = 0
  class Owned {
    constructor() {
      resources.add(this)
    }
    dispose() {
      resources.delete(this)
    }
  }
  class Group extends Owned {
    group = new THREE.Group()
    uniforms = {}
  }
  const queries = new Set()
  const { GpuTimer } = load(source('perf.ts', ['GpuTimer']), {})
  class Renderer extends Owned {
    domElement = element('canvas')
    shadowMap = {}
    constructor() {
      super()
      contexts.add(this)
    }
    forceContextLoss() {
      contexts.delete(this)
    }
    getContext() {
      return {
        getExtension: () => ({ TIME_ELAPSED_EXT: 1 }),
        createQuery: () => {
          const q = {}
          queries.add(q)
          return q
        },
        deleteQuery: (q) => queries.delete(q),
        beginQuery() {},
        endQuery() {},
      }
    }
  }
  class Observer {
    observe() {
      observers.add(this)
    }
    disconnect() {
      observers.delete(this)
    }
  }
  class Composer extends Owned {
    passes = []
    addPass(p) {
      this.passes.push(p)
    }
  }
  class Pass extends Owned {
    uniforms = {
      tDepth: {},
      dir: { value: new THREE.Vector2() },
      tLight: {},
      lightSize: { value: new THREE.Vector2() },
      tLook: {},
    }
  }
  const failAt = (stage) => {
    if (failure === stage) throw Error('injected ' + stage)
  }
  const noop = () => {}
  const env = {
    THREE: { ...THREE, WebGLRenderer: Renderer },
    document: {
      createElement: element,
      addEventListener(type, _, { signal }) {
        listeners.add(type)
        signal.addEventListener('abort', () => listeners.delete(type), { once: true })
      },
    },
    performance,
    AbortController,
    console,
    MutationObserver: Observer,
    ResizeObserver: class extends Observer {
      constructor() {
        super()
        failAt('second observer')
      }
    },
    requestAnimationFrame: () => {
      frames.add(++seq)
      return seq
    },
    cancelAnimationFrame: (id) => frames.delete(id),
    matchMedia: () => ({ matches: false }),
    storedPitch: () => 40,
    storedYaw: () => 0,
    tiltOf: () => ({}),
    storedDepthBlur: () => 'off',
    TILT_SHIFT_VIEW_HEIGHT: 1,
    PREVIEW_HOUR: 8,
    FOG_DENSITY: 0.01,
    Reflection: Owned,
    AutoQuality: class {},
    ChimneySmoke: class {
      group = new THREE.Group()
    },
    Villagers: Owned,
    PropStandees: Owned,
    gameModeLooks: () => [],
    Weather3D: class extends Owned {
      constructor() {
        failAt('weather')
        super()
      }
      reflectPuddles() {}
      useTrail() {}
    },
    Trail: Owned,
    REFLECTION_SKIP: 1,
    Horizon: class {},
    fromPx: (n) => n,
    fountainsOf: () => [],
    LightMap: class extends Owned {
      shade() {}
      setSources() {}
    },
    glowCanvas: () => ({}),
    landmarkSpot: () => noop,
    waterGridOf: () => ({}),
    tuftsOf: () => [],
    mownLawn: noop,
    Grass: Group,
    Fauna: Group,
    Motes: class {
      points = new THREE.Group()
    },
    PIXEL: 6,
    EffectComposer: Composer,
    SceneDepthPass: Pass,
    VolumetricPass: Pass,
    ShaderPass: Pass,
    tiltShader: {},
    gradeShader: {},
    finishShader: {},
    OutputPass: Pass,
    BokehPass: Pass,
    GlowPass: class extends Pass {
      constructor() {
        failAt('post')
        super()
      }
    },
    lookTexture: () => new THREE.Texture(),
    GpuTimer,
  }
  const code =
    source('gameModes/index.ts', ['mountModeLooks']) +
    '\n' +
    source('scene.ts', ['createComposerPasses', 'HdScene'])
  const { HdScene } = load(code, env)
  const p = HdScene.prototype
  for (const name of [
    'addHouses',
    'addRuins',
    'addPiers',
    'addBridges',
    'addStands',
    'addTrees',
    'addLamps',
    'setupSun',
    'setQualityChoice',
    'applyTilt',
    'resize',
  ])
    p[name] = noop
  p.addGround = () => ({})
  p.placeStandees = () => []
  p.installPitchControls = function () {
    this.pitchControl = element('pitch')
    container.append(this.pitchControl)
  }
  p.applyLight = function () {
    this.gpu.on = true
    this.gpu.time('初始化画面', noop)
    failAt('last init')
  }
  const make = (stage) => {
    failure = stage
    return new HdScene(
      { canvas: { width: 10, height: 10 }, spaces: [] },
      {
        width: 1,
        height: 1,
        wet: new Uint8Array(1),
        spring: [],
        docks: [],
        theme: { outer: 'ice', light: { sky: { day: '#fff' } } },
        decor: { vegetation: [] },
      },
      container,
      {},
      false,
      'low'
    )
  }
  const empty = () =>
    assert.deepEqual(
      [
        nodes.size,
        frames.size,
        observers.size,
        listeners.size,
        contexts.size,
        resources.size,
        queries.size,
      ],
      [0, 0, 0, 0, 0, 0, 0]
    )
  return { make, empty, nodes, frames, contexts }
}
for (const stage of ['weather', 'post', 'second observer', 'last init']) {
  test('HD 初始化在 ' + stage + ' 失败时释放已登记的资源，随后同一容器可成功重试', () => {
    const h = harness()
    for (let i = 0; i < 2; i++) {
      assert.throws(() => h.make(stage), new RegExp('injected ' + stage))
      h.empty()
    }
    const scene = h.make('none')
    assert.equal(h.frames.size, 1)
    assert.equal(h.contexts.size, 1)
    assert.equal(h.nodes.size, 3)
    scene.dispose()
    h.empty()
  })
}

test('打开的显示设置在自动切兼容和恢复 HD 后立即更新俯角行', async () => {
  const noop = () => {}
  const rows = new Map()
  const element = () => ({
    append: noop,
    addEventListener: noop,
    setAttribute: noop,
    querySelector: () => ({}),
  })
  const ui = load(
    source('../../../../town-shared/src/settings/display.ts', ['createDisplayPage']),
    {
      applyPlayerPreferences: noop,
      el: element,
      windowFullscreenAvailable: () => false,
      android: true,
      switchControl: () => ({ el: element(), set: noop }),
      segmented: () => ({ el: element(), set: noop }),
      settingRow: (name) => {
        const r = element()
        rows.set(name, r)
        return r
      },
      isTouch: () => false,
      document: { addEventListener: noop },
      motion: '系统',
      textSize: '标准',
      CHOICES: ['auto', 'compat'],
      depthBlurLabels: {},
      depthBlurNotes: {},
      qualityLabels: {},
      qualityNotes: {},
      storedQuality: () => 'auto',
      storedDepthBlur: () => 'off',
      syncFullscreen: noop,
    }
  )
  let hasHD = true
  const town = { mapPitch: () => (hasHD ? 45 : undefined) }
  const display = ui.createDisplayPage(town, true)
  display.onShow()
  const pitch = rows.get('地图俯角')
  assert.equal(pitch.hidden, false)
  hasHD = false
  town.onRenderModeChange?.()
  assert.equal(pitch.hidden, true)
  hasHD = true
  town.onRenderModeChange?.()
  assert.equal(pitch.hidden, false)
})

test('兼容地图重建 HD 在后期分配失败时继续可用，再选择 HD 后才交还旧平面', async () => {
  const h = harness()
  const file = new URL('../../render.ts', hd)
  const ast = ts.createSourceFile(
    'render.ts',
    readFileSync(file, 'utf8'),
    ts.ScriptTarget.Latest,
    true
  )
  const type = ast.statements.find((n) => n.name?.text === 'TownMap')
  const lifecycle = type.members.find((m) => m.name?.text === 'switchRenderer').getText(ast)
  let stage = 'post'
  const { Town } = load(`export class Town { ${lifecycle} }`, {
    AbortController,
    cancelAnimationFrame() {},
    console: { warn() {}, error() {} },
    require: () => ({
      HdScene: class {
        constructor() {
          return h.make(stage)
        }
      },
    }),
  })
  let disposed = 0,
    ready = 0
  const oldFlat = {
    dispose() {
      disposed++
    },
  }
  const town = Object.assign(new Town(), {
    flat: oldFlat,
    ground: {},
    camera: { shot: () => ({ center: [1, 2], width: 600 }) },
    svg: { parentElement: {}, classList: { remove() {} } },
    residents: { clearSprites() {} },
    restoreShot() {},
    attachHd() {},
    loaded() {
      ready++
    },
    followVillagers() {},
    onRenderNotice() {},
  })
  await town.switchRenderer(false)
  assert.equal(town.flat, oldFlat)
  assert.equal(disposed, 0)
  assert.equal(ready, 0)
  h.empty()
  stage = 'none'
  await town.switchRenderer(false)
  assert.equal(town.flat, undefined)
  assert.equal(disposed, 1)
  assert.equal(ready, 1)
  assert.equal(h.contexts.size, 1)
  assert.equal(h.frames.size, 1)
  town.hd.dispose()
  h.empty()
})
