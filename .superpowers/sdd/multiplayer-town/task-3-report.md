# T4.3 房主离场与权限收口

状态为 DONE_WITH_CONCERNS。分支 `feat/multiplayer-town`，基线 `d9e1c7c63a1d54b385431db0163d791e99335390`。实现提交 `f99feba45ce043c1fe2190ee52082abb897725b8`「按小镇核验玩家与房主权限并保留离场后的世界」。工作区中的 controller 进度和后续任务说明未纳入提交。

## 授权与世界生命周期

- manager 冷启动和重开共用签发函数。HMAC 同时覆盖玩家编号、UTF-8 昵称、稳定的小镇编号与到期时间。host 核对自己启动时的镇编号，验证签名和有效期，再从账号和本镇成员存储取得当前身份。带无效玩家令牌的连接在握手时被拒，受信管理服务保留原有内部会话通道。
- 令牌的 `world_id` 取自 manager 的 `town_id`。这是该镇的成员授权范围，重置存档会保留。运行中的 `population.world_id` 是存档世代，重置时更新，携带旧世代的写命令继续由既有防护拒绝。固定该世代作为握手期望值会导致重置后的镇和成员授权脱节。
- manager 把数据根目录显式传给 host。host 只读取 manager 原子替换的账号和成员文件，投影所需字段。账号被禁用或删除、文件缺失或损坏时不能取得相应权限。管理员须是当前有效账号，可介入所有镇。普通账号须仍在本镇名单上，房主另须匹配管理员指派的成员编号。
- 每个管理命令执行前均查询最新授权。每条已认证连接约每秒复核有效期、账号、成员、角色，变化时断开。WS 首包返回本次握手角色，重连后的前端会在开始取数前核对角色并按需重新打开页面。
- host 在分派前对客户端消息穷举分类。速度、重置、世界设定及相关写入由房主或服务器管理员执行。模型服务配置、连接测试、内置模型重启、居民模型绑定及 agent trace 设置由服务器管理员执行。读取状态、正常角色操作、玩家列表等保留原协议；角色建档和查询绑定继续走受信管理路径。多人模型配置保存与重启只给请求方返回配置，其他连接可接收公开的世界状态。旧单机连接和原有单机广播保留。
- 房主退出、返回列表、关闭页面或把移动页面切后台时不会自动关闭或暂停共享镇。房主离线不移交管理权，房主仍可回来，服务器管理员仍可介入。旧单机退出按原有 lease 流程保存关闭。管理员或房主主动在管理服务操作世界的既有能力不变。
- 前端依据 manager 返回的管理能力和 WS 确认的角色显示设置、速度、世界编辑和模型入口。普通成员不注册模型配置自动请求与自动更新监听。房主没有全局模型界面，预制开局可取公开世界状态已有的当前模型。普通游戏、角色面板、天气状态和在线名单继续使用原组件。
- 共享角色库由服务器管理员在管理后台维护，玩家经 manager 角色面板建角。多人普通镇房主与管理员均走已有的首次世界观对话框；预制镇走原预制开局。旧单机向导直接写模板或发 JoinResident，这种操作在阶段 3 已禁止所有玩家身份连接。本次收口保留原有建角边界，管理员可在设置中心配置模型。角色库、首次进入流程和两种世界标识的语义已同步既有 spec/plan。

## Agent.md 第六节自查

复用既有验签、世界世代、原子 JSON 文件、专用回执、WS 生命周期、设置中心、世界观对话框、预制开局和角色面板。host 只增加一个本镇授权读取器，包含运行时所需的账号与成员字段。用标准库和现有 serde 做投影与读盘，没有新依赖、通用权限框架、单实现接口或工厂。变更的导入位于文件顶部。测试在已有真实 host、manager、DOM 夹具上覆盖越权、有效路径和持久化副作用。

## RED 与 GREEN

均从 `E:/otherfile/my_project/my_town/src` 运行，Rust 命令中 `cargo` 为 `C:/Users/scydr/.cargo/bin/cargo.exe`，`CARGO_BUILD_JOBS=1`、`RUST_TEST_THREADS=1`。涉及回环和子进程的命令在获准环境中执行。

| 命令 | RED | GREEN |
|---|---|---|
| `cargo +1.88.0 test --locked --jobs 1 -p manager --test network first_open_and_reopen` | 预期 `Some("default-town")`，取到旧格式到期秒 `Some("1796313804")`。 | 完整 network 8 项通过，其中冷启动与重开的签发范围、昵称与管理员标记均通过。 |
| `cargo +1.88.0 test --locked --jobs 1 -p host --test host managed_credentials_follow` | 旧验证器拒绝已指派房主的本镇新令牌，真实握手失败。新增握手角色断言时实际为 Null，预期 owner。 | 有权限的房主可重置并以同一镇令牌进入新世代，提交旧世代命令得到失败回执。 |
| `cargo +1.88.0 test --locked --jobs 1 -p host --test host managed_` | 签名与成员修复后，4 项中 2 项通过；普通成员修改世界得到 `Bool(true)`；非管理员读取全局配置得到 `model_config`。 | 4 项通过。另用 `cargo +1.88.0 test --locked --jobs 1 -p host -p manager managed_` 验证握手角色和 4 项真实 host 场景。最终全量还验证了隔离临时存储中测试凭据只由管理员成功写入，旁观连接收不到模型配置。 |
| `node --test frontend/town-shared/tests/characters.test.mjs` | 原来离开多人页仍调用 close，普通成员首次进入仍打开原开局入口，3 通过、2 失败。细化多人管理员开局后，旧入口得到 `[undefined]`，预期为空，4 通过、1 失败。 | 5 通过，包括单机关闭、多人离场、普通与预制开局、成员进入和同一世界重复通知。 |
| `node --test --test-name-pattern='多人管理员' frontend/town-shared/tests/prefab-setup.test.mjs` | 旧夹具走旧向导，真实首次世界观对话框的 open 值为 false，预期 true。 | 1 通过。夹具接入与产品相同的开局分支；房主、管理员共用的 canManage 打开世界观对话框；预制入口可打开，均不从普通旧向导请求模型配置。 |

关键 host 场景还涵盖别镇有效令牌、非成员、禁用管理员、移除后被动断线、房主离场后成员的速度/设置/重置拒绝、非成员管理员介入、原房主权限即时撤销、房主对模型测试/重启和配置保存遭拒。原有受信建角、单机和名单单播/广播测试随完整 Rust 运行。

## 完整验证

| 检查 | 结果 |
|---|---|
| `cargo +1.88.0 test --locked --workspace --jobs 1` | 退出 0，262 项通过，0 失败，0 忽略；含工作区 doctest。真实 host 集成 69 项，manager 成员、网络与可见性测试全部执行。 |
| `cargo +1.88.0 fmt --all -- --check` | 退出 0。 |
| `corepack pnpm test` | Rust 完整测试退出后启动。退出 0，64 项中 62 通过，0 失败，2 跳过。Windows 没有 mkfifo，既有套件按平台跳过“阻塞磁盘超时、迟到失败与修复重试”和“阻塞保存时杀掉 manager 后子进程限时退出”。 |
| `corepack pnpm typecheck` | town-shared 和 town-2d 均通过，退出 0。 |
| `corepack pnpm build` | 退出 0，Vite 8.0.16 生成生产构建。现有 quality chunk 709.29 kB，超过 500 kB 阈值，Vite 给出拆包提示。 |
| `git diff --cached --check` | 提交前通过。Git 在 Windows 提示部分文件下次检出时 LF 将转为 CRLF。 |

前端通过已有 Corepack 缓存运行，`COREPACK_HOME=C:/Users/scydr/AppData/Local/node/corepack`、`COREPACK_ENABLE_NETWORK=0`。Rust 完整测试中的故障夹具会输出预期的损坏配置、保存故障等日志。

## 提交内文件

下列目录均相对 `src/`，共 42 个文件。

| 目录 | 文件 |
|---|---|
| `crates/host/src/` | `access.rs`、`main.rs`、`network.rs`、`player_token.rs`、`runtime.rs`、`runtime/tests.rs`、`settings.rs` |
| `crates/host/tests/` | `characters.rs`、`player_token.rs`、`support/mod.rs` |
| `crates/manager/` | `src/hosts.rs`、`src/routes.rs`、`tests/network.rs` |
| `crates/protocol/` | `src/client_msg.rs`、`src/lib.rs`、`src/server_msg.rs`、`tests/wire/samples.rs` |
| `frontend/town-shared/src/` | `avatar/chat.ts`、`avatar/controller.ts`、`avatar/panels.ts`、`connection.ts`、`gameShell.ts`、`info/tabs.ts`、`infoPanel.ts`、`mapDocument.ts`、`notices.ts`、`protocol.ts`、`settings/nav.ts`、`settingsCenter.ts`、`shell/firstRun.ts`、`shell/help.ts`、`shell/hud.css`、`shell/menu.ts`、`shell/panels.ts`、`shell/topbar.ts`、`townApi.ts`、`weather/panel.ts` |
| 前端测试和样式 | `frontend/town-shared/tests/characters.test.mjs`、`frontend/town-shared/tests/prefab-setup.test.mjs`、`frontend/town-2d/src/map/hd2d/gameModes/frostlight.css` |
| 已有设计与计划 | `docs/spec/2026-12-02-multiplayer-town-spec.md`、`docs/plans/2026-12-02-multiplayer-town-plan.md` |

## 未检查与风险

- 已签发的旧格式令牌在新 host 无效，页面重新向 manager 打开本镇可取得新令牌。manager 与 host 应使用同一版。普通读消息有约一秒的被动连接复核间隔，受保护管理写入按每条命令核验。轮询与管理命令会读取本地原子文件，实际较大规模并发负载未测。
- 阶段 2、3、4 手工验收均待统一进行。真实多浏览器/手机房主离场、成员持续在线、房主变更重连、预制开局观感和真实模型服务仍待手工确认。没有启动长期服务。公网部署加固和 T4.5 另行安排。

## 初审修复第 1 轮

基线 `f99feba45ce043c1fe2190ee52082abb897725b8`，修复提交 `ff18aee910fd5e3b8ab30f12423435969c3b1514`「收紧共享作品写入和道具管理入口」。修改限于初审 I1、I2。

- **公共作品。** `Content::Detail` 允许成员阅读。未控制角色的成员不能创建、修订或撤下作品，直接管理公共作品由房主或服务器管理员执行。核对 `avatar/bulletin.ts` 后确认，正常角色贴公告沿用作品创建消息。controller 确认保留这一动作。每次写入重新核对账号和成员状态，host 从连接的控制记录查取在场、存活且受控的角色，核对署名和当前处所。仅允许这种角色向公告栏创建新公告，公告栏存在、处所匹配与实例编号防覆盖继续由内核检查。普通角色的阅读、使用和物品动作沿用原有角色路径。
- **道具与公告 UI。** 道具页和「书与公告」接入现有 `canManage`。普通成员从地图与居民口袋进入同一道具卡，能按物品状态查看、定位或阅读。成员页面不创建摆放浮窗，物品栏不会打开含复制、移除或道具库编辑的整页。房主保留原有浮窗和管理页。「书与公告」中成员读得到正文和详情，只有有管理权的用户看到写书、发布、修订和撤下入口。复用现有卡片、角色控制记录和文件事务，未增加存储或依赖。

### 红绿记录

工作目录、Cargo 路径、串行环境变量与 Corepack 设置同上。下面是本轮执行结果。

| 检查 | RED | GREEN |
|---|---|---|
| `cargo +1.88.0 test --locked --jobs 1 -p host --test host managed_content` | 真实 host 收到旁观者修订命令，`left: Bool(true), right: false`，0 通过、1 失败。 | 1 通过。旁观者读详情可见原文，创建、修订、撤下均失败，落盘 `world.contents` 未改变。房主可发布和修改；已控角色可在自己所在地以本名张贴公告，冒名、异地和无公告栏的写书命令均被拒绝。 |
| `node --test --test-name-pattern='地图道具卡' frontend/town-shared/tests/prefab-setup.test.mjs` | 从地图卡片和居民口袋点击实际按钮，地图管理、摆放控制器、道具整页、移除、写书、张贴这六项对普通成员均为 true，预期均为 false。 | 1 通过。复用已有 DOM 夹具加载道具组件、真实物品栏与作品组件。对房主、成员分别验证阅读正文、创建与修订权限，以及两条道具入口。补充正文断言时夹具缺少 `document.createTextNode`，补齐该 DOM 方法后重新通过。 |
| `cargo +1.88.0 test --locked --jobs 1 -p host --test host managed_` | — | 加入“房主使用同一个异地有效公告栏成功”的对照后，最终 5 通过、0 失败、65 因筛选未运行。 |
| `cargo +1.88.0 fmt --all -- --check`、`git diff --cached --check` | — | 通过。 |
| `corepack pnpm test` | — | 完整 65 项，63 通过、0 失败、2 项按原 Windows 条件跳过，退出 0。 |
| `corepack pnpm typecheck`、`corepack pnpm build` | — | 均退出 0。构建仍提示 quality chunk 为 709.29 kB、超过 500 kB。 |

修复文件均相对 `src/`。后端为 `crates/host/src/runtime.rs` 和测试 `crates/host/tests/player_token.rs`。前端为 `frontend/town-shared/src/books.ts`、`props/content.ts`、`props/page.ts`、`props/pageState.ts`、`shell/panels.ts`，回归测试为 `frontend/town-shared/tests/prefab-setup.test.mjs`。Git 在 Windows 工作副本提示 LF 到 CRLF 的检出转换。

本轮按 controller 指定范围运行 Rust focused 测试。262 项全量通过记录属于前一提交。独立范围复核、阶段 2/3/4 手工验收及真实手机道具卡显示仍待执行。评审 Minor 3 的撤销访问后重试提示由 controller 留待最后核对。

## 初审修复第 2 轮

基线 `ff18aee910fd5e3b8ab30f12423435969c3b1514`，修复提交 `c238200dbace793ebcb002d22074f0a73919a4b9`「角色张贴公告时核验在线控制租约」。此轮处理 I1 剩余的角色控制心跳失效问题，I2 已获范围复核通过。

- **原因与修复。** 角色心跳超时会将租约标记为离线，角色条目在恢复期限内仍存在，玩家的世界连接可以继续使用。此前公告授权仅按连接找到控制表条目。现在该分支通过控制表查找连接后，复用角色状态回执使用的 `Lease::held_by(connection)`，只有在线持有该租约的连接能以本角色身份贴新公告。原有名册仍使用包含恢复窗口的既有角色查询。
- **源码与测试。** `src/crates/host/src/avatar/mod.rs` 增加在线角色查询，`src/crates/host/src/runtime.rs` 在角色贴公告处使用该查询。`src/crates/host/tests/player_token.rs` 扩充上一轮的真实 host 回归。同一 WebSocket 先在在线时成功发布，再等待服务端视图确认 `controlled=false` 且 `occupied=true`，随后申请发布不同编号的新公告。命令遭拒，磁盘中作品数据与请求前一致。现有租约用 `Instant::elapsed()`，此夹具依据名册事件和角色状态等待实际转换，用期限防止挂起，未依赖固定时长的 sleep。
- **RED / GREEN。** 从 `src/` 执行 `cargo +1.88.0 test --locked --jobs 1 -p host --test host managed_content`，设置 `CARGO_BUILD_JOBS=1`、`RUST_TEST_THREADS=1`，使用获准的本机回环环境。RED 为 0 通过、1 失败，16.90 秒，离线后实际写回 `Bool(true)`，预期 false。GREEN 为 1 通过、0 失败、69 项被筛选，16.97 秒。`cargo +1.88.0 fmt --all -- --check`、`git diff --cached --check` 均通过。
- **未验收。** 本轮范围为 host 在线租约判断，仅重跑对应 Rust 集成测试及 fmt。前一轮前端全量为 63 通过、2 项 Windows 跳过；Rust 工作区全量 262 项通过属于最初实现提交。新提交仍待独立范围复核，阶段 2/3/4 的手工验收仍待统一进行。
