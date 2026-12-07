import test from 'node:test'
import assert from 'node:assert/strict'
import { fetchModelNames, createModelPicker } from '../src/models/modelList.ts'

const provider = { id: 'deepseek', name: 'DeepSeek', base_url: 'https://fixture.invalid/v1' }

// 仅替换浏览器元素接口；列表请求、候选校验和异步选择状态均运行生产代码。
function browserElements(t) {
  const previous = { document: globalThis.document, Option: globalThis.Option }
  class Element {
    children = []
    value = ''
    append(...children) {
      this.children.push(...children)
    }
    replaceChildren(...children) {
      this.children = children
      this.value = children[0]?.value ?? ''
    }
    setAttribute() {}
  }
  globalThis.document = { createElement: () => new Element() }
  globalThis.Option = class {
    constructor(text, value = text) {
      this.text = text
      this.value = value
    }
  }
  t.after(() => {
    for (const key of ['document', 'Option']) {
      if (previous[key] === undefined) delete globalThis[key]
      else globalThis[key] = previous[key]
    }
  })
}

test('刷新列表期间放弃修改，迟到响应不能恢复未保存的模型', async (t) => {
  browserElements(t)
  let release
  let response = Promise.resolve(Response.json({ models: ['saved-model', 'unsaved-model'] }))
  t.mock.method(globalThis, 'fetch', () => response)
  const picker = createModelPicker()
  picker.set(provider, 'saved-model', '', false)
  await picker.load()
  picker.select.value = 'unsaved-model'
  response = new Promise((resolve) => {
    release = resolve
  })
  const refresh = picker.load()
  picker.set(provider, 'saved-model') // 默认模型和服务表单的放弃修改都会恢复已存值。
  release(Response.json({ models: ['saved-model', 'unsaved-model'] }))
  await refresh
  assert.equal(picker.value, 'saved-model')
})

test('新服务不自动选中第一项，未在服务目录中的模型不能使用', async (t) => {
  browserElements(t)
  t.mock.method(globalThis, 'fetch', async () => Response.json({ models: ['live-model'] }))
  const picker = createModelPicker()
  picker.set(provider, '', '', false)
  await picker.load()
  assert.equal(picker.value, '')
  picker.select.value = 'invented-model'
  assert.equal(picker.value, '')
  picker.select.value = 'live-model'
  assert.equal(picker.value, 'live-model')
  picker.set(provider, 'retired-model', '', false)
  await picker.load()
  assert.equal(picker.value, '')
})

test('更改服务配置后，旧服务的迟到列表不能覆盖新列表', async (t) => {
  browserElements(t)
  let release
  t.mock.method(
    globalThis,
    'fetch',
    () =>
      new Promise((resolve) => {
        release = resolve
      })
  )
  const picker = createModelPicker()
  picker.set(provider, '', '', false)
  const previous = picker.load()
  const oldResponse = release
  picker.set({ ...provider, base_url: 'https://new-fixture.invalid' }, '', '', false)
  const current = picker.load()
  release(Response.json({ models: ['current-model'] }))
  await current
  oldResponse(Response.json({ models: ['stale-model'] }))
  await previous
  picker.select.value = 'current-model'
  assert.equal(picker.value, 'current-model')
  picker.select.value = 'stale-model'
  assert.equal(picker.value, '')
})

test('查询使用配置的服务和临时密钥，只返回服务实时提供的模型', async (t) => {
  t.mock.method(globalThis, 'fetch', async (path, request) => {
    assert.equal(path, '/api/towns/models/list')
    assert.equal(request.method, 'POST')
    assert.equal(request.headers['X-Town-Client'], '1')
    assert.deepEqual(JSON.parse(request.body), { provider, api_key: 'temporary-fixture-key' })
    return Response.json({ models: ['live-alpha', 'live-beta'] })
  })
  assert.deepEqual(await fetchModelNames(provider, 'temporary-fixture-key'), [
    'live-alpha',
    'live-beta',
  ])
})

test('列表失败或为空时报告错误，不补入预置模型', async (t) => {
  const responses = [
    Response.json({ error: '密钥已失效' }, { status: 400 }),
    Response.json({ models: [] }),
    Response.json({ models: [''] }),
  ]
  t.mock.method(globalThis, 'fetch', async (_path, request) => {
    assert.deepEqual(JSON.parse(request.body), { provider })
    return responses.shift()
  })
  await assert.rejects(fetchModelNames(provider), /密钥已失效/)
  await assert.rejects(fetchModelNames(provider), /没有返回可用模型/)
  await assert.rejects(fetchModelNames(provider), /没有返回可用模型/)
})
