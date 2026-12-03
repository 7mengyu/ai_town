# 多人联机小镇实施计划

- 状态：阶段 3 实现完成，阶段 2/3 均待统一手工验收
- 依据：`docs/spec/2026-12-02-multiplayer-town-spec.md`
- 分支：`feat/multiplayer-town`
- 日期：2026-12-03

## 0. 约束与工作方式

### 0.1 开发流程

遵循根目录 `Agent.md`：

- 后端代码只在 `src` 目录内改动。
- TDD：每个任务先写测试，再写实现，测试通过后才算完成。
- 开发任务通过子 agent 执行；每个任务给子 agent 提供本计划的章节、spec 章节和相关文件清单。
- 分阶段开发：每个阶段完成后由用户手工测试，测试无误才进入下一阶段。
- 最终测试通过后，单独新开一个子 agent 校验实际代码与 spec、plan 是否一致；不一致则修正文档或代码。
- commit 信息使用中文；验收通过后才合并到主分支并推送。
- 代码中禁止 emoji；import 放在文件顶部。

### 0.2 环境与命令

```powershell
corepack pnpm install --frozen-lockfile
cargo +1.88.0 build --locked -p host -p manager --bins
corepack pnpm build
corepack pnpm dev
```

检查命令：

```powershell
cargo +1.88.0 test --locked --workspace
corepack pnpm test
corepack pnpm typecheck
```

- Rust 测试覆盖 kernel、host、protocol、manager。
- 前端测试使用 `node:test`，只运行 `scripts/tests/*.test.mjs` 和 `frontend/town-shared/tests/*.test.mjs`，新测试必须放在这两个目录之一。
- 协议样本测试链：`crates/protocol/tests/wire.rs` 穷举变体并写出样本，`frontend/town-shared/tests/protocol-wire.test.mjs` 核对前端类型。

### 0.3 阶段门禁

每个阶段必须满足以下条件后才能进入下一阶段：

1. 新增测试全部通过，全量测试无回归。
2. 用户按本阶段的"手工验收"步骤操作通过。
3. commit 完成，工作区干净。
4. 本阶段涉及的文档已同步更新。
5. 阶段结束时单独新开一个只读子 agent，对照 spec 和本计划逐条核对实际代码，输出差异清单；确认不一致的，先修代码或文档，再进入下一阶段。阶段 1 已按此执行，阶段 2、3、4 同样必须执行。

阶段 2 门禁已执行：只读核对发现的问题由 R1、R1b、R2 修复，差异清单与仍未修的遗留项见 3.5。

阶段 3 门禁已执行：只读核对发现 2 个 Important 代码缺口（同一玩家跨连接可控制多个角色、GetResidentStatus 未限制受信连接）与文档缺口，代码缺口由 2c62a607、60a37721 修复；差异清单、文档同步与遗留见 4.5。阶段 2、3 的联合手工验收仍未执行。

## 1. 关键设计决策

以下决策影响多个阶段，实施前需要确认。未经确认时按"推荐方案"执行。

### 1.1 玩家角色统一用 resident + possession 建模（已确认）

现状：`avatar` 是无住宅、不交给 Agent 的游客化身，且内核读档校验要求化身不能是 Agent（`crates/kernel/src/avatar/mod.rs` 的 `validate`）。

推荐：多人版的所有玩家角色都建模为普通 resident：

- 附身现有居民：对 resident 调用现有 `possess`。
- 新建角色：用 `crates/host/src/join.rs` 的 `admit` 创建 resident，再对其 `possess`。
- 玩家离线：`release_possession` 交还 AI，resident 继续生活。
- 玩家回来：再次 `possess`。
- 角色死亡：走现有生理死亡流程。

好处：

- 不需要让 avatar 变成 Agent，`validate` 的限制不用改。
- 不需要多化身，`avatar::ID` 常量和旧单机化身逻辑保持不变。
- AI 接管、新建角色、死亡全部复用现有 resident 能力。
- 阶段 1 的范围缩小为"多附身 + 多控制"。

代价：

- 玩家角色必须占用一个 resident 名额（住宅、人口）。
- 旧档里的 `player_avatar` 仍按单机模式保留，不参与多人控制。

如果放弃此方案，改为"多化身 + 让化身可被 Agent 驱动"，需要额外改动 `avatar` 的读档校验、会话创建和 `wants_request` 的排除条件，工作量明显更大。

### 1.2 控制归属

在 resident 上记录"由哪个玩家控制"：

- `possession::Control` 增加 `owner: PlayerId`，或在 Actor 上增加 `controller: Option<PlayerId>`。
- 推荐加在 `Control` 上，避免 Actor 多一个长期字段；读档时随 possession 一起持久化。
- `history.rs` 的 `current_state` 是逐字段显式拷贝，新增字段必须同步，否则撤离/回流会丢控制归属。

### 1.3 多附身

- `World::possessed()` 从"第一个被附身者"改为按 actor 查询。
- 删除 `possess` 中"全局只能有一个附身"的前置条件。
- 保留"附身目标不能被另一个玩家控制"的按目标互斥。
- `player_id()` 不再作为全局入口，改为调用方显式传 actor id；保留旧方法用于单机兼容，doc 注释标明仅限单玩家路径（未加 `#[deprecated]`，避免干扰现有调用）。
- 读档校验 `validate_player_actor` 与 `validate_avatar` 中的数量上限改为按玩家校验，不再限制世界总数。

### 1.4 存档版本

- kernel 的 `SCHEMA_VERSION` 从 5 升到 6；host 的 `migration::SCHEMA_VERSION` 从 8 升到 9。
- 新增 `Backup` 变体和迁移函数，旧档读入后控制归属为空。
- 旧档回归：v8 迁移用例在 `crates/host/tests/persistence.rs` 内由 v9 存档改造构造旧形状，未新增静态夹具；`save-v5` 真实夹具继续覆盖更早版本。
- 注意区分两个 `check_identity`：地图身份与存档身份不是同一套。

### 1.5 世界暂停语义

- 世界持续运转，玩家控制角色不再暂停世界。
- 只有房主显式暂停才暂停整个世界的推进。
- `crates/host/src/runtime.rs` 的 `next_pace` 去掉"有租约就暂停"的判断。

### 1.6 断线与 AI 接管

- 租约心跳超时 15 秒，重连窗口 30 秒（沿用 `lease.rs`）。
- 超过窗口：对角色调用 `release_possession`，resident 回到 AI 驱动。
- 玩家重连：凭 token 恢复租约，再 `possess` 收回角色。
- 进程重启时现有实现直接交还 AI（`main.rs`），多人版保持这一行为，不额外持久化租约。

### 1.7 可见性过滤放在 host 广播层

- `network.rs` 的 `broadcast` 当前把同一份消息发给所有连接，并录进录像。
- 旁观者看不到心里话，必须在 host 广播时按连接裁剪，不能只靠前端。
- 推荐新增按连接构造消息的广播函数，只对 `Roster` 的 `thought` 等私密字段做过滤。
- 录像记录完整广播，属于服务器侧数据；文档需要说明这一点。

### 1.8 玩家身份进入世界

- manager 登录后为玩家签发世界会话 token，token 里包含玩家 ID 和过期时间，用服务器密钥签名。
- 打开世界时把 token 放进 endpoint 查询参数，替换现有世界级 `connection_token` 的单一口令。
- host 握手时验证签名和过期时间，把连接绑定到玩家 ID；命令不再信任客户端自报的身份。
- 现有 `--connection-token` 保留为兼容路径，单机模式继续使用。

## 2. 阶段 1：内核多角色

### 2.1 目标

多个连接可以各自附身不同的 resident，互相看得见、可以交谈；同一目标仍不能被两个连接同时控制。本阶段不做账号、不做新建角色、不做公网。

### 2.2 改动清单

内核：

- `crates/kernel/src/possession.rs`：`possessed`、`player_id`、`player_control`、`possess`、`release_possession`、`validate_player_actor`、`migrate_departed_possession`。
- `crates/kernel/src/avatar/commands.rs`、`avatar/view.rs`：所有 `player_id()` 调用改为显式目标。
- `crates/kernel/src/history.rs`：`current_state` 增加控制归属字段。
- `crates/kernel/src/snapshot.rs`：版本号与读档校验。
- `crates/kernel/src/interactions/commands.rs`：双玩家互动由 `check_pair_here` 的"同一驻留处所"回退规则支持；`player_pair_place` 本身只处理一方玩家、一方村民。
- `crates/kernel/src/miracle.rs`、`sightings.rs`：移除对唯一玩家 ID 的假设。

host：

- `crates/host/src/avatar/mod.rs`：`Control` 单例改为按连接和目标的映射。
- `crates/host/src/avatar/command.rs`：`enter`、`take_over`、`resume_control`、`release_player` 的占用判断改为按目标。
- `crates/host/src/avatar/input.rs`、`tick.rs`：方向输入按控制者独立。
- `crates/host/src/avatar/view.rs`：`occupied_elsewhere` 保留"世界有任何控制"语义，用于没有控制权的连接显示占用；前端入口不再据此禁用，改按名册 `controlled_by` 判断。
- `crates/host/src/runtime.rs`：`next_pace` 暂停语义。
- `crates/host/src/transaction.rs`：回滚覆盖新的控制结构。
- `crates/host/src/network.rs`：阶段 1 不绑定玩家身份；控制归属 owner 由 `avatar/command.rs` 的 `take_over` 用连接号 `c{connection}` 生成，前端 `?player=` 参数只用于租约令牌分键。真实玩家 token 的握手校验在 T2.4 做。

协议：

- `crates/protocol/src/roster.rs`：`RosterMember` 增加控制者字段。
- 独立玩家列表消息已在 T4.2 补齐。
- `crates/protocol/tests/wire.rs`、`tests/wire/samples.rs`、`frontend/town-shared/src/protocol.ts` 同步。

前端：

- `frontend/town-shared/src/avatar/lease.ts`：存储键加入玩家维度。
- `frontend/town-shared/src/avatar/controller.ts`：处理控制权变更和新名册字段。
- `frontend/town-shared/src/info/strip.ts`：显示角色由谁控制。
- `frontend/town-shared/src/avatar/playerId.ts`：从 game.html 的 `?player=` 读取本页玩家标识（缺省 local），`shell/panels.ts` 传给控制器；两个浏览器各带不同值即可模拟两个玩家，launcher 页不生成该参数。

### 2.3 任务

每个任务交给一个子 agent，先写测试再写实现。

**T1.1 内核多附身**

- 先写测试：`crates/kernel/tests/possession_multi.rs`
  - 两个不同 resident 可以同时被附身。
  - 释放其中一个不影响另一个。
  - 同一个 resident 不能被附身两次。
  - 附身目标附带控制归属，读档后恢复。
- 实现：`possession.rs` 的查询与前置校验，`avatar/commands.rs`、`avatar/view.rs` 的入口改为显式目标。
- 验收：`cargo +1.88.0 test -p kernel`。

**T1.2 控制归属进存档**

- 先写测试：kernel 的存档往返用例，覆盖 `history::current_state` 的字段拷贝。
- 实现：`Control.owner`、`history.rs`、`snapshot.rs` 版本与校验。
- 验收：kernel 测试通过，旧档能读。

**T1.3 存档迁移**

- 先写测试：`crates/host/tests/persistence.rs` 增加旧版本夹具的迁移用例。
- 实现：kernel 版本 6、host 版本 9、迁移与备份。
- 验收：`cargo +1.88.0 test -p host --test persistence`。

**T1.4 host 多控制面**

- 先写测试：`crates/host/tests/multiplayer.rs`
  - 两个连接各附身不同 resident，均成功。
  - 第二个连接附身同一 resident 返回占用。
  - 两个连接的方向输入互不影响。
  - 一个连接断线后，其角色交还 AI，另一个不受影响。
- 同时反向改写 `crates/host/tests/avatar.rs`、`tests/possession.rs` 中"第二连接一律被拒"的旧断言。
- 实现：`Control` 映射、`avatar/command.rs`、`input.rs`、`tick.rs`、`view.rs`、`transaction.rs`。
- 验收：`cargo +1.88.0 test -p host`。

**T1.5 暂停语义**

- 先写测试：多人持控时世界时间仍推进；房主暂停才停。
- 实现：`runtime.rs` 的 `next_pace`。
- 验收：`cargo +1.88.0 test -p host`。

**T1.6 协议与名册**

- 先写测试：`crates/protocol/tests/wire.rs` 的变体清单与样本。
- 实现 `RosterMember` 控制者字段并同步前端 `protocol.ts`。玩家列表消息由 T4.2 实现。
- 验收：`cargo +1.88.0 test -p protocol`、`corepack pnpm test`。

**T1.7 前端多控制者**

- 先写测试：`frontend/town-shared/tests/` 或 `scripts/tests/` 中增加租约键与名册渲染用例。
- 实现：`lease.ts`、`controller.ts`、`info/strip.ts`。
- 验收：`corepack pnpm test`、`corepack pnpm typecheck`。

### 2.4 手工验收

1. `corepack pnpm dev` 启动。
2. 打开两个浏览器窗口，用两个不同的模拟玩家身份进入同一个世界。
3. 两个窗口分别附身两个不同居民，都能移动和说话，互相能在名册和场景里看到。
4. 第二个窗口尝试附身第一个窗口控制的居民，被拒绝并提示。
5. 关闭一个窗口，等待超过重连窗口，确认该居民恢复 AI 行为。
6. 重新打开窗口，确认可以重新附身。

### 2.5 风险

- `possession.rs` 被 game_mode、miracle、sightings、interactions 广泛引用，改动后必须跑全量测试。
- `history.rs` 的显式字段拷贝容易漏，必须用往返测试覆盖。
- 两个 `check_identity` 和两个 `SCHEMA_VERSION` 不要混用。

### 2.6 当前状态

- T1.1 到 T1.7 的代码与自动化测试已完成并提交。
- 已知缺口（不阻塞阶段 2）：
  - T4.2 已自动化验证断线超过 30 秒交还 AI。心跳超时路径仍待独立验证。
  - 双玩家互相交谈没有自动化测试；双玩家须在同一驻留处所才能开始交谈。
  - 玩家列表消息已在阶段 4 的 T4.2 补齐。
  - 进镇前暂停世界已在阶段 2 去掉：管理服务启动世界不再传 `--speed 0`，进镇也不再调用 `pauseWorld`（R1b、T2.7）。
- 待用户最终统一手工验收。

## 3. 阶段 2：公网接入

### 3.1 目标

玩家用昵称和口令登录，凭邀请码加入世界；世界只能由管理员创建。阶段 2 先做本地局域网与可配置监听，公网 Nginx 反向代理留到部署阶段。

### 3.2 改动清单

manager：

- `crates/manager/src/lib.rs`：监听地址可配置；启动时读取环境变量并同步管理员。
- `crates/manager/src/http.rs`、`routes.rs`：登录、注册、世界列表、邀请码、管理接口、权限校验。
- `crates/manager/src/hosts.rs`：为每个玩家签发 world session token，替换世界级单一口令。
- `crates/manager/src/creation.rs`：建镇与保存接口只允许管理员。
- `crates/manager/src/storage.rs`：用户、成员关系、邀请码、注册码的持久化。

host：

- `crates/host/src/network.rs`：验证玩家 token，连接绑定玩家 ID。
- `crates/host/src/startup.rs`：新增共享密钥或公钥参数。

前端：

- 新增登录页、注册页、世界列表过滤、邀请码入口。
- `frontend/town-2d/src/launcher/page.ts` 的 `refresh()` 改为按登录玩家过滤。
- `frontend/town-2d/src/launcher/creator.ts` 的建镇入口按管理员显示。
- 去掉进镇前的 `pauseWorld(endpoint)`。

部署：

- 公网部署时在 `docs/README.md` 补 Nginx 反代与 HTTP 明文风险说明；阶段 2 只做局域网说明。
- 环境变量：`TOWN_ADMIN_USER`、`TOWN_ADMIN_PASSWORD`，每次启动同步。
- 口令使用慢哈希并加盐；会话使用 HttpOnly Cookie。

### 3.3 任务

**T2.1 用户与登录**

- 先写测试：`crates/manager/tests/http.rs` 覆盖注册码、注册、登录、口令哈希、禁用、删除、管理员重置。
- 实现：用户存储、口令哈希、会话 Cookie、管理员环境变量同步。
- 验收：manager 测试通过。

**T2.2 邀请码与成员关系**

- 先写测试：邀请码生成、加入、失效、重置；成员关系过滤世界列表；管理员指派与撤销房主。
- 实现：邀请码、成员关系与房主字段的存储和接口。
- 验收：manager 测试通过。

**T2.3 世界创建权限**

- 先写测试：非管理员建镇与保存被拒绝；管理员可以创建。
- 实现：`creation.rs` 权限校验，前端入口按角色显示。
- 验收：manager 测试、前端 typecheck。
- 补充：建镇的 `options`、`parse`、`drafts`、`save` 都要求管理员；保存后默认房主是保存该世界的管理员，并自动生成邀请码（失败只记日志，不回滚已保存的世界）。

**T2.4 玩家 token 与世界连接**

- 先写测试：host 握手拒绝无效或过期 token；有效 token 绑定玩家 ID。
- 实现：token 签发与验证、endpoint 生成、前端连接参数。
- 验收：host 测试、端到端测试。
- 阶段 2 用 HMAC-SHA256 签发 `玩家.过期时间.签名` 格式的 token，握手验证后绑定玩家 ID。阶段 2 的修订清理了 `Peer.player` 冗余字段和连接映射，完整比较签名字节。T4.2 增加受签名保护的昵称，当前格式为 `玩家.昵称十六进制.过期时间.签名`。

**T2.5 监听地址与反向代理**

- 先写测试：监听地址配置生效；本机来源校验可配置为局域网或反向代理来源。
- 实现：`bind` 可配置、`routes.rs` 的来源校验策略。
- 交付：局域网访问说明；Nginx 反向代理与 HTTP 明文风险说明留到公网部署时启用。
- 验收：本地局域网另一台设备可以访问。
- 补充：管理服务用 `TOWN_BIND` 配监听地址、`TOWN_ALLOWED_HOSTS` 配 Host 白名单；管理服务非回环监听时世界进程监听 `0.0.0.0`，回环时监听 `127.0.0.1`，返回给页面的世界地址使用访问时的主机名。

**T2.6 容量限制**

- 先写测试：世界总数超过 10 时拒绝创建；单世界超过 6 名玩家时拒绝加入。
- 实现：管理服务的世界数量检查、单世界玩家上限。
- 验收：manager 与 host 测试通过。
- 补充：指派房主同样不能突破单世界 6 人上限。

**T2.7 前端登录与列表过滤**

- 先写测试：未登录访问世界列表被拒；登录后只看到已加入的世界；进入世界校验成员身份。
- 实现：登录/注册页面、管理后台入口、世界列表按成员过滤、`open` 校验成员、非管理员隐藏建镇入口、去掉进镇前的 `pauseWorld`。
- 验收：前端测试、typecheck、manager 测试。
- 补充：管理后台含用户管理、注册码与邀请码入口；列表返回 `owner`、`canManage`、`running`，前端按 `canManage` 显示邀请码、关闭、删除与预制小镇重置。世界面板的设置齿轮和世界内重置不在 `canManage` 范围内，世界内的成员都能打开或调用；WS 连接只校验 token，不校验世界成员，见 3.5。删除用户同时清理成员关系与房主身份，该清理不是事务。门禁修复 R1、R1b、R2 进一步补齐房主权限、默认与撤销房主、模型设置仅管理员、世界冷启动不强制暂停，以及恢复控制时校验玩家身份。

### 3.4 手工验收

1. 首次启动前设 `TOWN_ADMIN_USER`、`TOWN_ADMIN_PASSWORD`，并设 `TOWN_BIND=0.0.0.0`、`TOWN_ALLOWED_HOSTS=<主机局域网IP>:5174`；用管理员账号登录。系统防火墙要放行 5174 和世界进程的随机端口（按 host 程序放行），不能只放行管理端口。
2. 管理员生成注册码；创建世界（默认房主为管理员，自动生成邀请码）；在管理后台查看邀请码。
3. 局域网另一台设备用 `http://<主机IP>:5174` 打开（preview），用注册码注册，凭邀请码加入，进入世界。
4. 非管理员看不到建镇入口，直接调用建镇接口被拒（403）。
5. 启动器里普通成员看不到邀请码、关闭、删除、预制小镇重置入口，直接调用这些 HTTP 接口被拒（403）；房主（非管理员）可以查看/重置自己世界的邀请码。世界面板的设置与重置不校验房主，见 3.5。
6. 管理员重置某玩家口令，玩家用新口令登录。
7. 同一世界已有 6 名成员（含房主）时，第 7 名玩家加入被拒；服务器世界总数已达 10 个（含 3 个内置小镇）时，再创建新世界被拒。
8. 管理员撤销某世界房主后 owner 为空、成员仍在；重新指派恢复。

### 3.5 当前状态

- T2.1-T2.7 已完成并提交（`4117ab56` 到 `b7c01c98`）：T2.1 用户与登录、T2.2 邀请码与成员关系、T2.3 世界创建权限、T2.4 玩家 token、T2.5 监听与来源校验、T2.6 容量限制、T2.7 前端登录与列表过滤。
- 阶段 2 门禁已执行：只读核对发现的问题由 R1、R1b、R2 修复并提交。T2.1-T2.7 的自动化测试随各任务提交完成；本次只同步文档，未重新执行全量测试，统一手工验收时一并复核。
- 已确认接受、阶段 2 不修的遗留：
  - T4.3 已为世界设置、开始/暂停和重置补齐即时房主与管理员校验，令牌按本镇成员授权域签发。
  - T4.3 已将全局模型配置与测试、内置模型重启限制为服务器管理员和受信管理连接，配置回执在多人世界中单播。
  - 控制者昵称与玩家列表已由阶段 4 的 T4.2 补齐。
  - 登录与加入接口限流：公网部署前补。
  - 会话不持久化：manager 重启后玩家需重新登录，未完成的控制交还 AI；已接受。
  - 删除用户与成员清理不是事务：账号删除成功后若个别世界清理失败会返回 500，残留成员需手工处理。
  - 全新世界完成开场设置后仍保持暂停：保存世界观或预制开局每一步都会把速度设为 0，需要玩家点左上角的开始；之后世界持续运转，再次打开沿用存档速度。
  - 普通用户的列表经 `joined()` 读取已加入世界的 `members.json`，单个文件损坏时列表失败；管理员路径已容错。
  - 前端没有 DOM 级自动化测试，登录、管理后台、邀请码入口靠手工验收。
  - 安全加固尚未完成：登录失败按 IP 锁定与可信代理真实 IP 由 T4.6 补；注册/加入的限流与失败退避、并发连接上限、Host 字符校验均未实现，安全响应头目前只有 `nosniff`。这些等整体开发完成后统一沟通与实施；公网部署前必须完成，当前只允许在可信局域网验收。

## 4. 阶段 3：新建角色

### 4.1 目标

管理员维护角色库；玩家可以新建一个角色，角色交给 AI 生活，断线或离开后继续由 AI 驱动；角色死亡后可以重新选择。

### 4.2 改动清单

manager：

- `crates/manager/src/library.rs`：复用 `host::library` 的共享村民库读写、字段校验、版本与归档规则，提供列表、详情、保存、归档和一句话生成；管理员 HTTP 接口在 `/api/admin/library`。
- `crates/manager/src/characters.rs`：每个小镇一份 `characters.json`，记录玩家与新建角色的绑定、每人一个约束、死亡/失踪后按居民编号比较释放、删号清理。
- `crates/manager/src/routes.rs`：`GET/POST /api/towns/<id>/characters`，成员校验、世界运行校验、模板占用过滤，通过内部受信连接让 host 建角色并写绑定。
- 复用 `crates/agent/src/completion.rs` 的 `template_prompt`、`parse_template` 与 `looks::look_prompt`，生成结果经 `host::library::tidy_generated` 整理。

host 与 kernel：

- 新建角色走 `join.rs` 的 `admit`，用显式模板创建普通 resident；公开 `JoinResident` 不变。
- 玩家控制该 resident 用现有 `possess`；离开或断线超过重连窗口用 `release_possession` 交还 AI。
- 新增受信管理连接命令 `CreatePlayerCharacter`（只有管理服务内部 session 连接可用）与 `GetResidentStatus`；多人世界下玩家身份连接不能直接 `JoinResident` 或改角色库。
- 控制互斥按玩家身份而不是连接判断：同一玩家任一时刻只能控制一个角色。
- 死亡沿用现有生理死亡与死亡事件；角色状态查询返回 exists/alive，尸身保留在存档与人口中。

前端：

- 启动页管理后台新增「角色库」：列表、新建/编辑、一句话生成、保存、归档/恢复。
- 世界内新增「角色」面板：从角色库新建、收回角色、交还 AI、死亡后重新选择；多人世界隐藏旧的村民库/邀请管理入口，单机保持原样。
- 断线/离开后 AI 继续生活；重连后凭现有租约收回控制。

### 4.3 任务

**T3.1 角色库存储与校验**

- 先写测试：角色库增删改查、字段校验、生成结果解析。
- 实现：manager 角色库模块，复用 `library.rs` 的存储方式。
- 验收：manager 测试。
- 完成：`ca406d2a`、`66f25290`；manager 集成测试覆盖增改查、过期版本、字段校验、归档/恢复与未登录 401、非管理员 403。

**T3.2 模型生成与微调**

- 先写测试：提示词拼装、模型返回解析、失败回退。
- 实现：调用现有 completion 能力，生成后允许编辑再保存。
- 验收：manager 测试。
- 完成：`93b87477`、`c18d3676`；固定回复模式可离线生成并保存，空/超长描述与无模型配置返回 400，生成接口不落盘。

**T3.3 新建角色进世界**

- 先写测试：从角色库创建 resident、玩家附身、AI 接管、重连收回。
- 实现：`join.rs` 与 `possess`/`release_possession` 串联，绑定玩家。
- 验收：host 与 kernel 测试。
- 完成：`180d458c`、`2ade756f`；新增 `CreatePlayerCharacter`、`GetResidentStatus`、`WorldIdentity.multiplayer` 与协议样本；host 受信建角、玩家直建/改库被拒；manager 绑定与删号清理；端到端脚本改走管理服务新建。

**T3.4 每人一个与死亡释放**

- 先写测试：已有角色时不能新建；死亡后可以新建；删除账号释放角色。
- 实现：绑定约束与死亡事件处理。
- 验收：manager、host 测试。
- 完成：`06df6258`、`a321cf6c`；死亡/失踪按需释放，释放按 resident_id 比较避免并发覆盖；host 测试覆盖尸身保留与 exists/alive。

**T3.5 前端角色选择与角色库**

- 先写测试：角色选择流程、未占用过滤、管理员入口。
- 实现：角色选择页、角色库页面、死亡提示。
- 验收：`corepack pnpm test`、`corepack pnpm typecheck`。
- 完成：`42cfcb4`、`3860b42`；管理后台角色库、世界内角色面板、死亡刷新、多人入口统一；前端纯逻辑测试。
- 门禁修复：`2c62a607`（同一玩家跨页面控制互斥、角色状态仅受信连接）、`60a37721`（多人头像条改为角色入口）。

### 4.4 手工验收

1. 管理员在角色库用一句话生成一个角色，微调后保存。
2. 玩家新建该角色，进入世界，可以操控它。
3. 关闭窗口，超过重连窗口后，该角色由 AI 继续生活。
4. 重新登录并收回角色，控制权恢复。
5. 让角色因饥饿或受伤死亡，确认收到通知，并且可以重新新建。

### 4.5 当前状态

- T3.1-T3.5 与门禁修复已完成并提交：`ca406d2a` 到 `60a37721`，工作区干净。
- 自动化验证：`cargo +1.88.0 test --locked --workspace` 全绿；`cargo +1.88.0 fmt --all -- --check` 通过；`corepack pnpm test` 57 通过 / 2 跳过；`corepack pnpm typecheck`、`corepack pnpm build` 通过（仅既有 chunk 体积提示）。
- 阶段 3 手工验收（4.4）尚未执行；阶段 2 手工验收（3.4）也仍未执行。两者通过前不合并 main。
- 本阶段已知/接受：
  - 全服角色库由服务器管理员在管理后台维护，T4.3 已确定这一范围。
  - 死亡释放是按需的：host 保留尸身，玩家下一次查看/新建角色时 manager 按居民状态释放绑定，不是死亡当拍立即清绑定；死亡通知沿用世界内既有死亡事件。
  - 无真实模型端到端测试；生成接口用固定回复模式覆盖，真实模型路径由既有 agent/host 测试与手工验收覆盖。
  - 管理服务启动的世界都带玩家身份，世界内旧「居民/村民库/邀请」入口统一改为「角色」面板；单独运行 host 的旧单机路径保持不变。
  - 前端只有纯逻辑测试，无 DOM/浏览器自动化；需要按 4.4 手工确认。
  - 名册为空时的提示文案仍提到「邀请」，多人世界实际打开角色面板，属文案遗留（不影响命令边界）。
  - 已存在的边缘问题：host 创建成功后 manager 写 `characters.json` 失败会留下无绑定居民（磁盘故障窗口）；角色库生成依赖模型可用性。
  - T4.3 已补齐世界连接的授权域与成员核验，以及世界内模型设置的管理员校验。整体公网加固另行安排。

## 5. 阶段 4：收尾

### 5.1 目标

补齐登录页与登录失败锁定、旁观过滤、玩家列表、房主离场和手机端适配，完成长期运行验证。

### 5.2 任务

用户要求先补登录加固：T4.6 在 T4.1 完成后先于 T4.2 执行，其余任务编号不变。

**T4.1 旁观可见性过滤**

- 先写测试：旁观连接收到的名册不含任何角色的心里话；控制者能看到自己的。
- 实现：host 广播按连接裁剪，录像保持完整并记录说明。
- 验收：host 测试、手工旁观对比。

**T4.2 玩家列表**

- 自动化用例覆盖双人控制、旁观匿名、同账号多页、交还控制、断线重连、等待真实的 30 秒重连窗口结束和角色死亡。
- 管理服务在冷启动与重开路径签发含认证昵称的 token。host 通过 `get_players` 和 `players` 提供按玩家 ID 去重的名单。前端「在线玩家」面板已登记在 `frontend/town-shared/src/shell/panels.ts`，名单为空时隐藏。
- Rust 工作区串行执行 257 项通过。前端 59 项通过，2 项按现有 Windows 条件跳过。Rust 格式、前端类型和构建检查通过。
- 浏览器手工验收待执行。

**T4.3 房主离场与权限收口**

- 先写测试：房主离线后管理操作被拒，管理员仍可介入；非房主无法调用世界内管理命令。
- 实现：房主判断按世界成员，不按连接；世界内 WS 的 `set_speed`、世界设置、`reset_world`、模型设置按管理员/房主校验。
- 实现：玩家 token 的 `world_id` 绑定稳定镇编号，host 按本镇成员与当前账号角色校验。存档世代 `population.world_id` 在重置时更新。
- 角色库由服务器管理员统一维护。房主与玩家通过角色面板选用模板。多人普通镇由房主或管理员在首次世界观对话框中设置，预制镇沿用预制开局。管理员可在设置中心配置全局模型。
- 验收：manager、host 测试。

**T4.4 手机端适配**

- 角色选择复用地图与整页切换及紧凑滚动布局。返回按钮与安卓返回键走同一关闭路径。长角色名在正文换行，控制条内的超长姓名显示省略号，给「状态」和「交还 AI」留出空间。
- 在线玩家名单复用触屏 HUD、纵向滚动、长名字换行和空名单／断线隐藏行为。
- 验证：整页切换回归和 375 × 667 触屏视口检查。真实手机与用户验收见 5.3。

**T4.5 长期运行**

- 连续运行 24 小时，多玩家反复进出、断线、重连。
- 检查存档增长、模型调用量、内存和日志。
- 验收：无数据损坏，费用在预期内。

**T4.6 登录页与失败锁定**

- 背景：当前登录层在前端启动页里，未登录仍能拿到 `index.html`、`game.html` 与静态资源；登录失败没有限流。用户要求补独立登录页、HTML 服务端拦截，以及同一 IP 连续失败 5 次锁定 99 天。
- 先写测试：未登录访问 `/`、`/index.html`、`/game.html` 返回 302 到 `/login.html` 且带原地址；登录后可访问；已登录访问 `/login.html` 跳回首页；静态资源仍公开。同一 IP 连续 5 次失败后返回 429，此时正确口令也被拒绝；成功登录清零；锁定持久化，重启后仍生效；管理员可查看锁定列表并解锁。
- 实现：新增独立 `login.html` 构建入口和登录/注册页；manager 的 HTML 路由按登录状态跳转；登录失败按 IP 记录到 `<root>/login-locks.json`（连续失败计数、锁定截止时间），成功登录清零并清理过期记录；锁定期间不执行口令哈希；`Request` 记录 TCP 对端地址，配置 `TOWN_TRUSTED_PROXY=1` 时只信任回环来源的 `X-Real-IP`；管理员 HTTP 接口 `/api/admin/locks` 查看与解锁。
- 实现：管理后台 `frontend/town-2d/src/launcher/admin.ts` 增加「登录锁定」区：随管理后台加载 `GET /api/admin/locks`，逐行显示 IP、失败次数、锁定截止时间与「解锁」按钮；解锁走 `POST /api/admin/locks/unlock`，成功后刷新列表并提示；没有锁定时显示空提示。非管理员仍由服务端拒绝。
- 约束：未锁定时仍返回统一的「昵称或口令错误」，不泄露账号是否存在；99 天锁定会连带共享 NAT 用户，先按确认的策略实现，管理员解锁兜底；注册、加入等接口的限流不在本任务范围。
- 验收：manager 测试、前端测试与 typecheck/build、手工验证未登录跳转、5 次失败锁定和解锁。

### 5.3 阶段 2–4 统一手工验收清单

用户验收尚未进行。沿用 3.4 和 4.4 的操作，在可信局域网用隔离的测试存档验收。管理员、房主、普通成员各用独立会话，例如 Chrome、Edge 和手机。同一浏览器的普通窗口会共用登录会话。保留一个已登录的管理员会话用于解锁。死亡、重置和锁定都在测试环境操作。T4.5 的 24 小时运行另行讨论。

1. **账号、邀请与权限。** 验证登录、凭注册码注册、凭邀请加入和小镇列表过滤。让普通成员、房主、管理员分别检查邀请、关闭及管理入口，普通成员越权请求应被拒绝。管理员撤销、重新指派房主后，原房主与新房主重连应得到各自的新权限。复核 3.4 的容量限制。
2. **角色生命周期。** 管理员生成、编辑并保存模板。玩家在镇内创建、控制、交还及收回角色；关闭页面等过重连窗口，确认 AI 继续接管，重新进入可收回。角色死亡后确认收到提示并可重新选择。
3. **登录与 IP 锁定。** 未登录直接打开首页和游戏页应跳到登录页，登录后回到原地址。同一 IP 连续输错 5 次后，正确口令也被拒绝；用保留的管理员会话查看并解锁，再确认该 IP 可登录。
4. **共享世界。** 用不同身份查看在线名单与旁观视图，确认匿名旁观者不入名单、旁观者看不到角色的心里话。房主离开、关闭页面或手机切到后台时，另一名玩家确认世界继续运行，管理员仍可介入。普通成员能在「书与公告」阅读作品，从地图或背包查看道具；公共作品编辑、摆放和移除入口仅对有管理权的用户可见。
5. **手机操作。** 用手机触屏打开角色页，滑动选择并创建角色，验证收回、交还和返回；用长昵称和长角色名确认角色页与在线名单可读、无横向溢出。展开、收起名单，检查无人控制和断线时隐藏，以及窄屏下权限入口与对应账号一致。

## 6. 回归与兼容

- 全量 Rust 测试和前端测试在每个阶段结束时必须通过。
- 旧单玩家存档必须能读取；旧存档读入后没有玩家控制归属，按单机模式继续使用。
- 录像格式不改；多人录像包含所有广播，属于服务器侧数据。
- 协议样本测试必须覆盖新增消息。

## 7. 文档一致性校验

最终测试通过后，新开一个子 agent：

1. 对照 `docs/spec/2026-12-02-multiplayer-town-spec.md` 和本计划，逐条核对实际实现。
2. 检查是否有功能未实现、行为与文档不一致、文档遗漏。
3. 输出差异清单；由我修正代码或文档，直到一致。

## 8. 风险与未决

- 阶段 1 触碰内核核心，回归面最大，必须先完成并有完整测试。
- `Control` 从单例改为映射后，事务回滚和录像路径都要重新验证。
- 玩家 token 的设计涉及 manager 与 host 的信任边界，需要在阶段 2 单独评审。
- 角色库的 AI 生成依赖模型可用性和费用，需要失败回退。
- 世界持续运转的模型费用需要监控，阶段 4 给出统计方式。
