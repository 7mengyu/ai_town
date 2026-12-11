import { Scene } from 'three'
import type { Atlas } from 'town-shared/mapDocument'
import type { GameModeView } from 'town-shared/protocol'
import { el } from 'town-shared/svg'
import type { MapTheme } from './themes'
import { tiltOf } from './hd2d/layout'
import { Villagers } from './hd2d/villagers'
import { applyModeLooks, gameModeLooks, landmarkSpot, mountModeLooks } from './hd2d/gameModes'
import { drawFlatMode } from './hd2d/gameModes/flat'

/** 地面与交互属于 TownMap；这里仅把同一人物运动和玩法状态画成平面。 */
export class FlatScene {
  readonly villagers = new Villagers(new Scene(), tiltOf(82))
  private readonly modes = el('g', { class: 'flat-mode', 'pointer-events': 'none' })
  private readonly hud = document.createElement('div')
  private readonly status = document.createElement('span')
  private readonly looks
  private readonly landmark
  private modeKey = ''
  private frame = 0
  private dirty = true

  constructor(atlas: Atlas, theme: MapTheme, ground: SVGGElement,
    private container: HTMLElement, private paint: () => void, private beforeFrame: (t: number) => boolean) {
    this.villagers.setLowQuality(true)
    this.villagers.setAir(true, () => 0)
    this.looks = gameModeLooks(theme)
    this.landmark = landmarkSpot(atlas)
    try {
      ground.after(this.modes)
      mountModeLooks(this.looks, this.hud, container)
      this.status.className = 'flat-status'
      this.status.textContent = '兼容画面'
      this.hud.append(this.status)
      for (const look of this.looks) look.setLowQuality?.(true)
      this.frame = requestAnimationFrame(this.loop)
    } catch (error) {
      this.dispose()
      throw error
    }
  }

  requestDraw() { this.dirty = true }

  private loop = (t: number) => {
    this.frame = requestAnimationFrame(this.loop)
    if (document.hidden || !this.container.clientWidth || !this.container.clientHeight || this.container.closest('[hidden]')) return
    if (this.dirty || this.villagers.active()) {
      this.dirty = false
      this.villagers.step(t)
      this.paint()
    } else this.villagers.advanceClock(t)
    this.beforeFrame(t)
  }

  setGameMode(view: GameModeView | null, metre: number) {
    const key = view ? `${metre}|${JSON.stringify(view)}` : ''
    if (this.modeKey === key) return
    this.modeKey = key
    this.villagers.setBadges(applyModeLooks(this.looks, view, metre))
    const missing = drawFlatMode(this.modes, view, metre, this.landmark)
    this.status.textContent = missing ? `兼容画面 · ${missing}` : '兼容画面'
    this.requestDraw()
  }

  dispose() {
    cancelAnimationFrame(this.frame)
    this.modes.remove()
    this.hud.remove()
    this.villagers.dispose()
  }
}
