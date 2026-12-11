import test from 'node:test'
import assert from 'node:assert/strict'
import fs from 'node:fs'
import vm from 'node:vm'
import { createRequire } from 'node:module'
const ts = createRequire(new URL('../package.json', import.meta.url))('typescript')
const flush = () => new Promise((resolve) => setImmediate(resolve))
function harness() {
  const images = [],
    timers = new Map()
  let id = 0
  class Image {
    set src(value) {
      this.value = value
      if (value) images.push(this)
    }
    get src() {
      return this.value
    }
    decode() {
      this.decoded = true
      return Promise.resolve()
    }
  }
  const path = new URL('../src/resources/essential.ts', import.meta.url)
  const scope = {
    exports: {},
    Image,
    AbortController,
    DOMException,
    window: new EventTarget(),
    setTimeout: (fn) => {
      timers.set(++id, fn)
      return id
    },
    clearTimeout: (key) => timers.delete(key),
  }
  if (fs.existsSync(path))
    vm.runInNewContext(
      ts.transpileModule(fs.readFileSync(path, 'utf8'), {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
      }).outputText,
      scope
    )
  return { ...scope.exports, images, timers, window: scope.window }
}
test('图片去重最多四路，decode后汇报且等待阶段覆盖整个队列，失败可继续', async () => {
  const h = harness(),
    changes = []
  assert.equal(typeof h.prepareEssentialImages, 'function')
  const run = h.prepareEssentialImages(['a', 'b', 'a', 'c', 'd', 'e'], {
    onProgress: (p) => changes.push(p),
  })
  let ready = false
  const wait = h.waitForEssentialImages().then(() => {
    ready = true
  })
  assert.equal(h.images.length, 4)
  h.images[0].onload()
  await flush()
  assert.equal(h.images[0].decoded, true)
  assert.equal(h.images.length, 5)
  h.images[1].onerror()
  h.images[2].onload()
  h.images[3].onload()
  await flush()
  assert.equal(ready, false)
  for (const timer of [...h.timers.values()]) timer()
  await run
  await wait
  assert.deepEqual(JSON.parse(JSON.stringify(changes.at(-1))), { done: 5, total: 5, failed: 2 })
})
test('取消断开在途图片、不再调旧进度，旧阶段不能阻塞新阶段等待', async () => {
  const h = harness(),
    controller = new AbortController(),
    changes = []
  assert.equal(typeof h.prepareEssentialImages, 'function')
  const old = h.prepareEssentialImages(['old'], {
    signal: controller.signal,
    onProgress: (p) => changes.push(p),
  })
  controller.abort()
  await assert.rejects(old, { name: 'AbortError' })
  assert.equal(h.images[0].src, '')
  assert.equal(h.images[0].onload, null)
  const count = changes.length
  const next = h.prepareEssentialImages(['new'])
  h.images[1].onload()
  await next
  await h.waitForEssentialImages()
  assert.equal(changes.length, count)
})

test('重叠图片阶段全局最多四路，同URL共享且取消一个消费者不影响另一个', async () => {
  const h = harness(),
    controller = new AbortController(),
    changes = []
  const first = h.prepareEssentialImages(['same', 'a', 'b', 'c'], {
    signal: controller.signal,
    onProgress: (p) => changes.push(p),
  })
  const second = h.prepareEssentialImages(['same', 'd', 'e', 'f'])
  assert.equal(h.images.length, 4, '全局并发上限不能按调用各开四路')
  assert.equal(h.images.filter((image) => image.src === 'same').length, 1)
  controller.abort()
  await assert.rejects(first, { name: 'AbortError' })
  assert.equal(h.images[0].src, 'same', '共享图片仍有消费者，不能中断')
  assert.equal(h.images.length, 7, '取消a/b/c后释放名额给第二阶段')
  const count = changes.length
  for (const image of h.images) if (image.onload) image.onload()
  await second
  await h.waitForEssentialImages()
  assert.equal(changes.length, count)
})

test('最后消费者取消释放共享在途与排队图片，清空队列后不会发迟到请求', async () => {
  const h = harness(),
    a = new AbortController(),
    b = new AbortController()
  const first = h.prepareEssentialImages(['one', 'two', 'three', 'four', 'queued'], {
    signal: a.signal,
  })
  const second = h.prepareEssentialImages(['queued', 'one'], { signal: b.signal })
  assert.equal(h.images.length, 4)
  const rejectFirst = assert.rejects(first, { name: 'AbortError' })
  const rejectSecond = assert.rejects(second, { name: 'AbortError' })
  a.abort()
  b.abort()
  await rejectFirst
  await rejectSecond
  await h.waitForEssentialImages()
  assert.ok(h.images.every((image) => image.src === '' && image.onload === null))
  assert.equal(h.timers.size, 0)
  const count = h.images.length
  await flush()
  assert.equal(h.images.length, count, '已取消的排队资源不能稍后启动')
  const next = h.prepareEssentialImages(['fresh'])
  assert.equal(h.images.at(-1).src, 'fresh')
  h.images.at(-1).onload()
  await next
})

test('未知选图阶段让手选播放和设置下载等待，不占图片槽且显式释放幂等', async () => {
  const h = harness()
  assert.equal(typeof h.beginEssentialPreparation, 'function')
  const release = h.beginEssentialPreparation()
  const requests = []
  const play = h.waitForEssentialImages().then(() => requests.push('play'))
  const download = h.waitForEssentialImages().then(() => requests.push('download'))
  await flush()
  assert.deepEqual(requests, [])
  const pictures = h.prepareEssentialImages(['one', 'two', 'three', 'four'])
  assert.equal(h.images.length, 4, '未知文档阶段不占图片并发槽')
  for (const image of h.images) image.onload()
  await pictures
  await flush()
  assert.deepEqual(requests, [], '基础图片完成不能释放未知地图阶段')
  release()
  release()
  await Promise.all([play, download])
  assert.deepEqual(requests, ['play', 'download'])
})

test('未知选图阶段在abort、预取消和pagehide时均释放，晚到release不影响新阶段', async () => {
  const h = harness()
  assert.equal(typeof h.beginEssentialPreparation, 'function')
  const controller = new AbortController()
  const releaseOld = h.beginEssentialPreparation({ signal: controller.signal })
  controller.abort()
  await h.waitForEssentialImages()
  h.beginEssentialPreparation({ signal: controller.signal })
  await h.waitForEssentialImages()
  const release = h.beginEssentialPreparation()
  let finished = false
  const waiting = h.waitForEssentialImages().then(() => {
    finished = true
  })
  releaseOld()
  await flush()
  assert.equal(finished, false)
  h.window.dispatchEvent(new Event('pagehide'))
  await waiting
  release()
})
