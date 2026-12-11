import type { EssentialResourceProgress } from 'town-shared/resources/essential'
import './resourceLoading.css'

/** 复用入口原有加载层；每次选图拥有自己的 signal，旧回调不能改新一轮提示。 */
export function resourceLoadingView(host: HTMLElement, signal: AbortSignal) {
  const label = document.createElement('span')
  const bar = document.createElement('progress')
  const warning = document.createElement('small')
  host.setAttribute('aria-live', 'polite')
  bar.setAttribute('aria-label', '必要资源准备进度')
  bar.className = 'essential-resource-progress'
  warning.className = 'essential-resource-warning'
  host.replaceChildren(label, bar, warning)
  const progress = ({ done, total, failed }: EssentialResourceProgress) => {
    if (signal.aborted) return
    bar.max = Math.max(1, total)
    bar.value = done
    bar.hidden = done === total && total > 0
    label.textContent =
      done === total && total > 0 ? '正在准备地图' : `正在准备必要资源（${done}/${total}）`
    warning.textContent = failed ? '部分图片未能加载，继续使用原有图形' : ''
    warning.hidden = !failed
  }
  progress({ done: 0, total: 0, failed: 0 })
  return { progress }
}
