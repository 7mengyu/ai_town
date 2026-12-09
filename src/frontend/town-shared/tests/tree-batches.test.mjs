import test from 'node:test'
import assert from 'node:assert/strict'
import { createRequire } from 'node:module'
import { readFileSync } from 'node:fs'
import vm from 'node:vm'

const require = createRequire(new URL('../../town-2d/package.json', import.meta.url))
const THREE = require('three')
const ts = require('typescript')
function load(url) {
  const exports = {}
  vm.runInNewContext(
    ts.transpileModule(readFileSync(url, 'utf8'), {
      compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
    }).outputText,
    {
      exports,
      console,
      require(name) {
        if (name === 'three') return THREE
        if (name.startsWith('.')) return load(new URL(`${name}.ts`, url))
        throw Error(`Unexpected dependency: ${name}`)
      },
    }
  )
  return exports
}
const exports = load(new URL('../../town-2d/src/map/hd2d/standee.ts', import.meta.url))

test('树木批次在不同位置、尺寸及镜头转向后保持底边、树冠和包围盒正确', () => {
  const texture = new THREE.Texture({ width: 16, height: 32 })
  const tilt = { pitch: Math.PI / 6, yaw: 0, yawSin: 0, yawCos: 1 }
  const batch = exports.standeeBatch(
    texture,
    [
      { x: 100, y: 200, scale: 1 },
      { x: -80, y: 60, scale: 1.5 },
    ],
    tilt
  )
  assert.equal(batch.mesh.count, 2)
  const matrix = new THREE.Matrix4()
  batch.mesh.getMatrixAt(1, matrix)
  const foot = new THREE.Vector3(0, 0, 0).applyMatrix4(matrix)
  assert.ok(foot.distanceTo(new THREE.Vector3(-80, 0, 60)) < 0.001)
  const crown = new THREE.Vector3(0, 192, 0).applyMatrix4(matrix)
  assert.ok(crown.distanceTo(new THREE.Vector3(-80, 288 * Math.cos(Math.PI / 6), -84)) < 0.001)
  batch.setTilt({ ...tilt, yaw: Math.PI / 2, yawSin: 1, yawCos: 0 })
  batch.mesh.getMatrixAt(1, matrix)
  const rotated = new THREE.Vector3(0, 192, 0).applyMatrix4(matrix)
  assert.ok(rotated.distanceTo(new THREE.Vector3(-224, 288 * Math.cos(Math.PI / 6), 60)) < 0.001)
  assert.ok(batch.mesh.boundingBox.clone().expandByScalar(0.001).containsPoint(rotated))
  assert.ok(batch.mesh.customDepthMaterial)
  batch.mesh.dispose()
  batch.mesh.geometry.dispose()
  batch.mesh.material.dispose()
  texture.dispose()
})
