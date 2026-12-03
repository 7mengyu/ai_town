# 多人小镇最终核对修复

分支 `feat/multiplayer-town`，基线 `69a92845107f8e1658571b412f828e8f5cb12492`。以下自动化证据来自本轮隔离存档、固定回复模型和 DOM 夹具。

## 逐项结果

| 项目 | 实现与检验 |
| --- | --- |
| I1 局域网 HTTP | 角色、天气请求复用 `nextRequestId`，平面天气遮罩复用 `newId`。浏览器夹具移除 `crypto.randomUUID` 后，接管、交还和天气连续修改均能正常发送并处理回执。平面遮罩以构建和调用点核验，未做真机绘制。 |
| I2 多人游客入口 | 地图和手机进入角色页，已控制居民的正常行动、附身、恢复与交还保留。带签名身份的连接进入单机游客时收到拒绝回执；受信管理连接和直接单机沿用原行为。角色名单、公告和 WASD 移动回归使用真实 resident，原有双玩家名单案例继续覆盖不同 resident 的同时接管。旧档恢复原本就在加载后调用内核正常 `avatar_leave`，保留原角色与物品、记录离场和最后位置，无新增迁移。 |
| I3 名册与录像 | 所有发往客户端的名册，包括世界观、生理、预制开局、天气等命令的附带广播，均经过原有 `broadcast_roster`。签名玩家依在线租约裁剪，旧单机和受信连接的名册保留原有 `actor_of` 语义。房主保存后旁观名册没有心声，在线控制者只看自己，租约失效后清空。实读录像，完整名册有两名居民的心声，世界观更新只有一份，在线名单没有入卷；相同连续名册仍由录像格式去重。 |
| I4 日记、笔记与订阅 | 日记保留执行记录和日期，非当前控制者的当日及归档想法与次日自述清空。笔记列表含目标、正文预览和关联记录，详情含正文、来源及历史，因此两条读口均按解析后的居民 ID 授权，无权时使用原有的 typed error 字段。订阅保留动作结果与互动，裁掉个人目标及记忆，再比较已发送内容。保持套接字打开到心跳失效后，客户端收到清空私密目标的推送，名册、日记、笔记正文和列表都按新租约状态响应。受信内部和单机读口保持完整。 |
| I5 并发运行槽 | 保留管理服务的串行开镇和原有运行槽计算，删除自动关镇、最近打开时间和旧镇挤出登记。已有运行镇仍可进入。满槽冷启动返回 HTTP 409，由有权者显式关闭原镇后可开新镇。默认复用有效世界总量上限 `MAX_WORLDS`（10），`--max-running` 仍可设置更小值。两个身份的真实 HTTP 回归、默认多镇、并发抢最后一槽、旧关闭凭据均已验证。 |
| I6 文档 | 两个 README 与既有 plan/spec 同步了房主、成员与管理员权限，首开、选角、在线名单、明文 LAN、显式关镇、无人运行与费用、签名凭据中的稳定镇编号、录像例外、5 次登录失败锁 99 天、可信回环代理覆盖真实来源头、保留管理员会话解锁和公网加固留项。T4.5 本轮不执行。 |
| M1 访问撤销 | 重开接口保留 HTTP 状态。401 停止重试并给登录入口，403 或运行槽满的 409 给选镇入口；临时错误继续尝试，合法会话得到新地址后继续连接。 |
| M2 已占用角色 | 已知被占用时也向服务器确认，请求失败用其昵称回执提示。若本页已有其他角色，先保留其租约。离线或恢复窗口沿用已有通用说明。 |
| M3 重新打开角色页 | 仅与创建操作同次打开的角色页会在成功后关闭，持久绑定和控制状态仍更新。提交期间重新打开不发并行读取。回归同时覆盖切换到消耗页、重开角色页两种去向。 |

## 定向 RED 与 GREEN

Rust 命令统一采用 `C:/Users/scydr/.cargo/bin/cargo.exe +1.88.0`、`--locked --jobs 1`，并设置 `CARGO_BUILD_JOBS=1` 和 `RUST_TEST_THREADS=1`。网络和子进程测试在获准环境运行。DOM 命令使用 `node --test --test-name-pattern=… frontend/town-shared/tests/prefab-setup.test.mjs`。

- I1：`局域网 HTTP`。角色原调用和天气按钮原调用各自出现 `TypeError: crypto.randomUUID is not a function`。复用现有编号函数后，两项均通过，包括第二条请求。
- I2：`test -p host --bin host same_tick_player_list`。受管游客进入原回执为 true，预期为 false。修正后同拍的居民接管、查询名单、断线清空通过。另跑 `test -p host --test host managed_content_keeps_public`，真实 resident 的署名、地点和在线租约公告回归通过，约 17.5 秒。迁移公告夹具过程中出现一次未指定 UTF-8 的本地编辑脚本报错，已按 UTF-8 写入。
- I3：`test -p host --test host managed_settings_publish`。房主保存世界观后，发送的名册未采用旁观视图，断言失败。改为逐连接路径后通过。最终增强的同一案例通过，耗时 18.23 秒，含双居民、完整录像、本人名册和心跳失效。
- I4：最初的权限测试因读取接口尚未存在而编译失败，此项仅作接入记录。另在离线 Runtime 合成夹具对原日记投影调用 `test -p host --bin host public_diary_projection`，私密条数实际 1、预期 0，确认行为 RED。恢复最小裁剪后，同一测试 1/1 通过。上项真实 host 案例另验受信连接按名字读取、自己看心声、旁观看执行记录、私人笔记内容及持续订阅在租约过期后清空。
- I5：`node --test scripts/tests/accounts.test.mjs`。两个合法账号打开不同镇，槽满原返回 200，预期 409。删除自动腾位后串行重建管理服务。第一次编译发现旧方法残留，完整移除后构建通过。`node --test --test-concurrency=1 --test-name-pattern="players log in|满槽时|saved towns open|WASD|keyboard" scripts/tests/accounts.test.mjs scripts/tests/towns.test.mjs scripts/tests/avatar-runtime.test.mjs` 通过 5 项。
- M1/M3：`重连时保留|迟到的接管`。原行为在 401 后没有通知就再次重连，旧接管回执关闭重新打开的页面。原来切换到消耗页的案例仍绿。修正后 3/3 通过。
- M2：`从地图接管`。先补齐最小 DOM/Web API 夹具，接入失败未计作行为 RED；实际入口收到通用占用文字，未显示回执昵称。改后同一真实控制器案例 1/1 通过。最终相关 DOM 定向共 6/6。
- I6 为已有说明的校正，依据代码路径与命令状态复核，无文档字符串断言。

## 复用与边界

使用既有编号、角色页、租约、公告事务、名册裁剪、录像、权限回执、世界启动锁及容量常量。没有新增协议字段、框架、依赖、未来开关或存档格式变更。令牌的授权域仍为稳定 town_id，population.world_id 仍是可重置的存档世代。全服角色库只由管理员维护。

## 最终全量验证

全部源码与说明定稿后按以下顺序完成，每项退出码均为 0。Rust 使用 1.88.0。前端使用离线 Corepack 缓存 `C:/Users/scydr/AppData/Local/node/corepack` 和 `COREPACK_ENABLE_NETWORK=0`。

1. `cargo +1.88.0 fmt --all -- --check` 通过。
2. `cargo +1.88.0 test --locked --workspace --jobs 1` 汇总所有 suite 为 **265 通过、0 失败、0 忽略**。host 集成套件 71/71，含保存故障、真实重连窗口、单机化身与录像回归。故障注入测试按预期输出存盘失败/恢复日志；本次完整编译无 Rust warning。一次定向离线 RED 编译的增量缓存出现硬链接改用复制提示，未影响行为断言。
3. `corepack pnpm typecheck` 两个前端项目通过。
4. `corepack pnpm build` 通过，Vite 报既有 quality 分块 709.29 kB（gzip 198.11 kB），超过 500 kB 提示阈值。
5. `corepack pnpm test` 共 71 项，**69 通过、0 失败、2 跳过**，用时 53.98 秒。两个原有 Windows 跳过项均依赖 Unix mkfifo：阻塞存盘后迟到的失败和修复重试、阻塞存盘时结束 manager 后孤儿进程按时退出。

## 提交与文件

`d294a3be320876847f5db22d8b22044f892d498d`　修复多人角色隐私、局域网控制与共享世界运行边界。仅提交 src 内 36 个已跟踪文件。Git 按现有 Windows 配置提示 LF 将转 CRLF。报告独立存放，不包含 controller 的进度文件。

- `src/README.md`
- `src/crates/host/src/avatar/command.rs`
- `src/crates/host/src/avatar/mod.rs`
- `src/crates/host/src/network.rs`
- `src/crates/host/src/resident_detail.rs`
- `src/crates/host/src/runtime.rs`
- `src/crates/host/src/runtime/tests.rs`
- `src/crates/host/src/settings.rs`
- `src/crates/host/tests/player_token.rs`
- `src/crates/host/tests/visibility.rs`
- `src/crates/manager/src/hosts.rs`
- `src/crates/manager/src/lib.rs`
- `src/crates/manager/src/routes.rs`
- `src/crates/manager/src/storage.rs`
- `src/docs/README.md`
- `src/docs/plans/2026-12-02-multiplayer-town-plan.md`
- `src/docs/spec/2026-12-02-multiplayer-town-spec.md`
- `src/frontend/town-2d/src/replay/source.ts`
- `src/frontend/town-2d/src/weather.ts`
- `src/frontend/town-shared/src/avatar/commands.ts`
- `src/frontend/town-shared/src/avatar/controller.ts`
- `src/frontend/town-shared/src/avatar/entry.ts`
- `src/frontend/town-shared/src/characters/panel.ts`
- `src/frontend/town-shared/src/connection.ts`
- `src/frontend/town-shared/src/gameShell.ts`
- `src/frontend/town-shared/src/mobile/chrome.ts`
- `src/frontend/town-shared/src/shell/panels.ts`
- `src/frontend/town-shared/src/shell/reconnect.ts`
- `src/frontend/town-shared/src/shell/topbar.ts`
- `src/frontend/town-shared/src/townApi.ts`
- `src/frontend/town-shared/src/weather/panel.ts`
- `src/frontend/town-shared/tests/prefab-setup.test.mjs`
- `src/scripts/tests/accounts.test.mjs`
- `src/scripts/tests/avatar-runtime.test.mjs`
- `src/scripts/tests/support.mjs`
- `src/scripts/tests/towns.test.mjs`

## 尚未验证

本轮发现列表的代码修复均已完成。阶段 2、3、4 的可信 LAN 真机、多个真实用户会话及手机前后台手工测试由用户自行安排。未用真实模型测量生成效果或费用。未开展 T4.5 或 24 小时运行，未合并主分支或推送。此报告仅记录本轮自动化结果。
