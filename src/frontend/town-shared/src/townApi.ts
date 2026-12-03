// 游戏页用到的小镇接口：世界进程没了时重新打开（换新地址接着连），离开时保存并关闭。
import { isMultiplayerEndpoint } from './characters/logic.ts'
import type { MapEntry } from './mapDocument'

/** 自动重开时发现这个小镇是被另一个页面进的小镇挤掉的：不抢回来，由玩家决定回不回来 */
export class TownDisplaced extends Error {}

async function post<T>(id: string, action: string, body: unknown, keepalive = false): Promise<T> {
  const response = await fetch(`/api/towns/${encodeURIComponent(id)}/${action}`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', 'X-Town-Client': '1' },
    body: JSON.stringify(body),
    keepalive,
  })
  const data = await response.json().catch(() => null)
  if (response.ok) return data as T
  const message = data?.error ?? `小镇服务返回 ${response.status}`
  throw response.status === 409 && action === 'open' ? new TownDisplaced(message) : Error(message)
}

/** 重新打开小镇：世界进程不在了，管理服务就从存档把它拉起来。返回新的连接地址和打开凭证。
 *  automatic 是断线后自动重开：被另一个页面进的小镇挤掉时不抢回来，抛 TownDisplaced */
export function reopenTown(id: string, automatic = true) {
  return post<MapEntry>(id, 'open', { automatic })
}

/** 离开多人页面时共享世界继续运行。旧单机按打开凭证保存并关闭。 */
export async function closeTown(entry: MapEntry, keepalive = false): Promise<void> {
  if (isMultiplayerEndpoint(entry.endpoint)) return
  await post(entry.id, 'close', { lease: entry.lease }, keepalive)
}
