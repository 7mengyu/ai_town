// 查询当前登录用户；未登录或请求失败返回 null。
export interface Account {
  id: string
  nickname: string
  admin: boolean
}

export async function fetchAccount(): Promise<Account | null> {
  try {
    const response = await fetch('/api/auth/me')
    if (!response.ok) return null
    return (await response.json()) as Account
  } catch {
    return null
  }
}