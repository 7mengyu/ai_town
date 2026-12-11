export interface EssentialResourceProgress {
  done: number
  total: number
  failed: number
}

const pending = new Set<Promise<void>>()
const preparations = new Set<() => void>()
const controllers = new Set<AbortController>()
const ready = new Set<string>()
const abortError = () => new DOMException('图片准备已取消', 'AbortError')
interface ImageRequest {
  url: string
  consumers: Set<(success: boolean) => void>
  finish(success: boolean): void
  start(): void
  settled: boolean
}
const requests = new Map<string, ImageRequest>()
const queue: ImageRequest[] = []
let active = 0
let scheduled = false

function pump() {
  while (active < 4 && queue.length) {
    const request = queue.shift()!
    if (!request.settled && request.consumers.size) request.start()
  }
}
function schedulePump() {
  if (scheduled) return
  scheduled = true
  void Promise.resolve().then(() => {
    scheduled = false
    pump()
  })
}

function createRequest(url: string): ImageRequest {
  let image: HTMLImageElement | undefined
  let timer: ReturnType<typeof setTimeout> | undefined
  const request: ImageRequest = {
    url,
    consumers: new Set(),
    settled: false,
    finish(success) {
      if (request.settled) return
      request.settled = true
      if (timer !== undefined) clearTimeout(timer)
      if (image) {
        image.onload = image.onerror = null
        if (!success) image.src = ''
        active--
      } else {
        const index = queue.indexOf(request)
        if (index >= 0) queue.splice(index, 1)
      }
      if (success) ready.add(url)
      requests.delete(url)
      for (const consumer of [...request.consumers]) consumer(success)
      schedulePump()
    },
    start() {
      active++
      image = new Image()
      timer = setTimeout(() => request.finish(false), 15_000)
      image.onload = () => {
        try {
          const decoded = typeof image!.decode === 'function' ? image!.decode() : Promise.resolve()
          void decoded.then(
            () => request.finish(true),
            () => request.finish(false)
          )
        } catch {
          request.finish(false)
        }
      }
      image.onerror = () => request.finish(false)
      image.src = url
    },
  }
  requests.set(url, request)
  queue.push(request)
  return request
}

function prepareImage(url: string, signal: AbortSignal): Promise<boolean> {
  if (signal.aborted) return Promise.reject(abortError())
  if (ready.has(url)) return Promise.resolve(true)
  const request = requests.get(url) ?? createRequest(url)
  return new Promise((resolve, reject) => {
    let settled = false
    const finish = (success: boolean, aborted = false) => {
      if (settled) return
      settled = true
      request.consumers.delete(complete)
      signal.removeEventListener('abort', cancel)
      if (aborted) reject(abortError())
      else resolve(success)
      if (!request.consumers.size && !request.settled) request.finish(false)
    }
    const complete = (success: boolean) => finish(success)
    const cancel = () => finish(false, true)
    request.consumers.add(complete)
    signal.addEventListener('abort', cancel, { once: true })
    if (signal.aborted) cancel()
    else pump()
  })
}

export function prepareEssentialImages(
  urls: readonly string[],
  options: {
    signal?: AbortSignal
    onProgress?: (progress: EssentialResourceProgress) => void
  } = {}
): Promise<void> {
  const controller = new AbortController()
  const cancel = () => controller.abort()
  options.signal?.addEventListener('abort', cancel, { once: true })
  if (options.signal?.aborted) cancel()
  controllers.add(controller)
  const unique = [...new Set(urls.filter(Boolean))]
  const progress = { done: 0, total: unique.length, failed: 0 }
  const report = () => {
    if (!controller.signal.aborted) options.onProgress?.({ ...progress })
  }
  report()
  const task = Promise.all(
    unique.map(async (url) => {
      const success = await prepareImage(url, controller.signal)
      if (controller.signal.aborted) throw abortError()
      progress.done++
      if (!success) progress.failed++
      report()
    })
  )
    .then(() => {
      if (controller.signal.aborted) throw abortError()
    })
    .finally(() => {
      options.signal?.removeEventListener('abort', cancel)
      controllers.delete(controller)
      pending.delete(task)
    })
  pending.add(task)
  // 阶段取消由调用方处理；音乐只等待当前图片阶段收尾。
  void task.catch(() => {})
  return task
}

/** 地图文档尚未返回时先登记阶段，让音乐等待真正的当前地图图片清单。 */
export function beginEssentialPreparation(options: { signal?: AbortSignal } = {}): () => void {
  let complete!: () => void
  const task = new Promise<void>((resolve) => {
    complete = resolve
  })
  const release = () => {
    options.signal?.removeEventListener('abort', release)
    preparations.delete(release)
    pending.delete(task)
    complete()
  }
  preparations.add(release)
  pending.add(task)
  options.signal?.addEventListener('abort', release, { once: true })
  if (options.signal?.aborted) release()
  return release
}

export async function waitForEssentialImages(): Promise<void> {
  while (pending.size) await Promise.allSettled([...pending])
}

if (typeof window !== 'undefined') {
  window.addEventListener('pagehide', () => {
    for (const controller of controllers) controller.abort()
    for (const release of preparations) release()
  })
}
