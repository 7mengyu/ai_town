import type { GameModeView, TideCircle } from 'town-shared/protocol'
import { el } from 'town-shared/svg'

/** 平面地图的必要玩法标志随名册更新，时刻、距离和存亡全部由世界提供。 */
export function drawFlatMode(
  layer: SVGGElement,
  view: GameModeView | null,
  metre: number,
  landmark: (locale: string) => { x: number; z: number } | null
) {
  layer.replaceChildren()
  if (!view) return ''
  const missing: string[] = []
  const mark = (locale: string, name: string) => {
    const spot = landmark(locale)
    if (!spot) {
      missing.push(`${name} · ${locale}`)
      return
    }
    const { x, z: y } = spot
    layer.append(
      el('path', { d: `M ${x} ${y} l -17 -30 h 34 Z`, fill: '#ffbd61', stroke: '#332621', 'stroke-width': 4 }),
      el('text', { x, y: y - 42, 'text-anchor': 'middle', fill: '#fff1cf', stroke: '#332621',
        'stroke-width': 7, 'paint-order': 'stroke', 'font-size': 42 }, name)
    )
  }
  if (view.kind === 'swordholder' && view.antenna) mark(view.antenna, '天线')
  if (view.kind === 'frostlight') {
    const sites = new Map<string, string[]>([[view.generator, ['暖炉']]])
    for (const station of view.stations) {
      const names = sites.get(station.locale) ?? []
      names.push(station.name)
      sites.set(station.locale, names)
    }
    for (const [locale, names] of sites) mark(locale, names.join(' · '))
  }
  if (view.kind !== 'tide' || view.phase === 'over') return missing.join('、')
  const circle = (c: TideCircle) => ({ cx: c.center[0] * metre, cy: c.center[1] * metre, r: c.radius * metre })
  const edge = circle(view.edge)
  const { cx, cy, r } = edge
  const hole = `M ${cx-r} ${cy} a ${r} ${r} 0 1 0 ${2*r} 0 a ${r} ${r} 0 1 0 ${-2*r} 0 Z`
  layer.append(
    el('path', { d: `M -100000 -100000 h 200000 v 200000 h -200000 Z ${hole}`, 'fill-rule': 'evenodd', fill: '#184c76', opacity: 0.48 }),
    el('circle', { ...edge, fill: 'none', stroke: '#80e8ff', 'stroke-width': 3, 'vector-effect': 'non-scaling-stroke' })
  )
  if (view.next) layer.append(el('circle', { ...circle(view.next), fill: 'none', stroke: '#ffe69a',
    'stroke-width': 2, 'stroke-dasharray': '8 5', 'vector-effect': 'non-scaling-stroke' }))
  return ''
}
