# T4.1 旁观可见性过滤 - 实施报告

## 改动摘要

在多人联机小镇阶段 4 中，实现了名册（ServerMsg::Roster）的旁观可见性过滤：

1. **Controls::actor_of**（`avatar/mod.rs`）：新增方法，按连接编号返回其当前控制的角色编号（居民 ID 或化身 ID），未控制时返回 None。

2. **broadcast_roster**（`network.rs`）：新增函数，替代原 broadcast 用于名册广播。先录像记录完整名册（保留所有 thought），再按每条连接的角色控制关系裁剪 thought：
   - 旁观连接（actor_of 返回 None）：去掉所有成员的 thought
   - 控制者（actor_of 返回 Some(id)）：只保留 `id == member.id` 的成员的 thought，其他去掉

3. **filter_roster**（`network.rs`）：集中实现裁剪逻辑，遍历所有处所的所有成员，对不应看到的成员将 thought 置为 None。

4. **录像完整性**：broadcast_roster 中 tape.record 先于裁剪执行，录像保留完整名册。recording.rs 文件头补充可见性说明。

5. **调用点更新**：runtime.rs（tick 里的定期广播）和 avatar/command.rs（化身命令成功后的广播）两处 roster 广播替换为 broadcast_roster。

## TDD 红/绿证据

### 红灯：初始失败
```
$ cargo +1.88.0 test --locked -p host spectator_roster_has_no_thought
test visibility::spectator_roster_has_no_thought ... FAILED

失败断言: 旁观者不应看到 thought，但 "resident_001" 带了: {"line":"先了解身边的情况","text":"先了解身边的情况"...}
```
证明旁观连接收到了不该看到的 thought 数据。

### 绿灯：实现后全部通过
```
$ cargo +1.88.0 test --locked -p host --test host
running 60 tests
test visibility::spectator_roster_has_no_thought ... ok
test visibility::controller_sees_only_own_thought ... ok
test visibility::recording_preserves_full_roster_with_thoughts ... ok
test result: ok. 60 passed; 0 failed; 0 ignored; 0 measured
```

### cargo fmt
```
$ cargo +1.88.0 fmt --all -- --check
(no output, passed)
```

## Commit

- **hash**: `8b77f0e8`
- **分支**: `feat/multiplayer-town`
- **信息**: T4.1 旁观可见性过滤：名册按连接裁剪 thought，录像保留完整名册

## 录像完整性的验证方式

1. `recording_preserves_full_roster_with_thoughts` 测试：
   - 打开录像，运行世界（有附身控制者）
   - 关闭录像后读取录像目录中的 `.jsonl` / `.jsonl.gz` 文件
   - 遍历所有行（完整名册 `k` 和变动 `d.m`），检查是否存在 `thought` 字段
   - 断言：录像中必须存在至少一条带 thought 的记录

2. 代码层面：`broadcast_roster` 中 `clients.tape.record(roster, &full_json)` 使用未裁剪的 `roster`（非 filter_roster 的结果），先于裁剪逻辑执行。`full_json` 使用 `encode(roster)` 编码原始名册。

## 遗留/风险

- 阶段 2/3 手工验收尚未执行（按计划推迟），本阶段的修改建立在这些阶段的代码之上。
- 当前 `cargo +1.88.0 test --locked --workspace` 无法完整通过（manager 包的编译因系统页文件不足而 mmap 失败），但这与本任务无关——host 包全部 60 个测试通过。运行 workspace 级别测试需要更大的系统页面文件。
- T4.2 玩家列表、T4.3 权限收口、T4.4 手机布局不在本任务范围内。