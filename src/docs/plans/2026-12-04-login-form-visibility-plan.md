# BUG-001：独立登录页可见性修复计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development。按下列任务先复现失败，再最小修复和验证。

**Goal:** 恢复登录输入框、主按钮及登录/注册区域的正常显示。
**Architecture:** 登录入口复用 `town-shared/style.css` 的主题、基础组件和 hidden 规则，账号 CSS 保持现有职责。
**Tech Stack:** TypeScript、CSS、Vite、Node.js、Chrome DevTools 1.15.0。
**Spec:** `src/docs/spec/2026-12-04-login-form-visibility-spec.md`（仓库根目录相对路径）。

## Global Constraints

- 只在 `src/` 内修改；复用现有样式，不新增依赖、主题或重复变量。
- 保留现有登录、注册、错误提示与 next 跳转逻辑；不改 Rust、权限或存档。
- 服务由用户启动、停止或重启，助手和子 agent 均不得代启停；不替用户提交实际账号表单。
- 保留当前 `feat/multiplayer-town` 分支和已有未提交文档改动；不合并、不推送。
- 使用子 agent 实施；先写并运行真实行为检查确认 RED，再实现 GREEN，不保留实现字符串断言。

## Review Focus

- 独立 login.html 必须自行获得主题与基础样式，不依赖先打开其他页面。
- hidden 在 grid 容器上必须生效，切换登录/注册还须保持正确的 required 状态。
- 桌面与 375 × 667 均可看到、聚焦和输入昵称与口令，无横向溢出。
- 页签切换不提交表单；现有错误提示与 next 返回逻辑保留。
- 前端先构建再全量测试，用户服务和正在操作的标签页不被重启或接管。

### Task 1: 修复独立登录页并完成行为回归

**Files:**
- Modify: `src/frontend/town-2d/src/loginEntry.ts`。
- Optional: `src/frontend/town-2d/src/launcher/account.css`，仅在公共入口仍不能满足规格时改动并说明原因。
- Check: `src/.local/login-form-visibility/` 下的真实浏览器检查与证据；优先使用现有框架，不新增依赖。
- Record: 更新本 spec/plan 状态与多人计划 §5.4 的 BUG-001，保留其他任务记录。

**Interfaces:** 消费已有 `town-shared/style.css`、`launcher/account.css` 和现有 DOM 表单；不新增接口。

- [x] Step 1：阅读 spec、根目录 Agent.md 与 src/AGENTS.md；编写可重复浏览器检查。在独立标签页验证输入框边框非零、背景非透明、主按钮背景可辨识；默认注册码计算样式为 none 且非必填；注册时可见且必填，切回可隐藏；验证聚焦和窄屏无横向溢出。页签切换不得触发登录/注册提交。
- [x] Step 2：在修改实现前运行上述检查，保存命令与预期原因的失败输出；不把命令转义或测试接入错误当作 RED。
- [x] Step 3：在登录入口补齐公共样式依赖，公共样式先于账号样式。若页签按钮默认 submit 会导致切换提交，用原生 button 类型完成最小修正，不改请求处理。
- [x] Step 4：运行 `corepack pnpm typecheck`，再运行 `corepack pnpm build`；在用户已有服务上重读独立验证页，以同一行为检查确认桌面及 375 × 667 GREEN。构建后的页面由现有 preview 服务读取，不重启服务。
- [x] Step 5：构建结束后运行 `corepack pnpm test` 和 `git diff --check`，记录准确通过/跳过数与既有构建提示；若沙箱不允许回环网络，使用明确授权的单次命令权限，不代启服务。
- [x] Step 6：实施者自查并写报告，主 agent 派独立只读 reviewer 核对规格、代码与验证证据。更新 BUG-001 为“修复完成，待用户复测”，交用户刷新验证。只暂存/提交本任务明确文件时不得带入已有其他改动；本轮默认保留工作区供复核，不合并、不推送。

## 执行记录

- 实施者：`fix_login_visibility`；仅改动 `loginEntry.ts` 的公共样式导入和两个页签的 `type=button`，其余请求逻辑保持原有实现。
- 同一真实浏览器检查先 RED（退出 1），后 GREEN（退出 0），桌面及 375 × 667 的样式、hidden/required、焦点输入、无误提交和无横向溢出均有行为证据。
- `corepack pnpm typecheck`、`corepack pnpm build`、`git diff --check` 均退出 0。构建完成后 `corepack pnpm test` 退出 0，69 通过、0 失败、2 项既有 Windows 条件跳过；仅既有 Vite 分块体积提示。
- 实施报告及日志：`src/.local/login-form-visibility/task-1-report.md`；独立评审 `task-1-review.md` 为规格通过、质量 Approved，无 Critical／Important／Minor 问题。用户刷新复测待完成，无合并或推送。
