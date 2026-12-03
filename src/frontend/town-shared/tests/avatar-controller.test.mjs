// 多控制者（T1.7）：租约键按玩家分开、名册按 controlled_by 分控制归属、
// 进入化身的入口不再被「世界上有人控制」全局禁用。真实模块经编译在隔离环境执行，
// 只替换浏览器 DOM 与存储，不复制判定逻辑。
import test from 'node:test'
import assert from 'node:assert/strict'
import fs from 'node:fs'
import vm from 'node:vm'
import { createRequire } from 'node:module'

const require = createRequire(new URL('../package.json', import.meta.url))
const ts = require('typescript')

/** 把 avatar/ 下的一个模块编译成 CommonJS 在隔离环境执行；stubs 供它 require 的依赖 */
function load(name, globals = {}, stubs = {}) {
  const source = fs.readFileSync(new URL(`../src/avatar/${name}.ts`, import.meta.url), 'utf8')
  const scope = {
    exports: {},
    console,
    require(dependency) {
      if (dependency in stubs) return stubs[dependency]
      return {}
    },
    ...globals,
  }
  vm.runInNewContext(
    ts.transpileModule(source, {
      compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
    }).outputText,
    scope,
    { filename: `${name}.ts` }
  )
  return scope.exports
}

/** 隔离的会话存储：租约令牌按页面（玩家）存取 */
function sessionStorageOf(storage) {
  return {
    getItem: (key) => storage.get(key) ?? null,
    setItem: (key, value) => storage.set(key, String(value)),
    removeItem: (key) => storage.delete(key),
  }
}

const flush = () => new Promise((resolve) => setImmediate(resolve))

// ---------- 玩家标识 ----------

test('玩家标识读 URL 参数 player，缺省 local 保持单机兼容', () => {
  const { currentPlayerId } = load('playerId', { URLSearchParams })
  assert.equal(currentPlayerId(''), 'local')
  assert.equal(currentPlayerId('?map=2d-town'), 'local')
  assert.equal(currentPlayerId('?player=p1'), 'p1')
  assert.equal(currentPlayerId('?map=x&player=p2'), 'p2')
  assert.equal(currentPlayerId('?player='), 'local')
  assert.equal(currentPlayerId('?player=%20%20'), 'local')
})

// ---------- 租约键 ----------

test('租约键带玩家：同一世界不同玩家互不恢复', async () => {
  const storage = new Map()
  const world = () => 'w7'
  const mine = []
  const theirs = []
  const execute = (log) => async (command) => {
    log.push(command)
    return true
  }
  const lease = load('lease', { sessionStorage: sessionStorageOf(storage) })
  const p1 = lease.resumeLease(world, () => 'p1', execute(mine))
  p1.store('token-1')
  // p2 的页面：同一世界、另一名玩家，读不到 p1 存下的令牌
  const p2 = lease.resumeLease(world, () => 'p2', execute(theirs))
  p2.attempt(false, true)
  assert.equal(theirs.length, 0)
  // p1 刷新后自己能恢复
  p1.attempt(false, true)
  assert.equal(mine.length, 1)
  assert.equal(mine[0].kind, 'resume')
  assert.equal(mine[0].token, 'token-1')
})

test('缺省玩家 local：单机页面的租约照旧工作', async () => {
  const storage = new Map()
  const lease = load('lease', { sessionStorage: sessionStorageOf(storage) })
  const commands = []
  const one = lease.resumeLease(
    () => 'w7',
    () => 'local',
    async (command) => {
      commands.push(command)
      return true
    }
  )
  one.store('token-9')
  assert.deepEqual([...storage.keys()], ['town-avatar:local:w7'])
  one.attempt(false, true)
  assert.equal(commands.length, 1)
  assert.equal(commands[0].kind, 'resume')
  assert.equal(commands[0].token, 'token-9')
})

test('恢复失败清掉令牌；同一连接只试一次', async () => {
  const storage = new Map()
  const lease = load('lease', { sessionStorage: sessionStorageOf(storage) })
  const commands = []
  const one = lease.resumeLease(
    () => 'w7',
    () => 'p1',
    async (command) => {
      commands.push(command)
      return false
    }
  )
  one.store('token-2')
  one.attempt(false, true)
  one.attempt(false, true)
  await flush()
  assert.equal(commands.length, 1)
  assert.equal(storage.size, 0)
})

// ---------- 名册的控制归属 ----------

test('名册成员的控制归属：无人控制、本页控制、其他页面控制', () => {
  const { memberClaim, claimWord } = load('claim')
  assert.equal(memberClaim({ id: 'r1' }, null), 'ai')
  assert.equal(memberClaim({ id: 'r1', controlled_by: 'c12' }, 'r1'), 'mine')
  assert.equal(memberClaim({ id: 'r1', controlled_by: 'c12' }, 'r2'), 'other')
  assert.equal(memberClaim({ id: 'r1', controlled_by: 'c12' }, null), 'other')
  assert.equal(claimWord('mine'), '你控制中')
  assert.equal(claimWord('other'), '其他玩家控制中')
  assert.equal(claimWord('ai'), '')
})

// ---------- 进入化身的入口 ----------

class Element {
  constructor(tag) {
    this.tag = tag
    this.children = []
    this.attributes = new Map()
    this.dataset = {}
    this.style = { setProperty() {} }
    this.classList = { toggle() {}, add() {}, remove() {} }
    this.hidden = false
    this.disabled = false
    this.className = ''
    this.textContent = ''
    this.value = ''
  }
  append(...children) {
    this.children.push(...children)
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
  removeAttribute(name) {
    this.attributes.delete(name)
  }
  matches(selector) {
    if (selector.startsWith('.')) return this.className.split(' ').includes(selector.slice(1))
    return this.tag === selector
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
    return this.querySelectorAll(selector)[0] ?? null
  }
  focus() {}
  select() {}
  contains() {
    return false
  }
}

function loadEntry() {
  const dom = {
    el(tag, text, cls) {
      const node = new Element(tag)
      if (text !== undefined) node.textContent = text
      if (cls) node.className = cls
      return node
    },
    button(text, onclick, cls) {
      const node = new Element('button')
      node.textContent = text
      node.className = cls ?? ''
      node.onclick = onclick
      return node
    },
  }
  const view = {
    field: (label, input) => dom.el('label', label),
    keycap: (key) => dom.el('kbd', key),
    markerSvg: () => dom.el('span'),
  }
  const platform = { isTouch: () => false }
  const entry = load('entry', {}, { './view': view, '../platform': platform, '../dom': dom })
  const choice = {
    hasLooks: false,
    caption: '颜色',
    initial: '#a23',
    picker(initial) {
      const root = dom.el('div')
      return { root, value: initial, set() {} }
    },
    paintDot() {},
    command: (kind, name, value) => ({ kind, name, appearance: { color: value } }),
  }
  const opened = []
  return {
    create: () =>
      entry.createAvatarEntry(choice, {
        openDialog: () => opened.push(1),
        closeDialog: () => {},
        execute: async () => true,
      }),
    opened,
  }
}

test('进入入口：在线且世界开放就能进，别的页面控制着角色也不禁用', () => {
  const { create } = loadEntry()
  const entry = create()
  // occupied 是旧调用方照后端状态照传的字段：多人在场时入口照样要能进
  entry.render({ supported: true, controlling: false, online: true, occupied: true, actor: null })
  assert.equal(entry.pill.hidden, false)
  assert.equal(entry.pill.disabled, false)
  assert.equal(entry.pill.querySelector('.tool-name').textContent, '进入化身')
})

test('进入入口：断线时等连接，回来过的人写继续', () => {
  const { create } = loadEntry()
  const entry = create()
  entry.render({ supported: true, controlling: false, online: false, actor: null })
  assert.equal(entry.pill.disabled, true)
  assert.equal(entry.pill.querySelector('.tool-name').textContent, '等小镇连上…')
  entry.render({
    supported: true,
    controlling: false,
    online: true,
    actor: { name: '阿明', appearance: { color: '#123' } },
  })
  assert.equal(entry.pill.disabled, false)
  assert.equal(entry.pill.querySelector('.tool-name').textContent, '继续化身')
})

test('进入入口：点格子打开对话框', () => {
  const { create, opened } = loadEntry()
  const entry = create()
  entry.render({ supported: true, controlling: false, online: true, actor: null })
  entry.pill.onclick()
  assert.equal(opened.length, 1)
})
