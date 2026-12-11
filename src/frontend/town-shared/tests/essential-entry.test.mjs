import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync, existsSync } from 'node:fs'
import { createRequire } from 'node:module'

const ts = createRequire(new URL('../package.json', import.meta.url))('typescript')
const root = new URL('../../town-2d/src/', import.meta.url)
const tick = () => new Promise(setImmediate)

class Element extends EventTarget {
  children = []
  attributes = new Map()
  hidden = false
  dataset = {}
  style = {}
  textContent = ''
  classList = {
    add() {},
    remove() {},
    toggle() {},
    contains() {
      return false
    },
  }
  append(...children) {
    this.children.push(...children)
  }
  replaceChildren(...children) {
    this.children = children
  }
  setAttribute(name, value) {
    this.attributes.set(name, String(value))
  }
  getAttribute(name) {
    return this.attributes.get(name)
  }
  querySelector() {
    return new Element()
  }
  remove() {
    this.removed = true
  }
  getBoundingClientRect() {
    return { top: 0, bottom: 800, height: 800 }
  }
  scrollIntoView() {}
}

function loader(globals = {}, mocks = {}) {
  const modules = new Map()
  function load(url) {
    if (modules.has(url.href)) return modules.get(url.href)
    const exports = {}
    modules.set(url.href, exports)
    if (!existsSync(url)) return exports
    const compiled = ts.transpileModule(readFileSync(url, 'utf8'), {
      compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
    }).outputText
    const context = {
      exports,
      console,
      AbortController,
      DOMException,
      setTimeout,
      clearTimeout,
      ...globals,
      require(name) {
        if (name in mocks) return mocks[name]
        if (name.endsWith('.css')) return {}
        if (name === 'town-shared/resources/essential')
          return load(new URL('../src/resources/essential.ts', import.meta.url))
        if (name.startsWith('.')) return load(new URL(name + '.ts', url))
        throw Error('Unexpected import ' + name)
      },
    }
    if (url.pathname.endsWith('/gameEntry.ts')) {
      const AsyncFunction = Object.getPrototypeOf(async function () {}).constructor
      return new AsyncFunction(...Object.keys(context), compiled)(...Object.values(context))
    }
    new Function(...Object.keys(context), compiled)(...Object.values(context))
    return exports
  }
  return (name) => load(new URL(name, root))
}

const baseMocks = {
  'town-shared/brand/brand': { logoUrl: '/logo.svg' },
  'town-shared/game/icons': { paintedAtlas: '/icons.png' },
  './map/propArt': {
    propArtwork: (id) => ({ chair: 'data:image/png;base64,YQ==', tree: '/tree.png' })[id],
  },
}

test('只收集当前地图道具、共用图片与选中封面，保留data URL复用', () => {
  const resources = loader({}, baseMocks)('essentialResources.ts')
  assert.equal(typeof resources.essentialImageUrls, 'function')
  assert.deepEqual(
    resources.essentialImageUrls(
      {
        topology: {
          props: [
            { definition: 'chair' },
            { definition: 'tree' },
            { definition: 'chair' },
            { definition: 'unknown' },
          ],
        },
      },
      'data:image/jpeg;base64,Yg=='
    ),
    [
      '/logo.svg',
      '/icons.png',
      'data:image/png;base64,YQ==',
      '/tree.png',
      'data:image/jpeg;base64,Yg==',
    ]
  )
})

test('图片先启动并与地形并行，图片失败已完成仍可建图；setup.ground保持复用', async () => {
  const images = Promise.withResolvers(),
    ground = Promise.withResolvers(),
    order = [],
    progress = []
  const renderer = loader(
    {},
    {
      './essentialResources': { essentialImageUrls: () => ['/only-current.png'] },
      'town-shared/resources/essential': {
        prepareEssentialImages(urls, options) {
          order.push('images')
          options.onProgress?.({ done: 0, total: 1, failed: 0 })
          return images.promise.then(() => options.onProgress?.({ done: 1, total: 1, failed: 1 }))
        },
      },
      './assets': { dataFromDocument: () => ({ atlas: {}, topology: {}, theme: {} }) },
      './map/pixel/prepareGround': {
        prepareGround() {
          order.push('ground')
          return ground.promise
        },
      },
      './render': {
        TownMap: class {
          constructor(options) {
            this.options = options
            order.push('map')
          }
        },
      },
    }
  )('mapRenderers.ts')
  const run = renderer.createMapRenderer({}, {}, { onResourceProgress: (p) => progress.push(p) })
  assert.deepEqual(order, ['images', 'ground'])
  ground.resolve({ ready: true })
  await tick()
  assert.equal(order.includes('map'), false)
  images.resolve()
  const map = await run
  assert.equal(map.options.ground.ready, true)
  assert.deepEqual(progress.at(-1), { done: 1, total: 1, failed: 1 })
  const supplied = { supplied: true }
  assert.equal(
    (await renderer.createMapRenderer({}, {}, { ground: supplied })).options.ground,
    supplied
  )
  assert.equal(order.filter((entry) => entry === 'ground').length, 1)
})

test('加载视图展示真实进度、图片故障与地图阶段；取消后旧回调不再写DOM', () => {
  const document = { createElement: () => new Element() }
  const { resourceLoadingView } = loader({ document })('resourceLoading.ts')
  assert.equal(typeof resourceLoadingView, 'function')
  const host = new Element(),
    control = new AbortController()
  const view = resourceLoadingView(host, control.signal)
  view.progress({ done: 2, total: 5, failed: 1 })
  assert.match(host.children[0].textContent, /2\/5/)
  assert.equal(host.children[1].value, 2)
  assert.equal(host.children[1].max, 5)
  assert.ok(host.children[1].getAttribute('aria-label'))
  view.progress({ done: 5, total: 5, failed: 1 })
  assert.match(host.children[0].textContent, /正在准备地图/)
  assert.match(host.children[2].textContent, /部分图片未能加载/)
  control.abort()
  const next = resourceLoadingView(host, new AbortController().signal)
  next.progress({ done: 1, total: 3, failed: 0 })
  view.progress({ done: 5, total: 5, failed: 0 })
  assert.match(host.children[0].textContent, /1\/3/)
})

function launcherHarness(options = {}) {
  const nodes = new Map(),
    window = new EventTarget(),
    selection = [],
    choices = [],
    startup = []
  const node = (id) => {
    if (!nodes.has(id)) nodes.set(id, new Element())
    return nodes.get(id)
  }
  const document = Object.assign(new EventTarget(), {
    createElement: () => new Element(),
    querySelector: node,
    querySelectorAll: () => [],
  })
  const maps = [
    { id: 'first', mapHash: 'one', available: true, name: 'First', origin: 'builtin' },
    { id: 'second', mapHash: 'two', available: true, name: 'Second', origin: 'builtin' },
  ]
  const reads = [Promise.withResolvers(), Promise.withResolvers()]
  const renders = [Promise.withResolvers(), Promise.withResolvers()]
  const essential = loader({ window })('../../town-shared/src/resources/essential.ts')
  const music = {
    setChoice: () => choices.push('music'),
    dispose() {},
    subscribe() {
      return () => {}
    },
  }
  const load = loader(
    {
      document,
      window: Object.assign(window, { setInterval() {}, setTimeout() {} }),
      location: { href: 'http://localhost/' },
      history: { replaceState() {} },
      requestAnimationFrame: (fn) => fn(),
      setTimeout: (fn) => {
        queueMicrotask(fn)
        return 1
      },
      URL,
      URLSearchParams,
    },
    {
      'town-shared/dom': { $: node, query: (host, selector) => node(selector) },
      'town-shared/format': { errorText: (e) => e.message },
      '../assets': { loadDocument: (id) => reads[id === 'first' ? 0 : 1].promise },
      '../mapRenderers': {
        createMapRenderer(doc, host, options) {
          selection.push({ doc, options })
          return renders[selection.length - 1].promise
        },
      },
      './catalog': {
        listMaps: async () => {
          if (options.listError) throw Error('catalog failed')
          return options.maps ?? maps
        },
      },
      './creator': {},
      './account': {
        installAccount(options) {
          void options.refresh({ admin: false })
        },
      },
      'town-shared/prefabs/index': { PREFABS: [] },
      './prefabEntry': { isBuiltinTown: () => true, prefabRow: () => [] },
      './api': {},
      '../startupWarmup': { warmSelectedGame() {} },
      'town-shared/audio/catalog': { MUSIC_TRACKS: [] },
      'town-shared/audio/music': {
        createMusicController: () => {
          startup.push('controller')
          return music
        },
      },
      '../essentialResources': { essentialImageUrls: () => ['/logo.svg', '/icons.png'] },
      'town-shared/resources/essential': {
        ...essential,
        prepareEssentialImages: async () => {
          startup.push('images')
        },
      },
      'town-shared/audio/player': { createMusicPlayer: () => ({ dispose() {} }) },
      'town-shared/audio/scene': { titleChoice: () => ({}), musicWorldOf: () => ({}) },
      'town-shared/platform': {
        installPlatform() {},
        systemBars() {},
        onBack() {},
        isTouch: () => false,
        isCompact: () => false,
      },
      'town-shared/quality': { storedDepthBlur: () => 'off' },
      'town-shared/design/select': { installSelects() {} },
      'town-shared/brand/brand': { installFavicon() {}, logoUrl: '/logo.svg' },
      './settings': { installHomeSettings: () => ({}) },
      './invite': { createInvitePanel() {} },
      './operationFeedback': {},
      './scenery': { createSceneryBar: () => ({}) },
      '../map/themes': { themeOf: () => ({ id: 'town' }) },
      'town-shared/game/pixel': { decoratePixels() {}, pixelIcon: () => new Element() },
      './covers': { coverOf: () => undefined, signatureOf: () => undefined },
      'town-shared/portraits': {},
      'town-shared/weather/types': {},
      '../map/hd2d/villagerSprite': {},
      './camera': { createStageCamera: () => ({ show() {}, drop() {} }) },
      '../enterHandoff': {},
    }
  )
  load('launcher/page.ts')
  return {
    nodes,
    node,
    window,
    document,
    selection,
    choices,
    reads,
    renders,
    startup,
    wait: essential.waitForEssentialImages,
  }
}

test('首张选图图片阶段完成前不启动标题音乐，切图取消读取期间任务及旧进度', async () => {
  const h = launcherHarness()
  const requests = []
  const play = h.wait().then(() => requests.push('play'))
  const download = h.wait().then(() => requests.push('download'))
  await tick()
  assert.deepEqual(requests, [], '未知地图文档期间手选播放和设置下载都等待')
  assert.deepEqual(h.startup, ['images', 'controller'], '创建音乐控制器前先启动基础图片')
  assert.deepEqual(h.choices, [], '目录读取后仍不得在图片准备前播放')
  h.reads[0].resolve({ topology: { props: [] } })
  await tick()
  assert.equal(
    h.selection.length,
    1,
    h.node('preview-state').textContent + h.node('pause-status').textContent
  )
  const old = h.selection[0].options
  old.onResourceProgress({ done: 1, total: 3, failed: 0 })
  const groups = h.node('map-list').children
  const cards = groups[0].children[1].children
  cards[1].onclick()
  await tick()
  assert.equal(old.signal.aborted, true)
  h.reads[1].resolve({ topology: { props: [] } })
  await tick()
  const current = h.selection[1].options
  current.onResourceProgress({ done: 2, total: 4, failed: 0 })
  const host = h.node('preview-state')
  old.onResourceProgress({ done: 3, total: 3, failed: 1 })
  await tick()
  assert.deepEqual(requests, [], '快切图旧回调不能释放当前选图等待')
  assert.match(host.children[0].textContent, /2\/4/)
  assert.deepEqual(h.choices, [])
  current.onResourceProgress({ done: 4, total: 4, failed: 0 })
  await Promise.all([play, download])
  assert.deepEqual(requests, ['play', 'download'])
  assert.deepEqual(h.choices, ['music'])
  h.window.dispatchEvent(new Event('pagehide'))
  assert.equal(current.signal.aborted, true)
})

test('选图尚在读取文档时pagehide取消，迟到文档不开始准备或覆盖界面', async () => {
  const h = launcherHarness()
  await tick()
  h.window.dispatchEvent(new Event('pagehide'))
  await h.wait()
  h.reads[0].resolve({ topology: { props: [] } })
  await tick()
  assert.equal(h.selection.length, 0)
  assert.deepEqual(h.choices, [])
})

test('空目录、列表失败或当前文档失败释放初始等待，基础图片已结束时音乐可继续', async () => {
  for (const options of [{ maps: [] }, { listError: true }, {}]) {
    const h = launcherHarness(options)
    await tick()
    if (!options.maps && !options.listError) {
      h.reads[0].reject(Error('document failed'))
      await tick()
    }
    let released = false
    const wait = h.wait().then(() => {
      released = true
    })
    await tick()
    assert.equal(released, true, '失败或空目录不能留下永久初始等待')
    await wait
    h.window.dispatchEvent(new Event('pagehide'))
  }
})

test('缓存预览来回切换不再建场景，仍等待新场景ready后关闭加载层', async () => {
  const h = launcherHarness()
  const makeMap = (ready) => ({
    ready,
    getViewBox: () => [0, 0, 100, 100],
    setViewBox() {},
    dispose() {},
  })
  await tick()
  h.reads[0].resolve({ topology: { props: [] } })
  await tick()
  h.selection[0].options.onResourceProgress({ done: 2, total: 2, failed: 0 })
  const ready = Promise.withResolvers()
  h.renders[0].resolve(makeMap(ready.promise))
  await tick()
  assert.equal(h.node('preview-state').hidden, false)
  ready.resolve()
  await tick()
  assert.equal(h.node('preview-state').hidden, true)
  const cards = h.node('map-list').children[0].children[1].children
  cards[1].onclick()
  h.reads[1].resolve({ topology: { props: [] } })
  await tick()
  h.renders[1].resolve(makeMap(Promise.resolve()))
  await tick()
  cards[0].onclick()
  await tick()
  assert.equal(h.selection.length, 2)
  assert.equal(h.node('preview-state').hidden, true)
  h.window.dispatchEvent(new Event('pagehide'))
})

test('游戏及重演共用必要资源视图，图片结束前不建音频外壳，离页释放当前地图', async () => {
  const window = new EventTarget(),
    document = { createElement: () => new Element() }
  const hosts = new Map(),
    renders = [],
    ready = Promise.withResolvers()
  let shells = 0,
    disposed = 0,
    reads = 0
  const game = loader(
    { window, document },
    {
      'town-shared/dom': {
        $(id) {
          if (!hosts.has(id)) hosts.set(id, new Element())
          return hosts.get(id)
        },
      },
      'town-shared/gameShell': {
        startGameShell() {
          shells++
          return {
            dispose() {
              disposed++
            },
          }
        },
      },
      'town-shared/audio/scene': { musicWorldOf() {} },
      './assets': {
        async loadDocument() {
          reads++
          return { topology: { props: [] } }
        },
        dataFromDocument: () => ({ topology: {}, theme: {} }),
      },
      './launcher/covers': { coverOf: () => 'data:image/jpeg;base64,Yg==' },
      './mapRenderers': {
        createMapRenderer(doc, host, options) {
          renders.push(options)
          return ready.promise
        },
      },
    }
  )('main.ts')
  const run = game.startGame({ id: 'one', mapHash: 'hash' })
  await tick()
  assert.equal(shells, 0)
  assert.equal(renders[0].coverUrl, 'data:image/jpeg;base64,Yg==')
  renders[0].onResourceProgress({ done: 1, total: 3, failed: 1 })
  assert.match(hosts.get('game-loading-message').children[0].textContent, /1\/3/)
  ready.resolve({
    dispose() {
      disposed++
    },
  })
  await run
  assert.equal(shells, 1)
  window.dispatchEvent(new Event('pagehide'))
  assert.equal(renders[0].signal.aborted, true)
  assert.equal(disposed, 2)
  await game.startGame({ id: 'replay', mapHash: 'hash' }, { document: {}, connection() {} })
  assert.equal(reads, 1, '重演直接使用调用方文档')
  window.dispatchEvent(new Event('pagehide'))
})

test('真实图片准备在渲染入口复用已解码结果，data URL不经过fetch，单图失败仍建图', async () => {
  const images = [],
    progress = []
  class Image {
    set src(value) {
      this.value = value
      if (value) images.push(this)
    }
    decode() {
      this.decoded = true
      return Promise.resolve()
    }
  }
  const render = loader(
    {
      Image,
      fetch() {
        throw Error('图片不得改走HTTP fetch')
      },
    },
    {
      ...baseMocks,
      './assets': { dataFromDocument: () => ({ atlas: {}, topology: {}, theme: {} }) },
      './map/pixel/prepareGround': { prepareGround: async () => ({}) },
      './render': { TownMap: class {} },
    }
  )('mapRenderers.ts')
  const doc = { topology: { props: [{ definition: 'chair' }, { definition: 'tree' }] } }
  const first = render.createMapRenderer(doc, {}, { onResourceProgress: (p) => progress.push(p) })
  assert.deepEqual(
    images.map((image) => image.value),
    ['/logo.svg', '/icons.png', 'data:image/png;base64,YQ==', '/tree.png']
  )
  images[0].onload()
  images[1].onload()
  images[2].onload()
  images[3].onerror()
  await first
  assert.deepEqual(progress.at(-1), { done: 4, total: 4, failed: 1 })
  assert.equal(images[2].decoded, true)
  const second = render.createMapRenderer(doc, {})
  assert.equal(images.length, 5, '只重试失败图片，不重复创建已解码图片请求')
  assert.equal(images[4].value, '/tree.png')
  images[4].onload()
  await second
})

test('预览错误保留重试入口，失败任务迟到进度不能改错误，新重试继续汇报', async () => {
  const h = launcherHarness()
  await tick()
  h.reads[0].resolve({ topology: { props: [] } })
  await tick()
  const old = h.selection[0].options
  h.renders[0].reject(Error('preview failed'))
  await tick()
  assert.equal(old.signal.aborted, true)
  assert.equal(h.node('#preview-retry').hidden, false)
  assert.equal(h.node('preview-state').textContent, 'preview failed')
  old.onResourceProgress({ done: 3, total: 3, failed: 1 })
  assert.equal(h.node('preview-state').textContent, 'preview failed')
  h.node('#preview-retry').onclick()
  await tick()
  assert.equal(h.node('#preview-retry').hidden, true)
  h.selection[1].options.onResourceProgress({ done: 1, total: 3, failed: 0 })
  assert.match(h.node('preview-state').children[0].textContent, /1\/3/)
  h.window.dispatchEvent(new Event('pagehide'))
})

test('直接打开游戏也在场景ready后关闭加载层，等待时地图已可计算尺寸', async () => {
  const nodes = new Map(),
    ready = Promise.withResolvers()
  const node = (id) => {
    if (!nodes.has(id)) nodes.set(id, new Element())
    return nodes.get(id)
  }
  node('obs-view').hidden = true
  const run = loader(
    {
      document: {
        body: new Element(),
        documentElement: new Element(),
        createElement: () => new Element(),
      },
      location: { search: '?map=first', href: 'http://localhost/game.html?map=first' },
      URLSearchParams,
    },
    {
      'town-shared/gameShell.html?raw': { default: '' },
      'town-shared/dom': { $: node },
      'town-shared/format': {},
      './launcher/catalog': { openMap: async () => ({ id: 'first' }) },
      'town-shared/platform': { installPlatform() {} },
      'town-shared/design/select': { installSelects() {} },
      'town-shared/brand/brand': { installFavicon() {} },
      './enterHandoff': { takeHandoff() {} },
      './main': { startGame: async () => ({ ready: ready.promise }) },
    }
  )('gameEntry.ts')
  await tick()
  assert.equal(node('obs-view').hidden, false)
  assert.equal(node('game-loading').hidden, false)
  ready.resolve()
  await run
  assert.equal(node('game-loading').hidden, true)
})

test('第二张新图读取文档前重新登记必要阶段，旧图完成不能释放新阶段', async () => {
  const h = launcherHarness()
  await tick()
  h.reads[0].resolve({ topology: { props: [] } })
  await tick()
  const old = h.selection[0].options
  old.onResourceProgress({ done: 2, total: 2, failed: 0 })
  await h.wait()
  h.node('map-list').children[0].children[1].children[1].onclick()
  await tick()
  let released = false
  const waiting = h.wait().then(() => {
    released = true
  })
  await tick()
  assert.equal(released, false, '第二张文档未返回时音乐必须继续让位')
  old.onResourceProgress({ done: 2, total: 2, failed: 0 })
  await tick()
  assert.equal(released, false)
  h.reads[1].resolve({ topology: { props: [] } })
  await tick()
  h.selection[1].options.onResourceProgress({ done: 1, total: 1, failed: 0 })
  await waiting
  h.window.dispatchEvent(new Event('pagehide'))
})

test('只有一张图时bfcache连续两次往返恢复未完成预览，第二次仍取消旧任务', async () => {
  const h = launcherHarness({
    maps: [{ id: 'first', mapHash: 'one', available: true, name: 'First', origin: 'builtin' }],
  })
  await tick()
  h.window.dispatchEvent(new Event('pagehide'))
  const show = () =>
    h.window.dispatchEvent(Object.assign(new Event('pageshow'), { persisted: true }))
  show()
  h.reads[0].resolve({ topology: { props: [] } })
  await tick()
  assert.equal(h.selection.length, 1, '返回后重新加载当前唯一预览')
  const old = h.selection[0].options
  old.onResourceProgress({ done: 0, total: 1, failed: 0 })
  h.window.dispatchEvent(new Event('pagehide'))
  assert.equal(old.signal.aborted, true, '第二次离开仍取消')
  show()
  await tick()
  assert.equal(h.selection.length, 2)
  h.selection[1].options.onResourceProgress({ done: 1, total: 1, failed: 0 })
  h.renders[1].resolve({
    ready: Promise.resolve(),
    getViewBox: () => [0, 0, 100, 100],
    setViewBox() {},
    dispose() {},
  })
  await tick()
  assert.equal(h.node('preview-state').hidden, true)
  assert.equal(h.node('#preview-retry').hidden, true)
  h.window.dispatchEvent(new Event('pagehide'))
})
