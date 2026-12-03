import test from 'node:test'
import assert from 'node:assert/strict'
import { playerRows } from '../src/shell/panel.ts'

test('玩家列表只呈现服务端下发的角色与昵称，每个昵称一条', () => {
  const alpha = { nickname: '玩家_甲', character_name: '阿甲' }
  const beta = { nickname: 'Beta', character_name: '阿乙' }
  const message = {
    type: 'players',
    players: [
      alpha,
      { nickname: '', character_name: '' },
      { ...alpha, character_name: '重复角色' },
      beta,
    ],
  }
  assert.deepEqual(playerRows(message.players), [alpha, beta])
  assert.deepEqual(playerRows([]), [])
})
