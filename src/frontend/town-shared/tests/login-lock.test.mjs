// T4.6 前端纯逻辑测试：登录页 next 参数校验
import test from 'node:test'
import assert from 'node:assert/strict'
import { safeNext } from '../../town-2d/src/loginEntry.ts'

test('safeNext 只接受以单个 / 开头、不包含 // 的站内路径', () => {
  // 正常站内路径
  assert.equal(safeNext('/'), '/')
  assert.equal(safeNext('/game.html'), '/game.html')
  assert.equal(safeNext('/index.html'), '/index.html')
  assert.equal(safeNext('/api/towns'), '/api/towns')

  // 双斜线协议伪装
  assert.equal(safeNext('//evil.com'), '/')
  assert.equal(safeNext('//evil.com/path'), '/')

  // 外链
  assert.equal(safeNext('http://evil.com'), '/')
  assert.equal(safeNext('https://evil.com'), '/')

  // 空字符串和相对路径
  assert.equal(safeNext(''), '/')
  assert.equal(safeNext('evil'), '/')
  assert.equal(safeNext('../config'), '/')
})