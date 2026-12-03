// 前端登录与列表过滤（T2.7）走真实 HTTP：没登录看不到世界列表，管理员生成注册码，
// 玩家注册、凭邀请码加入之后只看到自己加入的世界。页面里的表单和面板不在这里测。
import test from 'node:test'
import assert from 'node:assert/strict'
import fs from 'node:fs/promises'
import os from 'node:os'
import path from 'node:path'
import { TEST_ADMIN, startManager } from './support.mjs'

function cookieOf(response, name) {
  const cookies = response.headers.getSetCookie?.() ?? []
  return cookies
    .map((cookie) => cookie.split(';')[0])
    .find((cookie) => cookie.startsWith(name + '='))
    ?.slice(name.length + 1)
}

async function call(origin, route, { method = 'GET', body, cookie } = {}) {
  const response = await fetch(origin + route, {
    method,
    headers: {
      ...(cookie ? { cookie: `town_user=${cookie}` } : {}),
      ...(body === undefined ? {} : { 'content-type': 'application/json', 'x-town-client': '1' }),
    },
    body: body === undefined ? undefined : JSON.stringify(body),
  })
  return { status: response.status, data: await response.json(), response }
}

test('players log in to see only the worlds they joined', async () => {
  const root = await fs.mkdtemp(path.join(os.tmpdir(), 'town-accounts-'))
  let m
  try {
    m = await startManager(root, { maxRunning: 1 })
    // 没登录：世界列表被拒
    const anonymous = await call(m.origin, '/api/towns')
    assert.equal(anonymous.status, 401)
    assert.equal(anonymous.data.error, '请先登录')

    // 管理员登录后生成注册码
    const adminLogin = await call(m.origin, '/api/auth/login', {
      method: 'POST',
      body: { nickname: TEST_ADMIN.user, password: TEST_ADMIN.password },
    })
    assert.equal(adminLogin.status, 200)
    const admin = cookieOf(adminLogin.response, 'town_user')
    assert(admin)
    const made = await call(m.origin, '/api/admin/codes', {
      method: 'POST',
      body: {},
      cookie: admin,
    })
    assert.equal(made.status, 200)

    // 玩家凭注册码注册即登录
    const registered = await call(m.origin, '/api/auth/register', {
      method: 'POST',
      body: { code: made.data.code, nickname: 'xiaomei', password: 'player-pass-1' },
    })
    assert.equal(registered.status, 200)
    const player = cookieOf(registered.response, 'town_user')
    assert(player)
    assert.deepEqual((await call(m.origin, '/api/towns', { cookie: player })).data.towns, [])
    assert.equal((await call(m.origin, '/api/towns', { cookie: admin })).data.towns.length, 3)

    // 管理员给出世界邀请码，玩家加入后列表里只出现这一个世界
    const invite = await call(m.origin, '/api/towns/default-town/invite', { cookie: admin })
    assert.equal(invite.status, 200)
    const joined = await call(m.origin, '/api/worlds/join', {
      method: 'POST',
      body: { code: invite.data.code },
      cookie: player,
    })
    assert.equal(joined.status, 200)
    assert.equal(joined.data.world_id, 'default-town')
    const visible = (await call(m.origin, '/api/towns', { cookie: player })).data.towns
    assert.deepEqual(
      visible.map((town) => town.id),
      ['default-town']
    )
    // A 镇已由管理员打开，另一账号合法打开自己的 B 镇时也不能挤掉 A。
    await m.api('/spring-valley/open', {})
    const open = () =>
      call(m.origin, '/api/towns/default-town/open', { method: 'POST', cookie: player, body: {} })
    const full = await open()
    assert.equal(full.status, 409, '运行槽已满应明确拒绝新的冷启动')
    assert.equal((await m.api('')).towns.find((town) => town.id === 'spring-valley').running, true)
    assert.ok((await m.api('/spring-valley/open', {})).endpoint)
    await m.api('/spring-valley/close', {})
    assert.equal((await open()).status, 200)
    // 管理员指派房主后，房主在列表里看到 canManage，并能自己查看、重置邀请码
    const assigned = await call(m.origin, '/api/admin/towns/default-town/owner', {
      method: 'POST',
      body: { user_id: registered.data.id },
      cookie: admin,
    })
    assert.equal(assigned.status, 200)
    const owned = (await call(m.origin, '/api/towns', { cookie: player })).data.towns
    assert.equal(owned[0].owner, registered.data.id)
    assert.equal(owned[0].canManage, true)
    const ownerInvite = await call(m.origin, '/api/towns/default-town/invite', { cookie: player })
    assert.equal(ownerInvite.status, 200)
    assert(ownerInvite.data.code)
    const resetInvite = await call(m.origin, '/api/towns/default-town/invite/reset', {
      method: 'POST',
      body: {},
      cookie: player,
    })
    assert.equal(resetInvite.status, 200)
    assert.notEqual(resetInvite.data.code, ownerInvite.data.code)

    // 登出后列表重新被拒
    assert.equal(
      (await call(m.origin, '/api/auth/logout', { method: 'POST', body: {}, cookie: player }))
        .status,
      200
    )
    assert.equal((await call(m.origin, '/api/towns', { cookie: player })).status, 401)
  } finally {
    await m?.stop()
    await fs.rm(root, { recursive: true, force: true })
  }
})
