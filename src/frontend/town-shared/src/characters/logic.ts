// 多人角色选择的纯逻辑：浏览器连接地址是否多人、玩家能新建哪些角色、绑定该显示什么操作。
import type { Appearance } from '../protocol'

/** 玩家面板里的一张角色库模板；后端只给可用的，前端仍按状态兜底过滤 */
export interface PlayerTemplate {
  template_id: string
  version: number
  name: string
  intro: string
  tags: string[]
  appearance: Appearance
  /** 兼容村民库卡片：已加入或已归档的不能拿来新建 */
  status?: 'available' | 'joined' | 'archived'
  joined?: boolean
  archived?: boolean
}

export interface CharacterBinding {
  resident_id: string
  template_id: string
  name: string
  created_at: number
}

export interface CharacterOptions {
  binding: CharacterBinding | null
  templates: PlayerTemplate[]
}

/** 管理服务给浏览器的世界地址在多人时带 ?player=<token>，单机没有 */
export function isMultiplayerEndpoint(endpoint: string): boolean {
  if (!endpoint) return false
  try {
    return !!new URL(endpoint).searchParams.get('player')
  } catch {
    return false
  }
}

/** 能拿来新建的角色：跳过归档、加入中和已有的，按姓名再按编号固定顺序 */
export function availableTemplates<T extends PlayerTemplate>(templates: readonly T[]): T[] {
  return templates
    .filter(
      (template) =>
        !template.archived &&
        !template.joined &&
        template.status !== 'joined' &&
        template.status !== 'archived'
    )
    .slice()
    .sort(
      (a, b) =>
        (a.name < b.name ? -1 : a.name > b.name ? 1 : 0) ||
        (a.template_id < b.template_id ? -1 : a.template_id > b.template_id ? 1 : 0)
    )
}

export type CharacterView =
  | {
      kind: 'bound'
      binding: CharacterBinding
      controlled: boolean
      action: 'possess' | 'release'
    }
  | { kind: 'unbound'; notice: string }

/**
 * 绑定状态：有绑定就能控制或交还；没有绑定时，只有名册说上次那个角色已死才提示可以重新选择。
 * 后端在角色死亡后已经释放绑定，previous 是面板上次看到的绑定。
 */
export function characterView(
  binding: CharacterBinding | null,
  options: {
    previous?: CharacterBinding | null
    life?: (id: string) => string | undefined
    controlled?: string | null
  } = {}
): CharacterView {
  if (binding) {
    const controlled = options.controlled === binding.resident_id
    return { kind: 'bound', binding, controlled, action: controlled ? 'release' : 'possess' }
  }
  const previous = options.previous
  const dead = !!previous && options.life?.(previous.resident_id) === 'dead'
  return { kind: 'unbound', notice: dead ? '角色已死亡，可以重新选择' : '' }
}
