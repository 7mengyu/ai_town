## 原问题复核

- **I1 · 控制租约离线后仍可贴公告 · ADDRESSED。** 普通成员创建角色公告时，host 通过 `online_actor_of(connection)` 从控制表取角色。该方法复用角色状态回执使用的 `Lease::held_by`，同时核对连接编号和租约在线状态。恢复窗口中的离线条目无法通过这一步。通过租约核验后，host 继续核对角色在场、存活、受控、本名和当前处所。证据见 `src/crates/host/src/runtime.rs:279`、`:294`、`:296`，`src/crates/host/src/avatar/mod.rs:109`，`src/crates/host/src/avatar/lease.rs:39`，`src/crates/host/src/avatar/view.rs:65`。
- **回归证据。** 真实 host 回归先断言同一连接在在线租约下成功张贴，再依据服务端名册和状态等待 `controlled=false`、`occupied=true`。夹具用同一连接请求另一编号的公告，断言失败且落盘作品数据一致。状态查询走 `View`。实现报告记录 RED 中离线请求返回 `Bool(true)`，GREEN 中该项通过，fmt 和差异空白检查通过。证据见 `src/crates/host/tests/player_token.rs:228`、`:232`、`:243`、`:250`，`src/crates/host/tests/avatar.rs:21`，`src/crates/host/src/avatar/command.rs:159`，`.superpowers/sdd/multiplayer-town/task-3-report.md:96`。

## 修复差异新增问题

无。公告写入复用既有租约规则，名册继续调用既有 `actor_of`。差异没有新增依赖、工厂、预留框架、导入或 emoji。证据见 `src/crates/host/src/avatar/mod.rs:105`、`:109`，`src/crates/host/src/network.rs:415`，`.superpowers/sdd/multiplayer-town/task-3-fix-2-package.md:5`。

## 范围外观察

原 Minor 3 撤销访问后的重试提示留待最终全分支核对（`.superpowers/sdd/multiplayer-town/task-3-review.md:19`）。

## 结论

本轮 I1 已解决，新增问题 0 项。I2 沿用前轮结论，本轮未重跑测试或执行手工验收（`.superpowers/sdd/multiplayer-town/task-3-fix-1-review.md:5`）。
