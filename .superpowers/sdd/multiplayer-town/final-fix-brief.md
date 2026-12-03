# 本次最终核对修复任务

工作目录 E:/otherfile/my_project/my_town，源码src/。先读Agent.md（尤其Ponytail）、src/AGENTS.md，再读 .superpowers/sdd/multiplayer-town/final-check-report.md；后者是所有发现、精确触发点和行号的单一需求源。T4.2-T4.4分项已完成，但最终核对有6个Important，尚不能签署收尾。

基线69a92845107f8e1658571b412f828e8f5cb12492，分支feat/multiplayer-town。不得合并main、push、force push或启动T4.5。阶段2/3/4用户手工验收未做。修复所有Important，并尽量用最小现有机制解决Minor1/2/3；若次要项需要违背YAGNI扩展，报告具体理由，不暗自跳过。不要派任何子agent；controller负责一次整体修复后的范围复核。当前只读审计已结束。

## 顺序与必须结果

1. HTTP局域网兼容：角色/天气的标识生成复用现有ids.ts降级入口，覆盖没有crypto.randomUUID时仍能发送、收回执和继续下一次命令；修复实际直调调用，不写新的随机数封装或依赖。真实LAN手机尚未测就如实留项。
2. 受管多人游客入口：UI转到既有角色/附身流程，host独立拒绝玩家身份进入单人游客化身，避免其在场阻断其他人附身。角色公告和相关管理回归改用实际resident，证明两个玩家可同时接管不同resident。保留直接单机host的游客回归，不改内核多角色模型。核对旧档已有游客状态；如需要收起，优先复用正常离场且证明不丢角色/物品/历史，不做静默删除或格式迁移，有语义疑点先向controller简报。
3. 全部客户端名册必须走同一逐连接隐私裁剪，管理/天气等Outcome附带的名册不能绕过。受管连接用现有online_actor_of确认当前在线控制；不改actor_of旧契约。完整服务器录像保留且每条只记一次，名单仍不进录像；单机已有约定保持。
4. 私有日记/笔记等读取：按当下在线控制角色保护心声和私密记录，非控制者不能读取他人私密内容；保留可公开事件和角色公共详情。明确检查实际DiaryDay、Notebook、订阅详情返回字段，优先最小类型化裁剪或现有拒绝回执，不建通用权限/序列化框架。受信内部和旧单机保持约定。用真实调用证明旁观者收不到私密内容、在线控制者看自己的、公共字段仍有、失租约后不再有权限。
5. 世界运行槽不能隐式关闭其他人的世界。当前manager的open需要认证User，启动host总带受管配置，没有可达的匿名单机manager换镇路径。受管满槽应拒绝新冷启动，不按LRU自动关闭；已有运行世界仍可打开。保留现有max-running可配，默认值对齐既有世界上限10并复用已有常量；不要为不存在的旧manager模式引入新flag或策略接口。直接单机host行为不受影响。两个身份/两个镇，显式较小运行槽时证明开B被拒且A仍运行；有权者显式关A后可开B。默认可同时开多镇，不能只靠调大数值掩盖隐式关闭漏洞。
6. 更新现有src/README.md、src/docs/README.md及既有plan/spec实际过期段落，与最终代码一致；包括身份/首开/选角/名单、显式关闭、世界后台继续和可能费用、已实现登录锁定与可信回环代理真实IP、解锁会话、凭据格式和录像例外。保留可信LAN和未完成公网加固限制，不新增说明文档、不宣传可直接公网部署。
7. Minor：访问撤销401/403与临时故障应区分、停止无效重连并给返回选镇/登录的清晰去向，保留自然到期后的合法续签；占用提示复用服务端昵称回执，不因本地通用提示挡住；角色页重新打开时旧回执不抢新一次页面，可复用现有生命周期或最小本地序号，不建请求代次框架，不取消已成功的绑定/接管。

## controller裁定与边界

- Token world_id仍为稳定town_id授权域；population.world_id是重置可变存档世代，别回退。
- 全服角色库仍仅服务器管理员维护，多人首开用世界观对话框/预制流程+manager角色面板。
- 正常角色公告只允许当前连接在线持有的在场存活角色，以服务端核对的名字/处所向有效公告栏新建。普通成员不能全局修订/撤下作品，房主/管理员可管理；既有online_actor_of和存档事务应复用。
- 公开角色/物品信息和正常角色行为不能为了隐私保护全部禁用；只确认并保护真实私密字段/读口。安全输入校验和数据错误处理不削减。
- Ponytail先需求/已有helper/标准库/平台原生/已装依赖/一行实现。无新依赖、工厂、未来脚手架或无用途配置，import顶部，禁止emoji。只改src/内实际源码、关键回归和上述既有文档；报告只写指定SDD路径，不动controller progress.md。

## TDD与验证

每个行为先写关键真实RED并确认原因，再最小GREEN。复用现有host/manager真实进程与DOM/浏览器夹具；不写源码字符串断言、DOM快照、批量参数变体、纯实现镜像。读报告中已有测试模式，避免重造夹具。迭代focused、各修复自查后可分中文commit。

所有Rust测试设置CARGO_BUILD_JOBS=1、RUST_TEST_THREADS=1，C:/Users/scydr/.cargo/bin/cargo.exe +1.88.0，必须带--locked和--jobs 1。socket/子进程测试require_escalated。Corepack设置COREPACK_HOME=C:/Users/scydr/AppData/Local/node/corepack、COREPACK_ENABLE_NETWORK=0，依赖均已安装。

最终在全部源码/文档定稿后严格顺序跑一次：Rust fmt --all -- --check；cargo +1.88.0 test --locked --workspace --jobs 1；corepack pnpm typecheck；corepack pnpm build；corepack pnpm test。不要并发完整测试、Rust或build，避免Windows句柄/网络/重建窗口争用。记录所有失败/跳过/既有警告，若故障先定位，不为掩盖环境改产品或测试重试。代码后改就针对新增影响补验证。

Git用单次-c user.name=mengzhiyu -c user.email=86341963+7mengyu@users.noreply.github.com，不改global，不包含controller的SDD改动。完整报告 .superpowers/sdd/multiplayer-town/final-fix-report.md：逐项I1-I6/M1-M3结果、所有关键RED/GREEN命令与输出、复用/最小化判断、完整验证、commits、文件和未检查风险。每个关键节点发一行简报，不必停等controller。最终简报仅状态、commit、一行测试、报告路径、未解决项。
