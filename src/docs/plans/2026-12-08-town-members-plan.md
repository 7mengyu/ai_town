# 小镇成员列表与管理实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox syntax for tracking.

**Goal:** 在管理后台展开对应小镇的成员名单，安全地指派房主和移出普通成员。

**Architecture:** 前端复用管理后台已读取的用户和成员信息，为每镇维护展开和操作状态，局部更新成员面板。后端在现有成员文件锁和原子写入链路中补充移出操作，复用 host 的在线授权复核断开被移出的普通成员。

**Tech Stack:** TypeScript、原生 DOM/CSS、Node test、Rust 1.88.0、现有 manager/host 集成测试。

**Spec:** [小镇成员折叠列表与管理规格](../spec/2026-12-08-town-members-spec.md)，来源为用户已确认方案。

## 全局约束

- 先 spec 后 plan，再实现；本计划不扩大已确认的成员管理范围。
- 开发采用 TDD 和子 agent；在新的 `codex/` 分支工作，不合并、不推送、不提交已有其他修改。
- 保留已有邀请码、性能和单端口改动。只修改 `src/` 内本任务文件，不新增运行依赖。
- 独立临时数据和 mock 模型，不改正式账号、存档、密钥、`.env.acceptance`、63000 配置；不强制终止现有服务。
- 当前管理员后台是本轮唯一 UI 入口；账号全局管理仍使用既有用户区。
- 规格已获用户确认，当前按用户「按这个方案实现」的授权连续执行，不再重复请求实施许可。

## Review Focus

- 异步迟到：移出或指派后旧名单请求不得恢复旧成员；由 Task 2 的延迟响应回归覆盖。
- 列表错误：初始成员读取失败不能显示为 0 人，刷新失败必须可见；由 Task 2 的失败/重试回归覆盖。
- 授权竞争：成员移出与房主指派必须在现有成员锁内判断房主身份；由 Task 1 的房主保护与保留文件断言覆盖，并审查锁范围。
- 管理员特权：全服访问不会因删成员而撤销；由 Task 1 后端拒绝及 Task 2 UI 提示覆盖。
- 数据边界：只移除指定镇关系，角色、账号及另镇成员必须保留；由 Task 1 真实临时目录断言覆盖。

## Task 1：成员移出接口与连接失效

**Files:**
- Modify: `crates/manager/src/members.rs`
- Modify: `crates/manager/src/routes.rs`
- Test: `crates/manager/tests/members.rs`
- Test: `crates/manager/tests/world_proxy.rs`（仅真实世界端到端需要时）

**Interfaces:**
- Consumes: `Members::managed(id, actor)` 的锁、现有账号查询、`storage::write_json`、host `TownAccess`。
- Produces: `POST /api/towns/<id>/members/remove`，JSON `{ user_id: string }`，200 `{ ok: true }`。
- Error contract: 401 未登录；403 非管理者或目标为管理员；404 小镇/成员不存在；400 user_id 缺失、空或非字符串；409 目标为当前房主。

- [x] 在现有真实管理服务夹具中先添加关键流程回归：普通成员被房主或管理员移出，列表/权限变化、其他镇/角色/账号保留、重复移出为 404、持邀请码可再次加入。
- [x] 添加拒绝与不修改数据的断言：普通成员操作、移出房主、移出管理员、无效 user_id、小镇不存在；运行新用例确认缺少接口而失败。
- [x] 在 `members.rs` 增加最小移出方法，复用受管文件锁，按 spec 检查权限及目标并原子替换当前镇 `members.json`。在 `routes.rs` 接入当前 JSON 写接口，不新增协议或关镇行为。
- [x] 增加真实 manager + 真实 mock host 的接口到断线回归：成员在世界中被移出后 5 秒内断线，旧 endpoint 不能重连，另一个连接仍可查询；不得用 fake host 声称已验证权限复核。
- [x] 运行 `cargo +1.88.0 test --locked -p manager --test members --target-dir target/member-management` 及相关世界连接测试，确认新用例从红转绿。执行变更 Rust 文件格式检查。

## Task 2：各镇独立折叠和成员管理 UI

**Files:**
- Modify: `frontend/town-2d/src/launcher/admin.ts`
- Modify: `frontend/town-2d/src/launcher/account.css`
- Test: `frontend/town-shared/tests/admin-codes.test.mjs`（沿用真实 TS 模块执行夹具）

**Interfaces:**
- Consumes: 既有成员 GET、用户表、管理员指派 POST，以及 Task 1 新接口。
- Produces: 每镇唯一可访问折叠按钮和名单区域；点击操作只写/重读该镇接口，不全量刷新后台。

- [x] 扩展现有测试夹具的必要 DOM 行为，先添加并运行失败用例：两镇独立展开、名单关联昵称/身份/加入时间；读取失败与空名单不同、失败可重试。
- [x] 添加关键管理行为的失败回归：取消不写入，确认移出防重入且成功更新人数；失败保留名单并恢复按钮；指派更新新旧房主，管理员/房主移出保护；迟到名单不能覆盖新状态。
- [x] 在 `admin.ts` 中用已有 DOM helper 创建成员按钮和面板，用每镇展开/处理中状态和请求版本维持局部更新；复用 `window.confirm` 与现有反馈。保留原有房主选择框及邀请码功能，既有指派按钮也走同一局部更新链路。
- [x] 在 `account.css` 增加与当前 admin 风格一致的成员区域、长昵称换行及窄屏布局；保留禁用态、键盘焦点和原有邀请码样式。
- [x] 运行 `node --test frontend/town-shared/tests/admin-codes.test.mjs`，确认新回归从红转绿且既有邀请码与注册码行为不回归。运行两包类型检查和前端构建。

## Task 3：整体验证与交付测试步骤

**Files:** 产品不扩展新范围；必要的临时验收脚本/数据保存在被忽略的 `.local/member-management/`。

- [x] 独立 reviewer 检查 Task 1、2 修改，重点复核权限、锁、异步迟到、成员读取失败、DOM 展开与焦点、既有未提交修改的保留。
- [x] 运行相关 manager 集成测试与 host 原有成员授权回归，前端全部关键回归，修改文件格式检查；前端构建/类型检查，后端独立目标目录构建。
- [x] 在独立端口/数据目录启动同一最终构建，真实浏览器验证至少两镇展开、成员昵称身份、指派、取消/确认移出、人数变化、保护提示、窄屏显示。使用 mock 模型，不操作正式世界。
- [x] 更新已有 `README.md` 或 `docs/README.md` 的成员管理使用说明，仅记录最终行为，不将临时测试记录加入说明。
- [x] 交付 spec/plan 链接、实测结果、未完成项和用户逐步测试方法。若 63000 尚未切换新后端，明确说明要先保存/关闭测试世界并重启新程序，不能只刷新页面。

## 验证命令

```powershell
# 在 src 中，独立目标目录避开正在运行的 EXE
cargo +1.88.0 test --locked -p manager --target-dir target/member-management
cargo +1.88.0 build --locked -p host -p manager --bins --target-dir target/member-management
node --test frontend/town-shared/tests/*.test.mjs
corepack pnpm typecheck
corepack pnpm build
git diff --check
```

若 Corepack 的 pnpm 下载受限，直接使用已安装的 TypeScript/Vite/Prettier 执行同等检查，不为此增加依赖。全库既有格式或 lint 失败单独列出，不顺手重写无关文件。

## 2026-12-09 提交状态

用户已要求更新到远端，授权提交并推送当前开发分支，取代上述开发阶段“不提交、不推送”的约束；不合并 main、不发布 tag。已由新 agent 独立核对成员管理说明与源码，未发现功能描述不符。逐条用户实机验收尚未反馈，不能记录为已通过。
