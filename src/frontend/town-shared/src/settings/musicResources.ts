import { button, el } from '../dom'
import { musicResources, type MusicResourceState } from '../audio/resourceCache'
import './musicResources.css'

function bytes(value: number): string {
  if (value < 1024) return `${value} B`
  if (value < 1024 * 1024) return `${(value / 1024).toFixed(1)} KiB`
  return `${(value / (1024 * 1024)).toFixed(1)} MiB`
}

/** 面板只订阅共享下载任务，关闭或重开设置不改变任务生命周期。 */
export function createMusicResources() {
  const section = el('section', '', 'set-music-resources')
  section.setAttribute('aria-label', '音乐资源')
  section.append(el('h3', '音乐资源', 'section-caption'))
  const summary = el('p')
  const progress = el('progress')
  progress.setAttribute('aria-label', '已缓存音乐曲目')
  const status = el('p', '', 'set-row-desc')
  status.setAttribute('role', 'status')
  status.setAttribute('aria-live', 'polite')
  const current = el('p', '', 'set-row-desc')
  const currentProgress = el('progress')
  currentProgress.setAttribute('aria-label', '当前音乐接收进度')
  const actions = el('div', '', 'set-music-actions')
  let clearing = false
  const download = button('下载全部音乐', () => {
    if (!clearing && musicResources.state().phase !== 'downloading') void musicResources.download()
  })
  const cancel = button('取消下载', () => musicResources.cancel())
  const clear = button('清理音乐缓存', () => {
    if (clearing) return
    clearing = true
    render(musicResources.state())
    void musicResources.clear().finally(() => {
      clearing = false
      render(musicResources.state())
    })
  })
  actions.append(download, cancel, clear)
  section.append(
    summary,
    progress,
    status,
    current,
    currentProgress,
    actions,
    el(
      'p',
      '仅点击下载才会保存全部音乐；取消保留已缓存曲目。清理仅影响本机音乐缓存。',
      'set-row-desc'
    )
  )
  const render = (state: MusicResourceState) => {
    const downloading = state.phase === 'downloading'
    const complete = state.phase === 'complete' && state.cached === state.total
    summary.textContent = `已缓存 ${state.cached} / ${state.total} 曲 · 占用 ${bytes(state.storedBytes)}`
    progress.max = Math.max(1, state.total)
    progress.value = state.cached
    status.textContent = clearing
      ? '正在清理音乐缓存'
      : state.error ||
        (downloading
          ? '正在下载音乐，完成保存后计入已缓存曲目'
          : complete
            ? '音乐资源已下载完成'
            : state.phase === 'cancelled'
              ? '下载已取消，已缓存曲目保留'
              : '音乐按需加载，可主动下载全部音乐')
    current.hidden = currentProgress.hidden = !downloading || !state.currentTitle || clearing
    current.textContent = state.currentTitle
      ? `${state.currentTitle}：已接收 ${bytes(state.receivedBytes)}${
          state.currentTotalBytes ? ` / ${bytes(state.currentTotalBytes)}` : ''
        }`
      : ''
    if (state.currentTotalBytes && state.currentTotalBytes > 0) {
      currentProgress.max = state.currentTotalBytes
      currentProgress.value = state.receivedBytes
    } else currentProgress.removeAttribute('value')
    download.textContent = state.phase === 'error' ? '重试下载' : '下载全部音乐'
    download.disabled = clearing || downloading || complete
    cancel.hidden = !downloading
    cancel.disabled = clearing || !downloading
    clear.disabled = clearing
  }
  let unsubscribe: (() => void) | undefined
  const connect = () => {
    unsubscribe ??= musicResources.subscribe(render)
  }
  connect()
  window.addEventListener('pagehide', () => {
    unsubscribe?.()
    unsubscribe = undefined
  })
  // bfcache 会保留这份面板；返回或重开时恢复同一份订阅，不重建下载任务。
  window.addEventListener('pageshow', connect)
  return {
    el: section,
    onShow() {
      connect()
      void musicResources.refresh()
    },
  }
}
