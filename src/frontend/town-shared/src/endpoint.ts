/** 世界连接地址的解析：相对路径是管理服务经单端口网关返回的新形式，绝对 ws 地址保持兼容。 */

/** 相对世界地址拼成当前站点的 ws/wss；绝对地址原样返回。 */
export function resolveWorldEndpoint(endpoint: string, origin: string): string {
  if (!endpoint.startsWith('/')) return endpoint
  const page = new URL(origin)
  const scheme = page.protocol === 'https:' ? 'wss:' : 'ws:'
  return `${scheme}//${page.host}${endpoint}`
}

/** 地址里带 player 参数就是多人世界；相对地址用固定 base 解析。 */
export function isMultiplayerEndpoint(endpoint: string): boolean {
  if (!endpoint) return false
  try {
    return !!new URL(endpoint, 'http://localhost').searchParams.get('player')
  } catch {
    return false
  }
}
