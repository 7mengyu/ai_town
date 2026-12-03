# T4.4 手机端适配评审

## 规格符合性

**需修复。** 常规角色选择、返回、纵向滚动、长名字和名单显隐符合要求。新建角色尚未完成时，用户返回并打开另一个整页，迟到的角色回执会把地图移回第一屏，后续页面的操作随之离开视口。见重要发现。

- `src/frontend/town-shared/src/characters/panel.ts:49` 复用整页生命周期，第 50 行绑定角色页返回按钮。针对回调契约补查了 `src/frontend/town-shared/src/gameShell.ts:317`，应用壳返回会点按可见整页的返回按钮。
- `src/frontend/town-shared/src/style.css:117` 保留角色正文的纵向滚动，第 125 行处理不可自然换行的长名称。`src/frontend/town-shared/src/mobile/style.css:641` 仅在触屏分支省略控制条姓名，完整名称仍可从角色页与名单阅读。`src/frontend/town-shared/src/platform.ts:74` 继续按原来的视口宽度和输入能力设置 `data-layout`、`data-input`。差异未改变设备分支的控制协议或权限。
- 因整页切换会隐藏地图范围内的 HUD，定点复核了原名单契约。`src/frontend/town-shared/src/shell/players.ts:19` 按空名单隐藏，第 26 行断线后清除。`src/frontend/town-shared/src/shell/hud.css:61` 限高并允许纵向滚动与长字换行，第 70 行的两个等宽栏可收缩。
- 实际查看了 `src/.local/t44/run-HzTqvq/` 内三张 375 × 667 Chrome 触屏仿真截图。`character-choices.png` 显示整页进入首屏、长模板名换行，以及可见的「返回地图」「新建角色」。`bound-role.png` 显示绑定姓名完整换行并保留「收回角色」。`player-list.png` 显示两栏长名字完整换行、控制条姓名省略、「状态」「交还 AI」标签完整可见。滚动位移、宽度数值、触摸结果和空名单／断线断言来自实现报告及测试脚本，静态截图提供界面证据。
- `src/docs/plans/2026-12-02-multiplayer-town-plan.md:510` 加入阶段 2–4 统一验收，记录独立会话、隔离存档、解锁管理员会话、权限、角色生命周期、登录锁定、共享世界、只读入口和手机操作。T4.5 留待讨论。

## 代码质量

**需修复。** 生产改动复用已有生命周期和原生 CSS。此次角色页新增的退出路径需要防止旧请求结束后改写地图显隐。

- `src/frontend/town-shared/tests/prefab-setup.test.mjs:182` 通过现有 DOM 夹具执行实际角色面板，验证开页隐藏地图及返回恢复地图。仅为 HTTP 响应提供替身，断言针对关键行为。实现报告第 11 行起记录两次 DOM RED/GREEN 和触屏仿真 RED/GREEN。生产差异集中在 `src/`，无新增依赖、配置、抽象、import 或 emoji，已有名单和权限规则继续复用。评审包第 4 行的实现提交使用中文标题。

### 重要发现

1. `src/frontend/town-shared/src/characters/panel.ts:98`。创建并接管成功后无条件调用 `close()`，该函数在第 200 行调用 `observationPage.close()`，后者在 `src/frontend/town-shared/src/observationPage.ts:30` 总会恢复地图。第 50 行接通页头返回后，用户可在创建请求未完成时退出并打开消耗页，管理员也可打开设定页。新页已经隐藏地图，迟到的回执又将地图显示在新页前方，挤走紧凑首屏内的操作。定点核对 `src/frontend/town-shared/src/gameShell.ts:46`、`src/frontend/town-shared/src/usage.ts:253`、`src/frontend/town-shared/src/shell/settingsSession.ts:66`，确认当前 2D 路径的两页都需要地图保持隐藏。最小修复是在角色的 `close()` 中复用 `lifecycle.isOpen()`，只在角色页仍打开时改写显隐，保留已成功创建及接管的结果。用现有 DOM 夹具挂起接管回执，先返回并模拟打开另一整页，再解开回执，断言地图仍隐藏。

### 次要发现

1. `.superpowers/sdd/multiplayer-town/task-4-report.md:25`。构建记录包含既有 `quality` 分块 709.29 kB 的 Vite 体积提示，构建退出 0，差异没有调整分块或依赖。若后续收口构建体积，先确认该分块的入口及依赖，再拆分可延迟加载的部分。此项不阻塞 T4.4。

## 待核验

- `task-4-report.md:37`、`:43` 和 `src/docs/plans/2026-12-02-multiplayer-town-plan.md:512`。控制方在 5.3 联合验收中核对 Android 真机返回与后台恢复、真实多会话、房主及管理员入口和重连权限。现有仿真只覆盖同一浏览器中的隔离身份切换。
- `task-4-report.md:23`。完整测试报告为 64 项通过、0 项失败，另有 2 个既有 `mkfifo` 用例在 Windows 跳过。评审按要求沿用已记录的结果。
- `task-4-review-package.md:3`、`:4` 与 `task-4-report.md:42`。评审按所给包的差异判断。控制方收口时确认包标注的 Head `2cf211f070ba480dd8ed9ccafb88e90440f053af` 对应报告中完成验证的实现树 `87c1a834c62fc7b4611006e68f6d4c429e941efc`，或注明其后提交是否只涉及评审资料。
