import { el } from '../dom'
import type { ClientMsg, PlayerView } from '../protocol'
import { playerRows, type ShellPanel } from './panel'

export function createPlayersPanel(dock: HTMLElement, send: (msg: ClientMsg) => void): ShellPanel {
  const panel = el('details', '', 'hud-players')
  const list = el('ul')
  panel.hidden = true
  panel.append(el('summary', '在线玩家'), list)
  dock.append(panel)

  function render(players: readonly PlayerView[]) {
    const rows = playerRows(players).map(({ nickname, character_name }) => {
      const row = el('li')
      row.append(el('b', nickname), el('span', character_name))
      return row
    })
    list.replaceChildren(...rows)
    panel.hidden = rows.length === 0
    if (panel.hidden) panel.open = false
  }

  const clear = () => render([])
  return {
    connected: () => send({ type: 'get_players' }),
    disconnected: clear,
    onReset: clear,
    dispose: () => panel.remove(),
    handleMsg(message) {
      if (message.type !== 'players') return
      render(message.players)
      return true
    },
  }
}
