// 名册成员的控制归属。阶段 1 的 controlled_by 是 host 的连接标识（如 c12），前端认不出
// 哪个是自己：本页控制着的角色（avatar_state 的 actor.id）就是自己，其余都是别人。
export type MemberClaim = 'ai' | 'mine' | 'other'

/** 这个成员由谁控制：无人控制是 AI 居民；controlled_by 有值时按本页当前控制的目标分辨 */
export function memberClaim(
  member: { id: string; controlled_by?: string },
  mine: string | null
): MemberClaim {
  if (!member.controlled_by) return 'ai'
  return member.id === mine ? 'mine' : 'other'
}

/** 头像条与近况卡上控制归属的短说法；AI 居民为空 */
export function claimWord(claim: MemberClaim): string {
  return claim === 'mine' ? '你控制中' : claim === 'other' ? '其他玩家控制中' : ''
}
