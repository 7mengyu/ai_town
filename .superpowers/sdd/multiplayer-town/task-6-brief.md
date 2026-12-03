# T4.6 登录页与失败锁定（任务说明）

## 项目上下文

多人联机小镇阶段 4，任务 T4.6。分支 `feat/multiplayer-town`，仓库根 `E:\my_project\my_town`。T4.1 已完成；本任务在 T4.2 之前执行。用户明确要求：独立登录页、未登录 HTML 服务端拦截、同一 IP 连续登录失败 5 次锁定 99 天、管理员在管理后台查看并解锁。

依据：
- spec `src/docs/spec/2026-12-02-multiplayer-town-spec.md` 4.2、4.8、6.6、6.7、9、10、12
- plan `src/docs/plans/2026-12-02-multiplayer-town-plan.md` 5.2 T4.6

## 必须实现的行为

1. 新增独立登录页 `login.html`，包含「登录」与「注册」两个页签；注册仍要求注册码。登录/注册调用现有 `/api/auth/login`、`/api/auth/register`，成功后按 `next` 参数回到原页面（只接受以单个 `/` 开头且不以 `//` 开头的站内地址），失败显示服务端错误。
2. 服务端 HTML 拦截：未登录访问 `GET /`、`/index.html`、`/game.html` 返回 302 到 `/login.html?next=<原路径>`；已登录访问 `/login.html` 返回 302 到 `/`。`/assets/*` 与 `/login.html` 保持公开。
3. 登录失败按 IP 记录：连续失败 5 次后锁定该 IP 99 天。锁定期间登录直接返回 429，且不执行口令哈希。成功登录清零该 IP 的失败记录。
4. 锁定状态持久化到数据目录 `<root>/login-locks.json`，服务重启后仍生效；读取时清理已过期记录。
5. 管理后台新增「登录锁定」区：显示 IP、失败次数、锁定截止时间，并提供「解锁」按钮；没有锁定时显示空提示。管理员 HTTP 接口：
   - `GET /api/admin/locks` 返回 `{"locks":[{"ip":"...","failures":5,"locked_until":<unix 秒>}]}`
   - `POST /api/admin/locks/unlock` 请求体 `{"ip":"..."}`，成功返回 `{"ok":true}`
   两个接口都要求已登录且是管理员，服务端独立校验。
6. 取真实 IP：默认用 TCP 对端地址。新增环境变量 `TOWN_TRUSTED_PROXY=1`；仅当对端是回环地址且该变量为真时，信任 `X-Real-IP`（必须是合法 IP），否则用对端地址。IPv4 映射的 IPv6 地址按 IPv4 记录。
7. 未锁定时登录失败仍返回统一的「昵称或口令错误」，不泄露账号是否存在。

## 关键代码入口

- `crates/manager/src/http.rs`：`Request` 增加 TCP 对端地址；`read_request` 里取 `stream.peer_addr()`。
- `crates/manager/src/lib.rs`：`Options` 增加 `trusted_proxy`（读 `TOWN_TRUSTED_PROXY`）；`App` 增加登录锁定组件；`connection` 已能拿到 `TcpStream`。
- 新增 `crates/manager/src/login_guard.rs`（或同等独立模块）：锁定记录读写、失败/成功/查询/解锁；使用 `crate::storage::write_json` 持久化；进程内用 `Mutex` 串行读改写。
- `crates/manager/src/auth.rs`：`login` 路由接锁定检查与失败记录；`admin_api` 增加 `/locks`、`/locks/unlock`；新增可返回 `Option<User>` 的登录态判断给 HTML 路由用。
- `crates/manager/src/routes.rs`：HTML 登录拦截；`static_file` 允许 `login.html`。
- `frontend/town-2d/login.html`、`frontend/town-2d/src/loginEntry.ts`（可加 `login.css`）：独立登录页；Vite `build.rollupOptions.input` 增加 `login` 入口。
- `frontend/town-2d/src/launcher/admin.ts`：管理后台新增「登录锁定」区；`load()` 增加 `GET /api/admin/locks`。
- 管理服务测试夹具 `crates/manager/tests/common/mod.rs`：web 目录补写 `login.html`；现有 `crates/manager/tests/http.rs` 中 `GET /` 未登录仍期望 200 的断言要改成 302。

## TDD 要求

先写失败测试并运行确认失败原因正确，再实现。至少覆盖：

1. manager 集成测试：未登录 `GET /`、`/index.html`、`/game.html` 返回 302 且 `Location` 指向 `/login.html?next=...`；未登录 `GET /login.html` 返回 200；登录后 `GET /` 200、`GET /login.html` 302 到 `/`；`/assets/app.js` 未登录仍 200。
2. manager 集成测试：同一 IP 连续 5 次错误口令后登录返回 429；此时用正确口令仍 429；管理员 `GET /api/admin/locks` 能看到该 IP 和解锁时间；`POST /api/admin/locks/unlock` 后正确口令登录成功；普通用户调用管理接口 403。
3. manager 集成测试：成功登录会清零之前的失败次数（例如先错 2 次、再成功、再错 4 次仍不锁，第 5 次才锁）；重启管理服务后锁定仍生效（复用 `Manager::start_at` 同一数据目录）。
4. 前端纯逻辑/接口测试：登录页 `next` 参数只接受站内路径，管理后台锁定列表的整理（空列表、按锁定时间显示、解锁按钮目标 IP）。测试放 `frontend/town-shared/tests/*.test.mjs` 或 `scripts/tests/*.test.mjs`，不写 DOM 快照。
5. 不写界面排列、批量字段变体或纯样式测试。

测试命名与注释用中文，禁止 emoji。

## 验证命令

在 `E:\my_project\my_town\src` 下：

```powershell
$env:CARGO_BUILD_JOBS='1'
C:\Users\scydr\.cargo\bin\cargo.exe +1.88.0 test --locked --workspace --jobs 1
C:\Users\scydr\.cargo\bin\cargo.exe +1.88.0 fmt --all -- --check
corepack pnpm test
corepack pnpm typecheck
corepack pnpm build
```

Rust 必须加 `--jobs 1`：本机页面文件不足，默认并行链接会报 os error 1455。所有测试必须通过；build 只允许既有 chunk 体积提示。

## 边界

- 只改 `src/` 内文件。import 放文件顶部。禁止 emoji。YAGNI。
- Windows 用 rg，不用 grep。
- 不要开子 agent。
- 不合并 main、不 force push、不推送远端。
- 中文 commit，只提交本任务相关改动。
- 不实现注册/加入接口的限流，不做账号维度锁定，不改变现有口令哈希。
- 99 天锁定会连带共享 NAT 用户，这是确认过的策略；用管理员解锁兜底。

完整报告写到 `E:\my_project\my_town\.superpowers\sdd\multiplayer-town\task-6-report.md`；回复只给状态、commit、一行测试摘要、风险。