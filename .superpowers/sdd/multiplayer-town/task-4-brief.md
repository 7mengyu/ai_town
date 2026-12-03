# T4.4 手机端适配（任务说明）

工作目录 E:/otherfile/my_project/my_town，源码 src/。先读 Agent.md、src/AGENTS.md；需求为 src/docs/plans/2026-12-02-multiplayer-town-plan.md 第5.2节T4.4 与 spec 第4.10节。基于T4.3评审通过的最终接口继续，不重复权限收口。

## 计划原文

- 先写测试：角色选择、玩家列表在紧凑布局下可用。
- 实现：按 `data-layout`、`data-input` 分支调整。
- 验收：手机尺寸下手工验收。

## 范围与边界

- 沿用现有手机/桌面布局和输入分支，不新增设备协议或另建客户端。
- 先检查现有角色面板、玩家名单HUD和布局规则。已满足的行为按Ponytail复用并在报告说明；确有缺口先写有意义的失败测试再修复，不为了TDD制造无意义新功能。
- 验证紧凑手机视口中的关键可用性：角色选择及操作可达，长昵称/角色名不会制造水平溢出，名单有内容时可读、为空或断线时隐藏；弹层/滚动不会阻断关闭、返回等必要操作。
- 维持T4.3服务端权限和对应客户端入口限制；视图分支不改变控制协议或权限。
- 测试只留关键行为与可用性回归，复用已有脚本/浏览器能力；不保留DOM快照、界面排列、源码字符串断言或批量尺寸变体测试，不为少量测试引入依赖。
- 选一个常见窄屏尺寸实际检查并记录尺寸、输入模式和结果。真实用户阶段2/3/4统一验收仍未执行，不能用自测冒充用户验收。
- 只改src/内本任务代码和必要既有文档；无emoji、imports顶部、YAGNI；中文commit。不推送、不合并main、不forcepush。不要派任何子agent，不修改controller的progress.md。

## 验证与环境

在src/运行 corepack pnpm test、corepack pnpm typecheck、corepack pnpm build；先RED再GREEN。Corepack环境 COREPACK_HOME=C:/Users/scydr/AppData/Local/node/corepack、COREPACK_ENABLE_NETWORK=0。完整pnpm测试涉及回环与子进程，使用require_escalated；typecheck/build可默认沙箱。不要与Rust测试并发运行完整pnpm测试。

若改动Rust或协议，其测试必须设置 CARGO_BUILD_JOBS=1、RUST_TEST_THREADS=1，并使用 C:/Users/scydr/.cargo/bin/cargo.exe +1.88.0 test --locked --workspace --jobs 1；Rust fmt命令使用+1.88.0。纯前端改动不重复已验证且未变化的完整Rust套件。

临时Git作者参数 -c user.name=mengzhiyu -c user.email=86341963+7mengyu@users.noreply.github.com；仅提交本任务文件，不改global配置。

报告写 .superpowers/sdd/multiplayer-town/task-4-report.md，包含已复用/实际修改、RED/GREEN命令及输出、完整验证、手机尺寸检查证据、提交、风险与待用户验收。最终回复仅状态、commit、一行测试摘要、报告路径与疑点。

用户要求每完成一个T任务由controller告知；T4.5最后再讨论，不启动长期运行。

## 收口交接

手机适配完成后，在既有plan的阶段4中补充一份精简统一手工验收清单（不要新增说明文档）：阶段2登录/注册/邀请/成员与房主权限、阶段3角色创建与死亡/断线/收回、阶段4登录跳转和IP锁定解锁、匿名玩家名单、房主离场和手机后台世界继续运行、公告和道具的普通成员只读入口、权限变更重连、窄屏角色/名单操作。参考既有阶段2/3验收步骤，不复制长篇说明。明确用户验收尚未进行；T4.5留最后讨论。登录锁定测试应保留一个已登录管理员会话用于解锁；使用隔离的测试数据，避免重置真实存档。
