# T4.6 登录页与失败锁定 - 实施报告

- 分支：`feat/multiplayer-town`
- 提交：`3b99dbaa`
- 状态：DONE

## 改动摘要

### 后端 (Rust, crates/manager)

| 文件 | 改动 |
|---|---|
| `src/login_guard.rs`（新增） | IP 归一化（IPv4-mapped IPv6 → IPv4）、失败计数、锁定检查（99 天）、持久化到 `<root>/login-locks.json`、读取时清理过期记录、管理员查询/解锁 |
| `src/http.rs` | `Request` 增加 `peer_addr: String` 字段；`reason()` 增加 429 Too Many Requests |
| `src/lib.rs` | 增加 `mod login_guard`；`Options` 增加 `trusted_proxy: bool`（读 `TOWN_TRUSTED_PROXY=1`）；`App` 增加 `login_guard: LoginGuard`；`connection()` 提取 TCP 对端地址并根据 `TOWN_TRUSTED_PROXY` 与回环判断信任 `X-Real-IP` |
| `src/auth.rs` | `login()` 保留原内部逻辑；新增 `login_with_lock()`：先查锁（429 则直接返回不解哈希），成功清零失败记录，失败 401 记录失败并再查锁；`admin_api` 新增 `GET /api/admin/locks` 与 `POST /api/admin/locks/unlock`（均要求已登录管理员） |
| `src/routes.rs` | HTML 登录拦截：未登录 `GET /`、`/index.html`、`/game.html` → 302 `/login.html?next=<原路径>`；已登录 `GET /login.html` → 302 `/`；`static_file()` 放行 `login.html` |

### 前端

| 文件 | 改动 |
|---|---|
| `frontend/town-2d/login.html`（新增） | 独立登录页 HTML |
| `frontend/town-2d/src/loginEntry.ts`（新增） | 登录/注册页签、调用 `/api/auth/login` 与 `/api/auth/register`、成功按 `next` 跳回、`safeNext()` 只接受站内路径 |
| `frontend/town-2d/vite.config.ts` | 构建 input 增加 `login` 入口 |
| `frontend/town-2d/src/launcher/admin.ts` | 管理后台新增「登录锁定」区：`load()` 并发取 `/api/admin/locks`，逐行显示 IP、失败次数、锁定截止时间与解锁按钮；没有锁定时显示空提示 |

### 测试

| 文件 | 测试 | 覆盖 |
|---|---|---|
| `tests/common/mod.rs` | 夹具增加 `login.html` 与 `game.html` | |
| `tests/http.rs` | 5 个新集成测试 + 修复 1 处旧断言 | HTML 重定向、IP 锁定 5 次、清零、重启持久化、无代理不信任 X-Real-IP |
| `frontend/town-shared/tests/login-lock.test.mjs`（新增） | 1 个纯逻辑测试 | `safeNext` 接受站内路径、拒绝外链与双斜线 |

## TDD 红/绿证据

### 红阶段

```
test html_redirect_when_not_logged_in ... FAILED  (期望 302 实际 200)
test ip_lock_after_5_login_failures ... FAILED    (期望 429 实际 401)
test lock_persists_across_restart ... FAILED      (期望 429 实际 200)
test successful_login_resets_failure_count ... FAILED  (期望 429 实际 401)
test ignores_x_real_ip_without_trusted_proxy ... FAILED  (期望 429 实际 401)
```

### 绿阶段

- **manager 全部 53 测试通过**（3 单元 + 50 集成），零回归
- **全 workspace 测试通过**：kernel 43、host 146、agent 3、protocol 5、manager 53，0 failures
- **前端测试**：`login-lock.test.mjs` 1 pass；全部测试 pass（含既有 34 个）
- **cargo fmt --check**：通过
- **corepack pnpm typecheck**：通过
- **corepack pnpm build**：成功，产出 `dist/assets/login-*.js`，仅有既有 chunk 体积提示

## 验证命令结果

```powershell
# Rust 全量测试
$env:CARGO_BUILD_JOBS='1'; cargo +1.88.0 test --locked --workspace --jobs 1
# => test result: ok. 0 failed（所有 crate）

# 格式检查
cargo +1.88.0 fmt --all -- --check
# => 无输出 = 通过

# 前端测试
corepack pnpm test
# => 全部 pass（含 login-lock.test.mjs）

# 类型检查
corepack pnpm typecheck
# => Done

# 构建
corepack pnpm build
# => 成功（仅有既有 chunk 体积提示）
```

## 遗留/风险

1. **共享 NAT 连带锁定**：99 天 IP 锁定会连带影响共享 NAT/公司/校园网的其他用户；策略已确认，管理员解锁兜底。
2. **会话不持久化**：管理服务重启后登录会话丢失（已有遗留），但锁定状态持久化到文件，重启后仍生效。
3. **注册/加入接口无限流**：本任务只在登录接口做 IP 锁定；注册、加入等接口的限流与失败退避仍未实现（不在本任务范围）。