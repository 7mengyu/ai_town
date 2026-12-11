import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import vm from 'node:vm'

const require = createRequire(new URL('../../town-2d/package.json', import.meta.url))
const ts = require('typescript')

function load(path, dependencies = {}) {
  const exports = {}
  const source = readFileSync(new URL(path, import.meta.url), 'utf8')
  const compiled = ts.transpileModule(source, {
    compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS },
  }).outputText
  vm.runInNewContext(compiled, { exports, require: (name) => dependencies[name] })
  return exports
}

const { effectiveQuality } = load('../src/quality.ts', { './platform': { isTouch: () => false } })
const { effectiveQuality: touchQuality } = load('../src/quality.ts', { './platform': { isTouch: () => true } })
const { AutoQuality, webglRendererName } = load('../../town-2d/src/map/hd2d/perf.ts')

function gpu(unmasked, masked = 'WebKit WebGL') {
  const ext = { UNMASKED_RENDERER_WEBGL: 1 }
  const context = {
    RENDERER: 2,
    getExtension: (name) => name === 'WEBGL_debug_renderer_info' && unmasked ? ext : null,
    getParameter: (parameter) => parameter === ext.UNMASKED_RENDERER_WEBGL ? unmasked : masked,
  }
  return { getContext: () => context }
}

test('自动档用当前 WebGL renderer 辨认软件后端，明确选择优先', () => {
  assert.equal(effectiveQuality('auto', webglRendererName(gpu('ANGLE (Microsoft Basic Render Driver Direct3D11)'))), 'low')
  assert.equal(effectiveQuality('auto', webglRendererName(gpu('ANGLE (Microsoft, WARP)'))), 'low')
  assert.equal(effectiveQuality('auto', webglRendererName(gpu('Google SwiftShader'))), 'low')
  assert.equal(effectiveQuality('auto', webglRendererName(gpu(null, 'llvmpipe (LLVM 19)'))), 'low')
  assert.equal(effectiveQuality('auto', webglRendererName(gpu(null, 'Software Rasterizer'))), 'low')
  assert.equal(effectiveQuality('auto', webglRendererName(gpu('ANGLE (NVIDIA GeForce)'))), 'high')
  assert.equal(touchQuality('auto', webglRendererName(gpu(null))), 'mid')
  assert.equal(touchQuality('ultra', webglRendererName(gpu('SwiftShader'))), 'ultra')
})

function initial(choice = 'auto') {
  const meter = new AutoQuality()
  meter.reset(choice, 0)
  return meter
}

function feed(meter, quality, from, to, interval, cpu, movingFrame) {
  const changes = []
  for (let t = from; t <= to; t += interval) {
    const change = meter.sample(quality, t, cpu, movingFrame)
    if (change) changes.push([t, change.next])
  }
  return changes
}

test('持续活跃实际帧超过 40ms 时，无 GPU 查询也逐档到 low，且只请求一次兼容画面', () => {
  const meter = initial()
  assert.deepEqual(feed(meter, 'high', 50, 4950, 50, 5, 50), [])
  assert.deepEqual(feed(meter, 'high', 5000, 5000, 50, 5, 50), [[5000, 'mid']])
  assert.deepEqual(feed(meter, 'mid', 5050, 11950, 50, 5, 50), [])
  assert.deepEqual(feed(meter, 'mid', 12000, 12000, 50, 5, 50), [[12000, 'low']])
  assert.deepEqual(feed(meter, 'low', 12050, 18950, 50, 5, 50), [])
  assert.deepEqual(feed(meter, 'low', 19000, 35000, 50, 5, 50), [[19000, 'compatibility']])
})

test('默认窗口须有至少 30 帧，持续处于 40ms 预算内时保持当前画质', () => {
  const meter = initial()
  assert.deepEqual(feed(meter, 'high', 3000, 11000, 50, 5, 40), [])
  const slow = initial()
  assert.deepEqual(feed(slow, 'high', 12000, 14520, 90, 45), [])
  assert.deepEqual(feed(slow, 'high', 14610, 14610, 90, 45), [[14610, 'mid']])
})

test('周期长帧压低实际吞吐时持续逐档降低，即使大多数画面很快', () => {
  const meter = initial()
  const changes = []
  let quality = 'high'
  let now = 3000
  for (let frame = 0; frame < 1000; frame++) {
    const interval = frame % 10 === 9 ? 600 : 20
    now += interval
    const change = meter.sample(quality, now, 5, interval)
    if (!change) continue
    changes.push({ next: change.next, averageMs: change.averageMs, at: now })
    if (change.next !== 'compatibility') quality = change.next
  }
  assert.deepEqual(changes.map(({ next }) => next), ['mid', 'low', 'compatibility'])
  assert.equal(changes[0].averageMs, 78)
  assert.ok(changes[1].at - changes[0].at >= 7000)
  assert.ok(changes[2].at - changes[1].at >= 7000)
})

test('单次长任务夹在持续顺畅的运动中不降档', () => {
  const meter = initial()
  let now = 3000
  for (let frame = 0; frame < 300; frame++) {
    const interval = frame === 10 ? 1800 : frame === 11 ? 42 : 20
    now += interval
    assert.equal(meter.sample('high', now, 5, interval), undefined)
  }
})

function periodicStalls(normalFrames, stallMs) {
  const meter = initial()
  const changes = []
  let now = 0
  for (let period = 0; period < 100; period++) {
    for (let frame = 0; frame <= normalFrames; frame++) {
      const interval = frame === normalFrames ? stallMs : 20
      now += interval
      const change = meter.sample('low', now, 5, interval)
      if (change) changes.push([now, change.next])
    }
  }
  return changes
}

for (const [normalFrames, stallMs] of [[30, 2000], [50, 1500]]) {
  test(`每 ${normalFrames} 个顺畅帧出现一次 ${stallMs}ms 长帧时，持续超预算触发一次兼容通知`, () => {
    const changes = periodicStalls(normalFrames, stallMs)
    assert.deepEqual(changes.map(([, choice]) => choice), ['compatibility'])
    assert.ok(changes[0][0] < 15_000)
  })
}

test('周期性长帧仍维持 40ms 以内的平均帧距时不降档', () => {
  assert.deepEqual(periodicStalls(60, 1200), [])
})

test('暂停前的孤立长帧不会和恢复后的孤立长帧合并', () => {
  const meter = initial()
  assert.deepEqual(feed(meter, 'low', 3000, 3560, 20, 5, 20), [])
  assert.equal(meter.sample('low', 5560, 5, 2000), undefined)
  meter.pause()
  assert.deepEqual(feed(meter, 'low', 10000, 13560, 20, 5, 20), [])
  assert.equal(meter.sample('low', 15560, 5, 2000), undefined)
})

test('严重慢帧占多数也需要观察满 2 秒和四个样本', () => {
  const meter = initial()
  assert.deepEqual(feed(meter, 'high', 3000, 5000, 1000, 5, 100), [])
  assert.deepEqual(feed(meter, 'high', 6000, 6000, 1000, 5, 100), [[6000, 'mid']])
  const occasional = initial()
  assert.deepEqual(feed(occasional, 'low', 3000, 3500, 500, 100), [])
  assert.deepEqual(feed(occasional, 'low', 4000, 6000, 500, 5), [])
})

test('暂停重置旧样本并恢复预热，手动 low 禁用采样且切回 auto 重新计时', () => {
  const meter = initial()
  assert.deepEqual(feed(meter, 'low', 3000, 4500, 500, 110), [])
  meter.pause()
  assert.deepEqual(feed(meter, 'low', 10000, 14500, 500, 110), [])
  assert.deepEqual(feed(meter, 'low', 15000, 15000, 500, 110), [[15000, 'compatibility']])
  meter.reset('low', 15000)
  assert.deepEqual(feed(meter, 'low', 15500, 30000, 500, 110), [])
  meter.reset('auto', 40000)
  assert.deepEqual(feed(meter, 'low', 40000, 44500, 500, 110), [])
  assert.deepEqual(feed(meter, 'low', 45000, 45000, 500, 110), [[45000, 'compatibility']])
})

test('运行半分钟后仍可根据新窗口降档，空闲时间不进入窗口', () => {
  const meter = initial()
  assert.deepEqual(feed(meter, 'high', 3000, 4000, 500, 110), [])
  meter.pause()
  assert.deepEqual(feed(meter, 'high', 45000, 49500, 500, 110), [])
  assert.deepEqual(feed(meter, 'high', 50000, 50000, 500, 110), [[50000, 'mid']])
})
