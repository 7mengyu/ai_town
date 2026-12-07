// 玩家角色面板（多人小镇）：从管理员角色库新建自己的角色，收回或交还控制。
// 只走管理服务的角色接口；不在这里发村民库、邀请等世界内管理命令。
import { $, button, el } from '../dom'
import { errorText } from '../format'
import { observationPage } from '../observationPage'
import { templateKey } from '../portraits'
import { marker } from '../residents/form'
import type { RosterFrame } from '../shell/panel'
import {
  availableTemplates,
  characterView,
  type CharacterBinding,
  type CharacterOptions,
  type PlayerTemplate,
} from './logic'

export interface CharactersDeps {
  town: string
  avatar: {
    possess(resident: string): Promise<boolean>
    release(): Promise<boolean>
    resident(): string | null
  }
  /** 打开整页面板时收起右栏的居民卡 */
  onOverlayOpen?: () => void
}

async function charactersRequest<T>(path: string, body?: unknown): Promise<T> {
  let response: Response
  try {
    response = await fetch(path, {
      method: body === undefined ? 'GET' : 'POST',
      headers:
        body === undefined ? {} : { 'Content-Type': 'application/json', 'X-Town-Client': '1' },
      ...(body === undefined ? {} : { body: JSON.stringify(body) }),
    })
  } catch {
    throw Error('连不上小镇服务，请检查连接后重试')
  }
  const data: { error?: string } | null = await response.json().catch(() => null)
  if (!response.ok) throw Error(data?.error ?? `小镇服务返回 ${response.status}`)
  if (!data) throw Error('小镇服务返回了无法解析的内容')
  return data as T
}

export function initCharactersPanel(deps: CharactersDeps) {
  const view = $('characters-view')
  const page = $('characters-page')
  const lifecycle = observationPage(view, $('obs-view'), () => void load(), null)
  $('characters-back').onclick = close
  let binding: CharacterBinding | null = null
  let previous: CharacterBinding | null = null
  let templates: PlayerTemplate[] = []
  let life = new Map<string, string | undefined>()
  let deadRefreshed: string | null = null
  let loading = false
  let loadFailed = false
  let opening = 0
  let busy = false
  let status = { text: '', bad: false }

  async function load() {
    if (loading || busy) return
    loading = true
    loadFailed = false
    status = { text: '读取角色中…', bad: false }
    render()
    try {
      const result = await charactersRequest<CharacterOptions>(
        `/api/towns/${encodeURIComponent(deps.town)}/characters`
      )
      binding = result.binding
      if (binding) previous = binding
      templates = availableTemplates(result.templates)
      status = { text: '', bad: false }
    } catch (error) {
      loadFailed = true
      status = { text: errorText(error), bad: true }
    } finally {
      loading = false
      render()
    }
  }

  async function create(template: PlayerTemplate) {
    if (busy) return
    const started = opening
    busy = true
    status = { text: '正在创建角色…', bad: false }
    render()
    try {
      const result = await charactersRequest<{ binding: CharacterBinding }>(
        `/api/towns/${encodeURIComponent(deps.town)}/characters`,
        { template_id: template.template_id, template_version: template.version }
      )
      binding = result.binding
      previous = result.binding
      deadRefreshed = null
      const controlled = await deps.avatar.possess(result.binding.resident_id)
      if (controlled) {
        status = { text: '', bad: false }
        if (opening === started) close()
        return
      }
      status = { text: '角色建好了，但没能收回控制；请点「收回角色」再试', bad: true }
    } catch (error) {
      status = { text: errorText(error), bad: true }
    } finally {
      busy = false
      render()
    }
  }

  async function control(action: 'possess' | 'release') {
    if (busy || !binding) return
    busy = true
    status = { text: action === 'release' ? '正在交还 AI…' : '正在收回角色…', bad: false }
    render()
    const ok =
      action === 'release'
        ? await deps.avatar.release()
        : await deps.avatar.possess(binding.resident_id)
    busy = false
    status = ok
      ? { text: '', bad: false }
      : {
          text: action === 'release' ? '没能交还 AI，请稍后重试' : '没能收回角色，请稍后重试',
          bad: true,
        }
    render()
  }

  function templateCard(template: PlayerTemplate) {
    const card = el('article', '', 'rv-card')
    const head = el('div', '', 'rv-head')
    head.append(
      marker(templateKey(template), template.appearance.marker),
      el('strong', template.name)
    )
    card.append(head, el('p', template.intro))
    if (template.tags.length) card.append(el('p', template.tags.join(' · '), 'dim'))
    const actions = el('div', '', 'row')
    const go = button('新建角色', () => void create(template), 'primary')
    go.disabled = busy || loading
    actions.append(go)
    card.append(actions)
    return card
  }

  function render() {
    const box = el('div', '', 'rv-library')
    if (status.text) {
      const line = el('p', status.text, `rv-notice${status.bad ? ' drop' : ''}`)
      line.setAttribute('role', 'status')
      box.append(line)
    }
    if (loadFailed) {
      box.append(button('重试', () => void load(), 'primary'))
      page.replaceChildren(box)
      return
    }
    const state = characterView(binding, {
      previous,
      life: (id) => life.get(id),
      controlled: deps.avatar.resident(),
    })
    if (state.kind === 'bound') {
      box.append(
        el('h2', `你的角色：${state.binding.name}`),
        el(
          'p',
          state.controlled
            ? '你正在控制这个角色；交还后 AI 会继续替他生活。'
            : '这个角色现在由 AI 控制，可以随时收回。',
          'dim'
        )
      )
      const actions = el('div', '', 'row')
      const action = button(
        state.controlled ? '交还 AI' : '收回角色',
        () => void control(state.action),
        'primary'
      )
      action.disabled = busy
      actions.append(action)
      box.append(actions)
      page.replaceChildren(box)
      return
    }
    if (state.notice) {
      const notice = el('p', state.notice, 'rv-notice')
      notice.setAttribute('role', 'status')
      box.append(notice)
    }
    box.append(
      el('p', '从角色库挑一个角色新建。每人只能有一个角色，角色死亡后可以重新选择。', 'dim')
    )
    if (!templates.length && !loading) {
      box.append(el('p', '角色库还没有可用的角色，请联系管理员添加。', 'dim'))
    } else {
      const cards = el('div', '', 'rv-cards')
      cards.append(...templates.map(templateCard))
      box.append(cards)
    }
    page.replaceChildren(box)
  }

  function close() {
    if (lifecycle.isOpen()) lifecycle.close()
  }

  const panel = {
    roster({ residents }: RosterFrame) {
      life = new Map(residents.map(({ member }) => [member.id, member.body?.life]))
      // 没有绑定时，死亡提示只在名册还标着 dead 时出现：名册更新后一起刷新
      if (!binding && previous && lifecycle.isOpen()) render()
      const known = binding ?? previous
      if (!lifecycle.isOpen() || !known || life.get(known.resident_id) !== 'dead') {
        deadRefreshed = null
        return
      }
      // 名册会继续报 dead：同一个角色只自动刷新一次，避免每个名册拍都请求
      if (deadRefreshed === known.resident_id) return
      deadRefreshed = known.resident_id
      void load()
    },
    onReset() {
      previous = binding
      binding = null
      life.clear()
      deadRefreshed = null
      if (lifecycle.isOpen()) void load()
    },
  }

  return {
    panel,
    open() {
      opening++
      deps.onOverlayOpen?.()
      lifecycle.open()
    },
    close,
    isOpen: lifecycle.isOpen,
  }
}
