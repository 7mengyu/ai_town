import test from 'node:test'
import assert from 'node:assert/strict'
import fs from 'node:fs/promises'
import os from 'node:os'
import path from 'node:path'
import { createCharacter, startManager, TEST_ADMIN, worldQuery } from './support.mjs'

test('管理员从列表重置世界：核对镇名和权限，保留地图与成员，清空角色绑定并保存暂停的新世界', async () => {
  const home = await fs.mkdtemp(path.join(os.tmpdir(), 'town-admin-reset-'))
  let manager
  try {
    manager = await startManager(home)
    const call = async (route, body, cookie) => {
      const response = await fetch(manager.origin + route, {
        method: body === undefined ? 'GET' : 'POST',
        headers: {
          ...(cookie ? { cookie } : {}),
          ...(body === undefined
            ? {}
            : { 'content-type': 'application/json', 'x-town-client': '1' }),
        },
        body: body === undefined ? undefined : JSON.stringify(body),
      })
      return { status: response.status, data: await response.json(), response }
    }
    const login = await call('/api/auth/login', {
      nickname: TEST_ADMIN.user,
      password: TEST_ADMIN.password,
    })
    const cookie = login.response.headers.getSetCookie()[0].split(';')[0]
    const towns = (await manager.api('')).towns
    const town = towns.find((town) => town.id === 'default-town')
    const route = `/api/admin/towns/${town.id}/reset-world`
    assert.equal((await call(route, { town_name: town.name })).status, 401)
    assert.equal((await call(route, { town_name: '错误镇名' }, cookie)).status, 400)
    assert.equal((await manager.api('')).towns.find((t) => t.id === town.id).running, false)
    const opened = await manager.api(`/${town.id}/open`, {})
    const settings = (
      await worldQuery(
        opened.endpoint,
        { type: 'get_world_settings' },
        (m) => m.type === 'world_settings'
      )
    ).state
    const setup = await worldQuery(
      opened.endpoint,
      {
        type: 'set_worldview',
        request_id: 'setup',
        world_id: settings.world_id,
        expected_revision: settings.revision,
        text: '一个用于验证管理重置的小镇。',
      },
      (m) => m.type === 'world_settings_saved'
    )
    assert.equal(setup.ok, true)
    const binding = await createCharacter(manager, town.id, 'builtin_mira')
    await call(`/api/admin/towns/${town.id}/owner`, { user_id: login.data.id }, cookie)
    await manager.api(`/${town.id}/invite`)
    const townDir = path.join(home, 'towns', town.id)
    const retained = ['map.json', 'members.json', 'invite.json']
    const originals = await Promise.all(
      retained.map((file) => fs.readFile(path.join(townDir, file)))
    )
    const config = await fs.readFile(path.join(home, 'config', 'credentials.json'))
    const before = JSON.parse(await fs.readFile(path.join(townDir, 'world.json')))
    assert.ok(binding.resident_id)
    const createdPlayer = await call(
      '/api/admin/users',
      { nickname: 'reset_player', password: 'reset-player-pass', admin: false },
      cookie
    )
    assert.equal(createdPlayer.status, 200, JSON.stringify(createdPlayer.data))
    const player = await call('/api/auth/login', {
      nickname: 'reset_player',
      password: 'reset-player-pass',
    })
    assert.equal(player.status, 200, JSON.stringify(player.data))
    const playerCookie = player.response.headers.getSetCookie()[0].split(';')[0]
    const beforeDenied = await fs.readFile(path.join(townDir, 'world.json'))
    assert.equal((await call(route, { town_name: town.name }, playerCookie)).status, 403)
    assert.deepEqual(await fs.readFile(path.join(townDir, 'world.json')), beforeDenied)
    const charactersBefore = await fs.readFile(path.join(townDir, 'characters.json'))
    await fs.mkdir(path.join(townDir, 'characters.json.tmp'))
    try {
      const blocked = await call(route, { town_name: town.name }, cookie)
      assert.notEqual(blocked.status, 200)
      assert.deepEqual(await fs.readFile(path.join(townDir, 'characters.json')), charactersBefore)
      const unchanged = await worldQuery(
        opened.endpoint,
        { type: 'get_population' },
        (m) => m.type === 'population'
      )
      assert.equal(unchanged.population.residents.length, 1)
      assert.equal(unchanged.population.world_id, before.population.world_id)
    } finally {
      await fs.rmdir(path.join(townDir, 'characters.json.tmp'))
    }
    // 阻断原子存盘的临时文件，确认 host 回滚时管理服务不会清掉角色绑定。
    await fs.mkdir(path.join(townDir, 'world.json.tmp'))
    try {
      const failed = await call(route, { town_name: town.name }, cookie)
      assert.equal(failed.status, 400, JSON.stringify(failed.data))
      assert.match(failed.data.error, /重置未生效|保存失败/)
      assert.deepEqual(await fs.readFile(path.join(townDir, 'characters.json')), charactersBefore)
      const unchanged = await worldQuery(
        opened.endpoint,
        { type: 'get_population' },
        (m) => m.type === 'population'
      )
      assert.equal(unchanged.population.residents.length, 1)
      assert.equal(unchanged.population.world_id, before.population.world_id)
    } finally {
      await fs.rmdir(path.join(townDir, 'world.json.tmp'))
    }
    const reset = await call(route, { town_name: town.name }, cookie)
    assert.equal(reset.status, 200, JSON.stringify(reset.data))
    const population = await worldQuery(
      opened.endpoint,
      { type: 'get_population' },
      (m) => m.type === 'population'
    )
    assert.equal(population.population.residents.length, 0)
    assert.notEqual(population.population.world_id, before.population.world_id)
    assert.deepEqual(
      JSON.parse(await fs.readFile(path.join(townDir, 'characters.json'))).characters,
      []
    )
    const saved = JSON.parse(await fs.readFile(path.join(townDir, 'world.json')))
    assert.equal(saved.speed, 0)
    assert.equal(saved.world.minutes, 420)
    assert.deepEqual(await fs.readFile(path.join(home, 'config', 'credentials.json')), config)
    for (const [index, file] of retained.entries())
      assert.deepEqual(await fs.readFile(path.join(townDir, file)), originals[index])
    await manager.api(`/${town.id}/close`, {})
    const secondReset = await call(route, { town_name: town.name }, cookie)
    assert.equal(secondReset.status, 200, JSON.stringify(secondReset.data))
    assert.equal((await manager.api('')).towns.find((t) => t.id === town.id).running, false)
  } finally {
    await manager?.stop()
    await fs.rm(home, { recursive: true, force: true })
  }
})
