## 原问题结论

- **I1 · 单播可以送出从未进入广播缓存的中间名单。ADDRESSED。** 查询回执与上次广播名单不同时，`src/crates/host/src/runtime.rs:364` 将发布缓存清为 `None`。拍末即使名单回到上次广播的空名单，也会广播空名单并恢复缓存。后续各拍名单相同时会跳过广播。见 `src/crates/host/src/runtime.rs:731`。
- 回归用真实 WebSocket 验证同拍取得控制、旁观者查询和控制者断线的顺序。断线前查询必须包含玩家甲，随后两拍必须合计推送一次空名单。见 `src/crates/host/src/runtime/tests.rs:104`、`src/crates/host/src/runtime/tests.rs:114`、`src/crates/host/src/runtime/tests.rs:122`、`src/crates/host/src/runtime/tests.rs:130`、`src/crates/host/src/runtime/tests.rs:142`。
- 实施报告的 RED 在最终推送断言处得到 `[]`，期望收到一条空名单消息。GREEN 记录该回归和另外三项名单行为用例通过，Rust 格式检查退出 0。复核采用这组已记录的结果。

## 修复引入的问题

- Critical 0、Important 0、Minor 0。
- 启动时的 `Some(Vec::new())` 保持了多人模式在名单初始为空时的行为。拍末推送仍由多人模式条件控制，旧单机入口不因此新增名单推送。见 `src/crates/host/src/main.rs:256`、`src/crates/host/src/runtime.rs:731`。

## 范围外观察

- 无。

## 本轮结论

- I1 已解决，本轮未发现新增问题。
