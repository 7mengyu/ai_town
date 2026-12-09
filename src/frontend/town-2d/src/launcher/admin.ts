// 管理后台（仅管理员）：用户与注册码、世界成员和邀请码。提交的改动都走 /api/admin
// 与 /api/towns 的管理接口，服务端独立校验管理员身份；这里只负责把结果画出来。
import { button, el } from 'town-shared/dom'
import { errorText } from 'town-shared/format'
import type { ResidentTemplate, TemplateFields } from 'town-shared/protocol'
import { EMPTY_FIELDS, templateForm, textarea } from 'town-shared/residents/form'
import { request } from './api'
import type { Account } from './account'
import {
  libraryEditorApply,
  libraryEditorFor,
  libraryEditorSave,
  type LibraryEditor,
} from './libraryLogic'
import { showOperationFeedback } from './operationFeedback'
import { createInvitePanel } from './invite'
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

interface LockEntry {
  ip: string
  failures: number
  locked_until: number
}

export function createAdminConsole(onWorldReset?: () => Promise<void | boolean>) {
  const invitePanel = createInvitePanel()
  const dialog = el('dialog', '', 'admin-console')
  dialog.setAttribute('aria-labelledby', 'admin-console-title')
  const head = el('header', '', 'admin-head')
  const title = el('h1', '管理后台')
  title.id = 'admin-console-title'
  const close = button('关闭', () => dialog.close(), 'admin-close')
  const status = el('p', '', 'admin-status')
  status.setAttribute('role', 'status')
  const refreshError = el('p', '', 'admin-status is-bad')
  refreshError.setAttribute('role', 'status')
  head.append(title, status, close)
  const body = el('div', '', 'admin-body')
  const usersSection = el('section', '', 'admin-section')
  const codesSection = el('section', '', 'admin-section')
  const worldsSection = el('section', '', 'admin-section')
  const librarySection = el('section', '', 'admin-section')
  const locksSection = el('section', '', 'admin-section')
  body.append(usersSection, codesSection, worldsSection, librarySection, locksSection)
  dialog.append(head, refreshError, body)
  document.body.append(dialog)

  let me = ''
  let users: UserEntry[] = []
  let codes: CodeEntry[] = []
  // 先发出的列表请求可能晚于删除返回，不能把已经删除的记录重新画出来。
  const deletedCodes = new Set<string>()
  const deletingCodes = new Set<string>()
  let towns: TownEntry[] = []
  let templates: ResidentTemplate[] = []
  let worldRows = new Map<string, ReturnType<typeof createWorldRow>>()
  let locks: LockEntry[] = []
  let loadRevision = 0

  async function load(revision: number) {
    const [userList, codeList, townList, libraryList, lockList] = await Promise.all([
      request<{ users: UserEntry[] }>('/api/admin/users'),
      request<{ codes: CodeEntry[] }>('/api/admin/codes'),
      request<{ towns: TownEntry[] }>('/api/towns'),
      request<{ templates: ResidentTemplate[] }>('/api/admin/library'),
      request<{ locks: LockEntry[] }>('/api/admin/locks'),
    ])
    if (revision !== loadRevision) return
    users = userList.users
    codes = codeList.codes.filter((code) => !deletedCodes.has(code.code))
    towns = townList.towns
    templates = libraryList.templates
    locks = lockList.locks
    render()
    await Promise.all([...worldRows.values()].map((world) => world.refresh()))
  }

  async function act(run: () => Promise<string>, reloadAfter = true) {
    status.textContent = '处理中…'
    try {
      showOperationFeedback(await run())
      if (reloadAfter) await reload()
    } catch (error) {
      showOperationFeedback(errorText(error), 'error')
    } finally {
      status.textContent = ''
    }
  }

  async function reload() {
    const revision = ++loadRevision
    try {
      await load(revision)
      if (revision === loadRevision) refreshError.textContent = ''
    } catch (error) {
      if (revision === loadRevision) {
        refreshError.textContent = `列表刷新失败，请关闭并重新打开管理后台重试。${errorText(error)}`
      }
    }
  }

  async function refreshWorlds() {
    // 重置之后的读取取代此前的后台列表请求，旧快照不能覆盖新世界状态。
    const revision = ++loadRevision
    const next = await request<{ towns: TownEntry[] }>('/api/towns')
    if (revision !== loadRevision) return false
    towns = next.towns
    renderWorlds()
    return true
  }

  function userName(id: string | null | undefined) {
    if (!id) return '未指派'
    return users.find((user) => user.id === id)?.nickname ?? id
  }

  function render() {
    renderUsers()
    renderCodes()
    renderWorlds()
    renderLibrary()
    renderLocks()
  }

  function renderUsers() {
    const create = el('form', '', 'admin-create')
    create.hidden = true
    const nicknameLabel = el('label', '昵称')
    const nickname = el('input')
    nickname.name = 'nickname'
    nickname.required = true
    nickname.minLength = 2
    nickname.maxLength = 16
    nickname.autocomplete = 'off'
    nickname.placeholder = '2-16 个字符，可用中文、字母、数字或下划线'
    nicknameLabel.append(nickname)
    const passwordLabel = el('label', '口令')
    const password = el('input')
    password.name = 'password'
    password.type = 'password'
    password.required = true
    password.minLength = 8
    password.maxLength = 64
    password.autocomplete = 'new-password'
    password.placeholder = '8-64 个字符'
    passwordLabel.append(password)
    const permissionLabel = el('label', '权限')
    const permission = el('select')
    permission.name = 'permission'
    permission.append(new Option('普通用户', 'player'), new Option('管理员', 'admin'))
    permissionLabel.append(permission)
    const save = el('button', '创建用户')
    save.type = 'submit'
    create.append(nicknameLabel, passwordLabel, permissionLabel, save)
    create.onsubmit = (event) => {
      event.preventDefault()
      if (save.disabled) return
      const name = nickname.value.trim()
      const admin = permission.value === 'admin'
      save.disabled = true
      void act(async () => {
        await request<UserEntry>('/api/admin/users', {
          method: 'POST',
          body: { nickname: name, password: password.value, admin },
        })
        create.reset()
        return `已创建${admin ? '管理员' : '用户'}“${name}”`
      }).finally(() => (save.disabled = false))
    }
    const createUser = button('新增用户', () => {
      create.hidden = !create.hidden
      if (!create.hidden) nickname.focus()
    })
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
                return user.admin
                  ? `已撤销“${user.nickname}”的管理员`
                  : `已授予“${user.nickname}”管理员`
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
    const createCode = button(
      '生成注册码',
      () =>
        void act(async () => {
          await request('/api/admin/codes', { method: 'POST', body: {} })
          return '注册码已生成'
        })
    )
    usersSection.replaceChildren(
      el('h2', '用户'),
      el('p', '昵称与口令登录。禁用会立刻踢下线；删除会清掉成员关系与房主身份。', 'admin-hint'),
      createUser,
      createCode,
      create,
      list
    )
  }

  function renderCodes() {
    const list = el('div', '', 'admin-list')
    for (const code of codes) {
      const row = el('div', '', 'admin-row')
      const codeText = el('code', code.code, 'admin-code')
      const used = code.used_by ? `已由 ${userName(code.used_by)} 使用` : '未使用'
      const remove = button('删除', () => {
        if (deletingCodes.has(code.code)) return
        deletingCodes.add(code.code)
        remove.disabled = true
        void act(async () => {
          await request(`/api/admin/codes/${encodeURIComponent(code.code)}`, {
            method: 'DELETE',
            body: {},
          })
          deletedCodes.add(code.code)
          codes = codes.filter((entry) => entry.code !== code.code)
          renderCodes()
          return '注册码已删除'
        }, false).finally(() => {
          deletingCodes.delete(code.code)
          if (!deletedCodes.has(code.code)) renderCodes()
        })
      })
      remove.disabled = deletingCodes.has(code.code)
      remove.setAttribute('aria-label', `删除注册码 ${code.code}`)
      row.append(codeText, el('span', used, 'admin-note'), remove)
      list.append(row)
    }
    codesSection.replaceChildren(
      el('h2', '注册码'),
      el(
        'p',
        '每个码只能用一次。未使用的码删除后立即失效，清理已使用记录不影响用户。',
        'admin-hint'
      ),
      list
    )
  }

  function renderWorlds() {
    const list = el('div', '', 'admin-list')
    const nextRows = new Map<string, ReturnType<typeof createWorldRow>>()
    for (const town of towns) {
      const world = worldRows.get(town.id) ?? createWorldRow(town)
      world.update(town)
      list.append(world.row)
      nextRows.set(town.id, world)
    }
    worldRows = nextRows
    worldsSection.replaceChildren(
      el('h2', '世界'),
      el('p', '展开成员可查看加入时间、指派房主或移出成员。玩家可通过邀请码加入。', 'admin-hint'),
      list
    )
  }

  function createWorldRow(town: TownEntry) {
    const id = encodeURIComponent(town.id)
    const membersPath = `/api/towns/${id}/members`
    const ownerPath = `/api/admin/towns/${id}/owner`
    let detail: MemberList | undefined
    let expanded = false
    let loading = false
    let busy = false
    let readRevision = 0
    let loadError: string | null = null
    let writeSuccess = ''
    let resetting = false
    let refreshingReset = false

    const row = el('div', '', 'admin-row admin-world')
    const name = el('b', town.name)
    const info = el('div', '', 'admin-who admin-actions')
    const toggle = button(
      '',
      () => {
        expanded = !expanded
        sync()
      },
      'admin-member-toggle'
    )
    const panel = el('div', '', 'admin-member-panel')
    panel.id = `admin-town-members-${id}`
    toggle.setAttribute('aria-controls', panel.id)
    info.append(name, el('span', town.id, 'admin-note'), toggle)

    const actions = el('div', '', 'admin-actions')
    const owner = el('select')
    owner.onchange = sync
    const assign = button('指派房主', () => assignOwner(owner.value || null))
    const invite = button('查看邀请码', () => {
      if (!busy) invitePanel.open(town)
    })
    const reset = button(
      '重置世界',
      () => {
        if (busy) return
        resetForm.hidden = !resetForm.hidden
        resetName.value = ''
        sync()
        if (!resetForm.hidden) resetName.focus()
      },
      'admin-danger'
    )
    actions.append(owner, assign, invite, reset)

    const resetForm = el('form', '', 'admin-world-reset')
    resetForm.hidden = true
    const resetHint = el(
      'p',
      '此操作不可撤销。清空所有村民及其行动、目标、记忆、对话和用量，回到第 1 天 07:00 并暂停。保留地图、模型配置、角色库、成员和房主；预制小镇需重新完成开局。',
      'admin-hint'
    )
    const resetLabel = el('label')
    const resetName = el('input')
    resetName.value = ''
    resetName.autocomplete = 'off'
    resetName.oninput = sync
    resetLabel.append(resetName)
    const resetActions = el('div', '', 'admin-actions')
    const resetCancel = button('取消', () => {
      if (busy) return
      resetForm.hidden = true
      resetName.value = ''
      reset.focus()
      sync()
    })
    const resetSubmit = el('button', '确认重置', 'admin-danger')
    resetSubmit.type = 'submit'
    const resetStatus = el('p', '', 'admin-reset-status')
    resetStatus.setAttribute('role', 'status')
    const retryResetRefresh = button('重试刷新', () => {
      if (!busy) void refreshAfterReset()
    })
    retryResetRefresh.hidden = true
    const resetResult = el('div', '', 'admin-reset-result')
    resetResult.hidden = true
    resetResult.append(resetStatus, retryResetRefresh)
    resetActions.append(resetCancel, resetSubmit)
    resetForm.append(resetHint, resetLabel, resetActions)
    resetForm.onsubmit = (event) => {
      event.preventDefault()
      if (busy || resetName.value.trim() !== town.name) return
      busy = true
      resetting = true
      resetResult.hidden = false
      retryResetRefresh.hidden = true
      resetStatus.textContent = '正在重置世界并保存，请稍候…'
      sync()
      void request(`/api/admin/towns/${id}/reset-world`, {
        method: 'POST',
        body: { town_name: resetName.value.trim() },
      })
        .then(async () => {
          resetForm.hidden = true
          resetName.value = ''
          resetting = false
          await refreshAfterReset()
        })
        .catch((error) => {
          resetStatus.textContent = `重置失败：${errorText(error)}`
          showOperationFeedback(errorText(error), 'error')
        })
        .finally(() => {
          resetting = false
          busy = false
          sync()
        })
    }

    async function refreshAfterReset() {
      busy = true
      refreshingReset = true
      retryResetRefresh.hidden = true
      resetStatus.textContent = `已重置“${town.name}”并暂停，正在刷新列表…`
      sync()
      const results = await Promise.allSettled([refreshWorlds(), onWorldReset?.()])
      const errors = results.flatMap((result, index) => {
        if (result.status === 'rejected') return [errorText(result.reason)]
        return result.value === false ? [index === 0 ? '后台世界列表未更新' : '选镇列表未更新'] : []
      })
      if (errors.length) {
        resetStatus.textContent = `已重置“${town.name}”并暂停，但列表刷新失败：${errors.join('；')}。可重试刷新，无需再次重置。`
        retryResetRefresh.hidden = false
        showOperationFeedback(resetStatus.textContent, 'error')
      } else {
        resetStatus.textContent = `已重置“${town.name}”并暂停，列表已刷新；请重新添加角色。`
        showOperationFeedback(resetStatus.textContent)
      }
      refreshingReset = false
      busy = false
      sync()
    }

    const notice = el('p', '', 'admin-status')
    notice.setAttribute('role', 'status')
    const retry = button('重试', () => {
      if (loading || busy) return
      if (document.activeElement === retry) toggle.focus()
      void refresh()
    })
    const retryActions = el('div', '', 'admin-actions')
    retryActions.append(retry)
    const members = el('ul', '', 'admin-member-list')
    const memberButtons: HTMLButtonElement[] = []
    panel.append(notice, retryActions, members)
    row.append(info, actions, resetForm, resetResult, panel)

    function sync() {
      const count =
        loadError !== null ? '成员加载失败' : detail ? `${detail.members.length} 人` : '加载中'
      toggle.textContent = `${expanded ? '收起' : '展开'}成员 · ${count}`
      toggle.setAttribute('aria-expanded', String(expanded))
      panel.hidden = !expanded

      const unavailable = busy || loadError !== null || !detail
      const controls = [owner, assign, ...memberButtons]
      if (unavailable && controls.some((control) => control === document.activeElement)) {
        toggle.focus()
      }
      for (const control of controls) control.disabled = unavailable
      assign.disabled = unavailable || (owner.value || null) === detail?.owner
      invite.disabled = busy
      reset.disabled = busy
      resetName.disabled = busy
      resetCancel.disabled = busy
      resetSubmit.disabled = busy || resetName.value.trim() !== town.name
      resetSubmit.textContent = resetting ? '正在重置…' : '确认重置'
      retryResetRefresh.disabled = refreshingReset
      row.setAttribute('aria-busy', String(busy))
      retry.disabled = loading || busy
      retryActions.hidden = loadError === null
      notice.classList.toggle('is-bad', loadError !== null)
      if (loadError !== null) {
        notice.textContent = `${writeSuccess ? `${writeSuccess}，` : ''}成员加载失败。${loadError}`
      } else if (loading) {
        notice.textContent = '正在加载成员…'
      } else if (busy) {
        notice.textContent = '正在处理…'
      } else {
        notice.textContent = detail?.members.length === 0 ? '暂无成员' : ''
      }
    }

    function update(nextTown: TownEntry) {
      town = nextTown
      name.textContent = town.name
      resetName.placeholder = `输入“${town.name}”确认`
      resetName.setAttribute('aria-label', `输入小镇名“${town.name}”确认重置世界`)
      owner.setAttribute('aria-label', `为${town.name}指派房主`)
      owner.replaceChildren(new Option('未指派', ''))
      for (const user of users) {
        if (!user.disabled || user.id === detail?.owner) {
          owner.append(new Option(user.nickname, user.id))
        }
      }
      if (detail?.owner && !users.some((user) => user.id === detail?.owner)) {
        owner.append(new Option(detail.owner, detail.owner))
      }
      owner.value = detail?.owner ?? ''

      if (memberButtons.some((control) => control === document.activeElement)) toggle.focus()
      memberButtons.length = 0
      members.replaceChildren()
      for (const entry of detail?.members ?? []) {
        const account = users.find((user) => user.id === entry.user)
        const nickname = account?.nickname ?? entry.user
        const isOwner = entry.user === detail?.owner
        const memberRow = el('li', '', 'admin-member-row')
        const who = el('div', '', 'admin-who')
        who.append(el('b', nickname), el('span', isOwner ? '房主' : '成员', 'ui-chip'))
        if (account?.admin) who.append(el('span', '管理员', 'ui-chip ok'))
        if (account?.disabled) who.append(el('span', '已禁用', 'ui-chip'))
        const joined = new Date(entry.joined_at * 1000)
        const localTime =
          Number.isFinite(entry.joined_at) && entry.joined_at > 0 && !Number.isNaN(joined.getTime())
            ? joined.toLocaleString('zh-CN')
            : '未知'
        who.append(el('span', `加入时间 ${localTime}`, 'admin-note'))

        const manage = el('div', '', 'admin-actions')
        if (!isOwner && account && !account.disabled) {
          const promote = button('设为房主', () => assignOwner(entry.user))
          promote.setAttribute('aria-label', `设为房主：${nickname}`)
          memberButtons.push(promote)
          manage.append(promote)
        }
        if (isOwner) manage.append(el('span', '请先转交房主', 'admin-note'))
        if (account?.admin) manage.append(el('span', '管理员拥有全服访问权限', 'admin-note'))
        if (!isOwner && !account?.admin) {
          const remove = button(
            '移出小镇',
            () => {
              void write(
                `${membersPath}/remove`,
                entry.user,
                `将“${nickname}”移出“${town.name}”？\n\n该玩家在这个小镇的连接将断开，账号与角色存档会保留。`,
                `已将“${nickname}”移出“${town.name}”`
              )
            },
            'admin-danger'
          )
          remove.setAttribute('aria-label', `移出小镇：${nickname}`)
          memberButtons.push(remove)
          manage.append(remove)
        }
        memberRow.append(who, manage)
        members.append(memberRow)
      }
      sync()
    }

    async function refresh(afterWrite = '') {
      if (busy && !afterWrite) return
      const revision = ++readRevision
      loading = true
      sync()
      try {
        const next = await request<MemberList>(membersPath)
        if (revision !== readRevision) return
        detail = next
        loadError = null
        writeSuccess = ''
        update(town)
      } catch (error) {
        if (revision !== readRevision) return
        loadError = errorText(error)
        if (afterWrite) writeSuccess = afterWrite
      } finally {
        if (revision === readRevision) {
          loading = false
          sync()
        }
      }
    }

    function assignOwner(userId: string | null) {
      if (userId === detail?.owner) return
      const nickname = userName(userId)
      const change = userId
        ? `将“${nickname}”设为“${town.name}”的房主？`
        : `撤销“${town.name}”的房主？`
      void write(
        ownerPath,
        userId,
        detail?.owner ? `${change}\n\n原房主将成为普通成员。` : change,
        userId ? `已指派“${nickname}”为“${town.name}”的房主` : `已撤销“${town.name}”的房主`
      )
    }

    async function write(path: string, userId: string | null, confirm: string, success: string) {
      if (!detail || loadError !== null || busy || !window.confirm(confirm)) return
      busy = true
      sync()
      try {
        await request(path, { method: 'POST', body: { user_id: userId } })
        // 写入后的读取取代在后台刷新时已发出的请求。
        await refresh(success)
        if (loadError !== null) {
          showOperationFeedback(`${success}，成员列表刷新失败，请重试。`, 'error')
        } else {
          showOperationFeedback(success)
        }
      } catch (error) {
        showOperationFeedback(errorText(error), 'error')
      } finally {
        busy = false
        sync()
      }
    }

    return {
      row,
      update,
      refresh,
      collapse() {
        if (!expanded) return
        expanded = false
        sync()
      },
    }
  }

  // ---------- 角色库：管理员维护全局模板，玩家从里面新建自己的角色 ----------
  const libraryEditor = el('dialog', '', 'admin-library-editor')
  const libraryForm = el('form', '', 'admin-library-form')
  const libraryEditorTitle = el('h2')
  const libraryBody = el('div', '', 'admin-library-body')
  const libraryStatus = el('p', '', 'admin-status')
  libraryStatus.setAttribute('role', 'status')
  const libraryFoot = el('div', '', 'admin-library-foot')
  const librarySave = button('保存', () => void saveLibrary(), 'primary')
  const libraryCancel = button('取消', () => libraryEditor.close())
  libraryFoot.append(libraryCancel, librarySave)
  const brief = textarea('', 2, '例如：一个爱钓鱼、话不多的老渔夫，早起晚归，喜欢在渔港待着')
  const generateStatus = el('span', '', 'dim')
  generateStatus.setAttribute('role', 'status')
  const generate = button('用模型生成', () => void generateLibrary(), 'primary')
  const aiRow = el('div', '', 'row')
  aiRow.append(generate, generateStatus)
  const ai = el('div', '', 'rv-ai')
  ai.append(
    el('strong', '用一句话描述这个人，让模型帮你填'),
    brief,
    aiRow,
    el('span', '调用一次模型；生成的内容只填进表单，保存前可以随意改。', 'dim')
  )
  const formHolder = el('div')
  libraryBody.append(ai, formHolder)
  libraryForm.append(libraryEditorTitle, libraryBody, libraryStatus, libraryFoot)
  libraryEditor.append(libraryForm)
  document.body.append(libraryEditor)
  let editor: LibraryEditor | null = null
  let editorForm: ReturnType<typeof templateForm> | null = null

  function setEditorStatus(text: string, bad = false) {
    libraryStatus.textContent = text
    libraryStatus.classList.toggle('is-bad', bad)
  }

  function openLibraryEditor(template?: ResidentTemplate) {
    editor = libraryEditorFor(template?.fields ?? EMPTY_FIELDS, template)
    editorForm = templateForm(editor.fields, () => {}, [])
    formHolder.replaceChildren(editorForm.form)
    libraryEditorTitle.textContent = template ? `编辑 ${template.fields.name}` : '新建角色'
    brief.value = ''
    generate.disabled = false
    generateStatus.className = 'dim'
    generateStatus.textContent = ''
    setEditorStatus('')
    if (!libraryEditor.open) libraryEditor.showModal()
    editorForm.focusName()
  }

  async function generateLibrary() {
    if (!editor || !editorForm) return
    const text = brief.value.trim()
    if (!text) {
      generateStatus.className = 'drop'
      generateStatus.textContent = '请先写一句话描述'
      return
    }
    generate.disabled = true
    generateStatus.className = 'dim'
    generateStatus.textContent = '正在生成，通常十几秒…'
    try {
      const result = await request<{ fields: TemplateFields }>('/api/admin/library/generate', {
        method: 'POST',
        body: { brief: text },
      })
      editor = libraryEditorApply(editor, result.fields)
      editorForm.fill(result.fields)
      showOperationFeedback('已填入表单，可以继续修改')
    } catch (error) {
      showOperationFeedback(`生成失败：${errorText(error)}`, 'error')
    } finally {
      generateStatus.textContent = ''
      generate.disabled = false
    }
  }

  async function saveLibrary() {
    if (!editor || !editorForm) return
    const fields = editorForm.collect()
    if (!fields.name) {
      setEditorStatus('姓名必填', true)
      editorForm.focusName()
      return
    }
    editor = { ...editor, fields }
    const wasEdit = !!editor.editing
    librarySave.disabled = true
    setEditorStatus('保存中…')
    try {
      await request<{ template: ResidentTemplate }>('/api/admin/library', {
        method: 'POST',
        body: libraryEditorSave(editor),
      })
      libraryEditor.close()
      showOperationFeedback(wasEdit ? '角色已保存' : '角色已新建')
      await reload()
    } catch (error) {
      showOperationFeedback(errorText(error), 'error')
    } finally {
      setEditorStatus('')
      librarySave.disabled = false
    }
  }

  function renderLibrary() {
    const list = el('div', '', 'admin-list')
    for (const template of templates) {
      const row = el('div', '', 'admin-row')
      const info = el('div', '', 'admin-who')
      info.append(
        el('b', template.fields.name),
        el('span', template.builtin ? '自带' : '自定义', 'ui-chip')
      )
      if (template.archived) info.append(el('span', '已归档', 'ui-chip'))
      info.append(el('span', `第 ${template.version} 版`, 'admin-note'))
      if (template.fields.intro) info.append(el('span', template.fields.intro, 'admin-note'))
      if (template.fields.tags.length)
        info.append(el('span', template.fields.tags.join(' · '), 'admin-note'))
      const actions = el('div', '', 'admin-actions')
      if (!template.builtin) actions.append(button('编辑', () => openLibraryEditor(template)))
      actions.append(
        button(template.archived ? '恢复' : '归档', () => {
          void act(async () => {
            await request(
              `/api/admin/library/${encodeURIComponent(template.template_id)}/archive`,
              {
                method: 'POST',
                body: { expected_version: template.version, archived: !template.archived },
              }
            )
            return template.archived
              ? `已恢复“${template.fields.name}”`
              : `已归档“${template.fields.name}”`
          })
        })
      )
      row.append(info, actions)
      list.append(row)
    }
    librarySection.replaceChildren(
      el('h2', '角色库'),
      el(
        'p',
        '玩家从角色库选择角色新建。自带角色只读，自定义角色可以编辑；归档后玩家不再能选。',
        'admin-hint'
      ),
      button('新建角色', () => openLibraryEditor(), 'primary'),
      list
    )
  }

  function formatLockTime(timestamp: number): string {
    if (!timestamp) return '-'
    const date = new Date(timestamp * 1000)
    return date.toLocaleString('zh-CN')
  }

  function renderLocks() {
    const list = el('div', '', 'admin-list')
    if (locks.length === 0) {
      list.append(el('p', '当前没有锁定的 IP。', 'admin-note'))
    } else {
      for (const lock of locks) {
        const row = el('div', '', 'admin-row')
        const info = el('div', '', 'admin-who')
        info.append(
          el('b', lock.ip),
          el('span', `失败 ${lock.failures} 次`, 'admin-note'),
          el('span', `锁定至 ${formatLockTime(lock.locked_until)}`, 'admin-note')
        )
        const actions = el('div', '', 'admin-actions')
        const unlockBtn = button('解锁', () => {
          void act(async () => {
            await request('/api/admin/locks/unlock', {
              method: 'POST',
              body: { ip: lock.ip },
            })
            return `已解锁 ${lock.ip}`
          })
        })
        actions.append(unlockBtn)
        row.append(info, actions)
        list.append(row)
      }
    }
    locksSection.replaceChildren(
      el('h2', '登录锁定'),
      el(
        'p',
        '同一 IP 连续登录失败 5 次会被锁定 99 天。管理员可在此查看并手动解锁。',
        'admin-hint'
      ),
      list
    )
  }

  return {
    open(account: Account) {
      me = account.id
      if (!dialog.open) {
        for (const world of worldRows.values()) world.collapse()
        dialog.showModal()
      }
      status.textContent = '正在加载…'
      void reload().finally(() => (status.textContent = ''))
    },
  }
}
