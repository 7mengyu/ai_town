# T4.3 独立评审

## 规格符合性

**需要修正。** 普通成员即使没有扮演角色，仍可以修改或撤下共享公告。前端也留下了通往道具管理的入口。这两项分别违反“其他玩家只能扮演角色与旁观”和“对非房主隐藏管理入口”。评审范围为 `d9e1c7c6..f99feba4`，下文文件路径均相对仓库根目录。

## 已核实的行为

- **世界、账号和房主授权。** manager 冷开和重开复用签发方法，以稳定镇号、账号、昵称、到期时间签名。host 在握手阶段匹配本镇并首次查询当前权限，受保护命令执行前再次查询。普通账号必须启用且属于本镇，房主还要匹配指派。管理员可以介入其他镇。重置更换存档世代，既有连接凭据仍属于原镇。证据见 `src/crates/manager/src/hosts.rs:139`、`:232`、`:265`，`src/crates/host/src/player_token.rs:57`、`:66`，`src/crates/host/src/network.rs:209`，`src/crates/host/src/access.rs:39`，`src/crates/host/src/runtime.rs:259` 和 `src/crates/host/tests/player_token.rs:25`。
- **管理写入与单播。** 房主、管理员可执行世界控制命令，全局模型读取、配置、测试、重启在分派前检查管理员。配置保存和重启在多人世界只向发起者回配置，公开世界设置另行广播。真实 host 测试检查拒绝、管理员写盘及旁观连接收到的消息。删除存档的 HTTP 路由沿用独立的管理校验。证据见 `src/crates/host/src/runtime.rs:192`、`:199`，`src/crates/host/src/settings.rs:346`、`:450`，`src/crates/host/tests/player_token.rs:94`、`:149` 和 `src/crates/manager/src/routes.rs:135`、`:313`。
- **受信建角和共享角色库。** 玩家凭据分支先于内部 session 分支，验证失败即拒绝。受信连接可进入原分派路径，玩家连接不能直接建居民、查内部绑定状态或写模板。普通多人镇沿用世界观对话框，预制镇保留预制开局，管理员后台统一维护共享模板。与修改后的 spec 第 4.4.3、4.8、6.7 节及计划 T4.3 的选择一致。旧单机在没有多人模式时继续使用原分派及离场关闭行为。证据见 `src/crates/host/src/network.rs:208`、`:228`，`src/crates/host/src/runtime.rs:189`、`:221`，`src/frontend/town-shared/src/shell/firstRun.ts:11`，`src/frontend/town-shared/src/townApi.ts:28`，`src/docs/spec/2026-12-02-multiplayer-town-spec.md:116`、`:158`、`:315` 和 `src/docs/plans/2026-12-02-multiplayer-town-plan.md:486`。
- **有效期和重新连接。** 活连接约每秒复核到期、账号、成员和角色。仍有成员资格且 HTTP 登录有效时，前端在连续两次关闭后调用 manager 的 open，后者签发新的限时地址。新连接收到的角色和页面预期不一致时，页面重新加载并重新 open。首次连接通过世界、地图和角色核验后才分发 connected 事件。非管理员不会在 connected 钩子请求全局模型配置。证据见 `src/crates/host/src/network.rs:274`，`src/frontend/town-shared/src/connection.ts:112`、`:118`、`:165`，`src/frontend/town-shared/src/gameShell.ts:106`，`src/frontend/town-2d/src/gameEntry.ts:45` 和 `src/frontend/town-shared/src/shell/panels.ts:618`。
- **房主离开。** 返回列表与 pagehide 共用 closeTown，多人地址提前返回。手机生命周期钩子仅在 worldReady 为真时发暂停，外壳已对多人世界返回假。普通成员仍无权启停或重置。证据见 `src/frontend/town-shared/src/shell/topbar.ts:129`、`:139`，`src/frontend/town-shared/src/townApi.ts:29`，`src/frontend/town-shared/src/gameShell.ts:218`，`src/frontend/town-shared/src/mobile/chrome.ts:218` 和 `src/crates/host/tests/player_token.rs:110`。

## 发现

1. **重要 · 旁观成员仍可修改公共作品。** `src/crates/host/src/runtime.rs:243` 将整个 Content 命令族归入所有成员可执行的操作。分派在同文件第 518 行传入请求编号和命令，未传入连接身份或受控角色。枚举还包含创建、修订和撤下，处理器会通过事务持久化修改。普通旁观成员因此可以更改他人发布的玩家公告。证据见 `src/crates/protocol/src/content.rs:8`、`:17`、`:24` 和 `src/crates/host/src/prop_commands.rs:198`、`:223`、`:232`。建议保留详情读取，将现有无角色归属的作品管理写入放进房主和管理员分支，按同一权限隐藏“书与公告”里的编辑操作。补覆盖旁观成员无法修改既有作品、房主仍可管理、详情仍可读的回归。
2. **重要 · 道具详情可重新打开管理界面。** `src/frontend/town-shared/src/shell/hud.css:788` 隐藏了道具按钮和底部入口，但居民物品栏的回调仍直接打开完整道具页。地图上的普通道具卡另有“镇上的道具”按钮，可以重新激活摆放浮窗。普通成员仍能看到摆放和移除动作，操作最终被 host 拒绝。证据见 `src/frontend/town-shared/src/shell/panels.ts:150`，`src/frontend/town-shared/src/info/inventory.ts:31`，`src/frontend/town-shared/src/gameShell.ts:359`，`src/frontend/town-shared/src/props/page.ts:263`、`:301`，`src/frontend/town-shared/src/props/placing.ts:898` 和 `src/frontend/town-shared/src/props/worldView.ts:200`。建议把现有 canManage 传入道具组件，在普通成员的详情页仅展示查看、定位或阅读操作，阻止二级入口进入编辑模式。用成员身份从地图和物品栏进入详情验证一次。
3. **次要 · 撤销访问后页面无限重试。** `src/frontend/town-shared/src/connection.ts:130` 只识别 409，`src/frontend/town-shared/src/townApi.ts:17` 将其余 HTTP 失败转为普通错误。被移出本镇的账号会在后续每轮重开时收到 403，页面仍交替重试旧连接与 open，持续显示重连。服务端保护有效，但用户得不到返回选镇或重新登录的提示。建议让重开流程区分 401、403 与临时故障，在前两种情形停止自动重试并显示相应去向，保留令牌自然到期后可重新签发的流程。

## 代码质量

**需要修正。** 穷举顶层 WS 消息、复用现有拒绝回执与真实持久化测试的方式可保留。问题集中在一个具有写操作的嵌套命令和既有 UI 的二级入口。修复应覆盖这两条实际路径。

## 证据与验收范围

- 以提供的一份 42 文件差异包为主。只针对会改变上述判断的调用契约补查了作品命令落盘、道具页入口、设置读写作用域、模型配置产生位置、删除存档校验、手机生命周期，以及令牌到期后的重试、重新签发和角色刷新。未执行越权操作，未重复运行完整测试。
- 实现报告记录 Rust 262 项通过，前端 62 项通过、2 项因 Windows 没有 mkfifo 跳过，fmt、类型检查与构建通过。既有 Vite 大包提示与本次权限发现无直接关系。新增的 host 和前端用例没有覆盖上述两个阻断场景。
- 阶段 2、3、4 手工验收仍待 controller 安排。修复后请用房主、普通成员和管理员三个独立会话确认道具与公告入口，观察房主关闭页面或手机切后台后其他成员看到的时钟是否继续推进，并核对角色变更、令牌续签及真实模型服务的界面行为。
