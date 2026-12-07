// 房主（或被管理员指派的人）在启动页查看、重置选中世界的邀请码。服务端按房主或管理员校验，
// 这里只把结果画出来；成员名单留给后续阶段。
import { button, el } from 'town-shared/dom'
import { errorText } from 'town-shared/format'
import type { MapEntry } from 'town-shared/mapDocument'
import { request } from './api'
import { showOperationFeedback } from './operationFeedback'
import './account.css'

export function createInvitePanel() {
  const dialog = el('dialog', '', 'join-world')
  dialog.setAttribute('aria-labelledby', 'invite-title')
  const form = el('div', '', 'join-form')
  const title = el('h2', '邀请码')
  title.id = 'invite-title'
  const who = el('p', '', 'login-intro')
  const codeLine = el('p', '', 'invite-code')
  const code = el('code', '', 'admin-code')
  codeLine.append(code)
  const status = el('p', '', 'admin-status')
  status.setAttribute('role', 'status')
  const actions = el('div', '', 'join-actions')
  const reset = button('重置邀请码', () => void resetCode(), 'login-submit')
  const close = button('关闭', () => dialog.close(), 'join-cancel')
  actions.append(close, reset)
  form.append(title, who, codeLine, status, actions)
  dialog.append(form)
  document.body.append(dialog)

  let town: MapEntry | undefined

  async function load() {
    if (!town) return
    status.textContent = '正在取邀请码…'
    try {
      const { code: value } = await request<{ code: string }>(
        `/api/towns/${encodeURIComponent(town.id)}/invite`
      )
      code.textContent = value
    } catch (error) {
      showOperationFeedback(errorText(error), 'error')
    } finally {
      status.textContent = ''
    }
  }

  async function resetCode() {
    if (!town || reset.disabled) return
    if (!window.confirm(`重置“${town.name}”的邀请码？旧邀请码会立刻失效。`)) return
    reset.disabled = true
    status.textContent = '正在重置…'
    try {
      const { code: value } = await request<{ code: string }>(
        `/api/towns/${encodeURIComponent(town.id)}/invite/reset`,
        { method: 'POST', body: {} }
      )
      code.textContent = value
      showOperationFeedback('邀请码已重置，旧邀请码已经失效')
    } catch (error) {
      showOperationFeedback(errorText(error), 'error')
    } finally {
      status.textContent = ''
      reset.disabled = false
    }
  }

  return {
    open(next: MapEntry) {
      town = next
      code.textContent = ''
      who.textContent = `“${next.name}”的邀请码，发给想加入的玩家。`
      if (!dialog.open) dialog.showModal()
      void load()
    },
  }
}
