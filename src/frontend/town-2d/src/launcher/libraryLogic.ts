// 管理后台角色库编辑器的纯逻辑：新建与编辑的保存载荷、模型生成结果替换表单。
import type { ResidentTemplate, TemplateFields } from 'town-shared/protocol'

export interface LibraryEdit {
  template_id: string
  expected_version: number
}

export interface LibraryEditor {
  fields: TemplateFields
  /** 编辑已有模板时才有；新建为 null */
  editing: LibraryEdit | null
}

export interface LibrarySaveBody {
  template_id?: string
  expected_version?: number
  fields: TemplateFields
}

/** 从空白字段或一张已有模板起一个编辑器 */
export function libraryEditorFor(
  fields: TemplateFields,
  template?: ResidentTemplate
): LibraryEditor {
  return {
    fields,
    editing: template
      ? { template_id: template.template_id, expected_version: template.version }
      : null,
  }
}

/** 保存接口：新建不带模板编号，编辑必须带编号和当前版本 */
export function libraryEditorSave(editor: LibraryEditor): LibrarySaveBody {
  const fields = editor.fields
  return editor.editing
    ? {
        template_id: editor.editing.template_id,
        expected_version: editor.editing.expected_version,
        fields,
      }
    : { fields }
}

/** 模型生成成功：整份字段替换表单里的值，编辑目标不变 */
export function libraryEditorApply(editor: LibraryEditor, fields: TemplateFields): LibraryEditor {
  return { ...editor, fields }
}
