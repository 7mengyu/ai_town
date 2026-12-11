import { MUSIC_TRACKS, STING_URLS } from './catalog'
import { waitForEssentialImages } from '../resources/essential'
import {
  MUSIC_CACHE_LIMIT,
  MusicCacheClearedError,
  musicCacheEpoch,
  verifyMusicCache,
  clearMusicCache,
  listMusicCache,
  readMusicBlob,
  writeMusicBlob,
} from './musicCacheStore'

export const MUSIC_RESOURCES: readonly { id: string; title: string; url: string }[] = [
  ...new Map(
    [
      ...MUSIC_TRACKS,
      ...Object.entries(STING_URLS).map(([id, url]) => ({
        id: `sting-${id}`,
        title: `提示音 · ${id}`,
        url,
      })),
    ].map((track) => [track.url, { id: track.id, title: track.title, url: track.url }])
  ).values(),
]
const targets = new Set(MUSIC_RESOURCES.map((track) => track.url))
export interface MusicResourceState {
  phase: 'idle' | 'downloading' | 'complete' | 'cancelled' | 'error'
  cached: number
  total: number
  storedBytes: number
  currentTitle: string
  receivedBytes: number
  currentTotalBytes?: number
  error?: string
}
export interface MusicSource {
  url: string
  release(): void
}
type Progress = (received: number, total?: number) => void
interface TransferResult {
  blob?: Blob
  storageError?: unknown
}
interface Transfer {
  controller: AbortController
  consumers: number
  progress: Set<Progress>
  promise: Promise<TransferResult>
}
const transfers = new Map<string, Transfer>()
const listeners = new Set<(state: MusicResourceState) => void>()
let state: MusicResourceState = {
  phase: 'idle',
  cached: 0,
  total: MUSIC_RESOURCES.length,
  storedBytes: 0,
  currentTitle: '',
  receivedBytes: 0,
}
let generation = 0
let batch: { controller: AbortController; promise: Promise<void> } | undefined
class MusicRequestCancelledError extends DOMException {
  constructor() {
    super('音乐请求已取消', 'AbortError')
  }
}
const abortError = () => new MusicRequestCancelledError()
const message = (error: unknown) => (error instanceof Error ? error.message : String(error))
function update(patch: Partial<MusicResourceState>) {
  state = { ...state, ...patch }
  for (const listener of listeners) listener({ ...state })
}
function throwIfAborted(signal?: AbortSignal) {
  if (signal?.aborted) throw abortError()
}
function abortable<T>(promise: Promise<T>, signal: AbortSignal): Promise<T> {
  if (signal.aborted) return Promise.reject(abortError())
  return new Promise((resolve, reject) => {
    const cancel = () => reject(abortError())
    signal.addEventListener('abort', cancel, { once: true })
    void promise.then(resolve, reject).finally(() => signal.removeEventListener('abort', cancel))
  })
}
function trusted(url: string): boolean {
  if (!targets.has(url) || typeof location === 'undefined') return false
  try {
    const parsed = new URL(url, location.href)
    return parsed.origin === location.origin && /^(https?:)$/.test(parsed.protocol)
  } catch {
    return false
  }
}

async function fetchBlob(
  url: string,
  transfer: Transfer,
  epoch: number,
  cacheEpoch: number
): Promise<TransferResult> {
  const { signal } = transfer.controller
  await abortable(waitForEssentialImages(), signal)
  throwIfAborted(signal)
  // 缓存故障允许在线播放；批量下载仍必须完成写入才能计为成功。
  try {
    if ((await abortable(musicCacheEpoch(), signal)) !== cacheEpoch)
      throw new MusicCacheClearedError()
    const cached = await abortable(readMusicBlob(url, targets), signal)
    if (cached) return { blob: cached }
  } catch (storageError) {
    throwIfAborted(signal)
    if (storageError instanceof MusicCacheClearedError) throw storageError
    return { storageError }
  }
  let timedOut = false
  const timeout = setTimeout(() => {
    timedOut = true
    transfer.controller.abort()
  }, 60_000)
  let reader: ReadableStreamDefaultReader<Uint8Array> | undefined
  const cancelReader = () => {
    void reader?.cancel().catch(() => {})
  }
  signal.addEventListener('abort', cancelReader, { once: true })
  try {
    await abortable(waitForEssentialImages(), signal)
    const response = await abortable(fetch(url, { signal, credentials: 'same-origin' }), signal)
    const type = response.headers.get('content-type')?.split(';')[0].trim().toLowerCase()
    if (
      response.status !== 200 ||
      response.headers.has('content-range') ||
      !type?.startsWith('audio/') ||
      !response.body ||
      (response.url && new URL(response.url).origin !== location.origin)
    ) {
      void response.body?.cancel().catch(() => {})
      throw new Error('服务器未返回完整音频')
    }
    const length = Number(response.headers.get('content-length'))
    const encoding = response.headers.get('content-encoding')
    const total =
      (!encoding || encoding === 'identity') && Number.isSafeInteger(length) && length > 0
        ? length
        : undefined
    if (total && total > MUSIC_CACHE_LIMIT) {
      void response.body.cancel().catch(() => {})
      throw new Error('单曲超过音乐缓存容量')
    }
    reader = response.body.getReader()
    const chunks: Uint8Array<ArrayBuffer>[] = []
    let received = 0
    for (;;) {
      const chunk = await abortable(reader.read(), signal)
      if (chunk.done) break
      received += chunk.value.byteLength
      if (received > MUSIC_CACHE_LIMIT) throw new Error('单曲超过音乐缓存容量')
      chunks.push(new Uint8Array(chunk.value))
      for (const progress of transfer.progress) progress(received, total)
    }
    if (!received || (total !== undefined && received !== total))
      throw new Error('音频数据不完整，请重试')
    throwIfAborted(signal)
    if (epoch !== generation) throw abortError()
    const blob = new Blob(chunks, { type })
    const prefix = await abortable(blob.slice(0, 128).text(), signal)
    if (/^\s*(?:<|\{|\[)/.test(prefix)) throw new Error('服务器返回了错误页')
    try {
      await abortable(
        writeMusicBlob(url, blob, () => epoch === generation && !signal.aborted, cacheEpoch),
        signal
      )
    } catch (storageError) {
      throwIfAborted(signal)
      if (epoch !== generation) throw abortError()
      if (storageError instanceof MusicCacheClearedError) throw storageError
      return { blob, storageError }
    }
    await refresh()
    throwIfAborted(signal)
    if (epoch !== generation) throw abortError()
    return { blob }
  } catch (error) {
    if (timedOut) throw new Error('音乐下载超时，请重试')
    throw error
  } finally {
    clearTimeout(timeout)
    signal.removeEventListener('abort', cancelReader)
    void reader?.cancel().catch(() => {})
  }
}

async function obtain(
  url: string,
  signal?: AbortSignal,
  progress?: Progress,
  expectedCacheEpoch?: number
): Promise<TransferResult> {
  throwIfAborted(signal)
  if (!trusted(url)) throw new Error('此音乐地址不可缓存')
  const epoch = generation
  let cacheEpoch: number
  try {
    const capture = musicCacheEpoch()
    cacheEpoch = await (signal ? abortable(capture, signal) : capture)
  } catch (storageError) {
    throwIfAborted(signal)
    if (epoch !== generation) throw abortError()
    const images = waitForEssentialImages()
    await (signal ? abortable(images, signal) : images)
    if (epoch !== generation) throw abortError()
    return { storageError }
  }
  throwIfAborted(signal)
  if (epoch !== generation) throw abortError()
  if (expectedCacheEpoch !== undefined && cacheEpoch !== expectedCacheEpoch)
    throw new MusicCacheClearedError()
  const key = `${cacheEpoch}:${url}`
  let transfer = transfers.get(key)
  if (!transfer) {
    transfer = {
      controller: new AbortController(),
      consumers: 0,
      progress: new Set(),
      promise: undefined!,
    }
    const own = transfer
    own.promise = fetchBlob(url, own, epoch, cacheEpoch).finally(() => {
      if (transfers.get(key) === own) transfers.delete(key)
    })
    transfers.set(key, own)
  }
  const own = transfer
  own.consumers++
  if (progress) own.progress.add(progress)
  return new Promise((resolve, reject) => {
    let settled = false
    const finish = (result?: TransferResult, error?: unknown) => {
      if (settled) return
      settled = true
      signal?.removeEventListener('abort', cancel)
      if (progress) own.progress.delete(progress)
      own.consumers--
      if (!own.consumers) {
        own.controller.abort()
        if (transfers.get(key) === own) transfers.delete(key)
      }
      if (error) reject(error)
      else resolve(result!)
    }
    const cancel = () => finish(undefined, abortError())
    signal?.addEventListener('abort', cancel, { once: true })
    void own.promise.then(
      (blob) => finish(blob),
      (error) => finish(undefined, error)
    )
  })
}

export async function acquireMusicSource(
  url: string,
  options: { signal?: AbortSignal } = {}
): Promise<MusicSource> {
  throwIfAborted(options.signal)
  try {
    const { blob } = await obtain(url, options.signal)
    throwIfAborted(options.signal)
    if (!blob) return { url, release() {} }
    const source = URL.createObjectURL(blob)
    let released = false
    return {
      url: source,
      release() {
        if (!released) {
          released = true
          URL.revokeObjectURL(source)
        }
      },
    }
  } catch (error) {
    throwIfAborted(options.signal)
    if (error instanceof MusicRequestCancelledError || error instanceof MusicCacheClearedError)
      throw error
    return { url, release() {} }
  }
}

async function refresh(): Promise<void> {
  const epoch = generation
  try {
    const records = await listMusicCache(targets)
    if (epoch === generation)
      update({
        cached: records.length,
        storedBytes: records.reduce((sum, record) => sum + record.bytes, 0),
      })
  } catch (error) {
    if (epoch === generation) update({ error: `音乐缓存不可用：${message(error)}` })
  }
}
function download(): Promise<void> {
  if (batch) return batch.promise
  const controller = new AbortController()
  const epoch = generation
  const own = { controller, promise: undefined! as Promise<void> }
  batch = own
  update({ phase: 'downloading', error: undefined, receivedBytes: 0, currentTotalBytes: undefined })
  own.promise = (async () => {
    try {
      const cacheEpoch = await abortable(musicCacheEpoch(), controller.signal)
      await abortable(waitForEssentialImages(), controller.signal)
      const records = await abortable(listMusicCache(targets), controller.signal)
      throwIfAborted(controller.signal)
      update({
        cached: records.length,
        storedBytes: records.reduce((sum, record) => sum + record.bytes, 0),
      })
      // 元数据只用于轻量统计；批量逐曲读取真实Blob，不能仅凭元数据宣告完成。
      const queue = MUSIC_RESOURCES
      let cursor = 0
      let error: unknown
      const worker = async () => {
        while (cursor < queue.length && !controller.signal.aborted) {
          const track = queue[cursor++]
          update({ currentTitle: track.title, receivedBytes: 0, currentTotalBytes: undefined })
          try {
            const result = await obtain(
              track.url,
              controller.signal,
              (receivedBytes, currentTotalBytes) => {
                if (!controller.signal.aborted && epoch === generation)
                  update({ currentTitle: track.title, receivedBytes, currentTotalBytes })
              },
              cacheEpoch
            )
            if (result.storageError) throw result.storageError
            if (!result.blob) throw new Error('缓存不完整')
            await refresh()
          } catch (failure) {
            error = failure
            if (failure instanceof MusicCacheClearedError) controller.abort()
          }
        }
      }
      await Promise.all([worker(), worker()])
      if (epoch !== generation) return
      await refresh()
      if (controller.signal.aborted) update({ phase: 'cancelled', currentTitle: '' })
      else {
        const verified = await abortable(verifyMusicCache(targets, cacheEpoch), controller.signal)
        const cached = verified.length
        const storedBytes = verified.reduce((sum, record) => sum + record.bytes, 0)
        if (epoch !== generation) return
        update(
          cached === state.total
            ? { phase: 'complete', cached, storedBytes, currentTitle: '', error: undefined }
            : {
                phase: 'error',
                cached,
                storedBytes,
                error: `音乐未全部保存：${message(error ?? '缓存不完整')}`,
              }
        )
      }
    } catch (error) {
      if (epoch === generation)
        update(
          controller.signal.aborted
            ? { phase: 'cancelled' }
            : { phase: 'error', error: `音乐下载失败：${message(error)}` }
        )
    } finally {
      if (batch === own) batch = undefined
    }
  })()
  return own.promise
}
function cancel() {
  batch?.controller.abort()
}
async function clear(): Promise<void> {
  generation++
  cancel()
  for (const transfer of transfers.values()) transfer.controller.abort()
  transfers.clear()
  try {
    await clearMusicCache()
    update({
      phase: 'idle',
      cached: 0,
      storedBytes: 0,
      currentTitle: '',
      receivedBytes: 0,
      currentTotalBytes: undefined,
      error: undefined,
    })
  } catch (error) {
    update({ phase: 'error', error: `清理音乐缓存失败：${message(error)}` })
  }
}
export const musicResources = {
  state: (): MusicResourceState => ({ ...state }),
  subscribe(listener: (state: MusicResourceState) => void): () => void {
    listeners.add(listener)
    listener({ ...state })
    return () => listeners.delete(listener)
  },
  refresh,
  download,
  cancel,
  clear,
}
if (typeof window !== 'undefined')
  window.addEventListener('pagehide', () => {
    generation++
    cancel()
    for (const transfer of transfers.values()) transfer.controller.abort()
  })
