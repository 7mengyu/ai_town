# 单端口入口与世界 WebSocket 代理 实现计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 公网只开放 Nginx 的 63000 端口，世界 WebSocket 经 `town-manager` 代理到只监听回环的世界进程。

**Architecture:** `town-manager` 返回相对世界地址 `/world/<镇ID>?player=<token>`；前端拼成当前站点的 `ws(s)://` 地址；`town-manager` 在 5174 上识别 `/world/` 升级请求，从内部运行表取世界端口，双向转发 WebSocket。Nginx 只做普通 HTTP 和 WebSocket 升级转发。

**Tech Stack:** Rust 1.88（manager、host、tungstenite 0.21）、TypeScript（town-shared）、Nginx、Docker Compose。

**Spec:** `docs/spec/2026-12-07-single-port-gateway-spec.md`

## Global Constraints

- 以 `src/AGENTS.md` 为准：不新增说明文档；实现说明写在源码注释里；测试只保留关键行为和回归，优先完整调用路径。
- 不改变 player token 的签名、过期和成员校验，代理只转发，不提升权限。
- 代理只能连接内部运行表中的世界端口，禁止客户端指定目标端口。
- 保留绝对 `ws://` endpoint 的兼容，相对路径是新增能力。
- 不提交 git；不修改远程服务器，部署验证由主会话完成。
- 代码注释和日志使用中文，不出现 emoji。

---

## Review Focus

- 未运行或已关闭的小镇访问 `/world/` 时，代理必须立即返回错误，不能挂起连接。
- 任一侧断开或出错时，另一侧连接必须释放，不能留下长期线程。
- 前端重连 `reopen` 返回的新 endpoint 也要经过相对路径解析。
- 世界进程只监听 `127.0.0.1` 后，manager 内部的 verify、close、shutdown 仍必须能连上。
- Nginx 的 `/world/` 必须覆盖全局的 `proxy_set_header Connection ""`，否则 WebSocket 握手失败。

---

### Task 1: 前端把世界地址解析为同源 WebSocket

**Files:**
- Create: `src/frontend/town-shared/src/endpoint.ts`
- Modify: `src/frontend/town-shared/src/connection.ts:58-142`
- Modify: `src/frontend/town-shared/src/characters/logic.ts:31-38`
- Test: `src/frontend/town-shared/tests/endpoint.test.mjs`

**Interfaces:**
- Produces: `resolveWorldEndpoint(endpoint: string, origin: string): string`
- Produces: `isMultiplayerEndpoint(endpoint: string): boolean`
- Consumes: 无

- [ ] **Step 1: 写失败测试**

`src/frontend/town-shared/tests/endpoint.test.mjs`：

```js
import test from 'node:test'
import assert from 'node:assert/strict'
import { resolveWorldEndpoint, isMultiplayerEndpoint } from '../src/endpoint.ts'

test('相对世界地址拼成当前站点的 ws', () => {
  assert.equal(
    resolveWorldEndpoint('/world/town-a?player=t', 'http://8.138.85.19:63000'),
    'ws://8.138.85.19:63000/world/town-a?player=t'
  )
})

test('https 页面用 wss', () => {
  assert.equal(
    resolveWorldEndpoint('/world/town-a?player=t', 'https://town.example.com'),
    'wss://town.example.com/world/town-a?player=t'
  )
})

test('绝对 ws 地址保持原样', () => {
  assert.equal(
    resolveWorldEndpoint('ws://127.0.0.1:8787/?player=t', 'http://127.0.0.1:5174'),
    'ws://127.0.0.1:8787/?player=t'
  )
})

test('相对和绝对地址都能识别多人世界', () => {
  assert.equal(isMultiplayerEndpoint('/world/town-a?player=t'), true)
  assert.equal(isMultiplayerEndpoint('ws://host:8787/?player=t'), true)
  assert.equal(isMultiplayerEndpoint('/world/town-a'), false)
  assert.equal(isMultiplayerEndpoint(''), false)
})
```

- [ ] **Step 2: 运行测试确认失败**

Run（在 `src/` 下）：`node --test frontend/town-shared/tests/endpoint.test.mjs`
Expected: FAIL，模块不存在。

- [ ] **Step 3: 新建 `endpoint.ts`**

```ts
/** 相对世界地址拼成当前站点的 ws/wss；绝对地址原样返回。 */
export function resolveWorldEndpoint(endpoint: string, origin: string): string {
  if (!endpoint.startsWith('/')) return endpoint
  const page = new URL(origin)
  const scheme = page.protocol === 'https:' ? 'wss:' : 'ws:'
  return `${scheme}//${page.host}${endpoint}`
}

/** 地址里带 player 参数就是多人世界；相对地址用固定 base 解析。 */
export function isMultiplayerEndpoint(endpoint: string): boolean {
  if (!endpoint) return false
  try {
    return !!new URL(endpoint, 'http://localhost').searchParams.get('player')
  } catch {
    return false
  }
}
```

- [ ] **Step 4: 接入 `connection.ts`**

导入 `resolveWorldEndpoint`，把 `let endpoint = url` 改为：

```ts
let endpoint = resolveWorldEndpoint(url, location.href)
```

`reopen()` 成功后的赋值改为：

```ts
.then((next) => (endpoint = resolveWorldEndpoint(next, location.href)))
```

- [ ] **Step 5: 复用 `isMultiplayerEndpoint`**

删除 `characters/logic.ts` 里的实现，改为：

```ts
export { isMultiplayerEndpoint } from '../endpoint'
```

`gameShell.ts` 的导入路径保持不变。

- [ ] **Step 6: 运行前端测试和类型检查**

Run（在 `src/` 下）：

```sh
node --test frontend/town-shared/tests/endpoint.test.mjs
corepack pnpm typecheck
```

Expected: 全部通过。

- [ ] **Step 7: 不提交**

---

### Task 2: manager 返回相对世界地址

**Files:**
- Modify: `src/crates/manager/src/hosts.rs:103-134,220-274,371-380`
- Test: `src/crates/manager/tests/network.rs`（如已有 endpoint 断言则更新）

**Interfaces:**
- Consumes: 无
- Produces: `Hosts::player_endpoint(&self, id: &str, player: &User) -> Result<String, ApiError>` 返回 `/world/<id>?player=<token>`

- [ ] **Step 1: 先找现有断言**

在 `src/crates/manager` 下搜索 `ws://`、`endpoint`，确认哪些测试断言了旧地址格式。

Run（在 `src/` 下）：`rg -n "endpoint" crates/manager/tests`

- [ ] **Step 2: 写/改失败测试**

在现有打开小镇的集成测试里，断言返回的 `endpoint`：

```rust
assert!(opened["endpoint"].as_str().unwrap().starts_with("/world/"));
assert!(opened["endpoint"].as_str().unwrap().contains("?player="));
```

如果现有测试只覆盖内部地址，新增一个最小断言即可，不复制整套打开流程。

- [ ] **Step 3: 运行测试确认失败**

Run：`cargo test -p manager`
Expected: 旧实现返回 `ws://...`，断言失败。

- [ ] **Step 4: 修改 `hosts.rs`**

`player_endpoint` 去掉 `host`、`port` 参数，保留签发 token 的逻辑，最后返回：

```rust
Ok(format!("/world/{id}?player={token}"))
```

删除 `browser_endpoint` 函数和它的调用；两处 `self.player_endpoint(id, host, port, player)` 改成 `self.player_endpoint(id, player)`。

- [ ] **Step 5: 运行测试**

Run：`cargo test -p manager`
Expected: 通过。

- [ ] **Step 6: 不提交**

---

### Task 3: manager 代理 `/world/` WebSocket

**Files:**
- Create: `src/crates/manager/src/world_proxy.rs`
- Modify: `src/crates/manager/src/lib.rs:1-30,335-380`
- Modify: `src/crates/manager/src/routes.rs:81-93`
- Modify: `src/crates/manager/src/hosts.rs:284-300`
- Modify: `src/crates/manager/src/ws.rs:12-21`
- Test: `src/crates/manager/tests/world_proxy.rs`

**Interfaces:**
- Consumes: `Hosts::port(&self, id: &str) -> Option<u16>`（本任务新增）
- Consumes: `ws::connect_plain(endpoint: &str) -> Result<Socket, ApiError>`（本任务新增，长期连接，不设 200ms 读超时）
- Produces: `world_proxy::parse_upgrade(head: &str) -> Option<Upgrade>`
- Produces: `world_proxy::serve(app: &App, stream: TcpStream, upgrade: Upgrade)`

`Upgrade` 字段：

```rust
pub(crate) struct Upgrade {
    pub town: String,
    pub player: String,
    pub host: String,
}
```

- [ ] **Step 1: 写 `parse_upgrade` 失败测试**

`tests/world_proxy.rs`：

```rust
use manager::world_proxy::parse_upgrade;

#[test]
fn parses_world_upgrade() {
    let head = "GET /world/default-town?player=abc HTTP/1.1\r\nHost: 8.138.85.19:63000\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n";
    let upgrade = parse_upgrade(head).expect("world upgrade");
    assert_eq!(upgrade.town, "default-town");
    assert_eq!(upgrade.player, "abc");
    assert_eq!(upgrade.host, "8.138.85.19:63000");
}

#[test]
fn rejects_other_paths() {
    let head = "GET /api/towns HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\n\r\n";
    assert!(parse_upgrade(head).is_none());
}
```

- [ ] **Step 2: 运行确认失败**

Run：`cargo test -p manager --test world_proxy`
Expected: 模块或函数不存在。

- [ ] **Step 3: 新建 `world_proxy.rs`**

实现要点：

- `parse_upgrade` 解析请求行、`Host`、`Upgrade`、`Connection`，只接受 `GET /world/<id>` 且 `Upgrade: websocket`。
- `peek(stream)` 用 `TcpStream::peek` 最多 200 ms 收集请求头，找到 `\r\n\r\n` 后调用 `parse_upgrade`；不是世界升级返回 `None`。
- `serve`：
  1. 用 `routes::allowed_host` 校验 Host，失败写 403 并返回。
  2. `app.hosts.port(&town)` 取端口；没有运行则写 404 或 409 并返回。
  3. `tungstenite::accept(stream)` 接受客户端；失败返回。
  4. `ws::connect_plain(&format!("ws://127.0.0.1:{port}/?player={player}"))` 连接世界；失败关闭客户端。
  5. 用 `WebSocket::split()` 得到两侧读写半，两个线程互相转发 `Message`；任一侧读到 `Close` 或错误就发送 Close 并退出。
  6. 两侧设置 TCP_NODELAY；读超时 60 秒，超时后继续检查另一侧是否已结束。
- 不解析消息体，不记录 player token。

- [ ] **Step 4: 接入 `lib.rs`**

在 `connection` 读取 HTTP 请求之前：

```rust
if let Some(upgrade) = world_proxy::peek(&stream) {
    world_proxy::serve(app, stream, upgrade);
    return;
}
```

并在文件顶部加 `mod world_proxy;`。

- [ ] **Step 5: 放宽可见性**

- `routes::allowed_host` 改为 `pub(crate) fn allowed_host(...)`。
- `hosts.rs` 新增 `pub(crate) fn port(&self, id: &str) -> Option<u16>`，从 `running` 取 `r.port`。
- `ws.rs` 新增：

```rust
pub(crate) fn connect_plain(endpoint: &str) -> Result<Socket, ApiError> {
    tungstenite::connect(endpoint)
        .map(|(socket, _)| socket)
        .map_err(|_| ApiError::bad("无法连接世界服务"))
}
```

- [ ] **Step 6: 运行测试和编译**

Run：

```sh
cargo test -p manager
cargo build --locked -p manager -p host
```

Expected: 通过。

- [ ] **Step 7: 不提交**

---

### Task 4: 世界进程只监听回环

**Files:**
- Modify: `src/crates/manager/src/lib.rs:233-245`
- Modify: `docs/deploy/docker-compose.yml`
- Test: `src/crates/manager/src/lib.rs`（同文件单元测试）

**Interfaces:**
- Produces: `TOWN_WORLD_BIND` 环境变量优先决定世界进程监听地址。

- [ ] **Step 1: 写失败测试**

把逻辑抽成纯函数并测试：

```rust
#[test]
fn world_bind_prefers_explicit_override() {
    assert_eq!(world_bind_from("0.0.0.0", Some("127.0.0.1")), "127.0.0.1");
}

#[test]
fn world_bind_keeps_lan_behavior_without_override() {
    assert_eq!(world_bind_from("0.0.0.0", None), "0.0.0.0");
    assert_eq!(world_bind_from("127.0.0.1", None), "127.0.0.1");
}
```

- [ ] **Step 2: 运行确认失败**

Run：`cargo test -p manager world_bind`
Expected: 函数不存在。

- [ ] **Step 3: 实现**

```rust
fn world_bind(manager_bind: &str) -> String {
    world_bind_from(manager_bind, env_value("TOWN_WORLD_BIND").as_deref())
}

fn world_bind_from(manager_bind: &str, override_bind: Option<&str>) -> String {
    if let Some(bind) = override_bind {
        return bind.to_owned();
    }
    // 原有逻辑保持不变
    ...
}
```

- [ ] **Step 4: Compose 加环境变量**

`docs/deploy/docker-compose.yml` 的 `environment` 加：

```yaml
      # 世界进程只监听回环，公网只能经 manager 代理访问
      TOWN_WORLD_BIND: "127.0.0.1"
```

- [ ] **Step 5: 运行测试**

Run：`cargo test -p manager`
Expected: 通过。

- [ ] **Step 6: 不提交**

---

### Task 5: Nginx 与部署文档

**Files:**
- Modify: `docs/deploy/nginx/ai-town.conf`
- Modify: `docs/deploy/README.md`
- Modify: `docs/deploy/docker-compose.yml`

- [ ] **Step 1: Nginx 增加 `/world/` 升级转发**

在 `server` 内、`location /` 之前加：

```nginx
    # 世界 WebSocket：浏览器 -> Nginx -> manager -> 世界进程
    location /world/ {
        proxy_pass http://127.0.0.1:5174;
        proxy_http_version 1.1;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection "upgrade";
        proxy_set_header Host $http_host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_read_timeout 3600s;
        proxy_send_timeout 3600s;
    }
```

- [ ] **Step 2: 更新端口说明**

`docs/deploy/README.md`：

- 进程与端口：公网只开 `63000/TCP`；`40000-41999` 是世界进程内部端口，不再放行。
- 安全组：删除 `40000-41999` 规则，只保留 `63000`。
- 收窄端口范围一节改说明：`TOWN_WORLD_BIND=127.0.0.1` 时世界进程只监听回环，端口范围只影响本机内部。
- 排错表：进不去世界时检查 `/world/` 的 Nginx 升级头和 manager 日志，而不是世界端口。

- [ ] **Step 3: 检查配置**

Run（本机没有 Nginx 时只做文件检查）：

```sh
rg -n "location /world/|Upgrade|TOWN_WORLD_BIND" docs/deploy
```

Expected: 三个配置点都能找到。

- [ ] **Step 4: 不提交**

---

### Task 6: 端到端验证（主会话执行）

**Files:** 无

- [ ] 构建镜像并部署到 ECS。
- [ ] Nginx 执行 `nginx -t` 和 reload。
- [ ] 关闭安全组的 `40000-41999`，只留 `63000`。
- [ ] 浏览器登录、打开小镇，DevTools 确认 WebSocket 是 `ws://8.138.85.19:63000/world/...`。
- [ ] `ss -ltnp` 确认世界进程只监听 `127.0.0.1`。
- [ ] 从外部确认 `40000-41999` 不可达。
- [ ] 复验未登录重定向和登录失败 IP 锁定。