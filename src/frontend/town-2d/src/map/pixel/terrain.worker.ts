import type { Atlas } from 'town-shared/mapDocument'
import { groundDataOf, type GroundStyle } from './terrain'

self.onmessage = (event: MessageEvent<{ atlas: Atlas; style: GroundStyle; seed: number }>) => {
  try {
    const { atlas, style, seed } = event.data
    const data = groundDataOf(atlas, style, seed)
    const transfer = Object.values(data)
      .filter((value): value is Uint8Array | Uint32Array => ArrayBuffer.isView(value))
      .map((value) => value.buffer)
    self.postMessage({ data }, { transfer })
  } catch (error) {
    self.postMessage({ error: error instanceof Error ? error.message : String(error) })
  }
}
