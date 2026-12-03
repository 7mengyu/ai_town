## 原问题复核

- **I1 · 普通成员的公共作品写入边界 · NOT ADDRESSED。** host 已公开保留 `Detail`，将三种写入归入管理权限，并向当前成员保留角色贴公告的分支。该分支从连接表取角色，用世界状态核对在场、存活、受控、本名和当前处所。正常前端取角色本名与所在地公告栏提交，内核校验有效公告栏、匹配处所和编号防覆盖。旁观者三种写入拒绝、其后正文和存档不变，房主发布和修订，以及合法角色与冒名、异地、无栏分支均有真实 host 覆盖。证据见 `src/crates/host/src/runtime.rs:221`、`:250`、`:269`、`:279`、`src/frontend/town-shared/src/avatar/controller.ts:243`、`:401`、`src/frontend/town-shared/src/avatar/bulletin.ts:113`、`src/crates/kernel/src/content/commands.rs:21`、`src/crates/kernel/src/props/commands.rs:23`、`:71`、`src/crates/kernel/src/topology.rs:258`、`src/crates/host/tests/player_token.rs:179`、`:186`、`:197`、`:206`、`:219`、`:227`。
- **I1 剩余重要问题 · 控制租约离线后仍可贴公告。** 新分支在 `src/crates/host/src/runtime.rs:292` 通过 `Controls::actor_of` 取角色，查找只要求连接在表里（`src/crates/host/src/avatar/mod.rs:105`）。角色心跳 15 秒未续会将租约标为离线，条目和世界中的角色保留至 30 秒恢复窗口结束（`src/crates/host/src/avatar/lease.rs:5`、`:39`、`:53`、`:61`，`src/crates/host/src/avatar/tick.rs:52`、`:64`）。WS 本身仍可保持登录并收普通命令（`src/crates/host/src/network.rs:274`、`:293`、`:305`、`:334`），角色状态回执则已按 `lease.held_by` 判定失去控制（`src/crates/host/src/avatar/view.rs:65`）。因此权限分支仍接受一个已失去角色控制的连接所提交的公告写入。建议公告授权复用现有 `Lease::held_by(connection)`，通过控制表只取在线角色，避免修改原名册查找的调用契约。补回归覆盖成员在 WS 有效而角色租约离线时写入被拒且存档未变，并保留在线角色正常张贴的结果。
- **I2 · 道具详情的二级管理入口 · ADDRESSED。** 两个组件都收到既有 `canManage`。普通成员不创建摆放控制器，在地图道具卡仅见适用的阅读、公告和定位操作。居民物品栏调用同一 `open(id)`，也进入道具卡。房主保留原摆放、整页、移除入口。作品组件保留正文浏览，写书、发布、修订、撤下按钮均按管理权限展示。DOM 夹具加载实际组件与物品栏点击回调，覆盖两种权限下的两条道具入口及作品正文和写入口。证据见 `src/frontend/town-shared/src/shell/panels.ts:150`、`:169`、`:176`、`src/frontend/town-shared/src/gameShell.ts:359`、`src/frontend/town-shared/src/props/page.ts:173`、`:265`、`:277`、`:289`、`:316`、`src/frontend/town-shared/src/props/content.ts:137`、`:355`、`src/frontend/town-shared/tests/prefab-setup.test.mjs:674`、`:700`、`:738`、`:759`。

## 修复差异新增问题

无独立问题。公告离线租约缺口计入 I1，严重级别为 Important。差异复用了现有控制记录、事务路径、权限值、道具卡及测试夹具，未增加依赖、工厂或预留权限框架，导入仍位于文件顶部，新增代码无 emoji。证据见 `.superpowers/sdd/multiplayer-town/task-3-fix-1-package.md:5`、`:18`、`:238`、`:286`、`:379`、`:539`、`:572`。

## 验证证据

- 实现报告记载真实 host RED 为原旁观者修订成功，GREEN 为旁观写入失败且公共作品存档不变，`managed_` 最终 5 项通过。既有 DOM 夹具的地图和物品栏回归从 RED 到 GREEN，前端全量 63 项通过，2 项按既有 Windows 条件跳过。fmt、类型检查和构建通过。原 Rust 全量 262 项通过属于修复基线。证据见 `.superpowers/sdd/multiplayer-town/task-3-report.md:38`、`:79`、`:80`、`:81`、`:82`、`:83`、`:84`。

## 范围外观察

原 Minor 3 撤销访问后的重试提示仍留给最终全分支核对（`.superpowers/sdd/multiplayer-town/task-3-review.md:19`）。

## 结论

I1 的在线角色控制校验待修，I2 已通过。未重跑测试或进行多客户端和手机手工验收。
