# SDD ledger — plan: src/docs/plans/2026-12-02-multiplayer-town-plan.md

- 2026-12-03: setup. Branch feat/multiplayer-town at 1b044a68, clean. User directed continuous development from T4.1; phase 2/3 manual acceptance deferred, no merge to main. Recorded in plan 4.5.
- Constraints: Rust tests `C:\Users\scydr\.cargo\bin\cargo.exe +1.88.0 test --locked --workspace`; fmt `cargo +1.88.0 fmt --all -- --check`; frontend `corepack pnpm test|typecheck|build`. TDD, Chinese commits, no emoji, imports at top, YAGNI. No force push.
- Ruling: treat phase 2/3 manual acceptance as still pending; phase 4 development may proceed per user instruction, but main merge stays blocked — spec 0.3 gate unchanged.- Ruling: user chose 5 failures -> 99-day IP lock, admin view/unlock, and server-side HTML gating. Added spec 4.2/6.6/6.7/9/10/12 and plan T4.6; T4.6 executes after T4.1 review, before T4.2. No code yet.
Task 1: complete (commits 1b044a68..8b77f0e8, review clean). Full workspace test passes with --jobs 1 (os error 1455 was pagefile/link concurrency); fmt clean. Docs commit cb4ca9a2 adds spec + T4.6.
Task 6: implement 3b99dbaa, review PASS/APPROVED (minor unused param). Main verification found frontend test failures: login test imports CSS; replay-reel test stale w.r.t. T4.1 thought filtering. Fix round dispatched; also harden lock-file load fail-open.
T4.1 note: replay-reel.test.mjs needs to compare recorded rosters after removing thought; T4.1 behavior is correct per spec, test assumption was old.
Task 6: complete (commits cb4ca9a2..8003ce22; review PASS/APPROVED, fix round verified). Full Rust workspace green with --jobs 1; pnpm test 58 pass/2 skip; typecheck/build pass. Agent.md Ponytail rules commit a8647b44. Pushed a8647b44.
Task 6: fix re-review APPROVED (8003ce22), pushed a8647b44, worktree clean.

## 2026-12-03 续接环境

- 已从 GitHub 拉取；开发分支 feat/multiplayer-town，起点 3fd143227be70c49f2cecf22e6e6edf6f26d5f02，工作区初始干净，与远端一致。
- 用户要求从 T4.2 连续按计划执行；T4.1 与 T4.6 不重新实现；阶段 2/3 手工验收仍待统一执行，不合并 main，不 force push。
- 当前目录为新克隆的专用开发目录 E:/otherfile/my_project/my_town，遵循用户指定分支原地开发，不另建 worktree。
- 环境：Node v24.21.0；初始只有 Rust stable，无 node_modules/target；正在安装 Rust 1.88.0 与冻结锁文件前端依赖。
- Rust 所有测试必须设置 CARGO_BUILD_JOBS=1 并传 --jobs 1；使用 C:/Users/scydr/.cargo/bin/cargo.exe +1.88.0。

### 剩余任务前置核对

| 任务或共享接口 | 产出与消费关系 | 结论 |
| --- | --- | --- |
| T4.2 自检 | 在线控制玩家昵称及角色名，旁观匿名，服务端生成，面板登记 | 沿用已有 task-2-brief；路径以当前目录为准 |
| T4.3 自检 | 按世界绑定 token、成员与角色权限，HTTP/WS 独立校验 | 与 spec 一致；具体校验沿用既有 manager/host |
| T4.4 自检 | 角色选择及玩家列表紧凑布局 | 复用 data-layout/data-input，不新建设备协议 |
| T4.5 自检 | 真实连续运行 24 小时，检查数据、调用、内存日志 | 不以短测代替 24 小时；结果据实记录 |
| T4.2/T4.3 token 与握手 | T4.2 加受签名昵称，T4.3 加世界与权限声明 | T4.2 不提前实现 T4.3，后续在同一 token 接口扩展 |
| T4.2/T4.4 玩家面板 | T4.2 登记面板，T4.4 调整紧凑布局 | T4.2 保持基础窄屏可用；专门手机适配交 T4.4 |
| T4.3/T4.4 世界界面 | T4.3 按权限收口入口，T4.4 布局复用 | 手机视图同样遵循服务端权限 |
| T4.2/T4.5 在线状态 | 玩家列表跟随租约和连接变更，长期运行反复重连 | 保留在线变化测试，长期运行再验证 |
| T4.3/T4.5 权限与重连 | token 世界绑定和权限更新影响长连接 | 长期运行使用更新后的鉴权链 |
| T4.4/T4.5 交互 | 紧凑视图参与进出与重连 | 不重复实现逻辑 |

Ruling: 已获用户明确执行现有 spec/plan 的授权，沿用现有设计与任务，不重新进行设计审批；专用新克隆目录按指定分支原地工作 — 避免偏离续接任务 — 若需额外隔离再按实际风险处理。
Task 2: starting (base 3fd14322), environment setup in progress.
- 环境准备已完成：Rust 1.88.0（rustfmt/clippy）、pnpm 10.34.5 冻结依赖、已有 MSVC BuildTools 与 Windows SDK。
- 基线 frontend typecheck/build 通过；build 仅有已有 500 kB chunk 提示。默认沙箱 LOCALAPPDATA 被重定向，运行 corepack 时设置 COREPACK_HOME=C:/Users/scydr/AppData/Local/node/corepack、COREPACK_ENABLE_NETWORK=0。
- 下载排障：Node fetch 使用 NODE_USE_ENV_PROXY=1 才采用 HTTP(S)_PROXY；Rustup/Cargo 使用 socks5h://127.0.0.1:1080。只改进程环境，不改用户全局代理。
- Rust 全量基线单并发验证正在下载锁定依赖；T4.2 子 agent 已准备测试补丁，等待基线后先 RED。
- Rust 全量基线退出 1：agent/host/kernel 与 manager auth/capacity/characters/http/library/members 均通过；manager tests/network.rs 三项非回环监听测试超时（common/mod.rs:161 管理服务没有就绪）：bind_address_is_configurable_and_reaches_towns_api、open_endpoint_uses_request_host_for_lan_players、world_bind_follows_manager_bind。后续测试尚未执行。先定位根因，不当作 T4.2 RED。
- T4.2 RED 已由子 agent 确认：host 18 项运行中 13 过 / 5 个预期失败（缺失 get_players、旧 token 声明解码、非法 hex 溢出）；manager 冷/暖签发昵称用例预期失败；frontend 列表整理 RED 后 GREEN 1/1。
- 网络基线复跑：原 3 项非回环监听均通过（首次环境绑定延迟超过 fixture 20 秒）；另 start_does_not_force_a_paused_world 偶发在假 host 关闭时未收到保存确认。记录并核查夹具退出链，不修改产品监听逻辑掩盖。
- 已清理本次失败基线的 3 个 manager 临时进程（精确 PID 与仓库可执行文件路径双重核验）。
- 已说明 T4.5 的 24 小时来自既有 plan；用户询问原因，尚未要求缩短或取消。模型环境尚未指定，未启动长期运行。
- T4.2 聚焦 GREEN：host 18/18（含真实 31 秒过窗、恢复、死亡与匿名），manager 冷/暖签发 1/1，wire 5/5，frontend players 1/1。fmt、typecheck/build 通过（仅已有 chunk 提示）。完整 Rust 验证已启动，随后在 elevated 环境跑完整 pnpm test。
- 用户明确：T4.5 留到最后再讨论；先完成 T4.2-T4.4，不启动长期运行。
- 独立系统 API 量测（elevated PowerShell/.NET TcpListener）：0.0.0.0:0 绑定 30018ms，随后 127.0.0.1:0 为 0ms；确认非回环启动窗口失败可脱离产品复现。未改 Windows 服务、安全设置或产品监听超时。
- 当前 Rust 完整命令再次失败于原有 3 项网络启动窗口；T4.2 host 65、kernel 86 等通过，继续补跑首错后未执行套件。不得宣称完整 workspace 全绿。
- T4.2 最终前端全量（elevated，独立运行）退出 0：59 通过 / 0 失败 / 2 个既有 Windows 平台跳过，总数 61；prefab、重开同世界地址、新玩家列表、协议类型样本全部通过。Rust 完整串行回归正在运行（CARGO_BUILD_JOBS=1，RUST_TEST_THREADS=1，原 --jobs 1 workspace 命令）。
- T4.2 实现提交 999fc58103da27a4f8867ac762f261c6a692d856（中文：实现多人联机在线玩家列表）；Git 作者使用已连接 GitHub 验证账号的隐私邮箱，仅对本次命令设置，不改 global。
- 最终完整串行 Rust workspace 退出 0：257 通过 / 0 失败 / 0 忽略；CARGO_BUILD_JOBS=1、RUST_TEST_THREADS=1，命令保留 --jobs 1。前端全量 59 通过 / 0 失败 / 2 既有 Windows 跳过；fmt/typecheck/build 通过，build 仅既有 chunk 提示。
- DONE_WITH_CONCERNS 的留项是并行环境延迟及统一手工验收未做；已完整串行通过，没有待处理的实现正确性疑问，进入独立评审。
Task 2: implemented (base 3fd14322, head 999fc581), independent review in progress.
- 独立评审 t42_review：spec 有问题 / quality Needs fixes，1 Important（I1）：单播中间名单未进入广播缓存；同拍附身、查询、断线后最终空名单与旧缓存相同，旁观页可能残留在线玩家。已交回原实现者严格 RED/GREEN 修复；fix base 999fc581。
- 评审无法从 diff 核验的双页/窄屏操作保留统一手工验收：特别检查最后一个控制者离开后整块名单隐藏、长名字折行与滚动、地图交互。
Task 2: fix round 1/5 starting (1 open — I1 同拍查询与广播缓存时序；base 999fc581).
Task 2: fix round 1/5 (1 addressed, 0 open — I1 已解决，新增问题 0；commits 999fc581..a7b920de).
Task 2: complete (commits 3fd14322..a7b920de, review clean). 实现 999fc581、修复 a7b920de；原完整串行 Rust 257 通过、pnpm 59 通过/2 平台跳过；修复后 4 个名单相关测试及 fmt 通过。真实双页与窄屏手工验收按用户要求留到最后统一执行，未宣称已验收。
- T4.2 规格/质量初审和 I1 范围复核均已收口；复核无新增问题，无 deferred minor。
