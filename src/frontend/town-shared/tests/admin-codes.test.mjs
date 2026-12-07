import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import vm from 'node:vm'

const require = createRequire(new URL('../package.json', import.meta.url))
const ts = require('typescript')
const source = ts.transpileModule(
  readFileSync(new URL('../../town-2d/src/launcher/admin.ts', import.meta.url), 'utf8'),
  { compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 } }
).outputText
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
function consolePage(request) {
  class Element {
    children = []
    classList = { toggle() {} }
    constructor(tag, text = '', className = '') {
      Object.assign(this, { tag, textContent: text, className })
    }
    append(...children) {
      this.children.push(...children)
    }
    replaceChildren(...children) {
      this.children = children
    }
    setAttribute() {}
    showModal() {
      this.open = true
    }
    close() {
      this.open = false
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
  vm.runInNewContext(source, {
    exports,
    document: { body },
    Option: Element,
    require(name) {
      if (name.endsWith('.css')) return {}
      if (name === 'town-shared/dom')
        return {
          el: (tag, text, cls) => new Element(tag, text, cls),
          button: (text, onclick, cls) =>
            Object.assign(new Element('button', text, cls), { onclick }),
        }
      if (name === 'town-shared/format') return { errorText: (error) => error.message }
      if (name === 'town-shared/residents/form') return { textarea: () => new Element('textarea') }
      if (name === './libraryLogic') return {}
      if (name === './api') return { request }
      if (name === './operationFeedback')
        return {
          showOperationFeedback: (message, tone = 'success') =>
            feedback.push({ message, tone, codes: codes() }),
        }
      throw Error(`Unexpected dependency: ${name}`)
    },
  })
  const page = exports.createAdminConsole()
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
  return { page, codes, remove, feedback }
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
