export const MUSIC_CACHE_LIMIT = 192 * 1024 * 1024
const STORES = ['metadata', 'blobs']
const CONTROL = 'control'
const TIMEOUT = 3_000

export interface MusicCacheMetadata {
  url: string
  bytes: number
}

export class MusicCacheClearedError extends DOMException {
  constructor() {
    super('音乐缓存已清理', 'AbortError')
  }
}

function open(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    if (typeof indexedDB === 'undefined') return reject(new Error('此浏览器无法使用音乐缓存'))
    let settled = false
    const timer = setTimeout(() => fail(new Error('音乐缓存打开超时')), TIMEOUT)
    const fail = (error: unknown) => {
      if (settled) return
      settled = true
      clearTimeout(timer)
      reject(error)
    }
    let request: IDBOpenDBRequest
    try {
      request = indexedDB.open('town-2d:music-cache', 2)
    } catch (error) {
      fail(error)
      return
    }
    request.onupgradeneeded = () => {
      for (const name of [...STORES, CONTROL]) {
        if (!request.result.objectStoreNames.contains(name)) request.result.createObjectStore(name)
      }
    }
    request.onerror = () => fail(request.error)
    request.onblocked = () => fail(new Error('音乐缓存正被其他页面占用'))
    request.onsuccess = () => {
      if (settled) return request.result.close()
      settled = true
      clearTimeout(timer)
      resolve(request.result)
    }
  })
}

async function transaction<T>(
  stores: string[],
  mode: IDBTransactionMode,
  work: (tx: IDBTransaction, result: (value: T) => void) => void
): Promise<T> {
  const db = await open()
  return new Promise((resolve, reject) => {
    let value: T
    let settled = false
    let tx: IDBTransaction
    const finish = (error?: unknown) => {
      if (settled) return
      settled = true
      clearTimeout(timer)
      db.close()
      if (error) reject(error)
      else resolve(value)
    }
    const timer = setTimeout(() => {
      finish(new Error('音乐缓存读写超时'))
      try {
        tx?.abort()
      } catch {
        /* 事务可能已经关闭。 */
      }
    }, TIMEOUT)
    try {
      tx = db.transaction(stores, mode)
      tx.oncomplete = () => finish()
      tx.onerror = tx.onabort = () => finish(tx.error ?? new Error('音乐缓存读写失败'))
      work(tx, (next) => {
        value = next
      })
    } catch (error) {
      finish(error)
    }
  })
}

function validMetadata(value: MusicCacheMetadata): boolean {
  return (
    typeof value?.url === 'string' &&
    Number.isSafeInteger(value.bytes) &&
    value.bytes > 0 &&
    value.bytes <= MUSIC_CACHE_LIMIT
  )
}

export function listMusicCache(urls: ReadonlySet<string>): Promise<MusicCacheMetadata[]> {
  return transaction(STORES, 'readwrite', (tx, result) => {
    const metadata = tx.objectStore('metadata')
    const request = metadata.getAll()
    request.onsuccess = () => {
      const records: MusicCacheMetadata[] = []
      for (const item of request.result as MusicCacheMetadata[]) {
        if (validMetadata(item) && urls.has(item.url)) records.push(item)
        else if (typeof item?.url === 'string') {
          metadata.delete(item.url)
          tx.objectStore('blobs').delete(item.url)
        }
      }
      result(records)
    }
  })
}

export function readMusicBlob(url: string, urls: ReadonlySet<string>): Promise<Blob | undefined> {
  return transaction(STORES, 'readwrite', (tx, result) => {
    const metadata = tx.objectStore('metadata')
    const meta = metadata.getAll()
    const blob = tx.objectStore('blobs').get(url)
    let completed = 0
    const check = () => {
      if (++completed !== 2) return
      const records = meta.result as MusicCacheMetadata[]
      for (const old of records) {
        if ((!validMetadata(old) || !urls.has(old.url)) && typeof old?.url === 'string') {
          metadata.delete(old.url)
          tx.objectStore('blobs').delete(old.url)
        }
      }
      const record = records.find((item) => item?.url === url)
      const data: unknown = blob.result
      if (
        record &&
        record.url === url &&
        validMetadata(record) &&
        data instanceof Blob &&
        data.size === record.bytes &&
        data.type.startsWith('audio/')
      )
        result(data)
      else {
        tx.objectStore('metadata').delete(url)
        tx.objectStore('blobs').delete(url)
      }
    }
    meta.onsuccess = blob.onsuccess = check
  })
}

export function musicCacheEpoch(): Promise<number> {
  return transaction([CONTROL], 'readonly', (tx, result) => {
    const request = tx.objectStore(CONTROL).get('epoch')
    request.onsuccess = () => result(request.result ?? 0)
  })
}

export function writeMusicBlob(
  url: string,
  blob: Blob,
  current: () => boolean,
  epoch: number
): Promise<void> {
  let cleared = false
  return transaction<void>([...STORES, CONTROL], 'readwrite', (tx, result) => {
    const metadata = tx.objectStore('metadata')
    const request = metadata.getAll()
    const version = tx.objectStore(CONTROL).get('epoch')
    let completed = 0
    request.onsuccess = version.onsuccess = () => {
      if (++completed !== 2) return
      if ((version.result ?? 0) !== epoch) {
        cleared = true
        tx.abort()
        return
      }
      if (!current()) {
        tx.abort()
        return
      }
      const bytes = (request.result as MusicCacheMetadata[])
        .filter((record) => validMetadata(record) && record.url !== url)
        .reduce((sum, record) => sum + record.bytes, 0)
      if (blob.size <= 0 || bytes + blob.size > MUSIC_CACHE_LIMIT) {
        tx.abort()
        return
      }
      metadata.put({ url, bytes: blob.size }, url)
      tx.objectStore('blobs').put(blob, url)
      result(undefined)
    }
  }).catch((error: unknown) => {
    if (cleared) throw new MusicCacheClearedError()
    throw error
  })
}

export function clearMusicCache(): Promise<void> {
  return transaction([...STORES, CONTROL], 'readwrite', (tx, result) => {
    const control = tx.objectStore(CONTROL)
    const epoch = control.get('epoch')
    epoch.onsuccess = () => control.put((epoch.result ?? 0) + 1, 'epoch')
    for (const store of STORES) tx.objectStore(store).clear()
    result(undefined)
  })
}

/** 批量收尾在同一快照逐曲校验；普通统计仍只读取metadata。 */
export function verifyMusicCache(
  urls: ReadonlySet<string>,
  epoch: number
): Promise<MusicCacheMetadata[]> {
  let cleared = false
  return transaction<MusicCacheMetadata[]>([...STORES, CONTROL], 'readonly', (tx, result) => {
    const version = tx.objectStore(CONTROL).get('epoch')
    const metadata = tx.objectStore('metadata').getAll()
    version.onsuccess = () => {
      if ((version.result ?? 0) !== epoch) {
        cleared = true
        tx.abort()
      }
    }
    metadata.onsuccess = () => {
      const records: MusicCacheMetadata[] = []
      result(records)
      for (const record of metadata.result as MusicCacheMetadata[]) {
        if (!validMetadata(record) || !urls.has(record.url)) continue
        const request = tx.objectStore('blobs').get(record.url)
        request.onsuccess = () => {
          const blob: unknown = request.result
          if (blob instanceof Blob && blob.size === record.bytes && blob.type.startsWith('audio/'))
            records.push(record)
        }
      }
    }
  }).catch((error: unknown) => {
    if (cleared) throw new MusicCacheClearedError()
    throw error
  })
}
