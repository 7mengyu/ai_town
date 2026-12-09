import type { Atlas } from 'town-shared/mapDocument'
import type { MapTheme } from '../themes/types'
import workerUrl from './terrain.worker.ts?worker&url'
import { cacheGround, readGround, validGroundData } from './groundCache'
import {
  groundDataOf,
  groundStyle,
  TERRAIN_SEED,
  type Ground,
  type GroundData,
  type GroundStyle,
} from './terrain'

interface Task {
  promise: Promise<GroundData>
  control: AbortController
  consumers: number
  done: boolean
}
const tasks = new Map<string, Task>()

function abortError() {
  return new DOMException('地图准备已取消', 'AbortError')
}
function check(signal?: AbortSignal) {
  if (signal?.aborted) throw abortError()
}

function inWorker(atlas: Atlas, style: GroundStyle, seed: number, signal: AbortSignal) {
  return new Promise<GroundData>((resolve, reject) => {
    check(signal)
    const worker = new Worker(workerUrl, { type: 'module' })
    let finished = false
    const finish = (error?: unknown, data?: GroundData) => {
      if (finished) return
      finished = true
      worker.terminate()
      clearTimeout(timer)
      signal.removeEventListener('abort', abort)
      if (error) reject(error)
      else resolve(data!)
    }
    const abort = () => finish(abortError())
    const timer = setTimeout(() => finish(new Error('地图工作线程超时')), 30000)
    signal.addEventListener('abort', abort, { once: true })
    worker.onmessage = ({ data }) => {
      if (data.error || !validGroundData(data.data, atlas, seed))
        finish(new Error(data.error || '地形结果不完整'))
      else finish(undefined, data.data)
    }
    worker.onerror = (event) => {
      event.preventDefault()
      finish(new Error(event.message || '地图工作线程不可用'))
    }
    worker.onmessageerror = () => finish(new Error('地图结果无法读取'))
    try {
      worker.postMessage({ atlas, style, seed })
    } catch (error) {
      finish(error)
    }
  })
}

function consume(task: Task, signal?: AbortSignal) {
  check(signal)
  task.consumers++
  return new Promise<GroundData>((resolve, reject) => {
    let ended = false
    const finish = (error?: unknown, data?: GroundData) => {
      if (ended) return
      ended = true
      signal?.removeEventListener('abort', abort)
      task.consumers--
      if (!task.consumers && !task.done) task.control.abort()
      if (error) reject(error)
      else resolve(data!)
    }
    const abort = () => finish(abortError())
    signal?.addEventListener('abort', abort, { once: true })
    task.promise.then(
      (data) => finish(undefined, data),
      (error) => finish(error)
    )
  })
}

/** 只有派生地面进缓存；完整风格的函数留在主线程，居民与世界状态不参与。 */
export async function prepareGround(
  atlas: Atlas,
  theme: MapTheme,
  options: { hash?: string; seed?: number; signal?: AbortSignal } = {}
): Promise<Ground> {
  check(options.signal)
  const style = groundStyle(theme)
  const seed = options.seed ?? TERRAIN_SEED
  // 生产URL带Worker及算法依赖的构建哈希；开发源码URL不带哈希，因此开发时不持久化。
  const persistent = !!options.hash && !import.meta.env.DEV
  const key = `ground-v1:${workerUrl}:${options.hash || JSON.stringify(atlas)}:${seed}:${JSON.stringify(style)}`
  let task = tasks.get(key)
  if (!task || task.control.signal.aborted) {
    const control = new AbortController()
    const promise = (async () => {
      const cached = persistent ? await readGround(key, atlas, seed) : undefined
      check(control.signal)
      if (cached) return cached
      let data: GroundData
      try {
        data = await inWorker(atlas, style, seed, control.signal)
      } catch {
        check(control.signal)
        data = groundDataOf(atlas, style, seed)
      }
      check(control.signal)
      if (persistent) void cacheGround(key, data)
      return data
    })()
    const created: Task = { control, consumers: 0, done: false, promise }
    task = created
    tasks.set(key, task)
    void task.promise
      .finally(() => {
        created.done = true
        if (tasks.get(key) === created) tasks.delete(key)
      })
      .catch(() => {})
  }
  const data = await consume(task, options.signal)
  check(options.signal)
  // 每个场景拿自己的副本，消费方不能污染另一个并发场景或下一次缓存命中。
  return { atlas, theme, ...structuredClone(data) }
}
