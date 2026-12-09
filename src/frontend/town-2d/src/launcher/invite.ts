// 房主（或被管理员指派的人）在启动页查看、重置选中世界的邀请码。服务端按房主或管理员校验，
// 这里只把结果画出来；成员名单留给后续阶段。
import { button, el } from 'town-shared/dom'
import { errorText } from 'town-shared/format'
import type { MapEntry } from 'town-shared/mapDocument'
import { request } from './api'
import './account.css'

let panelSerial = 0

export function createInvitePanel() {
  const dialog = el('dialog', '', 'join-world')
  const titleId = `invite-title-${++panelSerial}`
  dialog.setAttribute('aria-labelledby', titleId)
  const form = el('div', '', 'join-form')
  const title = el('h2', '邀请码')
  title.id = titleId
  const who = el('p', '', 'login-intro')
  const codeLine = el('p', '', 'invite-code')
  const code = el('input', '', 'invite-value')
  code.readOnly = true
  code.setAttribute('aria-label', '邀请码')
  codeLine.append(code)
  const status = el('p', '', 'admin-status')
  status.setAttribute('role', 'status')
  const actions = el('div', '', 'join-actions')
  const reset = button('重置邀请码', () => void resetCode(), 'login-submit')
  const copy = button('复制邀请码', () => copyCode(), 'login-submit')
  copy.disabled = true
  const close = button('关闭', () => dialog.close(), 'join-cancel')
  actions.append(close, copy, reset)
  form.append(title, who, codeLine, status, actions)
  dialog.append(form)
  document.body.append(dialog)

  let town: Pick<MapEntry, 'id' | 'name'> | undefined
  let revision = 0
  dialog.addEventListener('close', () => ++revision)

  async function copyCode() {
    if (copy.disabled || !code.value) return
    const current = revision
    const value = code.value
    try {
      if (navigator.clipboard?.writeText) await navigator.clipboard.writeText(value)
      else {
        // 局域网 HTTP 没有 Clipboard API，保留用户点击触发的原生复制路径。
        code.focus()
        code.select()
        if (!document.execCommand('copy')) throw new Error('自动复制不可用，请选中邀请码手动复制')
        copy.focus()
      }
      if (current === revision) status.textContent = '邀请码已复制'
    } catch (error) {
      if (current === revision) {
        code.focus()
        code.select()
        status.textContent = `自动复制失败，请手动复制选中的邀请码。${errorText(error)}`
      }
    }
  }

  async function load() {
    if (!town) return
    const current = ++revision
    copy.disabled = true
    reset.disabled = true
    status.textContent = '正在取邀请码…'
    try {
      const { code: value } = await request<{ code: string }>(
        `/api/towns/${encodeURIComponent(town.id)}/invite`
      )
      if (current !== revision) return
      code.value = value
      copy.disabled = false
      status.textContent = ''
    } catch (error) {
      if (current === revision) status.textContent = errorText(error)
    } finally {
      if (current === revision) {
        reset.disabled = false
      }
    }
  }

  async function resetCode() {
    if (!town || reset.disabled) return
    if (!window.confirm(`重置“${town.name}”的邀请码？旧邀请码会立刻失效。`)) return
    const current = ++revision
    reset.disabled = true
    copy.disabled = true
    status.textContent = '正在重置…'
    try {
      const { code: value } = await request<{ code: string }>(
        `/api/towns/${encodeURIComponent(town.id)}/invite/reset`,
        { method: 'POST', body: {} }
      )
      if (current !== revision) return
      code.value = value
      status.textContent = '邀请码已重置，旧邀请码已经失效'
    } catch (error) {
      if (current === revision) status.textContent = errorText(error)
    } finally {
      if (current === revision) {
        reset.disabled = false
        copy.disabled = !code.value
      }
    }
  }

  return {
    open(next: Pick<MapEntry, 'id' | 'name'>) {
      town = next
      code.value = ''
      who.textContent = `“${next.name}”的邀请码，发给想加入的玩家。`
      if (!dialog.open) dialog.showModal()
      void load()
    },
  }
}
