// 测试共用：仓库根目录、生成素材、Rust 校验入口、管理服务。不依赖 cwd。
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import fs from 'node:fs/promises'
import path from 'node:path'
import { spawn, spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'
import { generate } from '../mapgen/generate.mjs'
import { resolveWorldEndpoint } from '../../frontend/town-shared/src/endpoint.ts'
export const root = fileURLToPath(new URL('../../', import.meta.url))
export const read = (relative) => JSON.parse(readFileSync(path.join(root, relative), 'utf8'))
export const library = read('data/mapgen/templates.json')
export const contours = read('data/mapgen/contours.json')
export const definitions = read('data/props/core/definitions.json')
export const gen = (spec, options) => generate(spec, library, contours, definitions, options)
const binary = (name) =>
  path.join(
    process.env.CARGO_TARGET_DIR ?? path.join(root, 'target'),
    'debug',
    name + (process.platform === 'win32' ? '.exe' : '')
  )
// 用 Rust 的 town-map validate 校验一份地图，返回子进程结果。
export function townMap(document) {
  return spawnSync(binary('town-map'), ['validate'], {
    input: JSON.stringify(document),
    encoding: 'utf8',
    maxBuffer: 64 * 1024 * 1024,
    timeout: 60000,
    windowsHide: true,
  })
}
export function gate(document) {
  const r = townMap(document)
  assert.ifError(r.error)
  assert.equal(r.status, 0, r.stdout + r.stderr)
}
export function rejected(document) {
  const r = townMap(document)
  assert.notEqual(r.status, 0, r.stdout)
  return r.stdout
}

/** 测试管理员：startManager 默认用它登录，改夹具时各测试仍然以管理员身份调接口。 */
export const TEST_ADMIN = Object.freeze({ user: 'test-admin', password: 'test-admin-pass-1' })

/** 从响应里取某个 Set-Cookie 的值 */
function cookieOf(response, name) {
  const cookies = response.headers.getSetCookie?.() ?? []
  return cookies
    .map((cookie) => cookie.split(';')[0])
    .find((cookie) => cookie.startsWith(name + '='))
    ?.slice(name.length + 1)
}

/**
 * 起一个管理服务（crates/manager 的 town-manager，pnpm dev 和安装包里都是它）：数据目录 home，应用数据缺省
 * 是仓库本身（和 pnpm dev 一样），世界用固定回复模型。密钥先放一份空的，不把仓库里的密钥抄进临时目录。
 * 用 TEST_ADMIN 登录（TOWN_ADMIN_USER/TOWN_ADMIN_PASSWORD），api(路径, 请求体) 调 /api/towns 下的接口
 * 时带上 town_user；没给请求体是 GET；stop() 让它保存各世界后退出，返回退出码。
 */
export async function startManager(
  home,
  {
    app = root,
    web = path.join(root, 'frontend/town-2d/dist'),
    maxRunning,
    mock = true,
    managerBinary = binary('town-manager'),
    hostBinary = binary('host'),
  } = {}
) {
  await fs.mkdir(path.join(home, 'config'), { recursive: true })
  await fs
    .writeFile(path.join(home, 'config/credentials.json'), '{}', { flag: 'wx' })
    .catch((e) => {
      if (e.code !== 'EEXIST') throw e
    })
  const ready = path.join(home, 'manager-ready.json')
  await fs.rm(ready, { force: true })
  const child = spawn(
    managerBinary,
    [
      ...['--root', home, '--app', app, '--web', web, '--host-bin', hostBinary],
      '--port',
      '0',
      '--ready-file',
      ready,
      ...(maxRunning === undefined ? [] : ['--max-running', String(maxRunning)]),
      ...(mock ? ['--mock-llm'] : []),
      '--stop-on-stdin-close',
    ],
    {
      stdio: ['pipe', 'pipe', 'pipe'],
      windowsHide: true,
      env: {
        ...process.env,
        TOWN_ADMIN_USER: TEST_ADMIN.user,
        TOWN_ADMIN_PASSWORD: TEST_ADMIN.password,
      },
    }
  )
  let output = ''
  for (const stream of [child.stdout, child.stderr]) stream.on('data', (b) => (output += b))
  const exited = new Promise((resolve) => child.once('close', resolve))
  const deadline = Date.now() + 20000
  let port
  while (!port) {
    try {
      port = JSON.parse(await fs.readFile(ready, 'utf8')).port
    } catch (e) {
      if (e.code !== 'ENOENT') throw e
      if (child.exitCode !== null || Date.now() > deadline)
        throw Error(output || '管理服务没有就绪')
      await new Promise((r) => setTimeout(r, 30))
    }
  }
  const origin = `http://127.0.0.1:${port}`
  const response = await fetch(`${origin}/api/auth/login`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', 'x-town-client': '1' },
    body: JSON.stringify({ nickname: TEST_ADMIN.user, password: TEST_ADMIN.password }),
  })
  const data = await response.json().catch(() => ({}))
  if (!response.ok) throw Error(data.error ?? '测试管理员登录失败')
  const cookie = cookieOf(response, 'town_user')
  if (!cookie) throw Error('测试管理员登录没有拿到 town_user Cookie')
  async function api(route, body) {
    const r = await fetch(`${origin}/api/towns${route}`, {
      method: body === undefined ? 'GET' : 'POST',
      headers: {
        ...(cookie ? { cookie: `town_user=${cookie}` } : {}),
        ...(body === undefined ? {} : { 'content-type': 'application/json', 'x-town-client': '1' }),
      },
      body: body === undefined ? undefined : JSON.stringify(body),
    })
    const data = await r.json()
    if (!r.ok) throw Error(data.error)
    // Node 测试没有页面 origin；与实际前端共用单端口世界地址解析。
    if (typeof data.endpoint === 'string')
      data.endpoint = resolveWorldEndpoint(data.endpoint, origin)
    return data
  }
  return {
    origin,
    api,
    output: () => output,
    stop() {
      child.stdin.end()
      return exited
    },
  }
}

/** 和建镇页一样：地图在这边生成，交 /drafts 由管理服务校验成草稿 */
export async function draftTown(manager, spec) {
  const { document } = gen(spec)
  const draft = await manager.api('/drafts', { request_id: 'draft', document })
  return { document, draft }
}

/** 生成一座小镇并保存，返回保存回执（id、mapHash） */
export async function createTown(manager, spec) {
  const { draft } = await draftTown(manager, spec)
  return manager.api('/save', {
    draft_id: draft.id,
    expected_version: draft.version,
    request_id: 'save-' + draft.id,
  })
}

/** 管理员在这个世界里从角色库新建一个角色，返回绑定（resident_id、name 等）。
 *  玩家连接不能直接 join_resident，新建角色统一走管理服务。 */
export async function createCharacter(manager, townId, templateId) {
  const { templates } = await manager.api(`/${townId}/characters`)
  const template = templates.find((t) => t.template_id === templateId)
  assert.ok(template, `角色库里没有 ${templateId}`)
  const { binding } = await manager.api(`/${townId}/characters`, {
    template_id: template.template_id,
    template_version: template.version,
  })
  return binding
}

/** 连上世界、可选地发一条命令，等到第一条符合条件的消息就断开 */
export function worldQuery(endpoint, command, predicate, timeout = 5000) {
  return new Promise((resolve, reject) => {
    const ws = new WebSocket(endpoint)
    let done = false
    const finish = (error, value) => {
      if (done) return
      done = true
      clearTimeout(timer)
      ws.close()
      error ? reject(error) : resolve(value)
    }
    const timer = setTimeout(() => finish(Error('世界服务没有及时回应')), timeout)
    ws.onopen = () => {
      if (command) ws.send(JSON.stringify(command))
    }
    ws.onerror = () => finish(Error('无法连接世界服务'))
    ws.onmessage = (e) => {
      try {
        const m = JSON.parse(e.data)
        if (predicate(m)) finish(null, m)
      } catch {
        finish(Error('世界返回无效数据'))
      }
    }
    ws.onclose = () => {
      if (!done) finish(Error('世界连接已断开'))
    }
  })
}
