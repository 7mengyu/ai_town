# T4.2–T4.4 最终只读核对

**结论：需要修正。** Critical 0 项，Important 6 项，Minor 3 项。在线名单、镇域签名、管理命令与模型配置单播的主要实现已接通。普通局域网浏览器的控制操作、旁观数据边界和多人世界相互影响存在验收阻断。当前不能签署本次开发收尾通过，也不能合并 main。

核对范围为 `3fd143227be70c49f2cecf22e6e6edf6f26d5f02..69a92845107f8e1658571b412f828e8f5cb12492`。已分段通读 `final-check-package.md` 的全部累计差异，对照规格、计划、SDD ledger、任务报告、两个 README，并沿本次功能实际使用的旧接口做静态核对。下面区分新增逻辑和旧路径在受管多人环境中的影响。开发分支未改动。没有重跑已有套件或启动长期服务。

## Important

1. **局域网 HTTP 页面不能可靠接管或交还角色。** 面向手机的说明指定 `http://<局域网 IP>:<端口>`（`src/docs/README.md:20`）。普通非回环 HTTP 页面缺少安全上下文专用的 `crypto.randomUUID`。所有角色命令直接调用此方法，且变更命令在调用前已设置忙碌标记（`src/frontend/town-shared/src/avatar/commands.ts:31`、`:35`），导致发送前抛错，后续变更还可能一直被挡。角色面板先成功建立持久绑定再调用接管（`src/frontend/town-shared/src/characters/panel.ts:90`），因此玩家可能已建好角色却无法控制。天气修改与平面天气层同样直调（`src/frontend/town-shared/src/weather/panel.ts:131`、`src/frontend/town-2d/src/weather.ts:51`）。复用现有 `src/frontend/town-shared/src/ids.ts:2` 的请求/界面编号降级逻辑；用没有该 API 的浏览器能力配置验证发送与回执，再在真实 LAN HTTP 手机入口确认。此前的 375 × 667 本机 Chrome 自测不能覆盖这项运行前提。

2. **旧的单人游客化身能占住整个多人镇的接管入口。** 手机底栏仍可打开「化身」对话框（`src/frontend/town-shared/src/mobile/chrome.ts:83`、`src/frontend/town-shared/src/avatar/entry.ts:82`）。多人 host 的 `Enter` 仍进入单机化身逻辑（`src/crates/host/src/avatar/command.rs:268`、`:373`）。当时若尚无人附身，化身能进场；其在场期间内核会拒绝所有居民附身（`src/crates/kernel/src/avatar/mod.rs:125`、`src/crates/kernel/src/possession.rs:245`）。这使另一名玩家连自己的已建角色也无法接管。T4.3 公告测试实际使用的是这一旧化身路径（`src/crates/host/tests/player_token.rs` 的 `managed_content_keeps_public_reads_and_posts_bound_to_a_controlled_actor`）。多人玩家入口应转到角色面板或居民附身，host 对玩家身份关闭单机游客入口；将相关名单与公告案例切换到真实 resident，保留独立单机化身回归。

3. **部分名册广播仍向旁观者发送完整心声。** 周期名册使用逐连接裁剪，但设置与天气等命令也把名册交给 `Outcome::and_all`（`src/crates/host/src/world_commands.rs:35`、`:56`，`src/crates/host/src/weather_commands.rs:57`）；分派器对这些结果调用普通广播（`src/crates/host/src/runtime.rs:147`）。房主正常调整世界，旁观者即可能被动收到未过滤的居民心声。此外，周期裁剪查询包含离线恢复窗口的 `actor_of`（`src/crates/host/src/network.rs:415`），与名单和公告已经采用的在线租约不一致。让所有发往客户端的名册统一走逐连接裁剪，受管玩家使用 `online_actor_of`，保留服务器完整录像及既有单机约定。回归应涵盖管理命令附带的名册、心跳失效而连接尚在的状态。

4. **日记读取仍能显示别人的完整心声。** T4.3 权限表开放日记读取（`src/crates/host/src/runtime.rs:263`），分派未携带连接或受控角色身份（`:708`）。日记服务直接投影居民记录（`src/crates/host/src/settings.rs:213`），其中含按天归档和当日的想法（`src/crates/kernel/src/journal.rs:73`、`:256`）。正常日记页直接展示其正文（`src/frontend/town-shared/src/diary.ts:82`）。即使修好名册，规格 4.6 的旁观承诺仍不能成立。按在线控制归属裁剪此读取回执的私密字段或拒绝无权读取的日记，保留可公开的事件与单机行为。其他对玩家开放的居民笔记、订阅细节应在同次修复中确认实际返回字段。

5. **受管世界仍可被其他镇的一次正常打开间接关闭。** 返回列表、关闭页面和切后台的修正成立；但默认管理服务只有一个运行槽（`src/crates/manager/src/lib.rs:107`），常规 preview 启动未覆盖它（`src/scripts/start-client.mjs:36`）。打开已加入的另一镇会调用 `make_room`（`src/crates/manager/src/routes.rs:289`），按上次打开时间选镇并保存关闭，未考虑被关闭镇的在线玩家和本次请求者在那个镇的权限（`src/crates/manager/src/hosts.rs:101`、`src/crates/manager/src/lib.rs:155`、`:161`）。其他成员会掉线，该镇停止推进；既有测试对容量挤出行为已有覆盖。这是阶段 2 的单机换镇策略与 T4.3 共享世界持续运行约定之间的冲突。多人模式达到上限时应明确拒绝新的冷启动，让有权者显式关闭相应世界。确认多人启动入口的运行上限，保留旧单机换镇语义，补两个镇、两个身份的持续运行回归。

6. **实际使用和安全说明仍给出互相冲突的验收步骤。** `src/docs/README.md:30` 称世界内管理和模型设置未鉴权、凭据未绑定成员、可信代理真实 IP 与登录锁定未实现；前两项与本次代码直接矛盾，后两项由 T4.6 实现。此处也缺可信回环代理覆盖来源头与管理员解锁的操作前提。`src/README.md:181`、`:189` 让玩家走旧向导、编辑模型与世界设置，和同文件 `:192` 的多人入口矛盾。`src/README.md:265`、`src/docs/README.md:84` 仍说返回列表会关镇，实际多人镇继续运行并可能继续产生模型费用。更新两个现有 README，按身份说明普通镇首次世界观、预制开局、选角/名单和显式关镇，保留可信 LAN 及尚未完成的公网加固限制。同步计划 `src/docs/plans/2026-12-02-multiplayer-town-plan.md:317` 的当前令牌格式（缺稳定镇编号）、`:339`、`:347` 的过期权限描述和 `:366` 的锁定状态，避免联合验收要求同一行为既放行又拒绝。`:524` 的“所有广播”也应注明在线名单不进录像。

**授权与容量的复核依据。** Important 2 的受管成员入口是角色协议的 `AvatarCommand::Enter`（公告回归 `src/crates/host/tests/player_token.rs:204`）；应保留玩家对 resident 的 `Possess`、`Resume` 和 `Leave`。Important 3 中，房主或服务器管理员正常执行 `SetWorldview`、`SetPhysiology` 或 `SetWeather` 即有附带名册，旁观者无需操作；修复应保留命令回执，录像只录一份完整名册。Important 4 的 `GetDiary` 当前对普通成员和旁观连接都归入可读，图形界面会调用它。对玩家查询应使用当下在线控制的角色，受信内部访问与单机继续按原语义读。

Important 5 中，`--max-running` 是可配的**并发 host 数**（最小为 1）；另一个数是 Storage 创建世界时校验的**有效世界总数**，上限 10，已存在的同地图重复保存可直接成功（`src/crates/manager/src/storage.rs:19`、`:211`、`:241`）。后者不会自动把运行槽数设置为 10。普通用户的 `open` 只验证所进镇的 `can_view`（`src/crates/manager/src/routes.rs:278`），显式 `close` 会验证该镇的 `require_manager`（`:304`）。满槽时的内部腾位关闭绕开被选中镇的这一判断。关键修复是让受管多人世界不因身份无关的另一镇开镇请求被关闭，单纯调大 CLI 参数只能推迟触发。

## Minor

1. **撤销访问后反复重连。** T4.3 deferred Minor 3 仍可从代码确认。HTTP 打开接口将 401/403 都抛为一般错误（`src/frontend/town-shared/src/townApi.ts:18`），重连分支只对被其他世界挤出的情况暂停（`src/frontend/town-shared/src/connection.ts:126`、`:137`）。服务端持续拒绝访问，因而不升为越权阻断。保留 HTTP 状态，401 提示重新登录，403 提示返回选镇；停止相应重试，临时断网仍可恢复。

2. **常规前端占用提示丢失在线控制者昵称。** host 能返回已认证在线控制者昵称（`src/crates/host/src/avatar/command.rs:388`），但最新名册已知角色被占用时，前端直接显示「该村民由其他玩家控制」并提前返回（`src/frontend/town-shared/src/avatar/controller.ts:519`）。控制互斥有效，面板名单仍正常；规格 6.6 的昵称提示在这一真实入口未实现。复用服务端已有占用回执，或按可靠角色标识显示已知控制者，离线保留通用提示。

3. **角色页重新打开后，上一轮迟到回执仍能关闭新页面。** 建角接管成功后调用 `close()`（`src/frontend/town-shared/src/characters/panel.ts:95`），当前守卫只看面板此刻是否打开（`:200`）。从角色页离开并打开消耗页的既有场景已修复；等待期间返回地图又重新进入角色页时，这次新打开的角色页仍会被早先回执关掉。`src/frontend/town-shared/tests/prefab-setup.test.mjs:261` 只覆盖打开另一个面板。为该次打开记一个序号，仅当前次交互允许自动关闭；照常更新已完成的绑定与控制状态。

## 已核实的行为与证据边界

- **在线名单。** host 对签名身份、在线租约、在场存活角色取交集，按玩家 ID 去重。查询与拍末最终推送分别处理，避免同拍查询遗留名单（`src/crates/host/src/avatar/mod.rs:200`，`src/crates/host/src/runtime.rs:486`、`:853`）。交还、断线、真实 30 秒恢复窗口、重连和死亡有 host 回归；旁观者与内部会话不入名单。前端断线与空名单清屏，玩家名字通过文本节点展示。占用提示的例外见 Minor 2。
- **身份、角色与模型。** manager 按认证用户及稳定镇编号签发凭据（`src/crates/manager/src/hosts.rs:265`）。host 核对签名、镇编号、到期时间、当前账号与成员，管理员可跨镇（`src/crates/host/src/player_token.rs:66`，`src/crates/host/src/access.rs:39`）。管理写入即时复核，在线连接定期复核角色；房主降权后剩余旧页面不能继续执行管理写入。受信管理 session 与玩家凭据分别核验，独立无密钥单机保留旧分派。重置变化的是存档世代，带世代的陈旧写入仍被拒绝。全局模型配置在多人模式单播给请求者，公开运行设定可广播（`src/crates/host/src/settings.rs:346`）。全服角色库由服务器管理员维护的决定与现行规格一致。
- **离场与公开作品。** 地图页多人离场跳过关镇，手机后台跳过速度调整（`src/frontend/town-shared/src/townApi.ts:28`，`src/frontend/town-shared/src/gameShell.ts:218`）。普通成员在地图、物品栏及书报入口可阅读，公共作品修订、撤下、道具摆放与移除受权限控制。普通成员张贴新公告按当前在线租约、角色存活、所在处所和署名核验，另由内核校验公告栏（`src/crates/host/src/runtime.rs:282`、`:294`）。后端的既有 17 秒回归证明失去心跳且连接仍在时被拒绝；真实 resident 的多人操作仍应覆盖 Important 2 的修复。
- **紧凑页。** 角色页使用整页切换及原返回路径。既有 375 × 667 Chrome 触屏自测记录了模板列表滚动、长名换行和 HUD 省略、状态/交还按钮、折叠名单以及管理员/成员入口的差异。迟到回执切换到消耗页由组件回归覆盖。这些证据可支持布局与该切换场景，不足以代替真机、真实 HTTP IP 和并发用户验收。
- **既有检查。** T4.2 Rust 串行全量 257 项通过，名单修复后定向 4 项通过。T4.3 实现提交 Rust 全量 262 项通过，后续权限修复定向 5 项通过，在线租约约 17 秒回归 1 项通过。T4.4 最新前端全量 64 通过、0 失败、2 项既有 Windows 缺少 mkfifo 跳过，typecheck/build 通过。早期并发的 Rust 网络启动超时已通过串行复查，沙箱本机 socket 限制使用获准测试环境解决，构建与测试争用 dist 的失败已在构建后顺序重跑通过。没有把早期 Rust 全绿记作最终 HEAD 全量验证。
- **T4.4 deferred Minor。** Vite 的 quality 分块 709.29 kB 是既有体积提示。构建成功，现有记录未显示它导致本次角色页异常。保留为构建观察项，不计入上述缺陷，也无需为本次验收拆包。

## 尚待完成

阶段 2、3、4 的用户联合手工验收仍未执行。应使用可信局域网、隔离存档、独立的管理员/房主/成员会话和真正的手机，按计划 5.3 核对邀请与锁定解锁、角色与 AI 交接、死亡重建、旁观隐私、多人世界持续推进以及触屏前后台与返回。修复后应特别覆盖两个世界同时使用、手机明文 IP 地址接管、房主操作期间的旁观可见性。真实模型生成、运行费用与上述并发真机场景均未在本次审计测量。

既有接受风险包括 HTTP 明文、共享 NAT 连带锁定、管理服务重启需重新登录、删除账号/成员与建角双文件操作的故障窗口。注册/加入限流、并发连接上限、Host 与响应头加固仍属公网部署前留项。T4.5 由用户留到最后讨论，24 小时运行尚未启动。用户最终验收通过后，仍须依 Agent.md 另开子 agent 做正式文档一致性核验。
