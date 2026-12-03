// 多人角色选择（T3.5）：可新建的角色过滤与排序、绑定状态、多人页判定。
import test from 'node:test'
import assert from 'node:assert/strict'
import { closeTown } from '../src/townApi.ts'
import { installFirstRun } from '../src/shell/firstRun.ts'
import {
  availableTemplates,
  characterView,
  isMultiplayerEndpoint,
} from '../src/characters/logic.ts'

const template = (template_id, name, extra = {}) => ({
  template_id,
  version: 1,
  name,
  intro: `${name}的介绍`,
  tags: [],
  appearance: { marker: 'dot', color: '#b4691e' },
  ...extra,
})

test('可新建的角色：跳过已加入、已归档和已收起的，按姓名再按编号排好', () => {
  const list = availableTemplates([
    template('tpl_c', '丙'),
    template('tpl_a', '甲'),
    template('tpl_b', '乙'),
    template('tpl_joined', '已在村中', { status: 'joined' }),
    template('tpl_old', '旧角色', { archived: true }),
    template('tpl_taken', '被占了', { joined: true }),
  ])
  assert.deepEqual(
    list.map((item) => item.template_id),
    ['tpl_c', 'tpl_b', 'tpl_a']
  )
})

test('绑定状态：活着的角色给控制操作，死亡后允许重新选择', () => {
  const binding = {
    resident_id: 'r1',
    template_id: 'tpl_a',
    name: '阿甲',
    created_at: 1,
  }
  const life = (id) => (id === 'r1' ? 'dead' : 'alive')

  assert.deepEqual(characterView(binding, { controlled: null }), {
    kind: 'bound',
    binding,
    controlled: false,
    action: 'possess',
  })
  assert.deepEqual(characterView(binding, { controlled: 'r1' }), {
    kind: 'bound',
    binding,
    controlled: true,
    action: 'release',
  })

  assert.deepEqual(characterView(null, { previous: binding, life }), {
    kind: 'unbound',
    notice: '角色已死亡，可以重新选择',
  })
  assert.deepEqual(characterView(null, { previous: binding, life: () => 'alive' }), {
    kind: 'unbound',
    notice: '',
  })
  assert.deepEqual(characterView(null, {}), { kind: 'unbound', notice: '' })
})

test('多人页判定：浏览器连接地址带 player 参数才算多人', () => {
  assert.equal(isMultiplayerEndpoint('ws://127.0.0.1:5001/?player=token'), true)
  assert.equal(isMultiplayerEndpoint('ws://127.0.0.1:5001/'), false)
  assert.equal(isMultiplayerEndpoint('ws://127.0.0.1:5001/?session=trusted'), false)
  assert.equal(isMultiplayerEndpoint(''), false)
})

test('房主和成员离开多人世界时都不会关闭共享进程，旧单机继续保存关闭', async (t) => {
  const calls = []
  t.mock.method(globalThis, 'fetch', async (url, init) => {
    calls.push([url, JSON.parse(init.body)])
    return Response.json({ ok: true })
  })
  for (const canManage of [true, false]) {
    await closeTown({ id: 'town', endpoint: 'ws://host/?player=t', canManage, lease: 'old' }, true)
  }
  assert.deepEqual(calls, [])
  await closeTown({ id: 'town', endpoint: 'ws://localhost', lease: 'solo' })
  assert.deepEqual(calls, [['/api/towns/town/close', { lease: 'solo' }]])
})

test('进入新镇时按权限和小镇类型选择开局入口', () => {
  for (const [multiplayer, canManage, prefab, consumed, opened] of [
    [true, false, false, true, []],
    [true, false, true, true, []],
    [true, true, false, false, []],
    [true, true, true, true, ['prefab']],
    [false, true, false, true, ['guide']],
  ]) {
    const calls = []
    let first
    installFirstRun(
      { state: () => ({ world_id: 'epoch' }), setFirstRun: (f) => (first = f) },
      (mode) => calls.push(mode),
      { multiplayer, canManage, prefab }
    )
    assert.equal(first(), consumed)
    first()
    assert.deepEqual(calls, opened)
  }
})
