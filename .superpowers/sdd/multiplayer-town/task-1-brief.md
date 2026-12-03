# T4.1 旁观可见性过滤（任务说明）

## 项目上下文

多人联机小镇阶段 4 收尾，任务 T4.1。分支 `feat/multiplayer-town`，仓库根 `E:\my_project\my_town`，代码在 `src/`。阶段 1-3 已完成；本任务只做旁观可见性过滤，不做玩家列表（T4.2）、权限收口（T4.3）或前端面板。

依据：
- spec `src/docs/spec/2026-12-02-multiplayer-town-spec.md` 4.6、6.7、10
- plan `src/docs/plans/2026-12-02-multiplayer-town-plan.md` 1.7、5.2 T4.1

## 必须实现的行为

1. 名册（`ServerMsg::Roster`）按连接裁剪：旁观连接（当前没有控制角色）收到的名册中，任何成员的 `thought` 字段都必须被去掉。
2. 正在控制某个角色的连接，只能看到自己控制的那个成员的 `thought`；其他成员的 `thought` 同样去掉。判断依据是 host 当前控制表里的 actor（居民编号），不是前端隐藏，也不是客户端自报。
3. 服务端广播层完成裁剪。不要修改协议结构，不要新增消息类型。
4. 录像保持完整：录像记录未裁剪的完整名册（服务器侧数据）。在 `crates/host/src/recording.rs` 的模块或 `record` 注释里说明：可见性按连接裁剪，录像保留完整广播。录像格式不变。
5. 非名册消息（事件、错误、设定等）保持现有广播行为。

## 建议的代码入口（先读再改）

- `crates/host/src/network.rs`：`Clients`、`broadcast`、`send_to`。当前 `broadcast` 编码一次后发给所有连接，并把原文交给 `tape.record`。
- `crates/host/src/runtime.rs`：`Runtime::command` 的 `To::All` 分支；`tick` 里的 `broadcast(clients, &self.roster())`。
- `crates/host/src/avatar/mod.rs`：`Controls`、`online()`、`get()`；`Control.actor` 是控制目标居民编号。
- `crates/host/src/avatar/command.rs`：附身后直接 `network::broadcast(clients, &self.roster())`。
- `crates/host/src/world_commands.rs`、`resident_driver.rs`：`roster()` 的构造。
- `crates/host/src/recording.rs`：录像写入点。

实现方式自定，但要求把“按连接裁剪”集中到一处可复用入口；不要在每个调用点复制过滤逻辑。不得为了本任务引入无用的抽象或协议字段（YAGNI）。

## TDD 要求

必须先写会失败的测试，运行并确认失败原因是“旁观者/控制者收到了不该看到的 thought”，再写实现。测试放 `crates/host/tests/`，优先用现有 `support::Town` 真实 host 夹具（mock LLM 会产出 thought），不要只测纯函数拼接。

至少覆盖：
1. 旁观连接收到的名册不含任何 `thought`（遍历所有 locale 的所有 member）。
2. 控制者收到的名册保留自己控制成员的 `thought`。
3. 控制者看不到其他成员的 `thought`（如果测试能稳定制造两个 thought；否则用可控的最小实现路径证明过滤按 actor 精确匹配）。
4. 录像仍保留完整名册（可扩展现有 `crates/host/tests/recording.rs` 或新增用例；若录像分层难以在集成测试里读，至少直接测试广播入口“录像原文未裁剪”，不要删除完整录像）。

测试命名与注释用中文，禁止 emoji。测试只保留关键行为，不写界面排列或参数变体。

## 验证命令

在 `E:\my_project\my_town\src` 下：

```powershell
C:\Users\scydr\.cargo\bin\cargo.exe +1.88.0 test --locked --workspace
C:\Users\scydr\.cargo\bin\cargo.exe +1.88.0 fmt --all -- --check
```

两条都必须全绿。平台相关失败先查根因修掉，不得以“既有失败”带过。完成后提交中文 commit（不要合并 main、不要 force push）。报告里给出测试命令结果摘要、commit、以及你对录像完整性的验证方式。

## 边界

- 只改 `src/` 内文件。
- import 放文件顶部。
- 不新增说明文档；必要的说明写进源码注释。
- 不处理 T4.2 玩家列表、T4.3 权限、T4.4 手机布局。