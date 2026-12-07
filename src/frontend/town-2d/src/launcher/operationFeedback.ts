import { el } from 'town-shared/dom'
import './account.css'

const feedback = el('p', '', 'operation-feedback')
feedback.setAttribute('role', 'status')
if (typeof feedback.showPopover === 'function') feedback.popover = 'manual'
let hideTimer: ReturnType<typeof setTimeout> | undefined

function placeFeedback() {
  // 挂在当前模态框内，通知可被读屏访问；popover 则让它盖过模态框且不随内容滚动。
  const modal =
    document.activeElement?.closest('dialog[open]:modal') ??
    [...document.querySelectorAll('dialog[open]:modal')].at(-1)
  const host = modal ?? document.body
  if (feedback.parentElement !== host) {
    feedback.parentElement?.removeEventListener('close', followClosedDialog)
    host.append(feedback)
    modal?.addEventListener('close', followClosedDialog)
  }
  feedback.showPopover?.()
}

function followClosedDialog() {
  if (!feedback.hidden) placeFeedback()
}

export function showOperationFeedback(message: string, tone: 'success' | 'error' = 'success') {
  feedback.dataset.tone = tone
  feedback.hidden = false
  placeFeedback()
  feedback.textContent = message

  clearTimeout(hideTimer)
  hideTimer = setTimeout(() => {
    feedback.hidePopover?.()
    feedback.hidden = true
    feedback.textContent = ''
  }, 3000)
}
