import test from 'node:test'
import assert from 'node:assert/strict'
import fs from 'node:fs'
import vm from 'node:vm'
import { createRequire } from 'node:module'
const require = createRequire(new URL('../package.json', import.meta.url))
const ts = require('typescript')
const flush = () => new Promise((resolve) => setImmediate(resolve))

// 使用真正的声音设置及 DOM helper，只替换浏览器 DOM 和资源服务边界。
function harness() {
  class Element {
    children = []
    attributes = new Map()
    dataset = {}
    textContent = ''
    hidden = false
    disabled = false
    constructor(tagName) {
      this.tagName = tagName
    }
    append(...children) {
      this.children.push(...children)
    }
    setAttribute(name, value) {
      this.attributes.set(name, String(value))
    }
    getAttribute(name) {
      return this.attributes.get(name) ?? null
    }
    removeAttribute(name) {
      this.attributes.delete(name)
      if (name === 'value') delete this.value
    }
    click() {
      if (!this.disabled) this.onclick?.()
    }
  }
  const window = new EventTarget()
  const listeners = new Set()
  let state = {
    phase: 'idle',
    cached: 0,
    total: 5,
    storedBytes: 0,
    currentTitle: '',
    receivedBytes: 0,
  }
  const calls = { download: 0, cancel: 0, clear: 0, refresh: 0 }
  const update = (patch) => {
    state = { ...state, ...patch }
    for (const listener of listeners) listener({ ...state })
  }
  const resources = {
    state: () => ({ ...state }),
    subscribe: (listener) => {
      listeners.add(listener)
      listener({ ...state })
      return () => listeners.delete(listener)
    },
    refresh: async () => {
      calls.refresh++
    },
    download: async () => {
      calls.download++
      update({ phase: 'downloading', error: undefined })
    },
    cancel: () => {
      calls.cancel++
      update({ phase: 'cancelled' })
    },
    clear: async () => {
      calls.clear++
      update({ phase: 'idle', cached: 0, storedBytes: 0, error: undefined })
    },
  }
  const modules = new Map([
    ['platform', { isTouch: () => false }],
    ['audio/player', { musicVolumeControl: () => ({ el: new Element('input'), sync() {} }) }],
    ['audio/resourceCache', { musicResources: resources }],
  ])
  const load = (name) => {
    if (name.endsWith('.css')) return {}
    if (modules.has(name)) return modules.get(name)
    const source = fs.readFileSync(new URL(`../src/${name}.ts`, import.meta.url), 'utf8')
    const scope = {
      exports: {},
      window,
      document: { createElement: (tag) => new Element(tag) },
      require: (dependency) => load(new URL(dependency, `https://test/${name}`).pathname.slice(1)),
    }
    vm.runInNewContext(
      ts.transpileModule(source, {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
      }).outputText,
      scope,
      { filename: `${name}.ts` }
    )
    modules.set(name, scope.exports)
    return scope.exports
  }
  const music = {
    enabled: () => true,
    toggle() {},
    state: () => ({ volume: 0.32 }),
    subscribe: (fn) => {
      fn()
      return () => {}
    },
  }
  const create = () =>
    load('settings/sound').createSoundPage(false, { music, story: music, effects: music })
  const all = (root) => [root, ...root.children.flatMap(all)]
  const find = (root, label) =>
    all(root).find((element) => element.tagName === 'button' && element.textContent === label)
  const text = (root) =>
    all(root)
      .map((element) => element.textContent)
      .join(' ')
  return { create, all, find, text, calls, listeners, update, window }
}

test('共用声音设置默认不下载；持久完成曲目与未知长度字节进度真实显示，取消重试及清理可用', async () => {
  const h = harness()
  const page = h.create()
  assert.equal(h.calls.download, 0)
  const download = h.find(page.el, '下载全部音乐')
  assert.ok(download, '声音设置提供主动下载入口')
  download.click()
  download.click()
  assert.equal(h.calls.download, 1, '重复点击不创建第二个任务')
  h.update({
    cached: 2,
    storedBytes: 2048,
    currentTitle: '测试曲',
    receivedBytes: 512,
    currentTotalBytes: undefined,
  })
  assert.match(h.text(page.el), /2\s*\/\s*5/)
  assert.match(h.text(page.el), /2(?:\.0)? KiB/)
  assert.match(h.text(page.el), /512 B/)
  assert.doesNotMatch(h.text(page.el), /音乐资源已下载完成|NaN|undefined/)
  const progresses = h.all(page.el).filter((element) => element.tagName === 'progress')
  assert.equal(progresses[0].value, 2)
  assert.equal(progresses[0].max, 5)
  assert.ok(progresses.every((element) => element.getAttribute('aria-label')))
  assert.equal(progresses[1].value, undefined, '未知长度不伪造当前比例')
  h.update({ receivedBytes: 512, currentTotalBytes: 1024 })
  assert.equal(progresses[1].value, 512)
  assert.equal(progresses[1].max, 1024)
  h.find(page.el, '取消下载').click()
  assert.equal(h.calls.cancel, 1)
  assert.match(h.text(page.el), /保留|已取消/)
  h.update({ phase: 'error', error: '空间不足' })
  assert.match(h.text(page.el), /空间不足/)
  h.find(page.el, '重试下载').click()
  assert.equal(h.calls.download, 2)
  h.update({ phase: 'complete', cached: 4 })
  assert.doesNotMatch(h.text(page.el), /音乐资源已下载完成/)
  h.update({ phase: 'complete', cached: 5 })
  assert.match(h.text(page.el), /音乐资源已下载完成/)
  h.find(page.el, '清理音乐缓存').click()
  await flush()
  assert.equal(h.calls.clear, 1)
  assert.match(h.text(page.el), /0\s*\/\s*5/)
  h.find(page.el, '下载全部音乐').click()
  assert.equal(h.calls.download, 3)
  h.window.dispatchEvent(new Event('pagehide'))
})

test('声音设置重开沿用下载状态且不叠加订阅；关设置不取消下载，pagehide移除订阅', () => {
  const h = harness()
  const page = h.create()
  assert.equal(h.listeners.size, 1)
  h.find(page.el, '下载全部音乐').click()
  h.update({ cached: 3 })
  for (let i = 0; i < 4; i++) {
    page.onShow()
    page.discard()
  }
  assert.equal(h.listeners.size, 1)
  assert.equal(h.calls.download, 1)
  assert.equal(h.calls.cancel, 0)
  assert.match(h.text(page.el), /3\s*\/\s*5/)
  h.window.dispatchEvent(new Event('pagehide'))
  assert.equal(h.listeners.size, 0)
})

test('bfcache离开后通过pageshow与onShow恢复单次订阅，资源进度及下载控件继续更新', () => {
  const h = harness()
  const page = h.create()
  const download = h.find(page.el, '下载全部音乐')
  download.click()
  assert.equal(download.disabled, true)
  for (let cycle = 0; cycle < 2; cycle++) {
    const hide = new Event('pagehide')
    Object.defineProperty(hide, 'persisted', { value: true })
    h.window.dispatchEvent(hide)
    assert.equal(h.listeners.size, 0)
    h.update({ phase: 'cancelled', cached: cycle + 1 })
    if (cycle === 0) {
      const show = new Event('pageshow')
      Object.defineProperty(show, 'persisted', { value: true })
      h.window.dispatchEvent(show)
    } else page.onShow()
    assert.equal(h.listeners.size, 1, '返回原页面恢复资源订阅')
    assert.equal(download.disabled, false, '底层取消后的下载按钮恢复可用')
    assert.match(h.text(page.el), new RegExp(`${cycle + 1}\\s*\\/\\s*5`))
    page.onShow()
    page.onShow()
    assert.equal(h.listeners.size, 1, 'pageshow和反复展示不能叠加订阅')
    download.click()
    assert.equal(download.disabled, true)
    h.update({
      phase: 'downloading',
      cached: cycle + 2,
      currentTitle: '返回后的音乐',
      receivedBytes: 768,
    })
    assert.match(h.text(page.el), /返回后的音乐.*768 B/)
  }
  assert.equal(h.calls.download, 3)
  h.window.dispatchEvent(new Event('pagehide'))
  assert.equal(h.listeners.size, 0)
})
