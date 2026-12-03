// 本页扮演的玩家标识：URL 参数 player 指定（多控制者用），缺省 local 保持单机兼容。
// 同一世界的不同玩家各自恢复各自的租约，互不共用。
export function currentPlayerId(search: string): string {
  const id = new URLSearchParams(search).get('player')?.trim()
  return id || 'local'
}
