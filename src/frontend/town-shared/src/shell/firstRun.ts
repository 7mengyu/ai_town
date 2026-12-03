import type { WorldSettingsController } from '../worldSettings'

/** 开局入口与世界设定共用一处生命周期，普通向导和预制设置都从这里打开。 */
export function installFirstRun(
  worldSettings: WorldSettingsController,
  open: (page: 'guide' | 'prefab') => void,
  { multiplayer = false, canManage = true, prefab = false } = {}
) {
  let openedWorld = ''
  worldSettings.setFirstRun(() => {
    if (!canManage) return true
    // 多人玩家通过角色面板建角，世界观用原有首次对话框。预制开局仍走它自己的事务。
    if (multiplayer && !prefab) return false
    const world = worldSettings.state()?.world_id
    if (!world) return false
    if (openedWorld !== world) {
      openedWorld = world
      open(prefab ? 'prefab' : 'guide')
    }
    return true
  })
}
