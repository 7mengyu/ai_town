# T4.2 玩家列表（任务说明）

## 项目上下文

多人联机小镇阶段 4，任务 T4.2。分支 `feat/multiplayer-town`，仓库根 `E:\my_project\my_town`。T4.1 旁观可见性过滤已完成；本任务只做玩家列表，不做 T4.3 的房主/管理员权限收口，不做 T4.4 的专门手机布局（但列表在窄屏不能溢出）。

依据：
- spec `src/docs/spec/2026-12-02-multiplayer-town-spec.md` 4.6、6.4、6.6、10
- plan `src/docs/plans/2026-12-02-multiplayer-town-plan.md` 5.2 T4.2

## 必须实现的行为

1. 世界内提供玩家列表：列出当前在线、正在控制角色的玩家昵称和各自控制的角色名。
2. 观战者匿名：没有控制角色的连接（包括已登录但未附身/未新建角色的玩家、管理服务受信内部连接）不得出现在列表里。
3. 同一玩家多页面时最多出现一条（按玩家身份去重）；断开连接超过重连窗口（租约不再 online）后从列表移除。
4. 列表由服务端生成，前端只展示，不自行拼玩家身份。
5. 前端在世界内能看到该列表；挂到 `frontend/town-shared/src/shell/panels.ts` 的面板登记表。列表为空或只有匿名观战者时不显示空壳。

## 关键设计约束

- 现有 host 只知道玩家 ID，不知道昵称：`host::player_token` 当前格式是 `玩家.过期时间.签名`，manager 用 `player_id` 签发。需要把昵称放进受签名保护的 token（昵称由 manager 的认证用户提供，不能由浏览器自报）。昵称只允许字母数字下划线，可直接作为点分段；也可自定更清晰的编码，但必须保持 HMAC 覆盖全部声明、常量时间比较、过期校验和现有测试意图。
- 修改 token 时同步 manager 的两处签发（`crates/manager/src/hosts.rs` 的 `open` 已有运行与冷启动两条路径）、host 握手、host 测试辅助函数。token 是短期凭据，不要求兼容旧格式；旧页面刷新后重新取 endpoint 即可。管理服务的受信内部连接不带玩家 token，不得进入玩家列表。
- 建议新增独立协议消息（例如 `ServerMsg::Players { players: Vec<PlayerView> }`），并加一个客户端请求（例如 `ClientMsg::GetPlayers`），连接后请求一次；控制权变化、断线、重连、角色死亡释放时更新。消息类型与字段命名自定，但必须进 `crates/protocol/tests/wire.rs` 的样本链和 `frontend/town-shared/src/protocol.ts`。
- 列表项至少包含玩家昵称与控制角色名；是否带角色编号自定。
- 保留 `RosterMember.controlled_by` 现有语义，不要为了本任务改成昵称。
- 不要在本任务实现房主/管理员判断、world_id 绑定或模型权限；这些属于 T4.3。

## 先读代码

- `crates/host/src/player_token.rs`、`crates/host/src/network.rs`（握手、`NetworkEvent::Command.player`）
- `crates/host/src/runtime.rs`（`connection_players`、tick、`Outcome`）
- `crates/host/src/avatar/mod.rs` / `command.rs`（`Controls::online`、断线与恢复）
- `crates/manager/src/auth.rs`（`User` 的昵称字段与访问方式）、`crates/manager/src/hosts.rs`
- `crates/protocol/src/client_msg.rs`、`server_msg.rs`、`tests/wire.rs`、`tests/wire/samples.rs`
- `frontend/town-shared/src/shell/panels.ts`、`shell/panel.ts`、`gameShell.html`、`style.css`、`shell/hud.css`
- 前端测试位置只允许 `scripts/tests/*.test.mjs` 或 `frontend/town-shared/tests/*.test.mjs`

## TDD 要求

先写失败测试并运行确认失败原因正确，再实现。至少覆盖：

1. host 集成测试：两个玩家 token（不同昵称）各控制一个角色，玩家列表返回两条昵称与角色名；没有控制角色的观战者 token 不出现；管理服务受信连接不出现。
2. host 集成测试：玩家断线超过重连窗口后从列表消失（可参考 `crates/host/tests/multiplayer.rs` 的断线与恢复写法；如等待窗口太久，可用租约状态的可控测试入口，但不要为了测试暴露生产后门）。
3. 协议样本：新消息的 JSON 样本与前端 `protocol.ts` 对齐；`crates/protocol/tests/wire.rs` 变体清单更新。
4. 前端纯逻辑测试：玩家列表渲染/整理只依赖消息内容，观战者不会生成列表项，同一玩家去重。

不写界面排列、DOM 快照或批量字段变体测试。

## 验证命令

在 `E:\my_project\my_town\src` 下：

```powershell
C:\Users\scydr\.cargo\bin\cargo.exe +1.88.0 test --locked --workspace
C:\Users\scydr\.cargo\bin\cargo.exe +1.88.0 fmt --all -- --check
corepack pnpm test
corepack pnpm typecheck
corepack pnpm build
```

全部必须通过（build 只允许既有 chunk 体积提示）。前端改动必须跑后三项。平台相关失败先查根因修掉。

## 边界

- 只改 `src/` 内文件。import 放文件顶部。禁止 emoji。YAGNI。
- Windows 用 rg，不用 grep。
- 不要开子 agent。
- 不合并 main、不 force push、不推送远端。
- 中文 commit，只提交本任务相关改动。
- 完整报告写到 `E:\my_project\my_town\.superpowers\sdd\multiplayer-town\task-2-report.md`；回复只给状态、commit、一行测试摘要、风险。