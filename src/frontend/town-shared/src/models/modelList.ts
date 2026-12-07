import type { ProviderConfig } from '../protocol'
import { button, el } from '../dom.ts'
import { errorText } from '../format.ts'

/** 所有应用壳和浏览器客户端都经同一份管理服务查询，密钥不回读到页面。 */
export async function fetchModelNames(provider: ProviderConfig, apiKey = ''): Promise<string[]> {
  const response = await fetch('/api/towns/models/list', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', 'X-Town-Client': '1' },
    body: JSON.stringify({ provider, ...(apiKey ? { api_key: apiKey } : {}) }),
    signal: AbortSignal.timeout(35000),
  })
  const result = await response.json()
  if (!response.ok) throw Error(result.error ?? `获取模型列表失败（${response.status}）`)
  if (
    !Array.isArray(result.models) ||
    !result.models.length ||
    !result.models.every((id: unknown) => typeof id === 'string' && id.trim())
  )
    throw Error('模型服务没有返回可用模型')
  return result.models
}

/** 加载期间清空候选；只恢复仍在服务目录中的已保存模型，不替玩家选择第一项。 */
export function createModelPicker(onChange: () => void = () => {}) {
  const root = el('div', '', 'model-picker')
  const select = el('select')
  select.setAttribute('aria-label', '可用模型')
  const status = el('p', '', 'hint')
  status.setAttribute('role', 'status')
  const refresh = button('获取模型列表', () => void load())
  const row = el('div', '', 'row')
  row.append(select, refresh)
  root.append(row, status)
  let generation = 0
  let target: ProviderConfig | null = null
  let key = ''
  let current = ''
  let desired = ''
  let available: string[] = []
  let loading = false
  let initialized = false
  let locked = false

  function controls() {
    select.disabled = locked || loading || !available.length
    refresh.disabled = locked || loading || !target
  }

  function reset(message = '先获取可用模型列表') {
    generation++
    available = []
    loading = false
    select.replaceChildren(new Option('请选择模型', ''))
    controls()
    refresh.textContent = '获取模型列表'
    status.textContent = message
  }

  async function load() {
    if (!target || locked) return
    desired = select.value || current
    reset('正在获取可用模型…')
    loading = true
    controls()
    const run = generation
    try {
      const models = await fetchModelNames(target, key)
      if (run !== generation) return
      const chosen = desired
      available = models
      select.replaceChildren(new Option('请选择模型', ''), ...models.map((id) => new Option(id)))
      select.value = models.includes(chosen) ? chosen : ''
      refresh.textContent = '刷新列表'
      status.textContent =
        chosen && !models.includes(chosen)
          ? `原模型 ${chosen} 已不在可用列表中，请重新选择。`
          : '请选择要使用的模型。'
    } catch (error) {
      if (run !== generation) return
      status.textContent = `获取模型列表失败：${errorText(error)}`
      refresh.textContent = '重试'
    } finally {
      if (run === generation) {
        loading = false
        controls()
      }
    }
  }
  select.onchange = onChange
  reset()
  return {
    el: root,
    select,
    load,
    lock(value: boolean) {
      locked = value
      controls()
    },
    get value() {
      return !loading && available.includes(select.value) ? select.value : ''
    },
    set(provider: ProviderConfig | null, selected = '', apiKey = '', autoLoad = true) {
      if (
        initialized &&
        JSON.stringify(target) === JSON.stringify(provider) &&
        current === selected &&
        key === apiKey
      ) {
        desired = selected
        select.value = available.includes(selected) ? selected : ''
        return
      }
      initialized = true
      target = provider
      key = apiKey
      current = selected
      reset(provider ? undefined : '请先配置 DeepSeek 模型服务。')
      if (provider && autoLoad) void load()
    },
  }
}
