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
Task 3: starting (base d9e1c7c6), fresh implementer t43_implement. T4.2已向用户报告小阶段完成；按计划继续权限与世界隔离，T4.5最后讨论。
Task 3: Ruling: token.world_id 绑定稳定 town_id 授权域；population.world_id 保持为重置可变的存档世代，继续拒绝陈旧写入 — manager 的身份核对与成员目录按 town_id，运行中 reset 会刷新 Population — 若错误地要求重置即注销身份，后续需增加世代授权失效及页面重取凭据；当前保持同镇已授权连接可继续。
Task 3: Ruling: manager 显式传数据根，host 只读既有原子 users.json/members.json 投影；握手与管理命令即时校验，存量连接定期复核禁用/成员并关闭 — 避免短期token内静态角色长期保留撤销权限 — 若管理服务数据结构变更，需同步投影与回归。
Task 3: Ruling: 维持全服角色库仅服务器管理员维护，同步移除房主世界内管理的矛盾承诺 — T4.3计划明确允许此分支，复用既有管理后台最小实现 — 如后续确需房主管库，需新增对应受限入口与服务端校验。
- T4.3关键RED已确认缺失功能：普通成员设置世界返回成功、非管理员房主可读model_config；修复后4条host关键集成测试通过。
- 前端RED发现多人页主动离开/pagehide发close、手机后台自动暂停共享世界；已按房主离场世界继续运行的要求修复，2条前端回归GREEN。T4.4沿用此行为，不重复实现。
Task 3: Ruling: 多人管理员与非管理员房主统一走世界观首次设置和manager角色面板，保留管理员全局模型配置及预制小镇开局 — 旧管理员向导直接JoinResident/写模板，与阶段3明确禁止玩家身份直建的边界冲突，先前本来不能完成 — 如以后需要管理员直接批量导入AI居民，需另建受控入口，不为旧向导放开玩家写边界。
- T4.3 实现提交 f99feba45ce043c1fe2190ee52082abb897725b8；完整Rust串行262通过、前端62通过/2个既有Windows mkfifo跳过、fmt/typecheck/build通过，只有既有Vite大包提示。源码已提交且无未提交源改动。
- 按用户提醒重读Agent.md并要求实现者Ponytail自查；实施报告记录复用和最小化方案，独立评审另查接口/权限链、导入、测试等约束。
Task 3: implemented (base d9e1c7c6, head f99feba4), independent review t43_review in progress. DONE_WITH_CONCERNS仅涉及统一手工验收、规模负载和旧短期令牌刷新，未报告实现正确性阻塞。
- T4.3初审：规格未通过、质量Needs fixes。I1 Important：Content嵌套写命令被归为所有成员可执行，可修改/撤下共享作品。I2 Important：物品栏/地图道具详情二级入口仍可打开管理界面。交回原实现者先RED后修，fix base f99feba4。
Task 3: minor (deferred): 移出本镇/账号失效后401/403被当作普通网络故障，页面持续重试，缺少返回选镇或登录提示；服务端拒绝有效。最终全分支评审应核对是否需在验收前修正。
Task 3: fix round 1/5 starting (2 open — Content作品写权限、道具详情管理入口；base f99feba4).
Task 3: Ruling: 保留已控制、在场存活角色向当前处所公告栏创建新公告的既有行为；服务端确认受控角色与署名/处所，board非空并沿用kernel栏/处所/新id校验；旁观者及普通成员的修订/撤下、无角色归属创建仍拒绝 — 实查avatar/bulletin.ts正常角色动作复用Content::Create，笼统拦截Create会违反玩家通过角色交流的既有语义 — 若角色与处所核对不足，可能允许假冒署名或远程张贴，需覆盖拒绝回归并由范围复核核验。
- T4.3 fix实现 ff18aee910fd5e3b8ab30f12423435969c3b1514；真实Content旁观写入RED后GREEN，保留已控角色张贴并拒绝冒名/异地；道具两入口真实DOM先RED后GREEN。managed_5通过、完整pnpm63通过/2既有Windows跳过、fmt/typecheck/build通过；原262全量为f99feba4提交的证据，未冒称修复后全量。
- 范围复核 t43_fix_review已派发，仅I1/I2及fix新增破坏；Minor3留最终核对。
Task 3: fix round 1/5 (1 addressed, 1 open — I2道具入口已解决；I1角色租约离线但仍在重连窗口时actor_of仍返回角色，Content::Create缺少在线持有判断；commits f99feba4..ff18aee9). 新增独立问题0。
Task 3: fix round 2/5 starting (1 open — I1在线控制校验；base ff18aee9).
Task 3: fix round 2/5 (1 addressed, 0 open — I1在线控制已解决；commits ff18aee9..c238200d). 新增问题0，I2上一轮已通过。
Task 3: complete (commits d9e1c7c6..c238200d, 1 minor deferred). 实现f99feba4、修复ff18aee9/c238200d；初始完整Rust262通过，修复后managed_5通过与在线租约回归1通过；最新前端全量63通过/2平台跳过，fmt/typecheck/build通过。全部Important已收口，Minor3撤销访问后重试提示留最后核对，手工验收未执行。
Task 4: starting (base 7a96994b), fresh implementer t44_implement. 用户已获T4.3小阶段完成通知；优先复用角色面板和玩家HUD，检查实际窄屏可用性，保持T4.3只读/权限规则。T4.5继续留最后讨论，未启动长期运行。
- T4.4实现87c1a834、报告2cf211f0，前端完整64通过/2Windows跳过，typecheck/build通过，Chrome375x667仿真实际自测证据已查看。初审1 Important：新建/接管请求未结束便返回并进入别的整页，迟到回执无条件close角色页会把地图重新显示，覆盖当前页面。
Task 4: minor (deferred): 既有Vite quality分块709kB体积提示；与此次窄屏改动无关，不做拆包扩 scope。
Task 4: fix round 1/5 starting (1 open — 异步回执关闭已离开的角色页影响当前整页；base 2cf211f0).
- 核实87c1a834..2cf211f0的src树完全相同，后者仅记录验证报告，初审包Head与实际验证代码一致。
- 初审截图常规路径通过，Important只涉及新返回路径导致的迟到回执显隐竞争，交回原实现者先RED再最小守卫修复；不改全局页面生命周期或取消成功业务结果。
Task 4: fix round 1/5 (1 addressed, 0 open — 迟到回执仅在角色页仍打开时关闭，保留业务结果与当前页面；commits 2cf211f0..41f5a968). 新增问题0。
Task 4: complete (commits 7a96994b..41f5a968, 1 existing build-warning minor). 实现87c1a834、修复1a3fec29，报告2cf211f0/41f5a968仅资料；已核实两个报告提交均未改变各自src树。最新顺序前端全量64通过/2Windows跳过、typecheck/build通过，375x667 Chrome触屏实际自测与截图已查看；Android真机、多会话和用户联合验收未做。
- 用户要求的T4.2-T4.4代码任务均已完成并评审；下一步本次续接范围最终只读核对，T4.5留最后讨论，不启动长期服务。
- 最终只读核对未通过：Important6、Minor3，详final-check-report.md。分项评审完成不等于累计交界通过；已向用户明确仍有代码/文档修复，非仅剩测试。
Final check: Ruling: 当前manager所有open均认证并启动受管host，满运行槽不再隐式关闭别镇；默认并发槽对齐既有世界总数上限10，保留既有max-running配置，直接单机host不变 — 自动LRU关闭绕开被关闭镇权限且破坏持续运行 — 若日后需要独立单机manager自动换镇，应另行明确定义模式，当前不造未来flag。
Final check: remediation starting (base69a92845), one fresh implementer owns entire findings list and final sequential verification. T4.5/manual acceptance remain pending.
- 2026-12-04 用户最新明确边界：完成当前任务后停止；仅再启用一个只读子agent确认spec/plan是否需更新；不要执行T4.5，后续测试用户自行手动进行。当前已确认终核修复与必要自动化回归继续，禁止扩查扩修历史问题/新增手工验收/长期服务。
- 终核修复定向结果：I1 HTTP无randomUUID的控制/天气入口RED→GREEN；I2受管游客拒绝并切换真实resident回归；I3全部名册投影、录像完整与名单排除；I4真实读口与离线归属私密保护含真正行为RED→GREEN；I5满槽拒冷开而不关闭别镇；I6同步既有README/spec/plan；M1/M2/M3均已有RED/GREEN。最终顺序全量验证正在进行，尚未宣称通过。
Final remediation: complete (commit d294a3be320876847f5db22d8b22044f892d498d). 已列I1-I6/M1-M3修复完成，最终同版本顺序验证Rust265通过0失败0忽略，前端69通过0失败2既有Windows mkfifo跳过，fmt/typecheck/build通过；既有Vite709kB提示。真实LAN手机/多会话/真实模型未验，无T4.5或24小时运行。
- 按用户最后指令，代码开发已停止。仅启用spec_plan_check只读核对当前spec/plan是否需更新；不再进行测试、浏览器/服务、源代码修改或扩展审计。核对结论交用户后停止全部工作，main未合并、未推送。
Spec/plan check: complete (source HEAD d294a3be), report spec-plan-check-report.md. 结论仍需9项文档同步，均可校正文档处理；历史真实验证数字不替换。主要涉及当前状态/最新自动化证据、角色权限用词、resident与单机游客、完整隐私覆盖与录像、租约生命周期、DOM覆盖/手验状态、手机异步返回与HTTP兼容、失效访问重试、成员上限与在线名单区别。
- 用户要求的是确认是否需更新后停止；已报告9项清单，未继续编辑spec/plan或代码。代码开发与自动化已停止，后续手工测试用户自行安排，T4.5/24小时运行未启动。未合并main、未推送。
Session work: stopped after requested read-only spec/plan check. No further implementation, tests, browser, or long-running service scheduled.
