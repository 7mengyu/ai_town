import test from 'node:test'
import assert from 'node:assert/strict'
import fs from 'node:fs'
import vm from 'node:vm'
import { createRequire } from 'node:module'
import { MUSIC_TRACKS, STING_URLS } from '../src/audio/catalog.ts'
import * as scene from '../src/audio/scene.ts'

const require = createRequire(new URL('../package.json', import.meta.url))
const ts = require('typescript')

// 运行真正的播放器、淡化器与偏好存储，只替换浏览器媒体和时钟，不复制选曲或混音规则。
function playerHarness(storage = new Map()) {
  let now = 0
  let frameId = 0
  let defer = false
  let deferSource = false
  let blobSources = false
  const sources = []
  const frames = new Map()
  const audios = []
  const document = new EventTarget()
  document.hidden = false
  class Audio extends EventTarget {
    volume = 1
    currentTime = 0
    duration = 120
    paused = true
    released = false
    constructor(src) {
      super()
      this.src = src
      audios.push(this)
    }
    play() {
      this.paused = false
      return defer
        ? new Promise((resolve, reject) => {
            this.resolve = resolve
            this.reject = reject
          })
        : Promise.resolve()
    }
    pause() {
      this.paused = true
    }
    removeAttribute(name) {
      if (name === 'src') this.src = ''
    }
    load() {
      this.released = true
    }
  }
  const modules = new Map([
    ['catalog', { MUSIC_TRACKS, STING_URLS }],
    ['scene', scene],
    [
      'resourceCache',
      {
        acquireMusicSource: (url, { signal } = {}) => {
          const entry = { url, signal, releases: 0 }
          sources.push(entry)
          const source = { url: blobSources ? `blob:${url}` : url, release: () => entry.releases++ }
          return deferSource
            ? new Promise((resolve, reject) => {
                entry.resolve = () => resolve(source)
                entry.reject = reject
              })
            : Promise.resolve(source)
        },
      },
    ],
  ])
  const load = (name) => {
    if (modules.has(name)) return modules.get(name)
    const source = fs.readFileSync(new URL(`../src/audio/${name}.ts`, import.meta.url), 'utf8')
    const scope = {
      exports: {},
      Audio,
      document,
      DOMException,
      AbortController,
      window: document,
      console,
      setTimeout,
      clearTimeout,
      performance: { now: () => now },
      requestAnimationFrame: (callback) => {
        frames.set(++frameId, callback)
        return frameId
      },
      cancelAnimationFrame: (id) => frames.delete(id),
      localStorage: {
        getItem: (key) => storage.get(key) ?? null,
        setItem: (key, value) => storage.set(key, String(value)),
        removeItem: (key) => storage.delete(key),
      },
      require: (dependency) => load(dependency.replace('./', '')),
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
  const button = {
    querySelector: () => ({ textContent: '' }),
    setAttribute() {},
    contains: () => false,
  }
  const starts = []
  const player = load('music').createMusicController(button, {
    onStart: (cell) => starts.push(cell),
  })
  return {
    player,
    audios,
    starts,
    document,
    storage,
    sources,
    deferSource(value) {
      deferSource = value
    },
    blobSources(value) {
      blobSources = value
    },
    defer(value) {
      defer = value
    },
    advance(ms) {
      now += ms
      const pending = [...frames.values()]
      frames.clear()
      pending.forEach((callback) => callback(now))
    },
    active: () => audios.filter((audio) => !audio.released && !audio.paused),
  }
}
const flush = () => new Promise((resolve) => setImmediate(resolve))
const choice = (cell) => ({
  cell,
  tracks: MUSIC_TRACKS.filter((track) => track.cells.includes(cell)),
  urgency: 1,
  once: false,
})

test('手选曲保留到恢复自动；切歌中音量覆盖全部声部，静音与关闭不会漏出提示音，音量随刷新保留', async () => {
  const h = playerHarness()
  const p = h.player
  const snapshots = []
  p.subscribe((state) => snapshots.push(state))
  try {
    assert.equal(p.state().volume, 0.32, '首次打开保持原音乐音量')
    p.setChoice(choice('town/day'))
    await flush()
    const manual = MUSIC_TRACKS.find((track) => track.cells.includes('frozen/day'))
    p.selectTrack(manual.id)
    await flush()
    assert.equal(p.state().track.id, manual.id)
    assert.equal(p.state().mode, 'manual')
    const autoStarts = h.starts.length
    p.setChoice(choice('story/critical'))
    await flush()
    assert.equal(p.state().track.id, manual.id)
    assert.equal(h.starts.length, autoStarts, '手选不能消费剧情的自动播放记录')
    p.setVolume(0.5)
    h.advance(1500)
    assert.ok(h.active().length >= 2, '交叉淡化中同时检查新旧声部')
    assert.ok(h.active().every((audio) => audio.volume <= 0.5))
    p.setVolume(0)
    h.advance(100)
    assert.ok(h.active().every((audio) => audio.volume === 0))
    p.setAutomatic()
    await flush()
    p.setVolume(0.4)
    p.playSting('death')
    await flush()
    assert.ok(h.active().some((audio) => audio.src === STING_URLS.death && audio.volume > 0))
    p.setVolume(0)
    h.advance(1500)
    assert.ok(
      h.active().every((audio) => audio.volume === 0),
      '零音量也约束提示音'
    )
    assert.equal(p.state().mode, 'auto')
    assert.ok(p.state().track.cells.includes('story/critical'))
    p.toggle()
    const count = h.audios.length
    h.advance(3000)
    p.playSting('death')
    p.selectTrack(manual.id)
    await flush()
    assert.equal(h.audios.length, count, '关闭音乐时选歌不能偷偷播放')
    assert.equal(h.active().length, 0)
    p.setVolume(0.27)
    p.toggle()
    await flush()
    assert.equal(p.state().track.id, manual.id)
    assert.ok(snapshots.some((state) => state.mode === 'manual' && state.volume === 0))
  } finally {
    p.dispose()
  }
  const restored = playerHarness(h.storage)
  try {
    assert.equal(restored.player.state().volume, 0.27)
  } finally {
    restored.player.dispose()
  }
})

test('快速切歌与页面隐藏会废弃旧播放请求；浏览器阻止自动播放后可由用户恢复', async () => {
  const h = playerHarness()
  const p = h.player
  h.defer(true)
  try {
    p.setChoice(choice('town/day'))
    await flush()
    const first = h.audios.at(-1)
    first.reject(new DOMException('gesture required', 'NotAllowedError'))
    await flush()
    assert.equal(p.state().blocked, true)
    // 新播放器按钮先经过 document 的 pointerdown 捕获，再执行自己的 click。
    // 全局解锁若抢先清掉 blocked，后面的 toggle 会误把音乐关掉。
    const pointer = new Event('pointerdown')
    const control = {
      closest: (selector) => (selector === '[data-music-control]' ? control : null),
    }
    Object.defineProperty(pointer, 'target', { value: control })
    h.document.dispatchEvent(pointer)
    p.toggle()
    await flush()
    assert.equal(p.enabled(), true)
    const retry = h.audios.at(-1)
    retry.resolve()
    await flush()
    assert.equal(p.state().blocked, false)
    p.next()
    await flush()
    const stale = h.audios.at(-1)
    p.next()
    await flush()
    const latest = h.audios.at(-1)
    latest.resolve()
    await flush()
    const selected = p.state().track.id
    stale.resolve()
    await flush()
    assert.equal(p.state().track.id, selected)
    assert.equal(stale.released, true)
    p.next()
    await flush()
    const hidden = h.audios.at(-1)
    const beforeHide = p.state().track.id
    const startsBeforeHide = h.starts.length
    h.document.hidden = true
    h.document.dispatchEvent(new Event('visibilitychange'))
    hidden.resolve()
    await flush()
    assert.equal(hidden.released, true)
    assert.equal(p.state().track.id, beforeHide, '隐藏后晚到的请求不能成为当前曲目')
    assert.equal(h.starts.length, startsBeforeHide)
  } finally {
    p.dispose()
  }
  assert.equal(h.active().length, 0)
})

test('页面恢复的迟到回执不覆盖切歌、隐藏或关闭后的播放状态', async () => {
  const h = playerHarness()
  const p = h.player
  const visibility = (hidden) => {
    h.document.hidden = hidden
    h.document.dispatchEvent(new Event('visibilitychange'))
  }
  const denied = () => new DOMException('gesture required', 'NotAllowedError')
  try {
    p.setChoice(choice('town/day'))
    await flush()
    h.defer(true)
    const first = h.audios.at(-1)
    visibility(true)
    visibility(false)
    p.next()
    await flush()
    const second = h.audios.at(-1)
    first.reject(denied())
    await flush()
    second.resolve()
    await flush()
    assert.equal(p.state().track.url, second.src)
    assert.equal(p.state().blocked, false)
    assert.equal(p.state().error, null)
    p.toggle()
    assert.equal(p.enabled(), false, '当前曲已播放时开关应关闭，而不是重试')
    assert.equal(h.active().length, 0)

    p.toggle()
    await flush()
    const third = h.audios.at(-1)
    third.resolve()
    await flush()
    visibility(true)
    visibility(false)
    p.next()
    await flush()
    h.audios.at(-1).reject(denied())
    await flush()
    third.resolve()
    await flush()
    assert.equal(p.state().blocked, true, '旧恢复成功不能清掉新切歌的真实拒绝')
    p.toggle()
    await flush()
    const retry = h.audios.at(-1)
    retry.resolve()
    await flush()
    assert.equal(p.state().error, null)

    visibility(true)
    visibility(false)
    visibility(true)
    retry.reject(denied())
    await flush()
    assert.equal(p.state().blocked, false)
    assert.equal(p.state().error, null)
    assert.equal(h.active().length, 0)
    visibility(false)
    p.toggle()
    retry.reject(denied())
    await flush()
    assert.equal(p.enabled(), false)
    assert.equal(p.state().error, null)
    assert.equal(h.active().length, 0)
  } finally {
    p.dispose()
  }
})

test('只获取当前曲目；切歌、关闭、隐藏和销毁取消获取，迟到来源释放且不播放', async () => {
  for (const action of ['next', 'toggle', 'hidden', 'dispose', 'pagehide']) {
    const h = playerHarness()
    h.deferSource(true)
    h.player.setChoice(choice('town/day'))
    assert.equal(h.sources.length, 1, '默认只获取当前曲目')
    assert.equal(h.player.state().loading, true)
    const source = h.sources[0]
    if (action === 'hidden') {
      h.document.hidden = true
      h.document.dispatchEvent(new Event('visibilitychange'))
    } else if (action === 'pagehide') h.document.dispatchEvent(new Event('pagehide'))
    else h.player[action]()
    assert.equal(source.signal.aborted, true, action)
    source.resolve()
    await flush()
    assert.equal(source.releases, 1, '迟到 Object URL 必须释放一次')
    assert.equal(h.active().length, 0, '来源迟到不能启动媒体')
    h.player.dispose()
    for (const pending of h.sources.slice(1)) pending.resolve()
    await flush()
  }
})

test('淡出结束、媒体错误、播放拒绝和销毁都释放缓存来源，短提示同样取消与释放', async () => {
  const h = playerHarness()
  const p = h.player
  h.blobSources(true)
  try {
    p.setChoice(choice('town/day'))
    await flush()
    assert.match(h.audios.at(-1).src, /^blob:/, '使用缓存返回的来源地址')
    p.next()
    await flush()
    assert.equal(h.sources[0].releases, 0, '淡出前仍持有来源')
    h.advance(3000)
    assert.equal(h.sources[0].releases, 1)
    h.audios.at(-1).dispatchEvent(new Event('error'))
    assert.equal(h.sources[1].releases, 1)
    h.defer(true)
    p.next()
    await flush()
    h.audios.at(-1).reject(new DOMException('gesture required', 'NotAllowedError'))
    await flush()
    assert.equal(h.sources[2].releases, 1)
    assert.equal(p.state().blocked, true)
    h.defer(false)
    p.toggle()
    await flush()
    p.setAutomatic()
    await flush()
    p.playSting('death')
    await flush()
    const sting = h.sources.at(-1)
    assert.equal(sting.url, STING_URLS.death)
    h.audios.at(-1).dispatchEvent(new Event('ended'))
    assert.equal(sting.releases, 1)
    h.advance(3000)
    h.deferSource(true)
    p.playSting('death')
    const pendingSting = h.sources.at(-1)
    p.dispose()
    assert.equal(pendingSting.signal.aborted, true)
    pendingSting.resolve()
    await flush()
    assert.ok(h.sources.every((source) => source.releases === 1))
    assert.equal(h.active().length, 0)
  } finally {
    p.dispose()
  }
})

test('清理缓存导致 AbortError 不回退播放，也不假报浏览器拒绝', async () => {
  const h = playerHarness()
  h.deferSource(true)
  h.player.setChoice(choice('town/day'))
  assert.equal(h.sources.length, 1)
  h.sources[0].reject(new DOMException('cleared', 'AbortError'))
  await flush()
  assert.equal(h.active().length, 0)
  assert.equal(h.player.state().loading, false)
  assert.equal(h.player.state().error, null)
  h.player.dispose()
})

test('淡出中的旧媒体错误和页面恢复播放被拒绝也立即释放来源', async () => {
  const h = playerHarness()
  const p = h.player
  try {
    p.setChoice(choice('town/day'))
    await flush()
    const first = h.audios.at(-1)
    p.next()
    await flush()
    first.dispatchEvent(new Event('error'))
    assert.equal(h.sources[0].releases, 1, '淡出媒体失败不等计时器才释放')
    assert.equal(p.state().error, null, '旧媒体错误不覆盖新曲目状态')
    h.document.hidden = true
    h.document.dispatchEvent(new Event('visibilitychange'))
    h.defer(true)
    h.document.hidden = false
    h.document.dispatchEvent(new Event('visibilitychange'))
    h.audios.at(-1).reject(new DOMException('gesture required', 'NotAllowedError'))
    await flush()
    assert.equal(h.sources[1].releases, 1, '恢复播放拒绝释放来源，点击后重新获取')
    assert.equal(p.state().blocked, true)
  } finally {
    p.dispose()
  }
})

test('主曲被浏览器拒绝后，尚未获取完成的短提示不能迟到播放', async () => {
  const h = playerHarness()
  h.deferSource(true)
  h.defer(true)
  try {
    h.player.setChoice(choice('town/day'))
    h.player.playSting('death')
    assert.equal(h.sources.length, 2)
    h.sources[0].resolve()
    await flush()
    h.audios[0].reject(new DOMException('gesture required', 'NotAllowedError'))
    await flush()
    assert.equal(h.player.state().blocked, true)
    h.sources[1].resolve()
    await flush()
    assert.equal(h.active().length, 0, '等待的短提示不能绕过播放拒绝状态')
    assert.equal(h.sources[1].releases, 1)
  } finally {
    h.player.dispose()
  }
})

test('短提示等待来源时不压低背景音乐；等待与多个播放提示交错仍正确复位', async () => {
  const h = playerHarness()
  const p = h.player
  try {
    p.setChoice(choice('town/day'))
    await flush()
    const main = h.audios[0]
    assert.equal(main.volume, 0.32)
    h.deferSource(true)
    p.playSting('death')
    const first = h.sources.at(-1)
    h.advance(3000)
    assert.equal(h.active().length, 1, '短提示仍在获取，只有背景音乐正在播放')
    assert.equal(main.volume, 0.32, '等待短提示来源时不得降音')
    p.playSting('death')
    const waiting = h.sources.at(-1)
    first.resolve()
    await flush()
    h.advance(250)
    assert.equal(main.volume, 0.32 * 0.35, '真正开始提示音才压低音乐')
    h.audios[1].dispatchEvent(new Event('ended'))
    h.advance(1200)
    assert.equal(first.releases, 1)
    assert.equal(main.volume, 0.32, '另一个等待中的提示不能阻止背景音乐复位')
    waiting.reject(new DOMException('cancelled', 'AbortError'))
    await flush()
    assert.equal(main.volume, 0.32)

    h.deferSource(false)
    h.advance(3000)
    p.playSting('death')
    await flush()
    const secondAudio = h.audios.at(-1)
    const secondSource = h.sources.at(-1)
    h.advance(3000)
    p.playSting('death')
    await flush()
    const thirdAudio = h.audios.at(-1)
    const thirdSource = h.sources.at(-1)
    secondAudio.dispatchEvent(new Event('ended'))
    h.advance(1200)
    assert.equal(main.volume, 0.32 * 0.35, '仍有提示播放时继续压低')
    thirdAudio.dispatchEvent(new Event('error'))
    h.advance(1200)
    assert.equal(main.volume, 0.32, '最后一个提示结束或错误后恢复音量')
    assert.equal(secondSource.releases, 1)
    assert.equal(thirdSource.releases, 1)
  } finally {
    p.dispose()
  }
})
