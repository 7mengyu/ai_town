// 世界地址解析（单端口网关）：管理服务返回相对路径时拼成当前站点的 ws/wss，绝对地址保持原样。
import test from 'node:test'
import assert from 'node:assert/strict'
import { resolveWorldEndpoint, isMultiplayerEndpoint } from '../src/endpoint.ts'

test('相对世界地址拼成当前站点的 ws', () => {
  assert.equal(
    resolveWorldEndpoint('/world/town-a?player=t', 'http://8.138.85.19:63000'),
    'ws://8.138.85.19:63000/world/town-a?player=t'
  )
})

test('https 页面用 wss', () => {
  assert.equal(
    resolveWorldEndpoint('/world/town-a?player=t', 'https://town.example.com'),
    'wss://town.example.com/world/town-a?player=t'
  )
})

test('绝对 ws 地址保持原样', () => {
  assert.equal(
    resolveWorldEndpoint('ws://127.0.0.1:8787/?player=t', 'http://127.0.0.1:5174'),
    'ws://127.0.0.1:8787/?player=t'
  )
})

test('相对和绝对地址都能识别多人世界', () => {
  assert.equal(isMultiplayerEndpoint('/world/town-a?player=t'), true)
  assert.equal(isMultiplayerEndpoint('ws://host:8787/?player=t'), true)
  assert.equal(isMultiplayerEndpoint('/world/town-a'), false)
  assert.equal(isMultiplayerEndpoint(''), false)
})
