# 规格符合性：有问题

在线名单的身份来源、条目和面板登记符合任务要求。初次查询与后续推送存在一个时序缺口，会让已经交还控制或离线的玩家持续出现在新旁观页，见 I1。

无法从 diff 核验双页和窄屏的实际显示效果。阶段统一验收时，请在两个真实页面分别控制、旁观、交还，核对最后一项消失后整个面板隐藏，并在窄屏展开带长名字的名单检查折行、滚动和地图操作。样式和隐藏逻辑见 `src/frontend/town-shared/src/shell/hud.css:48`、`src/frontend/town-shared/src/shell/hud.css:64`、`src/frontend/town-shared/src/shell/players.ts:19`。计划在 `src/docs/plans/2026-12-02-multiplayer-town-plan.md:479` 已记录手工验收待办。

## Strengths

- manager 两条开镇路径从同一认证用户取 ID 与昵称。host 对包含昵称和到期时间的声明验签，核对固定长度签名字节后才接受昵称。测试有独立生成的签名样本、篡改昵称的握手和两条开镇路径。见 `src/crates/manager/src/routes.rs:294`、`src/crates/manager/src/hosts.rs:145`、`src/crates/manager/src/hosts.rs:251`、`src/crates/host/src/player_token.rs:54`、`src/crates/host/tests/player_token.rs:13`、`src/crates/host/tests/player_token.rs:228`、`src/crates/manager/tests/network.rs:152`。
- 名单同时要求在线租约、认证身份和存活且受控的角色，按玩家 ID 去重。真实 WebSocket 用例验证内部连接持有控制时依然匿名、两玩家同时显示、同账号二页、交还、恢复、过窗和死亡。原名册断言继续核对玩家 ID。见 `src/crates/host/src/avatar/mod.rs:194`、`src/crates/host/tests/player_token.rs:221`、`src/crates/host/tests/player_token.rs:277`、`src/crates/host/tests/player_token.rs:337`、`src/crates/host/tests/player_token.rs:396`。
- 两种消息均进入协议变体清单、样本和前端类型。面板在现有登记表注册，连接时查询，断线或重置时清空。名单广播跳过录像。见 `src/crates/protocol/tests/wire.rs:44`、`src/crates/protocol/tests/wire.rs:95`、`src/crates/protocol/tests/wire/samples.rs:432`、`src/crates/protocol/tests/wire/samples.rs:1749`、`src/frontend/town-shared/src/protocol.ts:984`、`src/frontend/town-shared/src/protocol.ts:1172`、`src/frontend/town-shared/src/shell/panels.ts:625`、`src/frontend/town-shared/src/shell/players.ts:23`、`src/crates/host/src/network.rs:359`。

## Critical

无。

## Important

**I1 · 单播可以送出从未进入广播缓存的中间名单。** `src/crates/host/src/runtime.rs:361` 为查询连接即时计算名单；`src/crates/host/src/runtime.rs:726` 在每拍末只与上一次广播比较。主循环在一次 tick 前可顺序处理多条网络事件（`src/crates/host/src/main.rs:341`）。假设上一次广播为空，本拍依次处理 A 附身、旁观页查询、A 断线。旁观页收到含 A 的名单，拍末名单已回到空，随后每拍都跳过广播。旁观页只在连接时主动查询（`src/frontend/town-shared/src/shell/players.ts:25`），会一直显示 A，直到另一次名单变化或重新连接。

建议让查询回执与推送共享同一个发布状态。例如，单播了与上次广播不同的名单时，标记本拍结束必须广播最终名单，并在广播后清标记。补一个可控事件顺序的回归测试，验证上述同拍情形中旁观页最终收到空名单。

## Minor

无。

## 核验记录

- 针对 I1，定点检查命令泵的循环和断线的身份清理，见 `src/crates/host/src/main.rs:341`、`src/crates/host/src/main.rs:350`、`src/crates/host/src/avatar/mod.rs:150`。针对跨模块契约，核对角色受控判定包含化身与附身、注册时昵称唯一、面板登记的多人模式标记来自当前选图的 endpoint，见 `src/crates/kernel/src/actor.rs:152`、`src/crates/manager/src/auth.rs:287`、`src/frontend/town-shared/src/shell/panels.ts:101`。
- 实施报告记录先红后绿、Rust 工作区串行 257 项通过、前端 59 项通过和 2 项既有 Windows 跳过，格式、类型和构建通过。并行局域网监听超时、故障注入日志及既有 Vite chunk 提示均有记录。此次按约定采用该验证记录。评审包显示 1 个中文提交，变更均位于 `src/`。

## Task quality：Needs fixes

修复 I1 并验证同拍查询与控制变更的最终结果后，可重新评审。
