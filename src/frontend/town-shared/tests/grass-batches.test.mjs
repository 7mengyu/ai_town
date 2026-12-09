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
      // 图集绘制不需要浏览器；实例矩阵、属性和包围体使用真实 Three。
      document: { createElement: () => ({ getContext: () => ({ fillRect() {} }) }) },
      require(name) {
        if (name === 'three') return THREE
        if (name === '../pixel/terrain') return { OPEN: {} }
        if (name === './weather') return { WIND: '' }
        if (name.startsWith('.')) return load(new URL(`${name}.ts`, url))
        throw Error(`Unexpected dependency: ${name}`)
      },
    }
  )
  return exports
}
const { Grass } = load(new URL('../../town-2d/src/map/hd2d/grass.ts', import.meta.url))
const tilt = { pitch: Math.PI / 6, yaw: 0 }
const theme = { ground: { grass: ['#000000'], tuft: '#ffffff', flowers: ['#ff0000'] } }
const counts = [5, 4, 3]
const tufts = counts.flatMap((n, chunk) =>
  Array.from({ length: n }, (_, i) => ({
    x: (chunk * 48 + 2 + i) * 6 - 600,
    y: (2 + i) * 6 - 600,
    variant: counts.slice(0, chunk).reduce((a, b) => a + b, 0) + i,
    scale: 0.8 + i * 0.1,
  }))
)
const phases = [
  0.5084455609321594, 0.5434351563453674, 0.48882922530174255, 0.5095613598823547,
  0.5686019659042358, 0.8735666275024414, 0.17318260669708252, 0.8757649064064026,
  0.9332162737846375, 0.15681150555610657, 0.46566537022590637, 0.6893612146377563,
]
function visibleVariants(grass) {
  return grass.group.children
    .flatMap((mesh) => [...mesh.geometry.getAttribute('aVariant').array.slice(0, mesh.count)])
    .sort((a, b) => a - b)
}

test('草批次合并相邻空间格子，保持每簇尺寸、根部、variant、phase和旧中档样本', () => {
  const grass = new Grass(tufts, theme, tilt)
  try {
    assert.equal(grass.group.children.length, 1)
    const matrix = new THREE.Matrix4()
    for (const mesh of grass.group.children) {
      for (let i = 0; i < mesh.count; i++) {
        const id = mesh.geometry.getAttribute('aVariant').getX(i)
        assert.equal(mesh.geometry.getAttribute('aPhase').getX(i), phases[id])
        mesh.getMatrixAt(i, matrix)
        const source = tufts[id]
        const foot = new THREE.Vector3().applyMatrix4(matrix)
        assert.ok(foot.distanceTo(new THREE.Vector3(source.x, 0, source.y)) < 0.001)
        const tip = new THREE.Vector3(0, 48, 0).applyMatrix4(matrix)
        assert.ok(
          tip.distanceTo(
            new THREE.Vector3(
              source.x,
              48 * source.scale * Math.cos(Math.PI / 6),
              source.y - 24 * source.scale
            )
          ) < 0.001
        )
      }
    }
    assert.deepEqual(visibleVariants(grass), [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11])
    grass.setDensity(0.5)
    // 旧 48 格、固定输入的实际样本；奇数格分别 round，不能对合并后的总数取一半。
    assert.deepEqual(visibleVariants(grass), [2, 3, 4, 5, 8, 9, 10])
    grass.setDensity(0.25)
    assert.deepEqual(visibleVariants(grass), [4, 8, 10])
    grass.setDensity(1)
    assert.equal(visibleVariants(grass).length, 12)
  } finally {
    grass.dispose()
  }
})

test('大范围草保持有界空间裁剪，批次数不超过100', () => {
  const field = Array.from({ length: 400 }, (_, i) => ({
    x: ((i % 20) * 48 + 3) * 6 - 600,
    y: (Math.floor(i / 20) * 48 + 3) * 6 - 600,
    variant: i % 12,
    scale: 1,
  }))
  const grass = new Grass(field, theme, tilt)
  try {
    assert.ok(grass.group.children.length <= 100)
    assert.ok(grass.group.children.length > 1)
    assert.equal(
      grass.group.children.reduce((sum, mesh) => sum + mesh.count, 0),
      400
    )
    const box = new THREE.Box3()
    for (const mesh of grass.group.children) {
      box.setFromObject(mesh)
      assert.ok(box.max.x - box.min.x < 1200)
      assert.ok(box.max.z - box.min.z < 1200)
    }
  } finally {
    grass.dispose()
  }
})

test('相同俯角方位不重复上传矩阵，转向及恢复密度后的完整包围体仍正确', () => {
  const grass = new Grass(tufts, theme, tilt)
  try {
    const versions = grass.group.children.map((m) => m.instanceMatrix.version)
    const bounds = grass.group.children.map((m) => m.boundingSphere.clone())
    let recomputed = 0
    for (const mesh of grass.group.children) {
      const compute = mesh.computeBoundingSphere.bind(mesh)
      mesh.computeBoundingSphere = () => {
        recomputed++
        compute()
      }
    }
    grass.setTilt({ ...tilt })
    assert.equal(recomputed, 0)
    assert.deepEqual(
      grass.group.children.map((m) => m.instanceMatrix.version),
      versions
    )
    assert.ok(grass.group.children.every((m, i) => m.boundingSphere.equals(bounds[i])))
    grass.setDensity(0.25)
    grass.setTilt({ pitch: Math.PI / 4, yaw: Math.PI / 2 })
    assert.equal(recomputed, grass.group.children.length)
    grass.setDensity(1)
    const matrix = new THREE.Matrix4()
    for (const mesh of grass.group.children) {
      assert.ok(mesh.instanceMatrix.version > versions[0])
      for (let i = 0; i < mesh.count; i++) {
        mesh.getMatrixAt(i, matrix)
        const id = mesh.geometry.getAttribute('aVariant').getX(i)
        const source = tufts[id]
        const tip = new THREE.Vector3(0, 48, 0).applyMatrix4(matrix)
        assert.ok(
          tip.distanceTo(
            new THREE.Vector3(
              source.x - (48 * source.scale) / Math.sqrt(2),
              (48 * source.scale) / Math.sqrt(2),
              source.y
            )
          ) < 0.001
        )
        assert.ok(
          mesh.boundingSphere.clone().expandByPoint(tip).radius - mesh.boundingSphere.radius < 0.001
        )
      }
    }
    grass.setScale(0.32)
    assert.equal(grass.group.visible, false)
    grass.setScale(0.33)
    assert.equal(grass.group.visible, true)
    grass.setDensity(0)
    grass.setScale(1)
    assert.equal(grass.group.visible, false)
  } finally {
    grass.dispose()
  }
})
