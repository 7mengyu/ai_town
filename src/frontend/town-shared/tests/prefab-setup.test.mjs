// 真实开局页经 WebSocket 写进隔离存档：页面消失、丢回执、关闭世界后仍接着同一局。
import test from 'node:test'
import assert from 'node:assert/strict'
import fs from 'node:fs/promises'
import { mkdirSync, readFileSync } from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import vm from 'node:vm'
import { createRequire } from 'node:module'
import { randomUUID } from 'node:crypto'
import { createTown, root, startManager, worldQuery } from '../../../scripts/tests/support.mjs'

const require = createRequire(new URL('../package.json', import.meta.url))
const ts = require('typescript')
const plain = (value) => JSON.parse(JSON.stringify(value))
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))
async function until(predicate, description) {
  const deadline = Date.now() + 15000
  while (!predicate()) {
    if (Date.now() > deadline) throw Error(description())
    await sleep(20)
  }
}

// 只替换浏览器 DOM/画像，不替换开局、世界设定、选择控件或任何持久化规则。
function browserDom(fetch, crypto = { randomUUID }, globals = {}) {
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
    textContent = ''
    classList = {
      toggle() {},
      add() {},
      remove() {},
      contains: (name) => this.className.split(' ').includes(name),
    }
    get childElementCount() {
      return this.children.length
    }
    contains() {
      return false
    }
    remove() {}
    scrollIntoView() {}
    constructor(tag) {
      this.tag = tag
    }
    add(option) {
      this.append(option)
    }
    append(...children) {
      this.children.push(...children)
    }
    prepend(...children) {
      this.children.unshift(...children)
    }
    replaceChildren(...children) {
      this.children = children
    }
    setAttribute(name, value) {
      this.attributes.set(name, value)
    }
    getAttribute(name) {
      return this.attributes.get(name)
    }
    toggleAttribute() {}
    addEventListener() {}
    after() {}
    blur() {}
    focus() {}
    select() {}
    showModal() {
      this.open = true
    }
    close() {
      this.open = false
    }
    matches(selector) {
      if (selector.startsWith('.')) return this.className.split(' ').includes(selector.slice(1))
      if (selector.startsWith('#')) return this.id === selector.slice(1)
      const attr = /^\[([^=]+)=['"]?([^'"]+)['"]?\]$/.exec(selector)
      return attr ? this.attributes.get(attr[1]) === attr[2] : this.tag === selector
    }
    querySelectorAll(selector) {
      return this.children
        .filter((child) => child instanceof Element)
        .flatMap((child) => [
          ...(child.matches(selector) ? [child] : []),
          ...child.querySelectorAll(selector),
        ])
    }
    querySelector(selector) {
      const found = this.querySelectorAll(selector)[0]
      if (found || !this.innerHTML) return found ?? null
      // 世界观首次对话框使用固定 innerHTML；这些控件不参与预制流程。
      if (!this.placeholders.has(selector)) this.placeholders.set(selector, new Element(selector))
      return this.placeholders.get(selector)
    }
  }
  const body = new Element('body')
  const flags = new Element('div')
  flags.id = 'hud-flags'
  body.append(flags)
  const document = {
    body,
    documentElement: new Element('html'),
    addEventListener() {},
    removeEventListener() {},
    createElementNS: (_, tag) => new Element(tag),
    createElement: (tag) => new Element(tag),
    createTextNode: (text) => text,
    getElementById: (id) => body.querySelector(`#${id}`),
    querySelectorAll: (selector) => body.querySelectorAll(selector),
  }
  const timers = new Set()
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
      fetch,
      AbortController,
      Option: Element,
      cancelAnimationFrame() {},
      ResizeObserver: class {
        observe() {}
      },
      HTMLInputElement: Element,
      HTMLSelectElement: Element,
      HTMLElement: Element,
      window: {
        setTimeout,
        clearTimeout,
        addEventListener() {},
        setInterval: () => 1,
        clearInterval() {},
        matchMedia: () => ({ matches: false }),
      },
      localStorage: {
        getItem: (key) => storage.get(key),
        setItem: (key, value) => storage.set(key, value),
      },
      location: { href: 'http://127.0.0.1:5174/' },
      console,
      crypto,
      setTimeout(callback, ms) {
        const timer = setTimeout(() => {
          timers.delete(timer)
          callback()
        }, ms)
        timers.add(timer)
        return timer
      },
      clearTimeout(timer) {
        clearTimeout(timer)
        timers.delete(timer)
      },
      require(dependency) {
        if (dependency.endsWith('.css')) return {}
        if (dependency.endsWith('/portraits'))
          return { lookKey: () => '', portraitFor: () => '', templateKey: () => '' }
        if (dependency.endsWith('/game/icons'))
          return { iconLabel() {}, gameIcon: () => new Element('span') }
        if (dependency.endsWith('/platform'))
          return { isTouch: () => false, isCompact: () => false, onBack: () => () => {} }
        const resolved = path.relative(
          path.join(root, 'frontend/town-shared/src'),
          path.resolve(path.dirname(filename), dependency === '.' ? './index' : dependency)
        )
        return load(resolved.endsWith('.ts') ? resolved : `${resolved}.ts`)
      },
      ...globals,
    }
    vm.runInNewContext(
      ts.transpileModule(readFileSync(filename, 'utf8'), {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
      }).outputText,
      scope,
      { filename }
    )
    return exports
  }
  return { body, document, load, timers }
}

test('局域网 HTTP 页面可以连续接管和交还角色', async () => {
  const { load } = browserDom(undefined, {})
  const receipts = []
  const commands = load('avatar/commands.ts').createAvatarCommands({
    context: () => ({ online: true, world: 'town', state: null }),
    nextSequence: () => receipts.length + 1,
    stopMoving() {},
    showToast: assert.fail,
    send(message) {
      receipts.push(message.request_id)
      commands.settle(message.request_id, true)
    },
  })
  assert.equal(await commands.execute({ kind: 'possess', resident: 'resident' }), true)
  assert.equal(await commands.execute({ kind: 'leave' }), true)
  assert.equal(new Set(receipts).size, 2)
})

test('局域网 HTTP 天气面板能确认修改并继续提交', () => {
  const { body, document, load } = browserDom(undefined, {})
  const clock = document.createElement('div')
  clock.id = 'hud-clock'
  body.append(clock)
  const sent = []
  const panel = load('weather/panel.ts').createWeatherPanel(
    (m) => sent.push(m),
    { weatherSupported: true },
    false,
    true
  )
  const environment = { world_id: 'town', revision: 1, kind: 'clear', mode: 'natural' }
  panel.connected()
  panel.handleMsg({ type: 'world_settings', state: { world_id: 'town', ready: true } })
  panel.handleMsg({ type: 'roster', clock: 'D1 08:00', environment })
  const dialog = body.querySelector('dialog')
  dialog.querySelector('[data-kind]').value = 'snow'
  dialog.querySelector('[data-fixed]').onclick()
  assert.equal(sent[0].kind, 'snow')
  panel.handleMsg({
    type: 'weather_saved',
    request_id: sent[0].request_id,
    world_id: 'town',
    environment: { ...environment, kind: 'snow', revision: 2 },
    message: '天气已保存',
  })
  dialog.querySelector('[data-natural]').onclick()
  assert.equal(sent[1].expected_revision, 2)
  assert.notEqual(sent[1].request_id, sent[0].request_id)
  panel.dispose()
})

test('从地图接管已占用的居民时显示在线控制者昵称', async () => {
  const { body, document, load } = browserDom()
  const map = document.createElement('div')
  map.id = 'map'
  body.append(map)
  const state = { world_id: 'town', supported: true, controlled: false, actor: null }
  const avatar = load('avatar/controller.ts').createAvatar({
    map: { avatarSupported: true },
    player: 'me',
    places: [],
    send(message) {
      if (message.type !== 'avatar') return
      const occupied = message.command.kind === 'possess'
      avatar.handleMsg({
        type: 'avatar_result',
        request_id: message.request_id,
        state,
        ok: !occupied,
        code: occupied ? 'occupied' : 'ok',
        message: occupied ? '该村民正由 小满 控制' : '',
      })
    },
  })
  avatar.connected()
  avatar.handleMsg({ type: 'world_settings', state })
  avatar.handleMsg({
    type: 'roster',
    sim_minutes: 0,
    locales: [{ members: [{ id: 'resident', controlled_by: 'another' }] }],
  })
  assert.equal(await avatar.possess('resident'), false)
  assert.match(map.querySelector('.avatar-toast').textContent, /小满/)
})

test('重连时保留临时重试和合法续签，访问撤销后给出明确去向', async () => {
  for (const status of [401, 403, 503]) {
    const timers = []
    const sockets = []
    const notices = []
    const { load } = browserDom(
      async () => Response.json({ error: '测试回执' }, { status }),
      {},
      {
        setTimeout(callback) {
          timers.push(callback)
        },
        WebSocket: class {
          constructor(url) {
            this.url = url
            sockets.push(this)
          }
        },
      }
    )
    const reopen = load('townApi.ts').reopenTown
    let renewed = false
    const connection = load('connection.ts').createConnection(
      'old',
      {
        unavailable: (code) => notices.push(code),
      },
      undefined,
      () => (renewed ? Promise.resolve('renewed') : reopen('town').then((t) => t.endpoint))
    )
    connection.connect()
    sockets.at(-1).onclose()
    timers.shift()()
    sockets.at(-1).onclose()
    await new Promise(setImmediate)
    if (status === 503) {
      assert.equal(timers.length, 1)
      renewed = true
      timers.shift()()
      sockets.at(-1).onclose()
      timers.shift()()
      sockets.at(-1).onclose()
      await new Promise(setImmediate)
      timers.shift()()
      assert.equal(sockets.at(-1).url, 'renewed')
    } else {
      assert.deepEqual(notices, [status])
      assert.equal(timers.length, 0)
    }
  }
})

test('角色列表读取失败后可在原页重试并完成建角，不把请求失败当成空角色库', async () => {
  const template = {
    template_id: 'tpl_retry',
    version: 1,
    name: '小满',
    intro: '小镇的新居民。',
    tags: [],
    appearance: { marker: 'dot', color: '#b4691e' },
  }
  const binding = {
    resident_id: 'retry-resident',
    template_id: template.template_id,
    name: template.name,
    created_at: 1,
  }
  let reads = 0
  let controlled = null
  const { body, document, load } = browserDom(async (_url, request) => {
    if (request.method === 'POST') return Response.json({ binding })
    if (++reads === 1) return Response.json({ error: '世界服务没有及时回应' }, { status: 502 })
    return Response.json({ binding: null, templates: [template] })
  })
  for (const id of ['obs-view', 'characters-view', 'characters-page', 'characters-back']) {
    const element = document.createElement(id === 'characters-back' ? 'button' : 'div')
    element.id = id
    body.append(element)
  }
  const page = document.getElementById('characters-page')
  const characters = load('characters/panel.ts').initCharactersPanel({
    town: 'test-town',
    avatar: {
      resident: () => controlled,
      async possess(id) {
        controlled = id
        return true
      },
    },
  })
  const findButton = (text) => page.querySelectorAll('button').find((b) => b.textContent === text)
  characters.open()
  await until(
    () => page.querySelectorAll('p').some((p) => p.textContent.includes('世界服务没有及时回应')),
    () => '应显示读取错误'
  )
  assert.ok(findButton('重试'), '读取失败后应可直接重试')
  assert.ok(!page.querySelectorAll('p').some((p) => p.textContent.includes('请联系管理员添加')))
  findButton('重试').onclick()
  await until(
    () => findButton('新建角色'),
    () => '重试后应列出可用角色'
  )
  findButton('新建角色').onclick()
  await until(
    () => !characters.isOpen(),
    () => '建角接管成功后应回到地图'
  )
  assert.equal(controlled, 'retry-resident')
  assert.equal(document.getElementById('obs-view').hidden, false)
})

test('个人角色页仍可交还与收回自己的角色', async () => {
  const binding = {
    resident_id: 'own-resident',
    template_id: 'tpl_own',
    name: '自己的角色',
    created_at: 1,
  }
  const { body, document, load } = browserDom(async () => Response.json({ binding, templates: [] }))
  for (const id of ['obs-view', 'characters-view', 'characters-page', 'characters-back']) {
    const element = document.createElement(id === 'characters-back' ? 'button' : 'div')
    element.id = id
    body.append(element)
  }
  let controlled = true
  const characters = load('characters/panel.ts').initCharactersPanel({
    town: 'test-town',
    avatar: {
      resident: () => (controlled ? binding.resident_id : null),
      async release() {
        controlled = false
        return true
      },
      async possess(id) {
        assert.equal(id, binding.resident_id)
        controlled = true
        return true
      },
    },
  })
  characters.open()
  const page = document.getElementById('characters-page')
  const control = (label) => page.querySelectorAll('button').find((b) => b.textContent === label)
  await until(
    () => control('交还 AI'),
    () => '应能交还自己的角色'
  )
  control('交还 AI').onclick()
  await until(
    () => control('收回角色'),
    () => '交还后应能收回'
  )
  assert.equal(controlled, false)
  control('收回角色').onclick()
  await until(
    () => control('交还 AI'),
    () => '收回后应继续控制同一个角色'
  )
  assert.equal(controlled, true)
  assert.equal(page.querySelector('h2').textContent, '你的角色：自己的角色')
  characters.close()
})

test('居民管理连续邀请多人时沿用当前选择的模型', async () => {
  const { body, document, load, timers } = browserDom()
  for (const id of [
    'obs-view',
    'residents-view',
    'residents-page',
    'residents-back',
    'residents-title',
    'residents-tabs',
    'residents-clock',
  ]) {
    const element = document.createElement('div')
    element.id = id
    body.append(element)
  }
  const sent = []
  let joined
  const residents = load('residents.ts').initResidentsPage({
    game: false,
    send(message) {
      sent.push(plain(message))
      setImmediate(() => {
        if (message.type === 'preview_resident_join')
          residents.handleMsg({
            type: 'join_preview',
            preview: {
              ok: true,
              template_id: message.template_id,
              template_version: 1,
              name: message.template_id,
              home: null,
            },
          })
        if (message.type === 'join_resident')
          residents.handleMsg({
            type: 'resident_joined',
            outcome: {
              ok: true,
              op_id: message.op_id,
              resident_id: message.template_id,
              name: message.name,
              message: '已入住',
            },
          })
      })
    },
    modelOptions: () => [
      { provider: 'local', model: 'active-model', name: '本地模型' },
      { provider: 'local', model: 'chosen-model', name: '本地模型' },
    ],
    onJoined: (list) => {
      joined = plain(list)
    },
    onLibrary() {},
  })
  residents.handleMsg({
    type: 'population',
    population: {
      world_id: 'world',
      revision: 0,
      residents: [],
      homes: [],
      entry_name: '入口',
    },
  })
  residents.setJoinModel({ provider: 'local', model: 'chosen-model' })
  try {
    await residents.invite(['tpl_one', 'tpl_two'])
    assert.equal(joined.length, 2)
    assert.deepEqual(
      sent.filter((m) => m.type === 'join_resident').map((m) => m.model),
      [
        { provider: 'local', model: 'chosen-model' },
        { provider: 'local', model: 'chosen-model' },
      ]
    )
  } finally {
    for (const timer of timers) clearTimeout(timer)
  }
})

async function checkLatePossession(reopen) {
  const template = {
    template_id: 'tpl_mobile',
    version: 1,
    name: '小满',
    intro: '小镇的新居民。',
    tags: [],
    appearance: { marker: 'dot', color: '#b4691e' },
  }
  const binding = {
    resident_id: 'mobile-resident',
    template_id: template.template_id,
    name: template.name,
    created_at: 1,
  }
  const possession = Promise.withResolvers()
  let posted
  let requestedResident
  let controlledResident = null
  const { body, document, load } = browserDom(async (url, request) => {
    if (request.method === 'POST') {
      posted = [url, JSON.parse(request.body)]
      return Response.json({ binding })
    }
    return Response.json({ binding: posted ? binding : null, templates: [template] })
  })
  for (const id of [
    'obs-view',
    'characters-view',
    'characters-page',
    'characters-back',
    'usage-view',
  ]) {
    const element = document.createElement(id === 'characters-back' ? 'button' : 'div')
    element.id = id
    body.append(element)
  }
  const map = document.getElementById('obs-view')
  const view = document.getElementById('characters-view')
  const page = document.getElementById('characters-page')
  const back = document.getElementById('characters-back')
  const characters = load('characters/panel.ts').initCharactersPanel({
    town: 'test-town',
    avatar: {
      resident: () => controlledResident,
      async possess(id) {
        requestedResident = id
        const ok = await possession.promise
        if (ok) controlledResident = id
        return ok
      },
    },
  })
  characters.open()
  assert.equal(view.hidden, false)
  assert.equal(map.hidden, true)

  back.onclick()
  assert.equal(view.hidden, true)
  assert.equal(map.hidden, false)

  const usageView = document.getElementById('usage-view')
  const usage = load('observationPage.ts').observationPage(usageView, map, () => {}, null)
  characters.open()
  const newCharacter = () =>
    page.querySelectorAll('button').find((b) => b.textContent === '新建角色')
  await until(newCharacter, () => '角色模板应已加载')
  newCharacter().onclick()
  await until(
    () => requestedResident,
    () => '建角成功后应请求接管'
  )
  assert.deepEqual(posted, [
    '/api/towns/test-town/characters',
    { template_id: 'tpl_mobile', template_version: 1 },
  ])
  assert.equal(requestedResident, binding.resident_id)

  back.onclick()
  if (reopen) characters.open()
  else usage.open()
  assert.equal(map.hidden, true)
  possession.resolve(true)
  await until(
    () => page.querySelectorAll('button').some((b) => b.textContent === '交还 AI' && !b.disabled),
    () => '迟到的成功回执应更新角色状态'
  )
  assert.equal(controlledResident, binding.resident_id)
  assert.equal(page.querySelector('h2').textContent, '你的角色：小满')
  assert.equal(view.hidden, !reopen)
  if (!reopen) assert.equal(usageView.hidden, false)
  assert.equal(map.hidden, true)
}
test('迟到的接管回执保留消耗页', () => checkLatePossession(false))
test('迟到的接管回执保留重新打开的角色页', () => checkLatePossession(true))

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
  const fixture = prefab ?? load('prefabs/swordholder.ts').swordholder
  const messages = []
  const sent = []
  let stopped = false
  let finished
  let interrupted
  let cutRequest
  let firstRuns = 0
  let socket
  const send = (message) => {
    if (stopped) return
    sent.push(plain(message))
    const kind =
      message.type === 'advance_prefab_setup'
        ? worldSettings.state()?.prefab_setup?.plan.steps[message.next_step]?.kind
        : message.type.replace(/^set_/, '')
    if (kind === interruptKind && !cutRequest) {
      cutRequest = message.request_id
      beforeCut?.(worldSettings.state())
    }
    socket?.send(JSON.stringify(message))
  }
  const worldSettings = load('worldSettings.ts').createWorldSettings(
    send,
    fixture.name,
    () => {},
    false
  )
  const setup = load('prefabs/setup.ts').createPrefabSetup({
    send,
    worldSettings,
    modelOptions: () => modelOptions,
    onFinish: (joined) => {
      finished = plain(joined)
    },
  })
  const guide = load('mobile/guide.ts').createGuide({
    send,
    save: () => assert.fail('本测试不调用模型配置保存'),
    suggestions: [],
    townName: fixture.name,
    description: '',
    worldSettings,
    speeds: { current: () => 1, choose() {} },
    normalSpeed: 1,
    onFinish: (_started, joined) => {
      finished = plain(joined)
    },
  })
  const registry = load('shell/panel.ts').createPanelRegistry()
  registry.add(setup.panel, guide.panel, worldSettings)
  load('shell/firstRun.ts').installFirstRun(
    worldSettings,
    (route) => {
      firstRuns++
      if (route === 'guide') guide.open(load('mobile/guide.ts').guideDone() ? 2 : 0)
      else setup.open(fixture)
    },
    { ...access, prefab: !ordinary }
  )
  function deliver(message) {
    registry.dispatch(message)
  }
  function connect() {
    socket = new WebSocket(endpoint)
    socket.onopen = () => registry.connected()
    socket.onmessage = ({ data }) => {
      const message = JSON.parse(data)
      messages.push(message)
      if (stopped) return
      if (cutRequest && message.request_id === cutRequest) {
        interrupted = message
        stopped = true
        registry.disconnected()
        socket.close()
        return
      }
      deliver(message)
    }
  }
  if (endpoint) connect()
  const active = () =>
    body.children.find((el) => el.className?.split(' ').includes('guide') && !el.hidden) ?? body
  const find = (predicate) => active().querySelectorAll('button').find(predicate)
  return {
    prefab: fixture,
    body,
    sent,
    messages,
    worldSettings,
    setup,
    guide,
    deliver,
    connect: () => registry.connected(),
    disconnect: () => registry.disconnected(),
    finished: () => finished,
    interrupted: () => interrupted,
    firstRuns: () => firstRuns,
    reconnect(nextKind) {
      stopped = false
      interrupted = undefined
      cutRequest = undefined
      interruptKind = nextKind
      beforeCut = undefined
      connect()
    },
    start() {
      const button = find((b) => /^(开始|继续)这一局$/.test(b.textContent))
      assert.ok(button, '未完成世界应重新打开开局页')
      assert.equal(button.disabled, false)
      button.onclick()
    },
    click(text) {
      const button = find((b) => b.textContent === text)
      assert.ok(button, `没有按钮 ${text}`)
      assert.equal(button.disabled, false)
      button.onclick()
    },
    close() {
      stopped = true
      for (const timer of timers) clearTimeout(timer)
      timers.clear()
      registry.dispose()
      socket?.close()
    },
  }
}

const stateOf = async (town) =>
  (
    await worldQuery(
      town.endpoint,
      { type: 'get_world_settings' },
      (m) => m.type === 'world_settings'
    )
  ).state
const populationOf = async (town) =>
  (await worldQuery(town.endpoint, { type: 'get_population' }, (m) => m.type === 'population'))
    .population
const diagnostic = (p) =>
  JSON.stringify({
    state: p.worldSettings.state(),
    messages: p.messages.slice(-3),
    sent: p.sent.slice(-3),
  })

// 一局跨真实提交边界：冻结选择、世界观、道具、首位入住、玩法。中途只换页面，不重选人数、规则或模型。
test(
  '预制开局丢回执、刷新和关镇重开后恢复原选择，人物道具不重建、已完成玩法不重开',
  { timeout: 90000 },
  async () => {
    const home = await fs.mkdtemp(path.join(os.tmpdir(), 'town-prefab-resume-'))
    let manager
    let current
    let blockedPath
    const pages = []
    const loader = page()
    const prefab = loader.prefab
    loader.close()
    const models = [
      { provider: 'setup-a', model: 'a', name: '测试甲' },
      { provider: 'setup-b', model: 'b', name: '测试乙' },
    ]
    try {
      manager = await startManager(home)
      const existing = (await manager.api('/models')).providers.map(({ id, name, base_url }) => ({
        id,
        name,
        base_url,
      }))
      await manager.api('/models', {
        active: null,
        providers: [
          ...existing,
          ...models.map((model) => ({
            id: model.provider,
            name: model.name,
            base_url: 'http://127.0.0.1:9/v1',
          })),
        ],
        keys: [],
      })
      const town = await createTown(manager, prefab.spec)
      current = await manager.api(`/${town.id}/open`, {})
      let selection
      let firstResident
      for (const kind of ['begin_prefab_setup', 'worldview', 'join_failed', 'join', 'game_mode']) {
        const blocker = path.join(home, 'towns', town.id, 'world.json.tmp')
        let beforeFailure
        const p = page(
          prefab,
          current.endpoint,
          models,
          kind === 'join_failed' ? 'join' : kind,
          kind === 'join_failed'
            ? (state) => {
                beforeFailure = plain(state.prefab_setup)
                mkdirSync(blocker)
                blockedPath = blocker
              }
            : undefined
        )

        pages.push(p)
        await until(
          () => p.firstRuns() > 0,
          () => diagnostic(p)
        )
        if (!selection) {
          p.click('−')
          p.click('−')
          p.click('固定种子')
          p.click('4 小时')
          const seed = p.body.querySelector('.prefab-seed')
          seed.value = '12345'
          seed.onchange()
          const choices = p.body.querySelectorAll('select')
          const second = choices.find(
            (el) => el.getAttribute('aria-label') === `${prefab.cast[1].name}用的模型`
          )
          second.value = 'setup-b\nb'
          second.onchange()
        }
        p.start()
        await until(
          () => p.interrupted(),
          () => diagnostic(p)
        )
        assert.equal(p.interrupted().ok, kind !== 'join_failed', diagnostic(p))
        if (kind === 'join_failed') {
          const failed = await stateOf(current)
          assert.deepEqual(failed.prefab_setup, beforeFailure, '写盘失败不能推进游标或留下入住结果')
          assert.equal((await populationOf(current)).residents.length, 0)
          await fs.rm(blocker, { recursive: true })
          blockedPath = undefined
        }
        const persisted = await stateOf(current)
        assert.ok(persisted.prefab_setup, '开局进度必须来自世界存档，不能只存在旧页面')
        selection ??= plain(persisted.prefab_setup.plan.selection)
        assert.deepEqual(persisted.prefab_setup.plan.selection, selection)
        assert.equal(selection.players, 7)
        assert.equal(selection.models[1].provider, 'setup-b')
        if (kind === 'begin_prefab_setup') {
          const begin = p.sent.find((message) => message.type === 'begin_prefab_setup')
          const competing = await worldQuery(
            current.endpoint,
            {
              ...begin,
              request_id: 'competing-page',
              setup_id: 'other-page',
              expected_revision: persisted.revision,
            },
            (message) => message.type === 'prefab_setup_saved'
          )
          assert.equal(competing.ok, false, JSON.stringify(competing))
          const ordinary = await worldQuery(
            current.endpoint,
            {
              type: 'set_worldview',
              request_id: 'old-worldview-page',
              world_id: persisted.world_id,
              expected_revision: persisted.revision,
              text: '旧页面不能覆盖正在恢复的剧本。',
            },
            (message) => message.type === 'world_settings_saved'
          )
          assert.equal(ordinary.ok, false, JSON.stringify(ordinary))
          assert.deepEqual((await stateOf(current)).prefab_setup, persisted.prefab_setup)
        }
        if (kind === 'game_mode') {
          assert.equal(persisted.ready, true)
          assert.equal(persisted.prefab_setup.next_step, persisted.prefab_setup.plan.steps.length)
        } else {
          assert.equal(persisted.ready, false, '半成品不能运行或被当成完成')
          const speed = await worldQuery(
            current.endpoint,
            { type: 'set_speed', world_id: persisted.world_id, speed: 1 },
            (m) => m.type === 'error'
          )
          assert.ok(speed.message)
        }
        if (kind === 'worldview') {
          // 回执丢失使等待者被 disconnected 取消；同一页面重连回读后继续到道具步骤。
          const received = p.messages.length
          p.reconnect('place_prop')
          await until(
            () =>
              p.worldSettings.online() &&
              p.messages.slice(received).some((m) => m.type === 'world_settings'),
            () => diagnostic(p)
          )
          p.start()
          await until(
            () => p.interrupted(),
            () => diagnostic(p)
          )
          assert.equal(p.interrupted().ok, true, diagnostic(p))
          const resumed = await stateOf(current)
          assert.deepEqual(resumed.prefab_setup.plan.selection, selection)
          assert.ok(resumed.prefab_setup.next_step > persisted.prefab_setup.next_step)
        }
        p.close()
        if (kind === 'join') {
          const population = await populationOf(current)
          assert.equal(population.residents.length, 1)
          firstResident = plain(population.residents[0])
          await manager.api(`/${town.id}/close`, {})
          current = await manager.api(`/${town.id}/open`, {})
          assert.equal(current.worldId, persisted.world_id)
          assert.deepEqual((await stateOf(current)).prefab_setup.plan.selection, selection)
        }
      }
      const finalPopulation = await populationOf(current)
      assert.equal(finalPopulation.residents.length, 7)
      assert.equal(new Set(finalPopulation.residents.map((r) => r.id)).size, 7)
      assert.deepEqual(finalPopulation.residents[0], firstResident)
      assert.equal(finalPopulation.residents[1].model.provider, 'setup-b')
      assert.deepEqual(
        finalPopulation.residents.map((r) => r.appearance.look),
        plain(prefab.cast.slice(0, 7).map((p) => p.look))
      )
      const savePath = path.join(home, 'towns', town.id, 'world.json')
      const saved = JSON.parse(await fs.readFile(savePath, 'utf8'))
      const beforeMode = plain(saved.world.game_mode)
      assert.equal(beforeMode.swordholder.seed, 12345)
      assert.equal(beforeMode.swordholder.day_hours, 4)
      const lastCommand = pages
        .at(-1)
        .sent.filter((message) => message.type === 'advance_prefab_setup')
        .at(-1)
      const repeated = await worldQuery(
        current.endpoint,
        { ...lastCommand, request_id: 'repeat-last-step' },
        (message) => message.type === 'prefab_setup_saved'
      )
      assert.equal(repeated.ok, true, JSON.stringify(repeated))
      for (const changed of [{ world_id: 'different-world' }, { setup_id: 'different-setup' }]) {
        const rejected = await worldQuery(
          current.endpoint,
          { ...lastCommand, ...changed, request_id: 'stale-page' },
          (message) => message.type === 'prefab_setup_saved'
        )
        assert.equal(rejected.ok, false, JSON.stringify(rejected))
      }
      const finished = page(prefab, current.endpoint, models)
      pages.push(finished)
      await until(
        () => finished.worldSettings.state(),
        () => diagnostic(finished)
      )
      assert.equal(finished.firstRuns(), 0, '完成标记持久化后刷新不应再开局')
      assert.equal(
        finished.sent.some((m) => m.type === 'advance_prefab_setup'),
        false
      )
      assert.equal((await stateOf(current)).game_mode, 'swordholder')
      const props = (
        await worldQuery(current.endpoint, { type: 'get_props' }, (m) => m.type === 'props')
      ).catalog
      for (const expected of prefab.furnish.place) {
        assert.equal(props.instances.filter((prop) => prop.id === expected.id).length, 1)
      }
      assert.deepEqual(JSON.parse(await fs.readFile(savePath, 'utf8')).world.game_mode, beforeMode)
      const fresh = await createTown(manager, prefab.spec)
      const next = await manager.api(`/${fresh.id}/open`, {})
      const normal = page(prefab, next.endpoint, models)
      pages.push(normal)
      await until(
        () => normal.firstRuns() > 0,
        () => diagnostic(normal)
      )
      normal.start()
      await until(
        () => normal.finished(),
        () => diagnostic(normal)
      )
      assert.equal(normal.finished().length, prefab.players.default)
      assert.equal((await populationOf(next)).residents.length, prefab.players.default)
      assert.equal((await stateOf(next)).ready, true)
    } finally {
      for (const p of pages) p.close()
      if (blockedPath) await fs.rm(blockedPath, { recursive: true, force: true })
      if (manager) assert.equal(await manager.stop(), 0, manager.output())
      await fs.rm(home, { recursive: true, force: true })
    }
  }
)

test('新预制小镇跳过仍交回普通世界观设置，不生成开局计划', () => {
  const p = page()
  try {
    p.connect()
    p.deliver({
      type: 'world_settings',
      state: { world_id: 'skip', revision: 0, ready: false, worldview: '' },
    })
    p.click('跳过')
    assert.equal(p.body.querySelector('#world-setup').open, true)
    assert.equal(
      p.sent.some((m) => m.type === 'begin_prefab_setup'),
      false
    )
  } finally {
    p.close()
  }
})

test(
  '同页预制完成后重置与跳过后重置都重新开局，人数与规则不沿用旧局',
  { timeout: 60000 },
  async () => {
    const home = await fs.mkdtemp(path.join(os.tmpdir(), 'town-prefab-reset-'))
    let manager
    let p
    try {
      manager = await startManager(home)
      const loader = page()
      const prefab = loader.prefab
      loader.close()
      const town = await createTown(manager, prefab.spec)
      const current = await manager.api(`/${town.id}/open`, {})
      p = page(prefab, current.endpoint)
      await until(
        () => p.firstRuns() === 1,
        () => diagnostic(p)
      )
      p.click('−')
      p.click('−')
      p.click('固定种子')
      p.click('4 小时')
      p.start()
      await until(
        () => p.finished(),
        () => diagnostic(p)
      )
      const old = await stateOf(current)
      assert.equal(p.finished().length, 7)
      for (let run = 2; run <= 3; run++) {
        const previousWorld = p.worldSettings.state().world_id
        await worldQuery(
          current.endpoint,
          { type: 'reset_world', request_id: randomUUID() },
          (m) => m.type === 'world_reset'
        )
        await until(
          () => p.worldSettings.state()?.world_id !== previousWorld && p.worldSettings.state(),
          () => diagnostic(p)
        )
        assert.equal(p.firstRuns(), run, '每个新世界必须重新进入开局入口')
        assert.equal(p.body.querySelector('.prefab-setup').hidden, false)
        assert.equal(p.body.querySelector('#world-setup').open, false)
        assert.equal((await populationOf(current)).residents.length, 0)
        if (run === 2) {
          p.click('跳过')
          assert.equal(p.body.querySelector('#world-setup').open, true)
        }
      }
      p.start()
      await until(
        () => p.worldSettings.state()?.ready,
        () => diagnostic(p)
      )
      const next = await stateOf(current)
      assert.notEqual(next.world_id, old.world_id)
      assert.notEqual(next.prefab_setup.id, old.prefab_setup.id)
      assert.equal(next.prefab_setup.plan.selection.players, prefab.players.default)
      assert.equal((await populationOf(current)).residents.length, prefab.players.default)
      assert.equal(next.game_mode, 'swordholder')
      const saved = JSON.parse(
        await fs.readFile(path.join(home, 'towns', town.id, 'world.json'), 'utf8')
      )
      assert.equal(
        saved.world.game_mode.swordholder.day_hours,
        Number(prefab.options.find((o) => o.label === '白天').initial)
      )
    } finally {
      p?.close()
      if (manager) assert.equal(await manager.stop(), 0, manager.output())
      await fs.rm(home, { recursive: true, force: true })
    }
  }
)

test('地图道具卡与物品栏详情按身份提供操作，书与公告共用同一管理权限', () => {
  for (const canManage of [false, true]) {
    const { body, document, load } = browserDom()
    for (const id of ['map', 'obs-view']) {
      const area = document.createElement('div')
      area.id = id
      body.append(area)
    }
    const sent = []
    const props = load('props/page.ts').initProps({
      canManage,
      game: true,
      map: {},
      send: (m) => sent.push(m),
      onUpdate() {},
      onLocate() {},
    })
    const prop = { id: 'notice', name: '公告', locale: 'square', actions: [], on_map: true }
    const catalog = {
      world_id: 'w',
      definitions: [],
      instances: [prop],
      locations: [],
      capabilities: { needs: [] },
    }
    props.handleMsg({ type: 'props', catalog })
    props.card(prop.id)
    const buttons = (node) => node.querySelectorAll('button').map((b) => b.textContent)
    const mapManagement = buttons(body.querySelector('.prop-card')).includes('镇上的道具')
    const inventory = document.createElement('div')
    load('info/inventory.ts')
      .createInventoryView(inventory, props.open)
      .render({
        used: 1,
        capacity: 1,
        slots: [{ name: prop.name, quantity: 1, items: [prop.id], actions: [] }],
      })
    inventory.querySelector('button').onclick()
    const fullPage = props.isOpen()
    const removal = fullPage && buttons(body.querySelector('#props-view')).includes('移除这个道具')
    const books = load('props/content.ts').createContentManager((m) => sent.push(m), { canManage })
    books.handleMsg({ type: 'props', catalog })
    books.show(prop.id)
    const request = sent.at(-1)
    assert.equal(request.command.operation, 'detail')
    books.handleMsg({
      type: 'prop_result',
      request_id: request.request_id,
      ok: true,
      preview: {
        id: prop.id,
        locale: prop.locale,
        versions: [],
        withdrawn: false,
        content: {
          kind: 'bulletin',
          author: '作者',
          title: '告示',
          text: '正在阅读',
          origin: { kind: 'player' },
          version: 1,
        },
      },
    })
    assert.equal(books.el.querySelector('.content-body').textContent, '正在阅读')
    assert.equal(buttons(books.el).includes('修订公告'), canManage)
    assert.equal(buttons(books.el).includes('撤下公告'), canManage)
    assert.deepEqual(
      {
        mapManagement,
        placing: Boolean(props.placing),
        fullPage,
        removal,
        write: buttons(books.el).includes('新写一本书'),
        post: buttons(books.el).includes('张贴公告'),
      },
      {
        mapManagement: canManage,
        placing: canManage,
        fullPage: canManage,
        removal: canManage,
        write: canManage,
        post: canManage,
      }
    )
    if (!canManage) assert.equal(body.querySelector('.prop-card').hidden, false)
  }
})

test('多人管理员与房主首次进入普通小镇可直接填写世界观，预制小镇保留开局入口', () => {
  // 管理服务对管理员、房主都返回 canManage，开局只依赖这个本镇权限。
  for (const ordinary of [true, false]) {
    const p = page(undefined, undefined, [], undefined, undefined, ordinary, {
      multiplayer: true,
      canManage: true,
    })
    try {
      p.connect()
      p.deliver({
        type: 'world_settings',
        state: { world_id: 'first', revision: 0, ready: false, worldview: '' },
      })
      assert.equal(p.body.querySelector('#world-setup').open, ordinary)
      assert.equal(p.firstRuns(), ordinary ? 0 : 1)
      assert.equal(p.guide.isOpen(), false)
      assert.ok(p.sent.every((m) => m.type !== 'get_model_config'))
    } finally {
      p.close()
    }
  }
})

test('普通向导完成、跳过和保存中重置都恢复入口，同世界重连保留当前步骤', async () => {
  const p = page(undefined, undefined, [], undefined, undefined, true)
  const settings = (world_id, ready = false) => ({
    type: 'world_settings',
    state: { world_id, revision: 0, ready, worldview: '' },
  })
  const existing = (world_id) =>
    p.deliver({
      type: 'population',
      population: { world_id, residents: [{ id: `${world_id}-resident` }], homes: [] },
    })
  const acceptWorldview = (world) => {
    const command = p.sent.filter((m) => m.type === 'set_worldview').at(-1)
    assert.equal(command.world_id, world)
    p.deliver(settings(world, true))
    p.deliver({
      type: 'world_settings_saved',
      request_id: command.request_id,
      ok: true,
      message: '已保存',
    })
    return command
  }
  try {
    p.connect()
    p.deliver(settings('first'))
    assert.equal(p.guide.isOpen(), true)
    existing('first')
    p.click('开始准备 · 大约一分钟')
    p.click('先不连接，看看小镇')
    p.click('不再请人，下一步')
    p.click('进入小镇')
    acceptWorldview('first')
    await sleep(0)
    assert.equal(p.guide.isOpen(), false, '普通向导确实完成')
    assert.deepEqual(p.finished(), [])

    p.deliver({ type: 'world_reset', clock: '08:00' })
    p.deliver(settings('second'))
    assert.equal(p.firstRuns(), 2)
    assert.equal(p.guide.isOpen(), true)
    p.click('跳过')
    assert.equal(p.body.querySelector('#world-setup').open, true)
    p.deliver({ type: 'world_reset', clock: '08:00' })
    p.deliver(settings('third'))
    assert.equal(p.firstRuns(), 3)
    assert.equal(p.guide.isOpen(), true)
    assert.equal(p.body.querySelector('#world-setup').open, false)

    // 回执已经 resolve，但续跑前收到新世界；旧成功/失败不能关掉新向导或发下一条入住命令。
    existing('third')
    p.click('不再请人，下一步')
    p.click('用默认的')
    const old = acceptWorldview('third')
    p.deliver({ type: 'world_reset', clock: '08:00' })
    p.deliver(settings('fourth'))
    existing('fourth')
    p.click('不再请人，下一步')
    p.click('用默认的')
    await sleep(0)
    assert.equal(p.guide.isOpen(), true)
    assert.equal(
      p.body.querySelectorAll('button').find((b) => b.textContent === '正在准备…').disabled,
      true
    )
    p.deliver({
      type: 'world_settings_saved',
      request_id: old.request_id,
      ok: false,
      message: '旧局失败',
    })
    await sleep(0)
    assert.equal(p.guide.isOpen(), true)
    // 未收到回执也立即作废；新世界可以先收到设置，再 connected，再回读。
    p.disconnect()
    p.deliver(settings('fifth'))
    assert.equal(p.firstRuns(), 4, '离线先收到设置不打开向导')
    p.connect()
    p.deliver(settings('fifth'))
    assert.equal(p.firstRuns(), 5)
    p.disconnect()
    p.connect()
    p.deliver(settings('fifth'))
    assert.equal(p.firstRuns(), 5, '同世界重连不重置选择')
  } finally {
    p.close()
  }
})

test('预制旧回执与已 resolve 的异步续跑都不能污染重置后立即开始的新局', async () => {
  const p = page()
  const settings = (world_id, prefab_setup) => ({
    type: 'world_settings',
    state: { world_id, revision: 0, ready: false, worldview: '', prefab_setup },
  })
  const latestBegin = () => p.sent.filter((m) => m.type === 'begin_prefab_setup').at(-1)
  const receipt = (command, state) => ({
    type: 'prefab_setup_saved',
    request_id: command.request_id,
    ok: true,
    message: '已保存',
    state,
  })
  const running = () => p.body.querySelectorAll('button').find((b) => b.textContent === '正在开局…')
  try {
    p.connect()
    p.deliver(settings('first'))
    p.click('−')
    p.click('固定种子')
    p.disconnect()
    assert.equal(
      p.body.querySelectorAll('button').find((b) => b.textContent === '开始这一局').disabled,
      true
    )
    p.connect()
    assert.equal(
      p.body.querySelectorAll('button').find((b) => b.textContent === '开始这一局').disabled,
      true,
      '重连仍需回读当前世界'
    )
    p.deliver(settings('first'))
    p.start()
    const first = latestBegin()
    const old = {
      id: first.setup_id,
      plan: first.plan,
      next_step: first.plan.steps.length,
      joined: ['旧局居民'],
    }
    // 同一拍收到回执、重置、新设置和新开局点击，Promise 尚未续跑。
    p.deliver(receipt(first, old))
    p.deliver({ type: 'world_reset', clock: '08:00' })
    p.deliver(settings('second'))
    p.start()
    const second = latestBegin()
    await sleep(0)
    assert.equal(second.world_id, 'second')
    assert.notEqual(second.setup_id, first.setup_id)
    assert.equal(second.plan.selection.players, p.prefab.players.default)
    assert.deepEqual(
      second.plan.selection.picks,
      plain(p.prefab.options.map((o) => [o.label, o.initial]))
    )
    assert.equal(running()?.disabled, true)
    assert.equal(p.finished(), undefined)
    assert.equal(p.body.querySelector('.prefab-status').textContent, '正在保存开局选择…')

    // 第二局仍在等回执时重置，旧 waiter 要拒绝，但旧 catch 不能覆盖第三局 running/status。
    p.deliver({ type: 'world_reset', clock: '08:00' })
    p.deliver(settings('third'))
    p.start()
    const third = latestBegin()
    p.deliver(receipt(second, old))
    await sleep(0)
    assert.equal(running()?.disabled, true)
    assert.equal(p.body.querySelector('.prefab-status').textContent, '正在保存开局选择…')
    assert.equal(p.finished(), undefined)
    assert.equal(p.sent.filter((m) => m.type === 'advance_prefab_setup').length, 0)

    // 当前局的有效回执仍能驱动原路径；下一条命令只能使用第三局的 id 和游标。
    p.deliver(receipt(third, { id: third.setup_id, plan: third.plan, next_step: 0, joined: [] }))
    await sleep(0)
    const advance = p.sent.filter((m) => m.type === 'advance_prefab_setup')
    assert.equal(advance.length, 1)
    assert.equal(advance[0].world_id, 'third')
    assert.equal(advance[0].setup_id, third.setup_id)
    assert.equal(advance[0].next_step, 0)
  } finally {
    p.close()
  }
})
