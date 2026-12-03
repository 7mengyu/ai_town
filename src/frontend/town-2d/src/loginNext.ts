/** 校验 next 参数：只接受以 / 开头且不以 // 开头的站内路径 */
export function safeNext(raw: string): string {
  if (raw.startsWith('/') && !raw.startsWith('//')) return raw
  return '/'
}