import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import vm from 'node:vm'

const require = createRequire(new URL('../package.json', import.meta.url))
const ts = require('typescript')
const compile = (name) =>
  ts.transpileModule(
    readFileSync(new URL(`../../town-2d/src/launcher/${name}.ts`, import.meta.url), 'utf8'),
    { compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 } }
  ).outputText
const source = compile('admin')
const tick = () => new Promise(setImmediate)
const deferred = () => {
  let resolve, reject
  const promise = new Promise((yes, no) => {
    resolve = yes
    reject = no
  })
  return { promise, resolve, reject }
}

// 执行真实管理后台，仅替换浏览器元素、HTTP边界和不参与本场景的角色编辑器。
function consolePage(request, confirm = () => true, onWorldReset) {
  let selected
  const copied = []
  class Element {
    children = []
    attributes = new Map()
    classList = { toggle() {}, add() {}, remove() {} }
    constructor(tag, text = '', className = '') {
      Object.assign(this, { tag, textContent: text, className })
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
      return this.attributes.get(name) ?? null
    }
    addEventListener() {}
    focus() {}
    select() {
      selected = this.value
    }
    showModal() {
      this.open = true
    }
    close() {
      this.open = false
    }
  }
  class Select extends Element {
    get value() {
      return this.children.find((child) => child.selected)?.value ?? this.children[0]?.value ?? ''
    }
    set value(value) {
      for (const child of this.children) child.selected = child.value === value
    }
  }
  const body = new Element('body')
  const all = (root = body) => [root, ...root.children.flatMap((child) => all(child))]
  const codes = () =>
    all()
      .filter((node) => node.className === 'admin-code')
      .map((node) => node.textContent)
  const feedback = []
  const exports = {}
  const context = {
    exports,
    document: {
      body,
      execCommand: () => {
        copied.push(selected)
        return true
      },
    },
    navigator: {},
    window: { confirm },
    Option: class extends Element {
      constructor(text, value, defaultSelected, selected) {
        super('option', text)
        Object.assign(this, { value, selected })
      }
    },
    require(name) {
      if (name.endsWith('.css')) return {}
      if (name === 'town-shared/dom')
        return {
          el: (tag, text, cls) => new (tag === 'select' ? Select : Element)(tag, text, cls),
          button: (text, onclick, cls) =>
            Object.assign(new Element('button', text, cls), { onclick }),
        }
      if (name === 'town-shared/format') return { errorText: (error) => error.message }
      if (name === 'town-shared/residents/form') return { textarea: () => new Element('textarea') }
      if (name === './libraryLogic') return {}
      if (name === './api') return { request }
      if (name === './invite') {
        const invite = {}
        vm.runInNewContext(compile('invite'), { ...context, exports: invite })
        return invite
      }
      if (name === './operationFeedback')
        return {
          showOperationFeedback: (message, tone = 'success') =>
            feedback.push({ message, tone, codes: codes() }),
        }
      throw Error(`Unexpected dependency: ${name}`)
    },
  }
  vm.runInNewContext(source, context)
  const page = exports.createAdminConsole(onWorldReset)
  const remove = (code) =>
    all()
      .find(
        (node) =>
          node.className === 'admin-row' &&
          node.children.some(
            (child) => child.className === 'admin-code' && child.textContent === code
          )
      )
      ?.children.find((node) => node.tag === 'button')
  async function account(callbacks) {
    const launcher = new Element('div', '', 'map-launcher')
    const corner = new Element('div', '', 'launcher-corner')
    body.append(launcher, corner)
    const accountExports = {}
    vm.runInNewContext(compile('account'), {
      ...context,
      exports: accountExports,
      require(name) {
        if (name === './admin') return exports
        if (name === 'town-shared/game/pixel') return { pixelIcon: () => new Element('svg') }
        if (name === 'town-shared/dom')
          return {
            ...context.require(name),
            query: (root, selector) =>
              all(root === context.document ? body : root).find(
                (node) => node.className === selector.slice(1)
              ),
          }
        return context.require(name)
      },
    })
    await accountExports.installAccount(callbacks)
  }
  return { page, codes, remove, feedback, all, copied, account }
}

const listed = [
  { code: 'code_a', created_at: 0, used_by: null },
  { code: 'code_b', created_at: 0, used_by: null },
]
const response = (path) =>
  ({
    '/api/admin/users': { users: [] },
    '/api/admin/codes': { codes: listed },
    '/api/towns': { towns: [] },
    '/api/admin/library': { templates: [] },
    '/api/admin/locks': { locks: [] },
  })[path]

test('管理世界重置要求镇名确认，提交期间禁用，失败可重试且成功后收起', async () => {
  let pending = deferred()
  const writes = []
  const ui = consolePage((path, options) => {
    if (options?.method === 'POST') {
      writes.push({ path, body: options.body })
      return pending.promise
    }
    if (path === '/api/towns')
      return Promise.resolve({ towns: [{ id: 'default-town', name: '我的小镇' }] })
    if (path.endsWith('/members')) return Promise.resolve({ owner: null, members: [] })
    return Promise.resolve(response(path))
  })
  ui.page.open({ id: 'admin' })
  await tick()
  const reset = ui.all().find((node) => node.tag === 'button' && node.textContent === '重置世界')
  assert.ok(reset, '管理世界行提供重置入口')
  reset.onclick()
  const form = ui.all().find((node) => node.className === 'admin-world-reset')
  const input = ui.all(form).find((node) => node.tag === 'input')
  const submit = ui.all(form).find((node) => node.textContent === '确认重置')
  assert.equal(form.hidden, false)
  assert.equal(submit.disabled, true)
  input.value = '别的小镇'
  input.oninput()
  form.onsubmit({ preventDefault() {} })
  assert.equal(writes.length, 0)
  input.value = '我的小镇'
  input.oninput()
  assert.equal(submit.disabled, false)
  form.onsubmit({ preventDefault() {} })
  form.onsubmit({ preventDefault() {} })
  assert.equal(submit.disabled, true)
  assert.equal(writes.length, 1)
  assert.equal(writes[0].path, '/api/admin/towns/default-town/reset-world')
  assert.equal(writes[0].body.town_name, '我的小镇')
  pending.reject(Error('保存失败'))
  await tick()
  assert.equal(form.hidden, false)
  assert.equal(submit.disabled, false)
  pending = deferred()
  form.onsubmit({ preventDefault() {} })
  pending.resolve({ ok: true })
  await tick()
  assert.equal(form.hidden, true)
  assert.match(ui.feedback.at(-1).message, /已重置.*我的小镇.*暂停/)
})

test('真实账号入口重置时显示进度，成功自动刷新后台与选镇列表，读取失败只重试读取', async () => {
  const resetRequest = deferred()
  const outerRefresh = deferred()
  let resetDone = false
  let townReads = 0
  let refreshFails = true
  const writes = []
  const refreshes = []
  const admin = { id: 'admin', nickname: '管理员', admin: true }
  const ui = consolePage((path, options) => {
    if (path === '/api/auth/me') return Promise.resolve(admin)
    if (options?.method === 'POST') {
      writes.push(path)
      return resetRequest.promise.then(() => {
        resetDone = true
        return { ok: true }
      })
    }
    if (path === '/api/towns') {
      townReads++
      return Promise.resolve({
        towns: [
          { id: 'default-town', name: resetDone ? '我的小镇（新状态）' : '我的小镇' },
          { id: 'another-town', name: '另一座镇' },
        ],
      })
    }
    if (path.endsWith('/members')) return Promise.resolve({ owner: null, members: [] })
    return Promise.resolve(response(path))
  })
  await ui.account({
    refresh: async (account) => {
      refreshes.push(account.id)
      if (refreshes.length === 2) return outerRefresh.promise
      return refreshes.length === 1 || !refreshFails
    },
  })
  ui.all()
    .find((node) => node.tag === 'button' && node.textContent === '管理')
    .onclick()
  await tick()
  const row = ui.all().find((node) => node.className === 'admin-row admin-world')
  const reset = ui.all(row).find((node) => node.textContent === '重置世界')
  reset.onclick()
  const form = ui.all(row).find((node) => node.className === 'admin-world-reset')
  const input = ui.all(form).find((node) => node.tag === 'input')
  const submit = ui.all(form).find((node) => node.textContent === '确认重置')
  input.value = '我的小镇'
  input.oninput()
  form.onsubmit({ preventDefault() {} })
  assert.equal(submit.textContent, '正在重置…')
  assert.equal(row.getAttribute('aria-busy'), 'true')
  const visibleStatus = ui.all(row).find((node) => node.className === 'admin-reset-status')
  assert.equal(visibleStatus.getAttribute('role'), 'status')
  assert.match(visibleStatus.textContent, /正在重置/)
  const otherRow = ui.all().filter((node) => node.className === 'admin-row admin-world')[1]
  assert.equal(ui.all(otherRow).find((node) => node.textContent === '重置世界').disabled, false)
  assert.equal(ui.all().find((node) => node.className === 'admin-close').disabled, undefined)
  resetRequest.resolve()
  await tick()
  assert.match(visibleStatus.textContent, /已重置.*正在刷新/)
  assert.equal(row.getAttribute('aria-busy'), 'true')
  outerRefresh.resolve(false)
  await tick()
  assert.equal(writes.length, 1)
  assert.equal(townReads, 2)
  assert.deepEqual(refreshes, ['admin', 'admin'])
  assert.match(visibleStatus.textContent, /已重置.*刷新失败/)
  assert.doesNotMatch(visibleStatus.textContent, /重置失败/)
  assert.equal(row.getAttribute('aria-busy'), 'false')
  assert.ok(ui.all(row).some((node) => node.textContent === '我的小镇（新状态）'))
  refreshFails = false
  const retryRead = ui.all(row).find((node) => node.textContent === '重试刷新')
  retryRead.onclick()
  await tick()
  assert.equal(writes.length, 1, '读取重试不能再次重置世界')
  assert.equal(townReads, 3)
  assert.equal(refreshes.length, 3)
  assert.match(visibleStatus.textContent, /已重置.*已刷新/)
})

test('两镇重置独立显示进度，重置前发出的旧列表不能覆盖完成后的新状态', async () => {
  const oldList = deferred()
  const pending = [deferred(), deferred()]
  const towns = [
    { id: 'east-town', name: '东镇' },
    { id: 'west-town', name: '西镇' },
  ]
  const completed = new Set()
  let reads = 0
  const writes = []
  const ui = consolePage((path, options) => {
    if (options?.method === 'POST') {
      const index = path.includes('east-town') ? 0 : 1
      writes.push(path)
      return pending[index].promise.then(() => {
        completed.add(index)
        return { ok: true }
      })
    }
    if (path === '/api/towns') {
      if (++reads === 2) return oldList.promise
      return Promise.resolve({
        towns: towns.map((town, index) => ({
          ...town,
          name: completed.has(index) ? `${town.name}新状态` : town.name,
        })),
      })
    }
    if (path.endsWith('/members')) return Promise.resolve({ owner: null, members: [] })
    return Promise.resolve(response(path))
  })
  ui.page.open({ id: 'admin' })
  await tick()
  ui.page.open({ id: 'admin' })
  const rows = ui.all().filter((node) => node.className === 'admin-row admin-world')
  for (const [index, row] of rows.entries()) {
    ui.all(row)
      .find((node) => node.textContent === '重置世界')
      .onclick()
    const form = ui.all(row).find((node) => node.className === 'admin-world-reset')
    const input = ui.all(form).find((node) => node.tag === 'input')
    input.value = towns[index].name
    input.oninput()
    form.onsubmit({ preventDefault() {} })
  }
  assert.equal(writes.length, 2)
  pending[0].resolve()
  await tick()
  assert.equal(rows[0].getAttribute('aria-busy'), 'false')
  assert.equal(rows[1].getAttribute('aria-busy'), 'true')
  assert.match(
    ui.all(rows[1]).find((node) => node.className === 'admin-reset-status').textContent,
    /正在重置/
  )
  pending[1].resolve()
  await tick()
  oldList.resolve({ towns })
  await tick()
  for (const [index, row] of rows.entries()) {
    assert.ok(ui.all(row).some((node) => node.textContent === `${towns[index].name}新状态`))
    assert.match(
      ui.all(row).find((node) => node.className === 'admin-reset-status').textContent,
      /已重置.*已刷新/
    )
    assert.equal(row.getAttribute('aria-busy'), 'false')
  }
})

test('后台刷新被另一镇的新读取替代时不虚报成功，新读取失败后两镇都可只重试刷新', async () => {
  const earlierRead = deferred()
  const latestRead = deferred()
  let reads = 0
  const towns = [
    { id: 'east-town', name: '东镇' },
    { id: 'west-town', name: '西镇' },
  ]
  const ui = consolePage((path, options) => {
    if (options?.method === 'POST') return Promise.resolve({ ok: true })
    if (path === '/api/towns') {
      if (++reads === 2) return earlierRead.promise
      if (reads === 3) return latestRead.promise
      return Promise.resolve({ towns })
    }
    if (path.endsWith('/members')) return Promise.resolve({ owner: null, members: [] })
    return Promise.resolve(response(path))
  })
  ui.page.open({ id: 'admin' })
  await tick()
  const rows = ui.all().filter((node) => node.className === 'admin-row admin-world')
  for (const [index, row] of rows.entries()) {
    ui.all(row)
      .find((node) => node.textContent === '重置世界')
      .onclick()
    const form = ui.all(row).find((node) => node.className === 'admin-world-reset')
    const input = ui.all(form).find((node) => node.tag === 'input')
    input.value = towns[index].name
    input.oninput()
    form.onsubmit({ preventDefault() {} })
    await tick()
  }
  latestRead.reject(Error('新列表读取失败'))
  await tick()
  earlierRead.resolve({ towns })
  await tick()
  for (const row of rows) {
    const status = ui.all(row).find((node) => node.className === 'admin-reset-status')
    assert.match(status.textContent, /已重置.*刷新失败/)
    assert.equal(ui.all(row).find((node) => node.textContent === '重试刷新').hidden, false)
  }
})

test('删除成功时先移除注册码再提示，无需等待全后台刷新；失败保留记录可重试', async () => {
  const deletion = deferred()
  const requests = []
  const ui = consolePage((path, options) => {
    requests.push({ path, method: options?.method ?? 'GET' })
    return options?.method === 'DELETE' ? deletion.promise : Promise.resolve(response(path))
  })
  ui.page.open({ id: 'admin' })
  await tick()
  requests.length = 0
  const button = ui.remove('code_a')
  button.onclick()
  assert.equal(button.disabled, true)
  assert.deepEqual(ui.codes(), ['code_a', 'code_b'])
  deletion.resolve({ ok: true })
  await tick()
  assert.deepEqual(ui.feedback[0].codes, ['code_b'], '成功提示出现时该行必须已消失')
  assert.deepEqual(ui.codes(), ['code_b'])
  assert.deepEqual(requests, [{ path: '/api/admin/codes/code_a', method: 'DELETE' }])

  const failed = consolePage((path, options) =>
    options?.method === 'DELETE'
      ? Promise.reject(Error('删除失败'))
      : Promise.resolve(response(path))
  )
  failed.page.open({ id: 'admin' })
  await tick()
  const retry = failed.remove('code_a')
  retry.onclick()
  await tick()
  assert.deepEqual(failed.codes(), ['code_a', 'code_b'])
  assert.equal(failed.remove('code_a').disabled, false)
  assert.equal(failed.feedback[0].tone, 'error')
})

test('删除成功后，之前发出的列表请求不能让注册码重新出现', async () => {
  const oldList = deferred()
  let delayed = false
  const ui = consolePage((path, options) => {
    if (options?.method === 'DELETE') return Promise.resolve({ ok: true })
    if (path === '/api/admin/codes' && delayed) return oldList.promise
    return Promise.resolve(response(path))
  })
  ui.page.open({ id: 'admin' })
  await tick()
  delayed = true
  ui.page.open({ id: 'admin' })
  ui.remove('code_a').onclick()
  await tick()
  oldList.resolve({ codes: listed })
  await tick()
  assert.deepEqual(ui.codes(), ['code_b'])
})

test('同时删除多个注册码，先返回的删除不会让其他待删记录重复提交', async () => {
  const first = deferred(),
    second = deferred()
  const requests = []
  const ui = consolePage((path, options) => {
    if (options?.method !== 'DELETE') return Promise.resolve(response(path))
    requests.push(path)
    return path.endsWith('code_a') ? first.promise : second.promise
  })
  ui.page.open({ id: 'admin' })
  await tick()
  ui.remove('code_a').onclick()
  ui.remove('code_b').onclick()
  first.resolve({ ok: true })
  await tick()
  assert.equal(ui.remove('code_b').disabled, true, '其他注册码仍在删除中')
  ui.remove('code_b').onclick()
  assert.equal(requests.filter((path) => path.endsWith('code_b')).length, 1)
  second.reject(Error('临时失败'))
  await tick()
  assert.equal(ui.remove('code_b').disabled, false)
  assert.deepEqual(ui.codes(), ['code_b'])
})

test('管理员查看邀请码打开可复制的弹框，局域网无 Clipboard API 时仍能复制且不重载后台', async () => {
  const requests = []
  const ui = consolePage(async (path) => {
    requests.push(path)
    if (path === '/api/towns') return { towns: [{ id: 'test-town', name: '测试镇' }] }
    if (path.endsWith('/members')) return { owner: null, members: [] }
    if (path.endsWith('/invite')) return { code: 'invite-for-test-town' }
    return response(path)
  })
  ui.page.open({ id: 'admin' })
  await tick()
  requests.length = 0
  ui.all()
    .find((node) => node.textContent === '查看邀请码')
    .onclick()
  await tick()
  const dialog = ui.all().find((node) => node.tag === 'dialog' && node.className === 'join-world')
  assert.equal(dialog?.open, true, '邀请码应留在独立弹框中供玩家读取和复制')
  const copy = ui.all().find((node) => node.textContent === '复制邀请码')
  assert.ok(copy && !copy.disabled)
  await copy.onclick()
  assert.deepEqual(ui.copied, ['invite-for-test-town'])
  assert.deepEqual(requests, ['/api/towns/test-town/invite'])
})

const east = '/api/towns/east/members'
const west = '/api/towns/west/members'
const ownerPath = '/api/admin/towns/east/owner'
const joinedAt = 1796682600
const eastDetail = {
  owner: 'owner',
  members: [
    { user: 'owner', joined_at: joinedAt },
    { user: 'player', joined_at: joinedAt },
    { user: 'admin', joined_at: -1 },
    { user: 'disabled', joined_at: joinedAt },
    { user: 'missing', joined_at: null },
  ],
}
const westDetail = { owner: null, members: [{ user: 'player', joined_at: joinedAt }] }

function membersPage(respond, confirm) {
  const requests = []
  const ui = consolePage(async (path, options) => {
    requests.push({ path, method: options?.method ?? 'GET', body: options?.body })
    const override = respond(path, options)
    if (override !== undefined) return override
    if (path === '/api/admin/users') {
      return {
        users: [
          { id: 'owner', nickname: '小明', admin: false, disabled: false },
          { id: 'player', nickname: '小红', admin: false, disabled: false },
          { id: 'admin', nickname: '管理员甲', admin: true, disabled: false },
          { id: 'disabled', nickname: '小黑', admin: false, disabled: true },
        ],
      }
    }
    if (path === '/api/towns') {
      return {
        towns: [
          { id: 'east', name: '东镇' },
          { id: 'west', name: '西镇' },
        ],
      }
    }
    if (path === east) return eastDetail
    if (path === west) return westDetail
    return response(path)
  }, confirm)
  const toggles = () => {
    const nodes = ui
      .all()
      .filter((node) => node.tag === 'button' && node.getAttribute('aria-controls'))
    assert.equal(nodes.length, 2, '每个小镇应有自己的成员折叠按钮')
    return nodes
  }
  const panel = (index = 0) => {
    const id = toggles()[index].getAttribute('aria-controls')
    const node = ui.all().find((element) => element.id === id)
    assert.ok(node, '折叠按钮关联实际名单区域')
    return node
  }
  const text = (node) =>
    ui
      .all(node)
      .map((child) => child.textContent)
      .join(' ')
  const member = (nickname, index = 0) =>
    ui.all(panel(index)).find((node) => node.tag === 'li' && text(node).includes(nickname))
  const action = (row, label) => {
    assert.ok(row, `操作“${label}”的成员行应存在`)
    return ui.all(row).find((node) => node.tag === 'button' && node.textContent === label)
  }
  return { ...ui, requests, toggles, panel, text, member, action }
}

test('成员折叠按钮分别控制东镇和西镇，成员行显示身份和本地加入时间', async () => {
  const ui = membersPage(() => {})
  ui.page.open({ id: 'admin' })
  await tick()
  const [eastToggle, westToggle] = ui.toggles()
  assert.notEqual(
    eastToggle.getAttribute('aria-controls'),
    westToggle.getAttribute('aria-controls')
  )
  assert.equal(eastToggle.getAttribute('aria-expanded'), 'false')
  assert.equal(westToggle.getAttribute('aria-expanded'), 'false')
  assert.equal(ui.panel(0).hidden, true)
  assert.equal(ui.panel(1).hidden, true)
  assert.match(eastToggle.textContent, /展开.*5/)
  eastToggle.onclick()
  assert.equal(eastToggle.getAttribute('aria-expanded'), 'true')
  assert.match(eastToggle.textContent, /收起.*5/)
  assert.equal(ui.panel(0).hidden, false)
  assert.equal(ui.panel(1).hidden, true)
  assert.match(ui.text(ui.member('小明')), /小明.*房主/)
  const localDate = new Date('2026-12-07T22:30:00Z').toLocaleString('zh-CN')
  assert.ok(ui.text(ui.member('小红')).includes(localDate))
  assert.match(ui.text(ui.member('管理员甲')), /管理员甲.*管理员.*未知/)
  assert.match(ui.text(ui.member('小黑')), /已禁用/)
  assert.match(ui.text(ui.member('missing')), /未知/)
  westToggle.onclick()
  eastToggle.onclick()
  assert.equal(ui.panel(0).hidden, true)
  assert.equal(ui.panel(1).hidden, false)
  assert.match(ui.text(ui.panel(1)), /小红/)
  assert.doesNotMatch(ui.text(ui.panel(1)), /小明/)
})

test('关闭并重新打开管理后台后，各镇成员名单恢复默认收起', async () => {
  const ui = membersPage(() => {})
  ui.page.open({ id: 'admin' })
  await tick()
  for (const toggle of ui.toggles()) toggle.onclick()
  const dialog = ui
    .all()
    .find((node) => node.tag === 'dialog' && node.className === 'admin-console')
  dialog.close()
  ui.page.open({ id: 'admin' })
  await tick()
  for (const [index, toggle] of ui.toggles().entries()) {
    assert.equal(toggle.getAttribute('aria-expanded'), 'false')
    assert.equal(ui.panel(index).hidden, true)
  }
})

test('查不到成员时显示加载失败，重试后才显示空名单和零人', async () => {
  let eastReads = 0
  const ui = membersPage((path) => {
    if (path === east) {
      if (++eastReads === 1) return Promise.reject(Error('临时离线'))
      return { owner: null, members: [] }
    }
  })
  ui.page.open({ id: 'admin' })
  await tick()
  ui.toggles()[0].onclick()
  assert.match(ui.text(ui.panel()), /成员加载失败/)
  assert.doesNotMatch(ui.text(ui.panel()), /暂无成员/)
  assert.doesNotMatch(ui.toggles()[0].textContent, /0/)
  ui.requests.length = 0
  ui.action(ui.panel(), '重试').onclick()
  await tick()
  assert.match(ui.text(ui.panel()), /暂无成员/)
  assert.match(ui.toggles()[0].textContent, /0/)
  assert.deepEqual(
    ui.requests.map(({ path, method }) => [path, method]),
    [[east, 'GET']]
  )
})

test('移出时确认镇名及影响，防止同镇重复提交并忽略早于移出发出的名单', async () => {
  const oldList = deferred()
  const removal = deferred()
  const prompts = []
  let eastReads = 0
  let allowed = false
  const ui = membersPage(
    (path) => {
      if (path === `${east}/remove`) return removal.promise
      if (path === east) {
        eastReads++
        if (eastReads === 2) return oldList.promise
        if (eastReads === 3)
          return {
            ...eastDetail,
            members: eastDetail.members.filter((member) => member.user !== 'player'),
          }
      }
    },
    (text) => {
      prompts.push(text)
      return allowed
    }
  )
  ui.page.open({ id: 'admin' })
  await tick()
  for (const toggle of ui.toggles()) toggle.onclick()
  ui.page.open({ id: 'admin' })
  await tick()
  const remove = ui.action(ui.member('小红'), '移出小镇')
  ui.requests.length = 0
  remove.onclick()
  assert.match(prompts[0], /东镇/)
  assert.match(prompts[0], /小红/)
  assert.match(prompts[0], /断开.*账号.*角色.*保留/)
  assert.deepEqual(ui.requests, [])
  allowed = true
  remove.onclick()
  remove.onclick()
  assert.equal(ui.action(ui.member('小红'), '移出小镇').disabled, true)
  assert.equal(ui.action(ui.member('小红'), '设为房主').disabled, true)
  assert.equal(ui.action(ui.member('小红', 1), '移出小镇').disabled, false)
  assert.equal(
    ui.all().find((node) => node.getAttribute('aria-label') === '为东镇指派房主').disabled,
    true
  )
  removal.resolve({ ok: true })
  await tick()
  oldList.resolve(eastDetail)
  await tick()
  assert.equal(ui.member('小红'), undefined)
  assert.ok(ui.member('小红', 1))
  assert.equal(ui.panel(0).hidden, false)
  assert.equal(ui.panel(1).hidden, false)
  assert.match(ui.toggles()[0].textContent, /4/)
  assert.deepEqual(
    ui.requests.map(({ path, method, body }) => [path, method, body?.user_id]),
    [
      [`${east}/remove`, 'POST', 'player'],
      [east, 'GET', undefined],
    ]
  )
})

test('移出写入失败保留原名单，写入成功但刷新失败提示重试读取', async () => {
  let writes = 0
  let reads = 0
  const ui = membersPage((path) => {
    if (path === `${east}/remove`) {
      if (++writes === 1) return Promise.reject(Error('移出失败'))
      return { ok: true }
    }
    if (path === east) {
      if (++reads === 2) return Promise.reject(Error('网络波动'))
      if (reads === 3)
        return {
          ...eastDetail,
          members: eastDetail.members.filter((member) => member.user !== 'player'),
        }
    }
  })
  ui.page.open({ id: 'admin' })
  await tick()
  ui.toggles()[0].onclick()
  ui.action(ui.member('小红'), '移出小镇').onclick()
  await tick()
  assert.equal(ui.feedback.at(-1).tone, 'error')
  assert.equal(ui.action(ui.member('小红'), '移出小镇').disabled, false)
  ui.action(ui.member('小红'), '移出小镇').onclick()
  await tick()
  assert.equal(ui.feedback.at(-1).tone, 'error')
  assert.match(ui.text(ui.panel()), /已将.*移出.*成员加载失败/)
  ui.action(ui.panel(), '重试').onclick()
  await tick()
  assert.equal(ui.member('小红'), undefined)
  assert.equal(writes, 2, '刷新失败后的重试只读取名单')
})

test('成员行和原房主选择框走同一局部指派链路并保护房主和管理员', async () => {
  let owner = 'owner'
  const prompts = []
  const select = () => ui.all().find((node) => node.getAttribute('aria-label') === '为东镇指派房主')
  const ui = membersPage(
    (path, options) => {
      if (path === ownerPath) {
        owner = options.body.user_id
        return { ok: true }
      }
      if (path === east) return { ...eastDetail, owner }
    },
    (text) => {
      prompts.push(text)
      return true
    }
  )
  ui.page.open({ id: 'admin' })
  await tick()
  ui.toggles()[0].onclick()
  const assign = ui.all().find((node) => node.tag === 'button' && node.textContent === '指派房主')
  assert.equal(assign.disabled, true, '当前房主已选定时无需重复指派')
  assert.equal(ui.action(ui.member('小明'), '移出小镇'), undefined)
  assert.equal(ui.action(ui.member('小明'), '设为房主'), undefined)
  assert.match(ui.text(ui.member('小明')), /请先转交房主/)
  assert.equal(ui.action(ui.member('管理员甲'), '移出小镇'), undefined)
  assert.match(ui.text(ui.member('管理员甲')), /管理员拥有全服访问权限/)
  assert.equal(ui.action(ui.member('小黑'), '设为房主'), undefined)
  ui.requests.length = 0
  ui.action(ui.member('小红'), '设为房主').onclick()
  await tick()
  assert.match(prompts[0], /小红.*原房主.*普通成员/s)
  assert.match(ui.text(ui.member('小红')), /小红\s+房主/)
  assert.match(ui.text(ui.member('小明')), /小明\s+成员/)
  assert.equal(select().value, 'player')
  assert.equal(ui.panel().hidden, false)
  assert.match(ui.toggles()[0].textContent, /5/)
  select().value = 'owner'
  select().onchange()
  assert.equal(assign.disabled, false)
  assign.onclick()
  await tick()
  assert.match(ui.text(ui.member('小明')), /小明\s+房主/)
  assert.equal(select().value, 'owner')
  assert.deepEqual(
    ui.requests.map(({ path, method, body }) => [path, method, body?.user_id]),
    [
      [ownerPath, 'POST', 'player'],
      [east, 'GET', undefined],
      [ownerPath, 'POST', 'owner'],
      [east, 'GET', undefined],
    ]
  )
})
