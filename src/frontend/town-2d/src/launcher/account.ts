// 账号：启动时问 /api/auth/me；没登录先出登录层（注册要管理员发的注册码），登录后右上角显示昵称、
// 管理员标记和管理后台入口。加入世界的入口也在这里，加入成功让选镇页刷新列表。
import { button, el, query } from 'town-shared/dom'
import { errorText } from 'town-shared/format'
import { pixelIcon } from 'town-shared/game/pixel'
import { createAdminConsole } from './admin'
import { request } from './api'
import { showOperationFeedback } from './operationFeedback'
import './account.css'

export interface Account {
  id: string
  nickname: string
  admin: boolean
}

/** 当前登录用户；未登录或请求失败返回 null。 */
export async function fetchAccount(): Promise<Account | null> {
  try {
    return await request<Account>('/api/auth/me')
  } catch {
    return null
  }
}

async function signIn(nickname: string, password: string): Promise<Account> {
  return request<Account>('/api/auth/login', {
    method: 'POST',
    body: { nickname, password },
  })
}

async function signUp(code: string, nickname: string, password: string): Promise<Account> {
  return request<Account>('/api/auth/register', {
    method: 'POST',
    body: { code, nickname, password },
  })
}

async function signOut() {
  await request('/api/auth/logout', { method: 'POST', body: {} })
}

type Callbacks = {
  /** 登录、注册、加入或重置世界之后刷新选镇列表；false 表示读取失败。 */
  refresh(account: Account, selectId?: string): Promise<void | boolean>
}

/** 登录层、右上角的账号与管理后台入口、加入世界。返回启动时问到的账号是否处理完。 */
export async function installAccount(callbacks: Callbacks): Promise<void> {
  const launcher = query(document, '.map-launcher')
  // 还没问清楚账号时先把选镇页藏起来，避免没登录时闪一下别人的世界列表
  launcher.classList.add('is-locked')
  const corner = query(document, '.launcher-corner')
  let account: Account | null = null
  const adminConsole = createAdminConsole(async () =>
    account ? callbacks.refresh(account) : false
  )

  // ---------- 右上角：昵称、管理员标记、管理后台、退出 ----------
  const chip = el('div', '', 'account-chip')
  chip.hidden = true
  const name = el('b', '', 'account-name')
  const badge = el('span', '管理员', 'account-badge')
  badge.hidden = true
  const adminButton = button('管理', () => account && adminConsole.open(account), 'account-action')
  adminButton.hidden = true
  const logout = button(
    '退出',
    () => {
      logout.disabled = true
      void signOut().finally(() => location.reload())
    },
    'account-action'
  )
  chip.append(name, badge, adminButton, logout)

  // ---------- 加入世界：输入邀请码 ----------
  const joinButton = button('加入世界', () => openJoin(), 'hud-button')
  joinButton.prepend(pixelIcon('door'))
  joinButton.hidden = true
  corner.prepend(joinButton)
  corner.prepend(chip)

  const joinDialog = el('dialog', '', 'join-world')
  joinDialog.setAttribute('aria-labelledby', 'join-world-title')
  const joinForm = el('form', '', 'join-form')
  const joinTitle = el('h2', '加入世界')
  joinTitle.id = 'join-world-title'
  const joinField = el('label', '', 'login-field')
  joinField.append(el('span', '邀请码'))
  const joinInput = el('input')
  joinInput.required = true
  joinInput.autocomplete = 'one-time-code'
  joinInput.placeholder = '向房主或管理员要一个邀请码'
  joinField.append(joinInput)
  const joinActions = el('div', '', 'join-actions')
  const joinSubmit = el('button', '加入', 'login-submit')
  joinSubmit.type = 'submit'
  const joinCancel = button('取消', () => joinDialog.close(), 'join-cancel')
  joinActions.append(joinCancel, joinSubmit)
  joinForm.append(joinTitle, joinField, joinActions)
  joinDialog.append(joinForm)
  document.body.append(joinDialog)
  joinForm.onsubmit = (event) => {
    event.preventDefault()
    if (!account || joinSubmit.disabled) return
    joinSubmit.disabled = true
    request<{ world_id: string }>('/api/worlds/join', {
      method: 'POST',
      body: { code: joinInput.value.trim() },
    })
      .then(async (result) => {
        joinDialog.close()
        joinInput.value = ''
        await callbacks.refresh(account!, result.world_id)
        showOperationFeedback('已加入世界')
      })
      .catch((error) => showOperationFeedback(errorText(error), 'error'))
      .finally(() => (joinSubmit.disabled = false))
  }

  function openJoin() {
    if (!joinDialog.open) joinDialog.showModal()
    joinInput.focus()
  }

  // ---------- 登录层：登录 / 注册 ----------
  const layer = el('div', '', 'login-layer')
  // 先藏着：已登录的人不该看到登录表单闪一下
  layer.hidden = true
  const card = el('form', '', 'login-card')
  const brand = el('h1', 'AI 小镇')
  const intro = el('p', '登录后可以看到你加入的小镇。', 'login-intro')
  const tabs = el('div', '', 'login-tabs')
  const loginTab = button('登录', () => setMode('login'))
  const registerTab = button('注册', () => setMode('register'))
  tabs.append(loginTab, registerTab)

  const nicknameField = el('label', '', 'login-field')
  nicknameField.append(el('span', '昵称'))
  const nickname = el('input')
  nickname.required = true
  nickname.minLength = 2
  nickname.maxLength = 16
  nickname.autocomplete = 'username'
  nicknameField.append(nickname)

  const codeField = el('label', '', 'login-field')
  codeField.append(el('span', '注册码'))
  const code = el('input')
  code.required = true
  code.autocomplete = 'one-time-code'
  codeField.append(code)

  const passwordField = el('label', '', 'login-field')
  passwordField.append(el('span', '口令'))
  const password = el('input')
  password.type = 'password'
  password.required = true
  password.minLength = 8
  password.maxLength = 64
  password.autocomplete = 'current-password'
  passwordField.append(password)

  const error = el('p', '', 'login-error')
  error.setAttribute('role', 'alert')
  const submit = el('button', '登录', 'login-submit')
  submit.type = 'submit'
  const note = el('p', '没有账号？向管理员要一个注册码。', 'login-note')
  card.append(brand, intro, tabs, nicknameField, codeField, passwordField, error, submit, note)
  layer.append(card)
  document.body.append(layer)

  let mode: 'login' | 'register' = 'login'
  function setMode(next: 'login' | 'register') {
    mode = next
    codeField.hidden = next === 'login'
    // 隐藏的注册码不能还占着 required，否则登录表单会被一个看不见的必填空拦下
    code.required = next === 'register'
    submit.textContent = next === 'login' ? '登录' : '注册并登录'
    password.autocomplete = next === 'login' ? 'current-password' : 'new-password'
    loginTab.setAttribute('aria-pressed', String(next === 'login'))
    registerTab.setAttribute('aria-pressed', String(next === 'register'))
    error.textContent = ''
  }
  setMode('login')

  function show(current: Account) {
    account = current
    launcher.classList.remove('is-locked')
    layer.hidden = true
    chip.hidden = false
    name.textContent = current.nickname
    name.title = current.nickname
    badge.hidden = !current.admin
    adminButton.hidden = !current.admin
    joinButton.hidden = false
  }

  card.onsubmit = (event) => {
    event.preventDefault()
    if (submit.disabled) return
    submit.disabled = true
    error.textContent = ''
    const action =
      mode === 'login'
        ? signIn(nickname.value.trim(), password.value)
        : signUp(code.value.trim(), nickname.value.trim(), password.value)
    action
      .then(async (current) => {
        password.value = ''
        code.value = ''
        show(current)
        await callbacks.refresh(current)
      })
      .catch((failure) => {
        error.textContent = errorText(failure)
        password.focus()
      })
      .finally(() => (submit.disabled = false))
  }

  const current = await fetchAccount()
  if (current) {
    show(current)
    await callbacks.refresh(current)
  } else {
    layer.hidden = false
    nickname.focus()
  }
}
