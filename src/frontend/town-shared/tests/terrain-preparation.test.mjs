import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync, existsSync } from 'node:fs'
import { createRequire } from 'node:module'
import { createHash } from 'node:crypto'

const require = createRequire(new URL('../../town-2d/package.json', import.meta.url))
const ts = require('typescript')
const root = new URL('../../town-2d/src/', import.meta.url)
function loader(globals = {}, mocks = {}) {
  const modules = new Map()
  function load(url) {
    if (modules.has(url.href)) return modules.get(url.href)
    const exports = {}
    modules.set(url.href, exports)
    const source = readFileSync(url, 'utf8').replaceAll('import.meta.env.DEV', 'false')
    const compiled = ts.transpileModule(source, {
      compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
    }).outputText
    const context = {
      exports,
      console,
      structuredClone,
      Uint8Array,
      Uint32Array,
      Float32Array,
      Map,
      Set,
      TextEncoder,
      AbortController,
      DOMException,
      setTimeout,
      clearTimeout,
      queueMicrotask,
      globalThis: globals,
      ...globals,
      require(name) {
        if (name in mocks) return mocks[name]
        if (name.endsWith('?worker&url')) return { default: '/assets/terrain-worker-code-a.js' }
        if (name.startsWith('.')) {
          let next = new URL(name, url)
          if (!existsSync(next)) next = new URL(name + '.ts', url)
          if (!existsSync(next)) next = new URL(name + '/index.ts', url)
          return load(next)
        }
        return require(name)
      },
    }
    new Function(...Object.keys(context), compiled)(...Object.values(context))
    return exports
  }
  return (name) => load(new URL(name, root))
}

function memoryIDB() {
  const records = new Map()
  const state = { rejectWrites: false, puts: [], modes: [] }
  const database = {
    createObjectStore() {},
    close() {},
    transaction(name, mode) {
      state.modes.push(mode)
      const tx = {
        pending: 0,
        oncomplete: undefined,
        onabort: undefined,
        onerror: undefined,
        abort() {
          this.onabort?.()
        },
        objectStore() {
          const request = (run) => {
            tx.pending++
            const result = {}
            queueMicrotask(() => {
              try {
                result.result = run()
                result.onsuccess?.()
              } catch {
                tx.onerror?.()
              }
              tx.pending--
              queueMicrotask(() => {
                if (!tx.pending) tx.oncomplete?.()
              })
            })
            return result
          }
          return {
            get: (key) => request(() => structuredClone(records.get(key))),
            getAll: () => request(() => structuredClone([...records.values()])),
            put: (value) => {
              state.puts.push(value.key)
              return request(() => {
                if (state.rejectWrites) throw Error('write denied')
                return records.set(value.key, structuredClone(value))
              })
            },
            delete: (key) =>
              request(() => {
                if (state.rejectWrites) throw Error('write denied')
                return records.delete(key)
              }),
          }
        },
      }
      return tx
    },
  }
  return {
    records,
    state,
    factory: {
      open() {
        const request = {}
        queueMicrotask(() => {
          request.result = database
          request.onsuccess?.()
        })
        return request
      },
    },
  }
}
const load = loader()
const terrain = load('map/pixel/terrain.ts')
const themes = load('map/themes/index.ts')
const documents = ['2d-town', 'spring-valley', 'broken-towers'].map((name) =>
  JSON.parse(readFileSync(new URL(`../../../data/maps/${name}/map.json`, import.meta.url), 'utf8'))
)
const tinyAtlas = {
  schema_version: 1,
  canvas: { width: 120, height: 120 },
  regions: [],
  nodes: [],
  edges: [],
  spaces: [],
  stations: [],
  props: [],
  standees: [],
}
const theme = themes.themeOf(documents[0])
const tick = () => new Promise(setImmediate)
const digest = (ground) => {
  const hash = createHash('sha256')
  for (const name of [
    'base',
    'wet',
    'open',
    'path',
    'snowCover',
    'depth',
    'shore',
    'calm',
    'spring',
  ])
    if (ground[name]) hash.update(ground[name])
  hash.update(
    JSON.stringify({
      decor: {
        ...ground.decor,
        water: [...ground.decor.water],
        harbors: [...ground.decor.harbors],
      },
      docks: ground.docks,
      bridges: ground.bridges,
      pavilions: ground.pavilions,
    })
  )
  return hash.digest('hex')
}

test('三套内置地图的纯地形数据可克隆，保留同步接口的像素、Map与附属几何', () => {
  assert.equal(typeof terrain.groundDataOf, 'function')
  for (const document of documents) {
    const theme = themes.themeOf(document)
    const sync = terrain.groundOf(document.layout, theme)
    const data = terrain.groundDataOf(document.layout, terrain.groundStyle(theme))
    assert.equal(digest(data), digest(sync))
    assert.equal(data.theme, undefined)
    assert.equal(data.atlas, undefined)
    const cloned = structuredClone(data)
    assert.ok(cloned.base instanceof Uint32Array)
    assert.ok(cloned.decor.water instanceof Map)
    assert.equal(digest(cloned), digest(sync))
  }
})

test('异步渲染入口优先复用setup.ground，取消后不构造过期场景', async () => {
  const prepared = Promise.withResolvers()
  const calls = []
  const ground = { supplied: true }
  const renderer = loader(
    {},
    {
      './assets': {
        dataFromDocument: () => ({ atlas: {}, theme: {}, topology: {}, appearanceFor() {} }),
      },
      './render': {
        TownMap: class {
          constructor(options) {
            calls.push(options)
            this.ground = options.ground
          }
        },
      },
      './map/pixel/prepareGround': { prepareGround: () => prepared.promise },
      './essentialResources': { essentialImageUrls: () => [] },
      'town-shared/resources/essential': { prepareEssentialImages: async () => {} },
    }
  )('mapRenderers.ts')
  const document = { content_hash: 'test-hash', origin: 'builtin' }
  const rendered = await renderer.createMapRenderer(document, {}, { ground })
  assert.equal(rendered.ground, ground)
  const abort = new AbortController()
  const old = renderer.createMapRenderer(document, {}, { signal: abort.signal })
  abort.abort()
  prepared.resolve({})
  await assert.rejects(old, { name: 'AbortError' })
  assert.equal(calls.length, 1)
})

test('Worker结果使用transfer保留TypedArray和Map，不发送完整风格函数', () => {
  const messages = []
  const self = {
    postMessage(message, options) {
      messages.push(structuredClone(message, options))
    },
  }
  loader({ self })('map/pixel/terrain.worker.ts')
  const expected = terrain.groundOf(tinyAtlas, theme)
  self.onmessage({
    data: { atlas: tinyAtlas, style: terrain.groundStyle(theme), seed: terrain.TERRAIN_SEED },
  })
  assert.equal(messages.length, 1)
  assert.equal(digest(messages[0].data), digest(expected))
  assert.ok(messages[0].data.base instanceof Uint32Array)
  assert.ok(messages[0].data.decor.harbors instanceof Map)
})

test('派生缓存命中跨实例复用，损坏条目被删除，并限制两条及64MiB', async () => {
  const idb = memoryIDB()
  const cache = loader({ indexedDB: idb.factory })('map/pixel/groundCache.ts')
  const data = terrain.groundDataOf(tinyAtlas, terrain.groundStyle(theme))
  await cache.cacheGround('a', data)
  const second = loader({ indexedDB: idb.factory })('map/pixel/groundCache.ts')
  const hit = await second.readGround('a', tinyAtlas, terrain.TERRAIN_SEED)
  assert.equal(digest(hit), digest(data))
  hit.base[0] = 0
  assert.equal(digest(await second.readGround('a', tinyAtlas, terrain.TERRAIN_SEED)), digest(data))
  await cache.cacheGround('b', data)
  await second.readGround('a', tinyAtlas, terrain.TERRAIN_SEED)
  await cache.cacheGround('c', data)
  assert.equal(idb.records.size, 2)
  assert.equal(idb.records.has('a'), false, '命中读取不改变最近生成两张的淘汰顺序')
  idb.records.get('c').data.base = new Uint32Array(0)
  assert.equal(await second.readGround('c', tinyAtlas, terrain.TERRAIN_SEED), undefined)
  await tick()
  assert.equal(idb.records.has('c'), false)
  const count = 2048 * 1536
  const large = { ...data, width: 2048, height: 1536, base: new Uint32Array(count) }
  for (const name of ['wet', 'open', 'path', 'depth', 'shore', 'calm', 'spring'])
    large[name] = new Uint8Array(count)
  await cache.cacheGround('large-a', large)
  await cache.cacheGround('large-b', large)
  assert.ok(
    [...idb.records.values()].reduce((sum, entry) => sum + entry.bytes, 0) <= 64 * 1024 * 1024
  )
  assert.ok(!idb.records.has('large-a') || !idb.records.has('large-b'))
  large.base = new Uint32Array((64 * 1024 * 1024) / 4 + 1)
  await cache.cacheGround('too-large', large)
  assert.equal(idb.records.has('too-large'), false)
})

test('缓存命中及地图/种子/风格/Worker版本失效；并发取消不影响其他消费者', async () => {
  const workers = []
  class Worker {
    constructor(url) {
      this.url = url
      workers.push(this)
    }
    postMessage(request) {
      this.request = structuredClone(request)
    }
    terminate() {
      this.terminated = true
    }
    finish() {
      this.onmessage({
        data: {
          data: terrain.groundDataOf(this.request.atlas, this.request.style, this.request.seed),
        },
      })
    }
  }
  const idb = memoryIDB()
  const prepare = loader({ indexedDB: idb.factory, Worker })(
    'map/pixel/prepareGround.ts'
  ).prepareGround
  const firstControl = new AbortController()
  const first = prepare(tinyAtlas, theme, { hash: 'same', signal: firstControl.signal })
  const second = prepare(tinyAtlas, theme, { hash: 'same' })
  await tick()
  assert.equal(workers.length, 1)
  assert.doesNotThrow(() => structuredClone(workers[0].request))
  firstControl.abort()
  await assert.rejects(first, { name: 'AbortError' })
  assert.notEqual(workers[0].terminated, true)
  workers[0].finish()
  const ground = await second
  assert.equal(ground.atlas, tinyAtlas)
  assert.equal(ground.theme, theme)
  assert.equal(workers[0].terminated, true)
  await tick()
  const cached = await prepare(tinyAtlas, theme, { hash: 'same' })
  assert.equal(workers.length, 1)
  assert.equal(digest(cached), digest(ground))
  const different = prepare(tinyAtlas, theme, { hash: 'different' })
  await tick()
  assert.equal(workers.length, 2)
  workers[1].finish()
  await different
  const changedSeed = prepare(tinyAtlas, theme, { hash: 'same', seed: 42 })
  await tick()
  assert.equal(workers.length, 3)
  workers[2].finish()
  assert.equal((await changedSeed).seed, 42)
  const changedTheme = { ...theme, ground: { ...theme.ground, plazaLight: '#ff0000' } }
  const changedStyle = prepare(tinyAtlas, changedTheme, { hash: 'same' })
  await tick()
  assert.equal(workers.length, 4)
  workers[3].finish()
  await changedStyle
  const rebuilt = loader(
    { indexedDB: idb.factory, Worker },
    { './terrain.worker.ts?worker&url': { default: '/assets/terrain-worker-code-b.js' } }
  )('map/pixel/prepareGround.ts').prepareGround
  const changedCode = rebuilt(tinyAtlas, theme, { hash: 'same' })
  await tick()
  assert.equal(workers.length, 5)
  workers[4].finish()
  await changedCode
  const abort = new AbortController()
  const canceled = prepare(tinyAtlas, theme, { hash: 'cancel', signal: abort.signal })
  await tick()
  abort.abort()
  await assert.rejects(canceled, { name: 'AbortError' })
  assert.equal(workers.at(-1).terminated, true)
})

test('合法缓存命中只读，所有写操作失败时不重写地形或重新创建Worker', async () => {
  const idb = memoryIDB()
  let workers = 0
  class Worker {
    constructor() {
      workers++
    }
    postMessage(request) {
      queueMicrotask(() =>
        this.onmessage({
          data: { data: terrain.groundDataOf(request.atlas, request.style, request.seed) },
        })
      )
    }
    terminate() {}
  }
  const prepare = loader({ indexedDB: idb.factory, Worker })(
    'map/pixel/prepareGround.ts'
  ).prepareGround
  const cold = await prepare(tinyAtlas, theme, { hash: 'read-only-hit' })
  await tick()
  assert.equal(workers, 1)
  idb.state.rejectWrites = true
  idb.state.puts.length = 0
  idb.state.modes.length = 0
  const warm = await prepare(tinyAtlas, theme, { hash: 'read-only-hit' })
  assert.equal(digest(warm), digest(cold))
  assert.equal(workers, 1)
  assert.equal(idb.state.puts.length, 0)
  assert.deepEqual(idb.state.modes, ['readonly'])
})

test('缓存拒绝及Worker创建/运行失败均回退同步地形', async () => {
  const expected = digest(terrain.groundOf(tinyAtlas, theme))
  const fallback = loader({
    Worker: class {
      constructor() {
        throw Error('Worker blocked')
      }
    },
  })('map/pixel/prepareGround.ts').prepareGround
  assert.equal(digest(await fallback(tinyAtlas, theme, { hash: 'fallback' })), expected)
  const denied = {
    open() {
      const request = {}
      queueMicrotask(() => request.onerror())
      return request
    },
  }
  let terminated = false
  const runtimeFailure = loader({
    indexedDB: denied,
    Worker: class {
      postMessage() {
        queueMicrotask(() => this.onerror({ message: 'worker failed', preventDefault() {} }))
      }
      terminate() {
        terminated = true
      }
    },
  })('map/pixel/prepareGround.ts').prepareGround
  assert.equal(digest(await runtimeFailure(tinyAtlas, theme, { hash: 'denied' })), expected)
  assert.equal(terminated, true)
})

test('游戏离开页面在地形准备完成前取消，不建立世界外壳', async () => {
  const listeners = new Map()
  const reading = Promise.withResolvers()
  let constructed = 0
  const game = loader(
    {
      window: {
        addEventListener: (name, callback) => listeners.set(name, callback),
        removeEventListener: (name) => listeners.delete(name),
      },
    },
    {
      'town-shared/gameShell': {
        startGameShell() {
          throw Error('不应建立外壳')
        },
      },
      'town-shared/audio/scene': { musicWorldOf() {} },
      'town-shared/dom': { $() {} },
      './assets': { loadDocument: () => reading.promise, dataFromDocument: () => ({}) },
      './resourceLoading': { resourceLoadingView: () => ({ progress() {} }) },
      './launcher/covers': { coverOf() {} },
      './mapRenderers': {
        createMapRenderer() {
          constructed++
          throw Error('不应建立场景')
        },
      },
    }
  )('main.ts')
  const pending = game.startGame({ id: 'default-town', mapHash: 'map' })
  assert.equal(typeof listeners.get('pagehide'), 'function')
  listeners.get('pagehide')()
  reading.resolve({})
  await assert.rejects(pending, { name: 'AbortError' })
  assert.equal(constructed, 0)
})

test('建镇预览切换后取消旧准备，迟到旧场景被释放且不覆盖新预览', async () => {
  const ready = [Promise.withResolvers(), Promise.withResolvers()]
  const signals = []
  const shared = {
    replaceChildren() {},
    querySelector() {
      return null
    },
    disabled: false,
    value: '',
  }
  const creator = loader(
    { window: { addEventListener() {}, removeEventListener() {} } },
    {
      'town-shared/format': { errorText: (error) => error.message },
      'town-shared/ids': { newId: () => 'preview' },
      '../mapRenderers': {
        createMapRenderer(doc, host, options) {
          signals.push(options.signal)
          return ready[signals.length - 1].promise
        },
      },
      './creatorForm': {},
      './api': {},
      './creatorProgress': {},
      './creatorReport': { renderReport() {} },
      './creatorSteps': { setCreatorStep() {} },
    }
  )('launcher/creatorPreview.ts')
  const context = { revision: 0, el: () => shared, input: () => shared, status() {} }
  const result = { document: { name: '测试镇' }, report: { places: [] } }
  const old = creator.showDraft(context, result, 1)
  context.revision++
  const current = creator.showDraft(context, result, 2)
  assert.equal(signals[0].aborted, true)
  const latest = { dispose() {} }
  ready[1].resolve(latest)
  await current
  let disposed = false
  ready[0].resolve({
    dispose() {
      disposed = true
    },
  })
  await old
  assert.equal(disposed, true)
  assert.equal(context.previewMap, latest)
})
