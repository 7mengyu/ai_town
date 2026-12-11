import type { MapDocument } from 'town-shared/mapDocument'
import { logoUrl } from 'town-shared/brand/brand'
import { paintedAtlas } from 'town-shared/game/icons'
import { propArtwork } from './map/propArt'

/** 只准备当前地图使用的图片；内联图片直接复用现有 data URL。 */
export function essentialImageUrls(document?: MapDocument, cover?: string): string[] {
  return [
    ...new Set([
      logoUrl,
      paintedAtlas,
      ...(document?.topology.props.flatMap((prop) => {
        const url = propArtwork(prop.definition ?? '')
        return url ? [url] : []
      }) ?? []),
      ...(cover ? [cover] : []),
    ]),
  ]
}
