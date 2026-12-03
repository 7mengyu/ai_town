// 游戏页用到的小镇接口：世界进程没了时重新打开（换新地址接着连），多人离开页面后继续运行。
import { isMultiplayerEndpoint } from './characters/logic.ts'
import type { MapEntry } from './mapDocument'

export class TownRequestError extends Error {
  readonly status: number

  constructor(status: number, message: string) {
    super(message)
    this.status = status
  }
}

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
  throw new TownRequestError(response.status, message)
}

/** 重新打开小镇：世界进程不在了，管理服务就从存档把它拉起来。返回新的连接地址和打开凭证。
 */
export function reopenTown(id: string) {
  return post<MapEntry>(id, 'open', {})
}

/** 离开多人页面时共享世界继续运行。旧单机按打开凭证保存并关闭。 */
export async function closeTown(entry: MapEntry, keepalive = false): Promise<void> {
  if (isMultiplayerEndpoint(entry.endpoint)) return
  await post(entry.id, 'close', { lease: entry.lease }, keepalive)
}
