import test from 'node:test'
import assert from 'node:assert/strict'
import fs from 'node:fs'
import vm from 'node:vm'
import { createRequire } from 'node:module'

const ts = createRequire(new URL('../package.json', import.meta.url))('typescript')
const tracks = [1, 2, 3].map((id) => ({
  id: String(id),
  title: `曲${id}`,
  url: `http://town/assets/${id}-hash.m4a`,
}))
const flush = () => new Promise((resolve) => setImmediate(resolve))

// 浏览器边界替身保留事务提交、分离store及跨页面持久数据；模块和流使用真实代码。
function database() {
  const stores = new Map()
  const reads = []
  let failure = false
  let transactionFailure
  let tail = Promise.resolve()
  const api = {
    stores,
    reads,
    fail(value) {
      failure = value
    },
    failTransactions(error) {
      transactionFailure = error
    },
    open() {
      const request = {}
      queueMicrotask(() => {
        if (failure) {
          request.error = failure instanceof Error ? failure : new Error('storage denied')
          request.onerror?.()
          return
        }
        const db = {
          objectStoreNames: { contains: (name) => stores.has(name) },
          createObjectStore(name) {
            stores.set(name, new Map())
          },
          close() {},
          transaction(names, mode) {
            let pending, release
            const previous = tail
            tail = new Promise((resolve) => {
              release = resolve
            })
            const started = previous.then(() => {
              pending = new Map([...stores].map(([name, records]) => [name, new Map(records)]))
            })
            let stopped = false
            const tx = {
              error: null,
              abort() {
                stopped = true
                tx.error = new Error('aborted')
                tx.onabort?.()
                release()
              },
              objectStore(name) {
                const data = () => (mode === 'readwrite' ? pending.get(name) : stores.get(name))
                const run = (op) => {
                  const req = {}
                  void started.then(() => {
                    if (!stopped) {
                      req.result = op()
                      req.onsuccess?.()
                    }
                  })
                  return req
                }
                return {
                  get(key) {
                    reads.push([name, 'get'])
                    return run(() => data().get(key))
                  },
                  getAll() {
                    reads.push([name, 'getAll'])
                    return run(() => [...data().values()])
                  },
                  put(value, key) {
                    return run(() => data().set(key ?? value.url, value))
                  },
                  delete(key) {
                    return run(() => data().delete(key))
                  },
                  clear() {
                    return run(() => data().clear())
                  },
                }
              },
            }
            void started.then(() =>
              setImmediate(() => {
                if (stopped) return
                if (failure || transactionFailure) {
                  tx.error =
                    transactionFailure ??
                    (failure instanceof Error ? failure : new Error('quota exceeded'))
                  tx.onerror?.()
                  release()
                  return
                }
                if (mode === 'readwrite') for (const [key, value] of pending) stores.set(key, value)
                tx.oncomplete?.()
                release()
              })
            )
            return tx
          },
        }
        request.result = db
        if (!stores.size) request.onupgradeneeded?.()
        request.onsuccess?.()
      })
      return request
    },
  }
  return api
}

function harness({
  db = database(),
  fetch = async () => audio(),
  wait = async () => {},
  clock,
} = {}) {
  const revoked = []
  let serial = 0
  const modules = new Map([
    ['audio/catalog', { MUSIC_TRACKS: tracks, STING_URLS: { death: tracks[0].url } }],
    ['resources/essential', { waitForEssentialImages: wait }],
  ])
  function load(name) {
    if (modules.has(name)) return modules.get(name)
    const path = new URL(`../src/${name}.ts`, import.meta.url)
    if (!fs.existsSync(path)) return {}
    const scope = {
      exports: {},
      console,
      Blob,
      URL: Object.assign(class extends URL {}, {
        createObjectURL: () => `blob:music-${++serial}`,
        revokeObjectURL: (url) => revoked.push(url),
      }),
      DOMException,
      AbortController,
      Uint8Array,
      setTimeout: clock?.setTimeout ?? setTimeout,
      clearTimeout: clock?.clearTimeout ?? clearTimeout,
      indexedDB: db,
      location: { href: 'http://town/game', origin: 'http://town' },
      fetch,
      window: new EventTarget(),
      require: (path) => load(new URL(path, `file:///${name}.ts`).pathname.slice(1)),
    }
    vm.runInNewContext(
      ts.transpileModule(fs.readFileSync(path, 'utf8'), {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
      }).outputText,
      scope,
      { filename: name }
    )
    modules.set(name, scope.exports)
    return scope.exports
  }
  const api = load('audio/resourceCache')
  return { ...api, db, revoked }
}
function audio(bytes = [1, 2, 3], headers = {}, status = 200) {
  return new Response(new Uint8Array(bytes), {
    status,
    headers: { 'content-type': 'audio/mp4', ...headers },
  })
}

test('冷缓存完整持久化、热缓存跨实例复用，统计只读小元数据，释放幂等', async () => {
  let calls = 0
  const h = harness({
    fetch: async () => {
      calls++
      return audio()
    },
  })
  assert.equal(typeof h.acquireMusicSource, 'function', '需要单曲缓存接口')
  assert.equal(calls, 0)
  const source = await h.acquireMusicSource(tracks[0].url)
  assert.match(source.url, /^blob:/)
  source.release()
  source.release()
  assert.equal(h.revoked.length, 1)
  const next = harness({
    db: h.db,
    fetch: async () => {
      throw Error('offline')
    },
  })
  assert.match((await next.acquireMusicSource(tracks[0].url)).url, /^blob:/)
  h.db.reads.length = 0
  await next.musicResources.refresh()
  assert.equal(next.musicResources.state().cached, 1)
  assert.equal(next.musicResources.state().storedBytes, 3)
  assert.ok(
    h.db.reads.every(([store]) => store !== 'blobs'),
    '列表不可读取音频Blob'
  )
  assert.equal(calls, 1)
})

test('206、错误页、空和截断响应不缓存，存储失败回退且批量不可假报成功', async () => {
  for (const response of [
    audio([1], {}, 206),
    new Response('<html>oops'),
    new Response('<html>oops', { headers: { 'content-type': 'audio/mp4' } }),
    audio([1], { 'content-range': 'bytes 0-0/8' }),
    audio([]),
    audio([1], { 'content-length': '8' }),
  ]) {
    const h = harness({ fetch: async () => response })
    assert.equal(typeof h.acquireMusicSource, 'function')
    assert.equal((await h.acquireMusicSource(tracks[0].url)).url, tracks[0].url)
    await h.musicResources.refresh()
    assert.equal(h.musicResources.state().cached, 0)
  }
  const db = database()
  db.fail(true)
  const h = harness({ db })
  assert.equal((await h.acquireMusicSource(tracks[0].url)).url, tracks[0].url)
  await h.musicResources.download()
  assert.equal(h.musicResources.state().phase, 'error')
  assert.equal(h.musicResources.state().cached, 0)
})

test('存储和网络永久不响应仍有界回退，网络超时会终止传输', async () => {
  const timers = new Map()
  let key = 0
  const clock = {
    setTimeout(fn, ms) {
      timers.set(++key, { fn, ms })
      return key
    },
    clearTimeout(id) {
      timers.delete(id)
    },
  }
  const blocked = harness({ db: { open: () => ({}) }, clock })
  const source = blocked.acquireMusicSource(tracks[0].url)
  for (let i = 0; i < 8; i++) {
    await flush()
    for (const [id, timer] of [...timers])
      if (timer.ms === 3_000) {
        timers.delete(id)
        timer.fn()
      }
  }
  assert.equal((await source).url, tracks[0].url)
  let aborted = false
  const network = harness({
    clock,
    fetch: (_url, { signal }) => {
      signal.addEventListener('abort', () => {
        aborted = true
      })
      return new Promise(() => {})
    },
  })
  const next = network.acquireMusicSource(tracks[0].url)
  for (let i = 0; i < 8 && ![...timers.values()].some((t) => t.ms === 60_000); i++) await flush()
  for (const timer of [...timers.values()]) if (timer.ms === 60_000) timer.fn()
  assert.equal((await next).url, tracks[0].url)
  assert.equal(aborted, true)
})

test('共享传输支持独立取消，最后消费者取消终止且Abort不回退播放', async () => {
  let calls = 0,
    aborted = false,
    finish
  const h = harness({
    fetch: (_url, { signal }) => {
      calls++
      signal.addEventListener('abort', () => {
        aborted = true
      })
      return new Promise((resolve) => {
        finish = () => resolve(audio())
      })
    },
  })
  assert.equal(typeof h.acquireMusicSource, 'function')
  const a = new AbortController(),
    b = new AbortController()
  const first = h.acquireMusicSource(tracks[0].url, { signal: a.signal })
  const rejected = assert.rejects(first, { name: 'AbortError' })
  const second = h.acquireMusicSource(tracks[0].url, { signal: b.signal })
  for (let i = 0; i < 5 && !finish; i++) await flush()
  a.abort()
  await rejected
  assert.equal(aborted, false)
  finish()
  assert.match((await second).url, /^blob:/)
  assert.equal(calls, 1)
  const third = h.acquireMusicSource(tracks[1].url, { signal: b.signal })
  const lastRejected = assert.rejects(third, { name: 'AbortError' })
  await flush()
  await flush()
  b.abort()
  await lastRejected
  assert.equal(aborted, true)
  finish()
})

test('批量至多两路、未知长度报告真实分块字节，清理阻止迟到写回且重试跳过成功记录', async () => {
  const streams = [],
    calls = []
  const h = harness({
    fetch: async (url) => {
      calls.push(url)
      return new Response(
        new ReadableStream({
          start(c) {
            streams.push(c)
          },
        }),
        { headers: { 'content-type': 'audio/mp4' } }
      )
    },
  })
  assert.ok(h.musicResources, '需要共享批量状态')
  const changes = []
  h.musicResources.subscribe((s) => changes.push(s))
  const run = h.musicResources.download()
  assert.equal(h.musicResources.download(), run)
  for (let i = 0; i < 30 && streams.length < 2; i++) await flush()
  assert.equal(streams.length, 2)
  streams[0].enqueue(new Uint8Array([1, 2, 3, 4]))
  await flush()
  assert.ok(changes.some((s) => s.receivedBytes === 4 && s.currentTotalBytes === undefined))
  streams[0].close()
  for (let i = 0; i < 30 && h.musicResources.state().cached < 1; i++) await flush()
  h.musicResources.cancel()
  await run
  assert.equal(h.musicResources.state().cached, 1)
  const retry = h.musicResources.download()
  for (let i = 0; i < 30 && calls.length < 4; i++) await flush()
  assert.equal(calls.filter((url) => url === tracks[0].url).length, 1)
  await h.musicResources.clear()
  for (const stream of streams) {
    try {
      stream.enqueue(new Uint8Array([5]))
      stream.close()
    } catch {}
  }
  await retry
  await h.musicResources.refresh()
  assert.equal(h.musicResources.state().cached, 0)
})

test('淘汰目录外版本，容量上限不会被写入突破，同源catalog边界不接受任意URL', async () => {
  const h = harness()
  assert.ok(h.musicResources)
  await h.musicResources.refresh()
  h.db.stores
    .get('metadata')
    .set('http://town/assets/old.m4a', { url: 'http://town/assets/old.m4a', bytes: 1 })
  h.db.stores.get('blobs').set('http://town/assets/old.m4a', new Blob(['x']))
  h.db.stores.get('metadata').set(tracks[1].url, { url: tracks[1].url, bytes: 192 * 1024 * 1024 })
  await h.musicResources.refresh()
  assert.equal(h.db.stores.get('metadata').has('http://town/assets/old.m4a'), false)
  assert.match((await h.acquireMusicSource(tracks[0].url)).url, /^blob:/)
  assert.equal(h.db.stores.get('metadata').has(tracks[0].url), false)
  assert.equal(
    (await h.acquireMusicSource('https://untrusted/music.m4a')).url,
    'https://untrusted/music.m4a'
  )
})

test('必要图片未结束前按需与批量都不发音乐请求', async () => {
  let release,
    calls = 0
  const gate = new Promise((resolve) => {
    release = resolve
  })
  const h = harness({
    wait: () => gate,
    fetch: async () => {
      calls++
      return audio()
    },
  })
  assert.equal(typeof h.acquireMusicSource, 'function')
  const source = h.acquireMusicSource(tracks[0].url)
  const download = h.musicResources.download()
  await flush()
  await flush()
  assert.equal(calls, 0)
  release()
  await source
  await download
  assert.equal(calls, 3)
  assert.equal(h.musicResources.state().phase, 'complete')
})

test('仅按需播放也淘汰旧目录，旧构建不能占满新曲容量', async () => {
  const h = harness()
  await h.musicResources.refresh()
  const old = 'http://town/assets/old-build.m4a'
  h.db.stores.get('metadata').set(old, { url: old, bytes: 192 * 1024 * 1024 })
  h.db.stores.get('blobs').set(old, new Blob(['old']))
  const current = await h.acquireMusicSource(tracks[0].url)
  assert.match(current.url, /^blob:/)
  assert.equal(h.db.stores.get('metadata').has(old), false)
})

test('清理取消单曲请求后抛AbortError，不把旧请求转成直接网络播放', async () => {
  let fetching = false
  const h = harness({
    fetch: () => {
      fetching = true
      return new Promise(() => {})
    },
  })
  const source = h.acquireMusicSource(tracks[0].url)
  const rejected = assert.rejects(source, { name: 'AbortError' })
  for (let i = 0; i < 8 && !fetching; i++) await flush()
  assert.equal(fetching, true)
  await h.musicResources.clear()
  await rejected
})

test('批量逐曲校验真实Blob，元数据齐全但缺失或损坏时重取且失败不可假报完成', async () => {
  let offline = true
  const calls = []
  const h = harness({
    fetch: async (url) => {
      calls.push(url)
      if (offline) throw new Error('offline')
      return audio()
    },
  })
  await h.musicResources.refresh()
  for (const track of tracks)
    h.db.stores.get('metadata').set(track.url, { url: track.url, bytes: 3 })
  h.db.stores.get('blobs').set(tracks[1].url, new Blob(['x'], { type: 'audio/mp4' }))
  h.db.stores.get('blobs').set(tracks[2].url, new Blob(['bad'], { type: 'text/html' }))
  await h.musicResources.download()
  assert.equal(h.musicResources.state().phase, 'error')
  assert.equal(h.musicResources.state().cached, 0)
  offline = false
  await h.musicResources.download()
  assert.equal(h.musicResources.state().phase, 'complete')
  assert.equal(h.musicResources.state().cached, 3)
  assert.equal(h.db.stores.get('blobs').size, 3)
  assert.equal(calls.length, 6)
  h.db.reads.length = 0
  await h.musicResources.refresh()
  assert.ok(
    h.db.reads.every(([store]) => store !== 'blobs'),
    '普通统计仍只读元数据'
  )
})

test('另页清理原子阻止在途晚写，批量不得用历史数覆盖真实清单', async () => {
  const db = database()
  let late
  const a = harness({
    db,
    fetch: async (url) =>
      url === tracks[2].url
        ? new Promise((resolve) => {
            late = () => resolve(audio())
          })
        : audio(),
  })
  const run = a.musicResources.download()
  for (let i = 0; i < 30 && (a.musicResources.state().cached < 2 || !late); i++) await flush()
  assert.equal(a.musicResources.state().cached, 2)
  await harness({ db }).musicResources.clear()
  late()
  await run
  assert.equal(db.stores.get('blobs').size, 0, '另页清理后旧传输不得写回')
  assert.equal(a.musicResources.state().cached, 0)
  assert.notEqual(a.musicResources.state().phase, 'complete')
})

test('存储自身AbortError不取消播放，读不可用直接网络回退且不先下载整曲', async () => {
  for (const failure of [
    new DOMException('IDB transaction aborted', 'AbortError'),
    new Error('denied'),
  ]) {
    const db = database()
    db.fail(failure)
    let calls = 0
    const h = harness({
      db,
      fetch: async () => {
        calls++
        return audio()
      },
    })
    assert.equal((await h.acquireMusicSource(tracks[0].url)).url, tracks[0].url)
    assert.equal(calls, 0, '已知缓存不可用时由媒体直接网络播放')
  }
})

test('下载完成后存储AbortError复用现有Blob，批量仍不能计入缓存', async () => {
  const db = database()
  let calls = 0
  const h = harness({
    db,
    fetch: async () => {
      calls++
      db.fail(new DOMException('IDB write aborted', 'AbortError'))
      return audio()
    },
  })
  const source = await h.acquireMusicSource(tracks[0].url)
  assert.match(source.url, /^blob:/)
  assert.equal(calls, 1)
  assert.equal(h.musicResources.state().cached, 0)
  await h.musicResources.download()
  assert.equal(h.musicResources.state().phase, 'error')
})

test('按需成功持久化即时发布轻量统计，失败不能虚增', async () => {
  const h = harness()
  const states = []
  h.musicResources.subscribe((s) => states.push(s))
  await h.acquireMusicSource(tracks[0].url)
  assert.equal(states.at(-1).cached, 1)
  assert.equal(states.at(-1).storedBytes, 3)
  h.db.reads.length = 0
  await h.musicResources.refresh()
  assert.ok(h.db.reads.every(([name]) => name !== 'blobs'))
})

test('批量最终快照拒绝此前已验证但后来丢失的Blob', async () => {
  const db = database()
  let late
  const h = harness({
    db,
    fetch: async (url) =>
      url === tracks[2].url
        ? new Promise((resolve) => {
            late = () => resolve(audio())
          })
        : audio(),
  })
  const run = h.musicResources.download()
  for (let i = 0; i < 30 && (h.musicResources.state().cached < 2 || !late); i++) await flush()
  assert.equal(h.musicResources.state().cached, 2)
  db.stores.get('blobs').delete(tracks[0].url)
  late()
  await run
  assert.equal(h.musicResources.state().phase, 'error')
  assert.equal(h.musicResources.state().cached, 2)
})

test('IDB事务异步AbortError可回退在线播放，不当作本模块主动取消', async () => {
  const db = database()
  db.failTransactions(new DOMException('IDB transaction aborted', 'AbortError'))
  let calls = 0
  const h = harness({
    db,
    fetch: async () => {
      calls++
      return audio()
    },
  })
  assert.equal((await h.acquireMusicSource(tracks[0].url)).url, tracks[0].url)
  assert.equal(calls, 0)
})

test('另页清理同时失效整个旧批量，后续未启动曲目不得借新epoch继续写回', async () => {
  const db = database()
  const late = []
  const calls = []
  const h = harness({
    db,
    fetch: async (url) => {
      calls.push(url)
      if (calls.length <= 2) return new Promise((resolve) => late.push(() => resolve(audio())))
      return audio()
    },
  })
  const run = h.musicResources.download()
  for (let i = 0; i < 30 && late.length < 2; i++) await flush()
  assert.equal(late.length, 2)
  await harness({ db }).musicResources.clear()
  late.forEach((finish) => finish())
  await run
  assert.equal(db.stores.get('blobs').size, 0, '旧worker余下曲目也不得写回')
  assert.equal(calls.length, 2, '已清理旧批量不再开始后续传输')
  assert.notEqual(h.musicResources.state().phase, 'complete')
})

test('按需请求在图片等待前固定epoch，本页或另页清理后放行不得回填', async () => {
  for (const local of [false, true]) {
    const db = database()
    let release
    const gate = new Promise((resolve) => {
      release = resolve
    })
    let calls = 0
    const a = harness({
      db,
      wait: () => gate,
      fetch: async () => {
        calls++
        return audio()
      },
    })
    const result = a.acquireMusicSource(tracks[0].url).then(
      (source) => ({ source }),
      (error) => ({ error })
    )
    await flush()
    await flush()
    await (local ? a : harness({ db })).musicResources.clear()
    release()
    const settled = await result
    assert.equal(db.stores.get('blobs').size, 0, '清理前发起的按需任务不可回填')
    assert.equal(settled.error?.name, 'AbortError')
    assert.equal(calls, 0, '过期的图片等待任务不再发起网络')
  }
})

test('跨页清理后的手选同曲使用新epoch传输，旧批量失败不得取消新播放', async () => {
  const db = database()
  const late = []
  const calls = []
  const a = harness({
    db,
    fetch: async (url) => {
      calls.push(url)
      return new Promise((resolve) => late.push(() => resolve(audio())))
    },
  })
  const batch = a.musicResources.download()
  for (let i = 0; i < 30 && late.length < 2; i++) await flush()
  assert.equal(late.length, 2)
  await harness({ db }).musicResources.clear()
  const selected = a.acquireMusicSource(tracks[0].url).then(
    (source) => ({ source }),
    (error) => ({ error })
  )
  for (let i = 0; i < 12 && late.length < 3; i++) await flush()
  late[0]()
  late[1]()
  await batch
  if (late[2]) late[2]()
  const result = await selected
  assert.match(result.source?.url ?? '', /^blob:/, '新用户手选不继承旧批量Abort')
  assert.equal(result.error, undefined)
  assert.equal(calls.filter((url) => url === tracks[0].url).length, 2)
  assert.equal(db.stores.get('blobs').size, 1)
  assert.equal(a.musicResources.state().cached, 1)
})
