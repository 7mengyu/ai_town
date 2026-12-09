import { MARGIN, PIXEL } from '../grid'
import type { Atlas } from 'town-shared/mapDocument'
import type { GroundData } from './terrain'

const DATABASE = 'town-2d:ground-cache'
const STORE = 'grounds'
export const GROUND_CACHE_LIMIT = 64 * 1024 * 1024
const WRITE_WAIT_MS = 750
const READ_WAIT_MS = 5000
const arrays = ['wet', 'open', 'path', 'depth', 'shore', 'calm', 'spring'] as const
const pair = (value: unknown): value is [number, number] =>
  Array.isArray(value) && value.length === 2 && value.every(Number.isFinite)

/** 派生缓存损坏时丢弃，不把不完整的数组或陈设结构交给场景。 */
export function validGroundData(value: unknown, atlas: Atlas, seed: number): value is GroundData {
  if (!value || typeof value !== 'object') return false
  const data = value as GroundData
  const width = Math.ceil((atlas.canvas.width + 2 * MARGIN) / PIXEL)
  const height = Math.ceil((atlas.canvas.height + 2 * MARGIN) / PIXEL)
  const count = width * height
  if (data.width !== width || data.height !== height || data.seed !== seed) return false
  if (!(data.base instanceof Uint32Array) || data.base.length !== count) return false
  if (arrays.some((name) => !(data[name] instanceof Uint8Array) || data[name].length !== count))
    return false
  if (
    data.snowCover !== undefined &&
    (!(data.snowCover instanceof Uint8Array) || data.snowCover.length !== count)
  )
    return false
  const decor = data.decor
  if (
    !decor ||
    !Array.isArray(decor.vegetation) ||
    !(decor.water instanceof Map) ||
    !(decor.harbors instanceof Map)
  )
    return false
  if (
    decor.vegetation.some(
      (v) =>
        !v ||
        ![v.x, v.y, v.scale].every(Number.isFinite) ||
        typeof v.flip !== 'boolean' ||
        !['tree0', 'tree1', 'tree2', 'bush', 'grass', 'flowers'].includes(v.kind)
    )
  )
    return false
  for (const [key, cells] of decor.water)
    if (typeof key !== 'string' || !Array.isArray(cells) || !cells.every(pair)) return false
  for (const [key, direction] of decor.harbors)
    if (typeof key !== 'string' || !pair(direction)) return false
  return (
    Array.isArray(data.docks) &&
    data.docks.every(
      (d) => d && [d.x, d.y, d.dx, d.dy, d.length, d.width].every(Number.isFinite) && pair(d.head)
    ) &&
    Array.isArray(data.bridges) &&
    data.bridges.every(
      (b) =>
        b &&
        pair(b.a) &&
        pair(b.b) &&
        pair(b.water) &&
        Number.isFinite(b.width) &&
        ['stone', 'wood'].includes(b.style)
    ) &&
    Array.isArray(data.pavilions) &&
    data.pavilions.every(
      (p) =>
        p &&
        Number.isFinite(p.x) &&
        Number.isFinite(p.y) &&
        (p.facing === undefined || pair(p.facing))
    )
  )
}

export function groundBytes(data: GroundData) {
  let bytes =
    data.base.byteLength +
    arrays.reduce((sum, name) => sum + data[name].byteLength, 0) +
    (data.snowCover?.byteLength ?? 0)
  if (bytes > GROUND_CACHE_LIMIT) return bytes
  bytes += new TextEncoder().encode(
    JSON.stringify({
      seed: data.seed,
      width: data.width,
      height: data.height,
      decor: { ...data.decor, water: [...data.decor.water], harbors: [...data.decor.harbors] },
      docks: data.docks,
      bridges: data.bridges,
      pavilions: data.pavilions,
    })
  ).byteLength
  return bytes
}

interface Entry {
  key: string
  data: GroundData
  bytes: number
  touched: number
}

function openCache(wait: number): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    if (!globalThis.indexedDB) return reject(new Error('地形缓存不可用'))
    const request = indexedDB.open(DATABASE, 1)
    let settled = false
    const fail = () => {
      if (!settled) {
        settled = true
        clearTimeout(timer)
        reject(new Error('地形缓存不可用'))
      }
    }
    const timer = setTimeout(fail, wait)
    request.onupgradeneeded = () => request.result.createObjectStore(STORE, { keyPath: 'key' })
    request.onerror = fail
    request.onblocked = fail
    request.onsuccess = () => {
      if (settled) return request.result.close()
      settled = true
      clearTimeout(timer)
      resolve(request.result)
    }
  })
}

async function transaction<T>(
  mode: IDBTransactionMode,
  action: (store: IDBObjectStore, result: (value: T) => void) => void
): Promise<T | undefined> {
  let database: IDBDatabase | undefined
  try {
    const wait = mode === 'readonly' ? READ_WAIT_MS : WRITE_WAIT_MS
    database = await openCache(wait)
    return await new Promise<T | undefined>((resolve) => {
      const tx = database!.transaction(STORE, mode)
      let value: T | undefined
      const timer = setTimeout(() => {
        try {
          tx.abort()
        } catch {
          /* 事务可能已经结束。 */
        }
        resolve(undefined)
      }, wait)
      const finish = (result?: T) => {
        clearTimeout(timer)
        resolve(result)
      }
      tx.oncomplete = () => finish(value)
      tx.onerror = tx.onabort = () => finish()
      try {
        action(tx.objectStore(STORE), (next) => {
          value = next
          // 只读命中拿到数据即可返回，不等额外的事务提交或任何缓存写入。
          if (mode === 'readonly') finish(next)
        })
      } catch {
        tx.abort()
      }
    })
  } catch {
    return undefined
  } finally {
    database?.close()
  }
}

function validEntry(
  entry: Entry | undefined,
  key: string,
  atlas: Atlas,
  seed: number
): entry is Entry {
  return (
    !!entry &&
    entry.key === key &&
    validGroundData(entry.data, atlas, seed) &&
    groundBytes(entry.data) <= GROUND_CACHE_LIMIT
  )
}

export function readGround(key: string, atlas: Atlas, seed: number) {
  return transaction<GroundData>('readonly', (store, result) => {
    const request = store.get(key)
    request.onsuccess = () => {
      const entry = request.result as Entry | undefined
      if (validEntry(entry, key, atlas, seed)) {
        result(entry.data)
      } else if (entry) {
        // 清理不挡进入；再次核对，不能删掉期间被另一个页面换上的合法结果。
        void transaction<void>('readwrite', (cleanup) => {
          const current = cleanup.get(key)
          current.onsuccess = () => {
            if (current.result && !validEntry(current.result, key, atlas, seed)) cleanup.delete(key)
          }
        })
      }
    }
  })
}

/** 后台保留最近生成的两张/64MiB地形；读取不为更新时间重写整张地形。 */
export async function cacheGround(key: string, data: GroundData) {
  const bytes = groundBytes(data) + new TextEncoder().encode(key).byteLength + 64
  if (bytes > GROUND_CACHE_LIMIT) return
  await transaction<void>('readwrite', (store) => {
    const request = store.getAll()
    request.onsuccess = () => {
      const incoming: Entry = { key, data, bytes, touched: Date.now() }
      const entries = (request.result as Entry[]).filter((entry) => entry.key !== key)
      entries.push(incoming)
      entries.sort((a, b) => b.touched - a.touched || Number(b.key === key) - Number(a.key === key))
      let kept = 0,
        total = 0
      for (const entry of entries) {
        if (
          !Number.isFinite(entry.bytes) ||
          entry.bytes < 0 ||
          kept >= 2 ||
          total + entry.bytes > GROUND_CACHE_LIMIT
        ) {
          store.delete(entry.key)
          continue
        }
        kept++
        total += entry.bytes
        if (entry === incoming) store.put(incoming)
      }
    }
  })
}
