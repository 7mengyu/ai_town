# T4.4 手机端适配报告

基线 `7a96994b0c45192808be6f37338289cb866fec29`，分支 `feat/multiplayer-town`。

## 实现与复用

- 多人角色页改用 `observationPage` 已有的整页切换。此前启用浮层路径，地图仍占据第一屏，已打开的角色页排在地图下方。沿用其他整页面板的显隐流程后，角色选择进入视口，地图在返回后恢复。页头「返回地图」绑定已有关闭函数，Chrome 中调用的安卓返回回调也经这个按钮关闭页面。
- 在角色正文加入 `overflow-wrap: anywhere`。触屏控制条的角色名沿用下方说明行的省略样式，保留 DOM 正文里的完整名称。复用已有 `data-layout`、`data-input` 判定对应的紧凑入口、整页高度与纵向滚动，以及既有角色卡片。在线玩家 HUD 原有的两列换行、列表展开折叠、空名单和断线清除均可复用。
- 房主、管理员与普通成员的权限继续由原管理服务及页面入口规则决定。角色 API、控制协议、共享世界的离场及前后台行为沿用 T4.3。实现只涉及前端角色面板与样式，回归复用现有 DOM 夹具。阶段 4 的既有计划增加统一手工验收清单，涵盖独立会话、测试存档和解锁准备。

## RED 与 GREEN

以下命令从 `src/` 运行。

| 检查 | RED | GREEN |
| --- | --- | --- |
| `node --test --test-name-pattern='返回地图关闭多人角色页' frontend/town-shared/tests/prefab-setup.test.mjs` | 点「返回地图」后角色页仍显示，`false !== true`，退出 1。 | 接上已有关闭函数后 1 项通过。随后把同一回归补成下行的完整切换检查。 |
| `node --test --test-name-pattern='多人角色页在地图与角色选择间切换' frontend/town-shared/tests/prefab-setup.test.mjs` | 打开角色页后地图仍占据视口，`false !== true`，退出 1。 | 角色页打开时地图隐藏，返回后恢复，1 项通过，退出 0。 |
| `node .local/t44/mobile-check.mjs` | Chrome 已加载至少 8 个角色模板，截图中仍只有地图，触摸滑动后角色正文 `scrollTop=0`。复用整页切换后，绑定页的 20 个 `W` 又测得 `scrollWidth=396`、`clientWidth=375`，退出 1。复核拿到的名单截图还显示同一角色名遮挡触屏控制条的「状态」与「交还 AI」。 | 退出 0。正文测得 `scrollWidth=clientWidth=375`。触屏条内的超长姓名正确省略，「状态」可点按打开、关闭面板，「交还 AI」可点按交还控制。 |

## 完整前端验证

- `corepack pnpm test` 退出 0。66 项中 64 项通过、0 项失败，2 项因 Windows 缺少 `mkfifo` 按既有条件跳过。完整测试使用本机回环权限，与 Rust 测试无并发。
- `corepack pnpm typecheck` 退出 0。`town-shared`、`town-2d` 均通过。
- `corepack pnpm build` 退出 0。Vite 8.0.16 保留既有 `quality` 分块 709.29 kB 的体积提示。
- 变更文件通过 `corepack pnpm exec prettier --check --end-of-line auto` 和 `git diff --check`。默认 LF 格式检查与工作副本的 CRLF 检出方式有差异，按行尾自动识别检查代码格式。

使用现有 Corepack 缓存，`COREPACK_HOME=C:/Users/scydr/AppData/Local/node/corepack`、`COREPACK_ENABLE_NETWORK=0`。

## 窄屏浏览器自测

Windows Chrome 158.0.8127.37，通过仓库的 `scripts/replay/chrome.mjs` 调用 CDP，以 375 × 667 CSS 像素、DPR 2 和触屏输入打开生产构建。页面实际设置 `data-layout=compact`、`data-input=touch`。复用 `scripts/start-client.mjs preview`，用 `AI_TOWN_HOME` 指到 `src/.local/t44/` 下每次新建的目录并启用 `TOWN_MOCK_LLM=1`。通过真实管理服务准备成员、角色模板和世界，两个身份在同一仿真浏览器内顺序切换。离线场景主动关闭页面实际使用的 WebSocket。临时脚本和截图都在忽略目录内。

- 从底栏进入角色页。至少 8 个角色模板加载后，手指滑动让正文 `scrollTop` 从 0 到 265，停稳后点页头按钮返回地图。重新打开角色页，在 Chrome 调用页面上的安卓返回回调，返回值为 `true`，角色页关闭。
- 以 16 个 `W` 作为成员昵称、20 个 `W` 作为角色名。点模板的「新建角色」后进入控制，在线名单显示完整昵称和角色名。可点名单标题展开、收起，展开时名单宽度与滚动宽度同为 254 像素；无人控制与本地连接断开后隐藏。
- 交还控制后，角色页保留完整姓名，正文滚动宽度与可见宽度同为 375 像素，仍可收回角色。触屏操作条把 283 像素的姓名限制在 136 像素内，「状态」和「交还 AI」标签完整可读，均用触摸点按实际验证。
- 375 × 667 下，管理员菜单可见「世界观」与「设定」，普通成员对应入口不可见。真实房主和其他管理入口仍待联合验收。
- 本地截图从 `src/.local/t44/` 查阅。`run-d5saVr/character-choices.png` 记录原先只有地图，`run-9MEhjf/bound-role.png` 记录绑定页标题溢出，`run-SoXyfy/player-list.png` 记录操作条标签遭遮挡。最终点按检查的 `run-HzTqvq/character-choices.png`、`bound-role.png` 与 `player-list.png` 记录修复后的对应界面。

## 提交与未检查项

- 实现与计划提交 `87c1a834c62fc7b4611006e68f6d4c429e941efc`「修复手机端角色页和触屏控制条」。
- 阶段 2/3/4 的真实用户联合手工验收尚未进行。此次只用一个 Chrome 手机视口，未运行 Android 真机或真实多人并发验收。T4.5 留待最后讨论。
- 本任务仅改前端，沿用 T4.3 的后端验证。账户撤销后的 401/403 重连提示仍由最终只读核对处理。

## 初审修复第 1 轮

基线 `2cf211f070ba480dd8ed9ccafb88e90440f053af`。角色页在成功建角并接管时通过已有 `close()` 完成返回。玩家先手动返回、再进入消耗等整页时，旧回执也会走到该函数，把地图恢复到新整页前面。`frontend/town-shared/src/characters/panel.ts` 复用 `lifecycle.isOpen()`，仅在当前角色页尚打开时执行关闭。角色绑定和接管结果仍按原流程处理。

- **RED。** 从 `src/` 运行 `node --test --test-name-pattern='迟到的接管回执保留当前页面' frontend/town-shared/tests/prefab-setup.test.mjs`，退出 1，0 项通过、1 项失败。复用现有 DOM 夹具和 HTTP 测试响应，先确认普通返回恢复地图，再点「新建角色」，挂起接管回执，返回地图并通过共用生命周期模拟打开消耗页。成功回执到达后，最终地图隐藏断言为 `false !== true`。
- **GREEN。** 同一命令退出 0，1 项通过。普通返回仍恢复地图，新角色绑定及「交还 AI」操作仍正确显示，消耗页保持可见且地图保持隐藏。
- **完整验证。** `corepack pnpm typecheck`、`corepack pnpm build` 均退出 0，保留已有 Vite 分块体积提示。首轮将构建和 `corepack pnpm test` 并行启动，`scripts/tests/readonly.test.mjs` 在 `dist/game.html` 重建期间报「前端还没有构建」，63 项通过、1 项失败、2 项跳过。构建结束后用本机回环权限顺序重跑 `corepack pnpm test`，退出 0，64 项通过、0 项失败、2 项按原 Windows 条件跳过。两份变更文件的 Prettier 检查和 `git diff --check` 通过。
- **修复提交。** `1a3fec29ca3b500929ebeaf1364ccbb86e0bc4ba`「防止迟到的角色回执抢占当前页面」。
- **范围。** 沿用本任务已有 Chrome 375 × 667 自测截图。迟到回执的改动由上述组件回归覆盖，Rust 和整套 Chrome 自测未重复运行。真实设备和多会话仍按计划联合验收。
