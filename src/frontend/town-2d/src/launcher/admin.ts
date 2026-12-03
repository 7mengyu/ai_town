// 管理后台（仅管理员）：用户与注册码、世界的房主指派和邀请码。提交的改动都走 /api/admin
// 与 /api/towns 的管理接口，服务端独立校验管理员身份；这里只负责把结果画出来。
import { button, el } from 'town-shared/dom'
import { errorText } from 'town-shared/format'
import { request } from './api'
import type { Account } from './account'
import './account.css'

interface UserEntry {
  id: string
  nickname: string
  admin: boolean
  disabled: boolean
}

interface CodeEntry {
  code: string
  created_at: number
  used_by: string | null
}

interface TownEntry {
  id: string
  name: string
}

interface MemberList {
  owner: string | null
  members: { user: string; joined_at: number }[]
}

export function createAdminConsole() {
  const dialog = el('dialog', '', 'admin-console')
  dialog.setAttribute('aria-labelledby', 'admin-console-title')
  const head = el('header', '', 'admin-head')
  const title = el('h1', '管理后台')
  title.id = 'admin-console-title'
  const close = button('关闭', () => dialog.close(), 'admin-close')
  head.append(title, close)
  const body = el('div', '', 'admin-body')
  const status = el('p', '', 'admin-status')
  status.setAttribute('role', 'status')
  const usersSection = el('section', '', 'admin-section')
  const codesSection = el('section', '', 'admin-section')
  const worldsSection = el('section', '', 'admin-section')
  body.append(usersSection, codesSection, worldsSection, status)
  dialog.append(head, body)
  document.body.append(dialog)

  let me = ''
  let users: UserEntry[] = []
  let codes: CodeEntry[] = []
  let towns: TownEntry[] = []
  let details = new Map<string, MemberList | null>()

  function setStatus(text: string, bad = false) {
    status.textContent = text
    status.classList.toggle('is-bad', bad)
  }

  async function load() {
    const [userList, codeList, townList] = await Promise.all([
      request<{ users: UserEntry[] }>('/api/admin/users'),
      request<{ codes: CodeEntry[] }>('/api/admin/codes'),
      request<{ towns: TownEntry[] }>('/api/towns'),
    ])
    users = userList.users
    codes = codeList.codes
    towns = townList.towns
    const members = await Promise.all(
      towns.map((town) =>
        request<MemberList>(`/api/towns/${encodeURIComponent(town.id)}/members`).catch(() => null)
      )
    )
    details = new Map(towns.map((town, index) => [town.id, members[index] ?? null]))
    render()
  }

  async function act(run: () => Promise<string>) {
    setStatus('处理中…')
    try {
      const message = await run()
      await load()
      setStatus(message)
    } catch (error) {
      setStatus(errorText(error), true)
    }
  }

  function userName(id: string | null | undefined) {
    if (!id) return '未指派'
    return users.find((user) => user.id === id)?.nickname ?? id
  }

  function render() {
    renderUsers()
    renderCodes()
    renderWorlds()
  }

  function renderUsers() {
    const list = el('div', '', 'admin-list')
    for (const user of users) {
      const row = el('div', '', 'admin-row')
      const who = el('div', '', 'admin-who')
      who.append(el('b', user.nickname))
      if (user.id === me) who.append(el('span', '我', 'ui-chip'))
      if (user.admin) who.append(el('span', '管理员', 'ui-chip ok'))
      if (user.disabled) who.append(el('span', '已禁用', 'ui-chip'))
      const actions = el('div', '', 'admin-actions')

      const reset = el('form', '', 'admin-reset')
      reset.hidden = true
      const password = el('input')
      password.type = 'password'
      password.required = true
      password.minLength = 8
      password.maxLength = 64
      password.placeholder = '新口令（8-64 个字符）'
      password.setAttribute('aria-label', `为 ${user.nickname} 设置新口令`)
      const save = el('button', '保存口令')
      save.type = 'submit'
      reset.append(password, save)
      reset.onsubmit = (event) => {
        event.preventDefault()
        const value = password.value
        void act(async () => {
          await request(`/api/admin/users/${encodeURIComponent(user.id)}/password`, {
            method: 'POST',
            body: { password: value },
          })
          return `已重置“${user.nickname}”的口令`
        })
      }
      actions.append(button('重置口令', () => (reset.hidden = !reset.hidden)))

      if (user.id !== me) {
        actions.append(
          button(
            user.disabled ? '启用' : '禁用',
            () =>
              void act(async () => {
                await request(`/api/admin/users/${encodeURIComponent(user.id)}/disabled`, {
                  method: 'POST',
                  body: { disabled: !user.disabled },
                })
                return user.disabled ? `已启用“${user.nickname}”` : `已禁用“${user.nickname}”`
              })
          ),
          button(
            user.admin ? '撤销管理员' : '授予管理员',
            () =>
              void act(async () => {
                await request(`/api/admin/users/${encodeURIComponent(user.id)}/admin`, {
                  method: 'POST',
                  body: { admin: !user.admin },
                })
                return user.admin ? `已撤销“${user.nickname}”的管理员` : `已授予“${user.nickname}”管理员`
              })
          ),
          button(
            '删除',
            () => {
              if (
                !window.confirm(
                  `删除用户“${user.nickname}”？\n\n他的账号、登录会话、各世界的成员关系和房主身份都会清掉，世界本身保留。`
                )
              )
                return
              void act(async () => {
                await request(`/api/admin/users/${encodeURIComponent(user.id)}`, {
                  method: 'DELETE',
                  body: {},
                })
                return `已删除“${user.nickname}”`
              })
            },
            'admin-danger'
          )
        )
      }
      row.append(who, actions, reset)
      list.append(row)
    }
    const createCode = button('生成注册码', () =>
      void act(async () => {
        await request('/api/admin/codes', { method: 'POST', body: {} })
        return '注册码已生成'
      })
    )
    usersSection.replaceChildren(
      el('h2', '用户'),
      el('p', '昵称与口令登录。禁用会立刻踢下线；删除会清掉成员关系与房主身份。', 'admin-hint'),
      createCode,
      list
    )
  }

  function renderCodes() {
    const list = el('div', '', 'admin-list')
    for (const code of codes) {
      const row = el('div', '', 'admin-row')
      const codeText = el('code', code.code, 'admin-code')
      const used = code.used_by ? `已由 ${userName(code.used_by)} 使用` : '未使用'
      row.append(codeText, el('span', used, 'admin-note'))
      list.append(row)
    }
    codesSection.replaceChildren(
      el('h2', '注册码'),
      el('p', '每个码只能用一次。玩家注册页填昵称、口令和注册码。', 'admin-hint'),
      list
    )
  }

  function renderWorlds() {
    const list = el('div', '', 'admin-list')
    for (const town of towns) {
      const row = el('div', '', 'admin-row admin-world')
      const info = el('div', '', 'admin-who')
      const detail = details.get(town.id)
      info.append(el('b', town.name), el('span', town.id, 'admin-note'))
      info.append(el('span', `${detail?.members.length ?? 0} 名成员`, 'admin-note'))
      const actions = el('div', '', 'admin-actions')
      const owner = el('select')
      owner.setAttribute('aria-label', `为${town.name}指派房主`)
      owner.append(new Option('未指派', ''))
      for (const user of users) {
        if (user.disabled && user.id !== detail?.owner) continue
        owner.append(new Option(user.nickname, user.id, false, user.id === detail?.owner))
      }
      actions.append(
        owner,
        button('指派房主', () => {
          const userId = owner.value
          if (!userId) {
            setStatus('先选一个用户', true)
            return
          }
          void act(async () => {
            await request(`/api/admin/towns/${encodeURIComponent(town.id)}/owner`, {
              method: 'POST',
              body: { user_id: userId },
            })
            return `已指派“${userName(userId)}”为“${town.name}”的房主`
          })
        }),
        button('查看邀请码', () =>
          void act(async () => {
            const { code } = await request<{ code: string }>(
              `/api/towns/${encodeURIComponent(town.id)}/invite`
            )
            inviteText.textContent = `邀请码：${code}`
            inviteText.hidden = false
            return `“${town.name}”的邀请码已取出`
          })
        ),
        button('重置邀请码', () => {
          if (!window.confirm(`重置“${town.name}”的邀请码？旧邀请码会立刻失效。`)) return
          void act(async () => {
            const { code } = await request<{ code: string }>(
              `/api/towns/${encodeURIComponent(town.id)}/invite/reset`,
              { method: 'POST', body: {} }
            )
            return `“${town.name}”的新邀请码：${code}`
          })
        })
      )
      const inviteText = el('code', '', 'admin-code')
      inviteText.hidden = true
      row.append(info, actions, inviteText)
      list.append(row)
    }
    worldsSection.replaceChildren(
      el('h2', '世界'),
      el('p', '管理员看得到服务器上的全部世界，可指派房主、查看与重置邀请码。', 'admin-hint'),
      list
    )
  }

  return {
    open(account: Account) {
      me = account.id
      if (!dialog.open) dialog.showModal()
      setStatus('正在加载…')
      load().then(
        () => setStatus(''),
        (error) => setStatus(errorText(error), true)
      )
    },
  }
}
