// 管理后台角色库（T3.5）：新建与编辑的保存载荷、模型生成结果替换表单。
import test from 'node:test'
import assert from 'node:assert/strict'
import {
  libraryEditorApply,
  libraryEditorFor,
  libraryEditorSave,
} from '../../town-2d/src/launcher/libraryLogic.ts'

const fields = (name) => ({
  name,
  age: '',
  gender: '',
  intro: '',
  tags: [],
  personality: '',
  speech: '',
  background: '',
  drives: '',
  interests: '',
  occupation: '',
  appearance: { marker: 'dot', color: '#b4691e' },
})

const template = {
  template_id: 'tpl_custom',
  version: 4,
  builtin: false,
  archived: false,
  fields: fields('旧名字'),
}

test('新建角色不带模板编号，编辑带上编号和当前版本', () => {
  const created = libraryEditorFor(fields('新角色'))
  assert.deepEqual(libraryEditorSave(created), { fields: fields('新角色') })

  const edited = libraryEditorFor(template.fields, template)
  assert.deepEqual(libraryEditorSave(edited), {
    template_id: 'tpl_custom',
    expected_version: 4,
    fields: fields('旧名字'),
  })
})

test('模型生成的字段替换表单，不保留旧值', () => {
  const before = libraryEditorFor(fields('旧角色'), template)
  const generated = fields('生成的角色')
  generated.tags = ['安静']
  const after = libraryEditorApply(before, generated)
  assert.deepEqual(after.fields, generated)
  assert.deepEqual(after.editing, before.editing)
  assert.deepEqual(libraryEditorSave(after), {
    template_id: 'tpl_custom',
    expected_version: 4,
    fields: generated,
  })
})
