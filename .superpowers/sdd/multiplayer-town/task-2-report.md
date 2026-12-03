# T4.2 玩家列表实施报告

- 分支 `feat/multiplayer-town`
- 实现提交 `999fc581`
- 状态 DONE_WITH_CONCERNS
- 本次提交用临时 Git 参数设置为已验证的仓库账户作者。

## 实现

- 管理服务在首次开镇和重开时从认证账号取昵称。玩家 token 的签名覆盖玩家 ID、以十六进制编码的 UTF-8 昵称及到期时间。host 握手验证全部声明，保留签名字节的定长比较和过期检验。非法十六进制签名会被拒绝。
- host 使用在线控制租约与已认证身份生成 `players` 消息，按玩家 ID 去重。旁观者和管理服务内部连接保持匿名。浏览器连接时发 `get_players`，之后接收名单变化。断线立即从名单移除，窗口内成功恢复控制后重新列出。交还控制或角色死亡也会更新名单。
- `RosterMember.controlled_by` 继续承载玩家 ID。附身遭遇在线且已认证的占用者时，失败回执包含当前占用者昵称。
- 地图 HUD 的「在线玩家」面板由外壳注册。空名单、断线或世界重置时隐藏，列表高度受视口限制，长名字可折行。公开的在线名单仅作实时展示。
- 既有小镇隔离测试复用地址比较逻辑，检查同一世界进程稳定的主机和端口。跨秒重新签发会改变到期时间和签名，首次完整前端回归验证了原断言的间歇失败。

## 改动文件

| 区域 | 文件 |
|---|---|
| host 令牌、连接和名单 | `crates/host/src/player_token.rs`、`network.rs`、`runtime.rs`、`main.rs`、`avatar/mod.rs`、`avatar/command.rs` |
| 管理服务签发 | `crates/manager/src/auth.rs`、`hosts.rs`、`routes.rs` |
| 线上协议与样本 | `crates/protocol/src/client_msg.rs`、`server_msg.rs`、`lib.rs`、`crates/protocol/tests/wire.rs`、`wire/samples.rs`、`frontend/town-shared/src/protocol.ts` |
| 前端面板 | `frontend/town-shared/src/shell/panel.ts`、`panels.ts`、`players.ts`、`hud.css` |
| 行为测试 | `crates/host/tests/player_token.rs`、`support/mod.rs`、`crates/manager/tests/network.rs`、`frontend/town-shared/tests/players.test.mjs`、`scripts/tests/towns.test.mjs` |
| 现状文档 | `docs/spec/2026-12-02-multiplayer-town-spec.md`、`docs/plans/2026-12-02-multiplayer-town-plan.md` |

## TDD 红绿证据

在 `E:/otherfile/my_project/my_town/src` 执行。Rust 使用 1.88.0、锁定依赖和单构建作业。集成测试在允许本机套接字的环境执行。

| 命令 | RED | GREEN |
|---|---|---|
| `cargo +1.88.0 test --locked -p host -p manager --test host --test network --jobs 1 player_` | host 13 通过、5 失败。两个名单用例收到 `unknown variant get_players`，所有权和死亡用例将带昵称的令牌声明误当作玩家 ID，一个非法十六进制签名使旧解码乘法溢出。Cargo 在 host 首错后停止。 | host 18 通过，manager 1 通过。名单用例覆盖双人控制、双页、旁观者、受信内部控制、交还、恢复、过窗和死亡。最后一轮完整测试使用等待 31 秒时持续读取名册的夹具。 |
| `cargo +1.88.0 test --locked -p manager --test network --jobs 1 first_open_and_reopen_include_the_authenticated_player_nickname` | 预期认证昵称 `admin` 的十六进制声明，实际读取到旧格式的到期时间。 | 冷启动和重开两次访问均通过昵称断言。 |
| `node --test frontend/town-shared/tests/players.test.mjs` | 真实数据整理断言得到空数组，预期为两条去重的账号昵称和角色名。 | 1 通过，包含空名单断言。 |
| `cargo +1.88.0 test --locked -p protocol --test wire --jobs 1` | WebSocket RED 已确认原协议拒绝 `get_players`。 | wire 5 通过，重新生成包含此次请求与响应的样本。最终前端全量中的 TypeScript 样本检查通过。 |

## 完整验证

### Rust 工作区

- `cargo +1.88.0 test --locked --workspace --jobs 1` 的默认并行测试与改动前基线均在三项局域网监听用例报告「管理服务没有就绪」。最终并行轮次共 243 项通过、3 项失败，Cargo 在 `manager --test network` 后停止。
- 三项失败为 `bind_address_is_configurable_and_reaches_towns_api`、`open_endpoint_uses_request_host_for_lan_players` 和 `world_bind_follows_manager_bind`。夹具等 20 秒。改动前就绪文件在约 32.08、61.93、61.96 秒生成，改动后并行轮次约为 31.88、55.77、55.77 秒。独立 .NET 复现了约 30 秒的全接口绑定延迟，回环绑定即时完成。
- `RUST_TEST_THREADS=1` 的独立 `manager --test network` 8 项全部通过。独立补跑 `manager --test visibility` 6 项、`protocol` 5 项及全工作区 doctest，均退出 0。
- 相同完整工作区命令设置 `RUST_TEST_THREADS=1` 后退出 0，257 项通过、0 失败、0 忽略。局域网 8 项、可见性 6 项、wire 5 项和工作区 doctest 均执行完成。
- 基线的一次独立网络复测另见 `start_does_not_force_a_paused_world` 关闭时未收到保存确认，后续并行及串行网络验证中该项通过。已有故障注入用例会输出写盘拒绝、坏配置及恢复日志。

### Rust 格式

- `cargo +1.88.0 fmt --all -- --check` 退出 0。

### 前端测试

- 最终在允许本机回环、无其他 Rust 测试运行的环境执行 `corepack pnpm test`。61 项中 59 通过、0 失败，另有 2 项已有 Windows 平台跳过。
- 默认沙箱基线的两项预制开局测试失败并有进程未退出。最小 Node 自连探测复现了 `connect EACCES`，终止该次无效基线后释放了临时管理进程。两项预制测试在最终全量通过。
- 一次中间回归的预制开局测试在 WebSocket 握手时报告「无法连接世界服务」。它在前后两次允许回环的运行中通过。重开地址断言修正前可因跨秒重签失败，修正后两次均通过。

### 前端类型

- `corepack pnpm typecheck` 退出 0，共享前端与 town-2d 通过。

### 前端构建

- `corepack pnpm build` 退出 0。仅有既有 Vite chunk 体积提示，最大质量模块约 709 kB。

## 验收留项

- 旧版短期令牌随页面刷新重新获取。真实浏览器双页面及窄屏手工验收尚未执行。
- 阶段 4.3 的权属及世界成员校验仍按原计划处理。

## 评审修复 I1

- 修复提交 `a7b920de66139976b48a6a1d8c4fac6876655f61`。评审基线为 `999fc58103da27a4f8867ac762f261c6a692d856`。
- 当查询回执包含与上次广播不同的名单时，`runtime.rs` 将发布缓存设为 `None`。拍末会广播最终名单并恢复缓存，即使名单恢复成上一拍的内容。下一拍名单保持不变时继续跳过广播。
- 回归在 `crates/host/src/runtime/tests.rs`。测试使用正式 Runtime 与两个本机 WebSocket，依序处理角色取得控制、旁观者查询和控制者断线，再执行两拍。旁观者先收到含玩家甲的查询回执，然后在世界设定回执之前恰好收到一次空名单推送。

### RED

```text
cargo +1.88.0 test --locked -p host --bin host --jobs 1 same_tick_player_list_query_receives_final_empty_list
test runtime::tests::same_tick_player_list_query_receives_final_empty_list ... FAILED
left: []
right: [Object {"players": Array [], "type": String("players")}]
test result: FAILED. 0 passed; 1 failed
```

退出 101。中间查询断言已经通过，失败点为拍末漏发最终空名单。

### GREEN

```text
cargo +1.88.0 test --locked -p host --bin host --test host --jobs 1 player_list_
test runtime::tests::same_tick_player_list_query_receives_final_empty_list ... ok
test result: ok. 1 passed; 0 failed
test player_token::player_list_shows_only_authenticated_controllers_once ... ok
test player_token::player_list_updates_when_a_controlled_character_dies ... ok
test player_token::player_list_tracks_resumption_and_removes_players_after_the_reconnect_window ... ok
test result: ok. 3 passed; 0 failed
```

`cargo +1.88.0 fmt --all -- --check` 退出 0。此次按评审修复范围运行 host 聚焦用例。上文保留原工作区与前端完整验证结果。
