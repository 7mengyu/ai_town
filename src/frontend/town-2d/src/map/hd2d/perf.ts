import type * as THREE from 'three'
import type { Quality, QualityChoice } from 'town-shared/quality'

export function webglRendererName(renderer: THREE.WebGLRenderer): string {
  const gl = renderer.getContext()
  const debug = gl.getExtension('WEBGL_debug_renderer_info')
  return (debug && gl.getParameter(debug.UNMASKED_RENDERER_WEBGL)) || gl.getParameter(gl.RENDERER) || ''
}

const WARMUP_MS = 3000
const WINDOW_MS = 2000
const WINDOW_FRAMES = 30
const COOLDOWN_MS = 5000
const BUDGET_MS = 40
const SEVERE_MS = 100
const SEVERE_FRAMES = 4

/** 自动档使用实际绘制的 CPU 工作和连续运动的帧距。GPU 查询只用于诊断。 */
export class AutoQuality {
  private enabled = false
  private requestedCompatibility = false
  private paused = false
  private readyAt = 0
  private firstSample?: number
  private frames = 0
  private severe = 0
  private total = 0
  private longest = 0
  private accumulatedExcess = 0
  private largestExcess = 0

  reset(choice: QualityChoice, now: number) {
    this.enabled = choice === 'auto'
    this.requestedCompatibility = this.paused = false
    this.readyAt = now + WARMUP_MS
    this.clearSamples()
  }

  private clearWindow() {
    this.firstSample = undefined
    this.frames = this.severe = this.total = this.longest = 0
  }

  private clearSamples() {
    this.clearWindow()
    this.accumulatedExcess = this.largestExcess = 0
  }

  pause() {
    if (this.paused) return
    this.paused = true
    this.clearSamples()
  }

  sample(
    quality: Quality,
    now: number,
    cpuMs: number,
    intervalMs = 0
  ): { next: 'mid' | 'low' | 'compatibility'; averageMs: number } | undefined {
    if (!this.enabled || this.requestedCompatibility || quality === 'ultra') return
    if (this.paused) {
      this.readyAt = Math.max(this.readyAt, now + WARMUP_MS)
      this.paused = false
    }
    if (now < this.readyAt) return
    this.firstSample ??= now
    const ms = Math.max(cpuMs, intervalMs)
    this.frames++
    this.total += ms
    this.longest = Math.max(this.longest, ms)
    if (ms >= SEVERE_MS) this.severe++
    if (now - this.firstSample < WINDOW_MS) return
    const severe = this.frames >= SEVERE_FRAMES && this.severe * 2 > this.frames
    if (this.frames < WINDOW_FRAMES && !severe) return
    const excess = this.total - this.frames * BUDGET_MS
    const longestExcess = Math.max(0, this.longest - BUDGET_MS)
    // 快帧的余量抵消先前的超额，跨窗口累计的超额只宽限一次最长帧。
    this.accumulatedExcess = Math.max(0, this.accumulatedExcess + excess)
    this.largestExcess = this.accumulatedExcess > 0 ? Math.max(this.largestExcess, longestExcess) : 0
    const slow = excess > longestExcess || this.accumulatedExcess > this.largestExcess
    const averageMs = this.total / this.frames
    if (!slow) {
      this.clearWindow()
      return
    }
    this.clearSamples()
    this.readyAt = now + COOLDOWN_MS
    const next = quality === 'high' ? 'mid' : quality === 'mid' ? 'low' : 'compatibility'
    this.requestedCompatibility = next === 'compatibility'
    return { next, averageMs }
  }
}

// 开发版 ?hd-perf 的 GPU 分段诊断。同一时刻只能有一个 WebGL2 计时查询。

interface TimerExt {
  TIME_ELAPSED_EXT: number
  GPU_DISJOINT_EXT: number
}

export class GpuTimer {
  private readonly gl: WebGL2RenderingContext
  private readonly ext: TimerExt | null
  private active: { query: WebGLQuery; label: string } | null = null
  private readonly waiting: { query: WebGLQuery; label: string; frame: number }[] = []
  private frame = 0
  /** 每段最近 60 帧的耗时（毫秒） */
  readonly samples = new Map<string, number[]>()
  /** 每帧各段加起来的耗时（毫秒），最近 120 帧 */
  readonly frames: number[] = []
  private frameSum = new Map<number, number>()
  /** 关着时不量（不建查询） */
  on = false

  constructor(renderer: THREE.WebGLRenderer) {
    this.gl = renderer.getContext() as WebGL2RenderingContext
    this.ext = this.gl.getExtension('EXT_disjoint_timer_query_webgl2') as TimerExt | null
  }

  get available() {
    return !!this.ext
  }

  /** 开始量一段；上一段没收尾或不支持时不量 */
  begin(label: string) {
    if (!this.ext || this.active || !this.on) return
    const query = this.gl.createQuery()
    if (!query) return
    this.gl.beginQuery(this.ext.TIME_ELAPSED_EXT, query)
    this.active = { query, label }
  }

  end() {
    if (!this.ext || !this.active) return
    this.gl.endQuery(this.ext.TIME_ELAPSED_EXT)
    this.waiting.push({ ...this.active, frame: this.frame })
    this.active = null
  }

  /** 量 fn 这一段 */
  time<T>(label: string, fn: () => T): T {
    this.begin(label)
    try {
      return fn()
    } finally {
      this.end()
    }
  }

  /** 每帧结束时调：收回已经出结果的查询 */
  endFrame() {
    const gl = this.gl
    if (!this.ext) return
    if (gl.getParameter(this.ext.GPU_DISJOINT_EXT)) {
      this.reset()
      return
    }
    for (let i = 0; i < this.waiting.length;) {
      const w = this.waiting[i]
      if (!gl.getQueryParameter(w.query, gl.QUERY_RESULT_AVAILABLE)) {
        i++
        continue
      }
      const ms = gl.getQueryParameter(w.query, gl.QUERY_RESULT) / 1e6
      const list = this.samples.get(w.label) ?? []
      list.push(ms)
      if (list.length > 60) list.shift()
      this.samples.set(w.label, list)
      this.frameSum.set(w.frame, (this.frameSum.get(w.frame) ?? 0) + ms)
      gl.deleteQuery(w.query)
      this.waiting.splice(i, 1)
    }
    // 早于还在等结果的最早一帧的，各段都齐了，记成一帧的总耗时
    const oldest = this.waiting.length
      ? Math.min(...this.waiting.map((w) => w.frame))
      : this.frame + 1
    for (const [f, ms] of this.frameSum)
      if (f < oldest) {
        this.frames.push(ms)
        if (this.frames.length > 120) this.frames.shift()
        this.frameSum.delete(f)
      }
    this.frame++
  }

  /** 最近 n 帧的平均总耗时（毫秒）；不够 n 帧时为 undefined */
  average(n: number) {
    if (!n || this.frames.length < n) return
    const recent = this.frames.slice(-n)
    return recent.reduce((a, b) => a + b, 0) / n
  }

  reset() {
    this.dispose()
    this.samples.clear()
    this.frames.length = 0
  }

  dispose() {
    if (this.active) this.end()
    for (const w of this.waiting) this.gl.deleteQuery(w.query)
    this.waiting.length = 0
    this.frameSum.clear()
  }
}

/** 开发版的耗时浮层：每段最近 60 帧的平均，每秒刷新一次 */
export class PerfOverlay {
  private readonly el = document.createElement('pre')
  private last = 0

  constructor(
    container: HTMLElement,
    private readonly timer: GpuTimer
  ) {
    Object.assign(this.el.style, {
      position: 'absolute',
      top: '8px',
      right: '8px',
      zIndex: '50',
      margin: '0',
      padding: '6px 8px',
      font: '11px/1.4 ui-monospace, Menlo, monospace',
      color: '#e8f0e0',
      background: 'rgba(10, 14, 24, 0.72)',
      borderRadius: '6px',
      pointerEvents: 'none',
      whiteSpace: 'pre',
    })
    container.append(this.el)
  }

  update(now: number, cpuMs: number, intervalMs?: number) {
    if (now - this.last < 1000) return
    this.last = now
    const cpu = [`CPU 绘制    ${cpuMs.toFixed(2).padStart(6)} ms`]
    if (intervalMs !== undefined) cpu.push(`运动帧距   ${intervalMs.toFixed(2).padStart(6)} ms`)
    if (!this.timer.available) {
      this.el.textContent = [...cpu, 'GPU 计时：这个浏览器不支持'].join('\n')
      return
    }
    const rows = [...this.timer.samples].map(([label, list]) => {
      const avg = list.reduce((a, b) => a + b, 0) / list.length
      return `${label.padEnd(10)} ${avg.toFixed(2).padStart(6)} ms`
    })
    const total = this.timer.average(Math.min(30, this.timer.frames.length))
    this.el.textContent = [
      ...cpu,
      ...rows,
      `${'合计'.padEnd(9)} ${total?.toFixed(2).padStart(6) ?? '   —'} ms`,
    ].join('\n')
  }

  reset() {
    this.last = -Infinity
    this.el.textContent = ''
  }

  dispose() {
    this.el.remove()
  }
}
