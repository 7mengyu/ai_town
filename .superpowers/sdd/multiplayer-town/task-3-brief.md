# T4.3 房主离场与权限收口（任务说明）

## 来源与范围

先读 Agent.md 与 src/AGENTS.md。工作目录 E:/otherfile/my_project/my_town，源码在 src/。
需求权威：src/docs/spec/2026-12-02-multiplayer-town-spec.md 第 3.1、4.2、4.8、6.7 节。
实施计划：src/docs/plans/2026-12-02-multiplayer-town-plan.md 第 5.2 节 T4.3。
在 T4.2 通过评审后的代码上工作，不重做玩家列表。T4.1/T4.6 已完成，不扩大为整体公网部署或全面安全加固。T4.4 手机专门适配后续单独做，T4.5 用户要求最后再讨论。

## 计划原文

- 先写测试：房主离线后管理操作被拒，管理员仍可介入；非房主无法调用世界内管理命令。
- 实现：房主判断按世界成员，不按连接；世界内 WS 的 `set_speed`、世界设置、`reset_world`、模型设置按管理员/房主校验。
- 实现：玩家 token 绑定 `world_id` 并在 host 校验世界成员，替代当前“有任意有效 token 即可连入”的临时边界。
- 实现：房主/管理员管理角色库（若保留 spec 4.8 的房主管理需求）；否则同步修正 spec。
- 验收：manager、host 测试。

## 必须守住的行为

- 房主来自管理员对该世界的指派；普通成员无权通过 WS 暂停、修改世界设置或重置共享世界。房主离场不自动给普通成员管理权，世界继续运行，服务器管理员仍可介入。
- 全局模型配置与密钥仅服务器管理员可读写、重启内置模型、测试模型连接；普通房主只有其世界的管理权。保留页面必要的非敏感状态，不能把密钥广播给非管理员。
- 世界成员与身份验证由服务端独立完成，不能信任 URL 自报 player、前端显示状态或客户端携带的未签名角色。token 必须按当前世界验证；其他世界有效 token 不能接入当前世界。继续保护昵称、身份、过期等声明。
- 管理服务受信内部 session 连接仍能建角色、查询与管理；玩家 token 不能伪装成受信 session。单独 host 的旧单机使用路径保持兼容。
- 前端非房主隐藏相应管理入口；模型管理只向管理员提供；必须覆盖原先自动 get_model_config 与设置齿轮等接入点，避免隐藏入口但仍自动发出无权请求。
- 角色库需求按计划明确允许的两个方向选择最小一致方案：若保留房主管理，则完成对应服务端校验与界面；若维持全服角色库仅服务器管理员维护，则同步消除 spec/plan 中矛盾承诺，报告所作判断。不能仅增加客户端入口或放开所有玩家。
- 对所有 WS 管理命令做集中、可读的分类与校验，复用现有错误回执、用户/成员存储和模式；不新增通用权限框架、依赖或未来预留配置。对改动触及的危险写入与全局密钥访问留真实调用路径测试。

## 测试与验证

严格 TDD：先写关键行为测试，运行确认因缺失权限/世界隔离而失败，再写最小实现。覆盖普通成员拒绝、房主可管理自己世界、管理员介入、跨世界凭据拒绝、受信连接与单机兼容、客户端不能伪造权限；按实现需要覆盖运行中角色/成员变更，不得把过期授权无限保留。

所有 Rust 测试设置 CARGO_BUILD_JOBS=1、RUST_TEST_THREADS=1，并且命令带 --jobs 1（本机并行网络测试会超过启动窗口；串行完整测试已验证可通过）：
C:/Users/scydr/.cargo/bin/cargo.exe +1.88.0 test --locked --workspace --jobs 1
C:/Users/scydr/.cargo/bin/cargo.exe +1.88.0 fmt --all -- --check
corepack pnpm test
corepack pnpm typecheck
corepack pnpm build

从 src/ 运行。涉及 loopback socket 和测试子进程的命令使用 require_escalated（默认沙箱实际返回 connect EACCES，导致前端 prefab 挂起）；纯逻辑、typecheck/build 可默认环境。Corepack 设置 COREPACK_HOME=C:/Users/scydr/AppData/Local/node/corepack，COREPACK_ENABLE_NETWORK=0；Cargo 下载缓存已有，必要时 CARGO_HTTP_PROXY=socks5h://127.0.0.1:1080。

只改 src/ 内本任务代码与必要的既有文档。中文 commit，不包含 controller 的 progress.md。Git 作者用单次命令参数 -c user.name=mengzhiyu -c user.email=86341963+7mengyu@users.noreply.github.com（当前已连接 GitHub 认证账号，勿写 global 配置）。不 push、不合并 main、不 force push。不要生成新说明文档。实现者不派发任何子 agent，独立评审由 controller 派发。

完整报告写 .superpowers/sdd/multiplayer-town/task-3-report.md，包含 RED/GREEN 命令与输出、完整验证结论、文件/提交、决策与风险；回复只给状态、commit、测试摘要和报告路径。

