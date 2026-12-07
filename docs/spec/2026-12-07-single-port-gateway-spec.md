# 单端口入口与世界 WebSocket 代理 规格

日期：2026-12-07

## 背景

当前部署由 Nginx 的 63000 端口反向代理 `town-manager` 的 5174 端口，页面和 HTTP API 已经走单端口。但打开小镇后，`town-manager` 返回给浏览器的是：

```text
ws://<访问主机名>:<40000-41999 随机端口>/?player=<token>
```

浏览器会直连世界进程端口，所以公网必须额外放行 `40000-41999`。这与“公网只开一个端口”的目标冲突，也把自研的世界进程直接暴露在公网。

## 目标

1. 公网只开放一个 TCP 端口：Nginx 的 `63000`。
2. 世界 WebSocket 也走 `63000`：
   浏览器 -> Nginx -> `town-manager` -> 本机世界进程。
3. 世界进程只监听 `127.0.0.1`，公网无法直达。
4. 未登录只能访问登录页；登录失败按真实客户端 IP 锁定（保持现有行为）。
5. 已登录用户通过 `63000` 访问页面、API 和世界连接，行为与现在一致。

## 非目标

- 不做登录 IP 白名单。
- 不做会话绑定 IP（登录后换 IP 不强制失效）。
- 不做 HTTPS/wss。当前页面和世界连接仍是明文，TLS 需要另立需求。
- 不改动登录失败锁定的天数和阈值。

## 现状

- `town-manager`（`src/crates/manager`）监听 5174，负责页面、账号、小镇列表和拉起世界进程。
- 每个世界由 `host`（`src/crates/host`）监听一个随机端口，浏览器直连。
- 前端 `createConnection` 直接 `new WebSocket(endpoint)`（`src/frontend/town-shared/src/connection.ts`）。
- 未登录访问 `/`、`/index.html`、`/game.html` 会 302 到 `/login.html`（`src/crates/manager/src/routes.rs`）。
- 登录失败按 IP 锁定：连续 5 次锁 99 天（`src/crates/manager/src/login_guard.rs`）。
- 通过 Nginx 访问时，Nginx 传 `X-Real-IP`，`town-manager` 设置 `TOWN_TRUSTED_PROXY=1` 后使用真实 IP。

## 方案

采用 manager 内置 WebSocket 代理：

1. `town-manager` 返回给浏览器的世界地址改为同源相对路径：

   ```text
   /world/<小镇ID>?player=<玩家token>
   ```

2. 前端把相对路径拼成当前页面的 WebSocket 地址：

   - `http://IP:63000` -> `ws://IP:63000/world/<小镇ID>?player=...`
   - `https://...` -> `wss://...`（为将来留出，不在本次启用 HTTPS）

3. `town-manager` 在 5174 上识别 `/world/` 的 WebSocket 升级请求：

   - 校验 Host 白名单。
   - 从路径取小镇 ID，从 query 取 player token。
   - 只接受当前正在运行的小镇，端口从内部运行表取，绝不接受客户端指定端口。
   - 作为 WebSocket 客户端连接 `ws://127.0.0.1:<世界端口>/?player=<token>`，让世界进程继续校验签名、过期时间和成员关系。
   - 双向转发消息，任一侧关闭或出错时结束另一侧。

4. 世界进程绑定地址由 `TOWN_WORLD_BIND` 控制：

   - 容器部署设置 `TOWN_WORLD_BIND=127.0.0.1`。
   - 不设置时保持现有逻辑（manager 监听非回环地址时世界也监听 `0.0.0.0`），避免破坏局域网直连玩法。

5. Nginx 增加 `/world/` 的 WebSocket 升级转发到 `127.0.0.1:5174`，其余路径保持现有反向代理。

6. 阿里云安全组只需要放行 `63000/TCP`；`40000-41999/TCP` 可以关闭。

## 关键约束

- 代理只能连接内部运行表中的世界端口，不能成为任意端口转发器。
- player token 不落日志；manager 只把它原样转给世界进程。
- 世界进程的 token 校验、过期和成员校验保持不变，代理不提升权限。
- 前端继续兼容绝对 `ws://` 地址（录像、测试、旧入口），相对路径只是新增能力。
- 未登录页面拦截、API 鉴权和登录 IP 锁定行为不变。

## 验收标准

1. 未登录访问 `http://8.138.85.19:63000/` 被重定向到 `/login.html`。
2. 登录后打开内置小镇，浏览器 DevTools 的 WebSocket 地址是 `ws://8.138.85.19:63000/world/<小镇ID>?player=...`。
3. 上面这条连接可以正常收到世界消息，角色可以移动、对话。
4. 服务器上 `ss -ltnp` 显示世界进程只监听 `127.0.0.1:<端口>`。
5. 公网访问 `8.138.85.19:40000-41999` 不应有服务可达；安全组可以只保留 `63000`。
6. 同一 IP 连续登录失败 5 次仍会锁定 99 天，管理员后台可以解锁。
7. `cargo test -p manager`、`cargo build --locked -p manager -p host`、`corepack pnpm typecheck`、`corepack pnpm test` 通过。

## 风险

- 代理多一层转发，世界消息延迟略微增加；消息仍是 JSON 文本，转发不做解析。
- 如果代理线程没有正确关闭，可能留下连接线程；实现时要设置读超时并在任一侧断开后退出。
- 明文 `ws://` 和 HTTP 的中间人风险不变；单端口不解决加密问题。
- 世界进程绑定 `127.0.0.1` 后，未经过 manager 的局域网直连玩法不再可用；需要时通过 `TOWN_WORLD_BIND` 显式放开。