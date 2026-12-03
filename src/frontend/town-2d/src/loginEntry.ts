// 独立登录页：登录/注册两个页签，调用现有 /api/auth/login 与 /api/auth/register
// 成功后按 next 参数回到原页面；next 只接受以 / 开头且不以 // 开头的站内地址
import { el } from 'town-shared/dom'
import { errorText } from 'town-shared/format'
import './launcher/account.css'

/** 校验 next 参数：只接受以 / 开头且不以 // 开头的站内路径 */
export function safeNext(raw: string): string {
  if (raw.startsWith('/') && !raw.startsWith('//')) return raw
  return '/'
}

async function signIn(nickname: string, password: string): Promise<void> {
  const response = await fetch('/api/auth/login', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', 'X-Town-Client': '1' },
    body: JSON.stringify({ nickname, password }),
  })
  if (!response.ok) {
    const body = await response.json().catch(() => ({}))
    throw new Error(body.error ?? `HTTP ${response.status}`)
  }
}

async function signUp(code: string, nickname: string, password: string): Promise<void> {
  const response = await fetch('/api/auth/register', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', 'X-Town-Client': '1' },
    body: JSON.stringify({ code, nickname, password }),
  })
  if (!response.ok) {
    const body = await response.json().catch(() => ({}))
    throw new Error(body.error ?? `HTTP ${response.status}`)
  }
}

function main() {
  const next = safeNext(new URLSearchParams(location.search).get('next') ?? '')
  const layer = el('div', '', 'login-layer')
  const card = el('form', '', 'login-card')
  const brand = el('h1', 'AI 小镇')
  const intro = el('p', '登录后可以看到你加入的小镇。', 'login-intro')
  const tabs = el('div', '', 'login-tabs')
  const loginTab = el('button', '登录', 'login-tab')
  const registerTab = el('button', '注册', 'login-tab')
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
    code.required = next === 'register'
    submit.textContent = next === 'login' ? '登录' : '注册并登录'
    password.autocomplete = next === 'login' ? 'current-password' : 'new-password'
    loginTab.setAttribute('aria-pressed', String(next === 'login'))
    registerTab.setAttribute('aria-pressed', String(next === 'register'))
    error.textContent = ''
  }
  setMode('login')
  loginTab.onclick = () => setMode('login')
  registerTab.onclick = () => setMode('register')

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
      .then(() => {
        location.href = next
      })
      .catch((failure) => {
        error.textContent = errorText(failure)
        password.focus()
      })
      .finally(() => (submit.disabled = false))
  }

  nickname.focus()
}

if (typeof document !== 'undefined') main()