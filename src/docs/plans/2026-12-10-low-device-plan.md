# 低配置设备适配实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development。按任务TDD，具体实现交子agent，根agent负责基线、集成验证和用户交付。不自动提交。

**Goal:** 完善最低画质、实际帧耗时自动降级，并为软件渲染提供经过移动与交互验证的方案。

**Architecture:** 复用TownMap/HdScene和质量存储，关闭low的实际pass与动画工作，限制内部像素，保持SVG文字和点击。perf.ts提供可独立测试的自动降级判定，scene接实际帧。根据实测复用已有flat补预测与插值，不新建客户端。

**Tech Stack:** TypeScript、Three.js、Canvas/SVG、Node test、Vite、Chrome DevTools MCP；无新增依赖。

**Spec:** ../spec/2026-12-10-low-device-spec.md

## Global Constraints

- 保留资源缓存、音乐下载、登录样式等全部已有未提交修改。
- 测试只用独立临时数据与固定回复模型，不重启用户服务，不操作真实存档，不提交、推送或部署。
- 不新增依赖、独立客户端或改动世界推进、碰撞、权限、模型调用、存档语义。
- 实际应用目录src；spec/plan按Agent.md存入src/docs。测试证据只放src/.local/low-device-20261210。
- 用户最终测试通过后才另开全新子agent核对文档一致性；本轮代码审查不替代此步骤。

## Review Focus

1. low切回高档必须恢复天气、雾、材质和屋顶；task1测恢复。
2. low人物方向、玩家预测/校正及AI插值不能因停动画停止；task1/3测完整位置路径。
3. 隐藏后恢复、初次加载、空闲主动限帧不能误判；task2测恢复采样。
4. 手动档切换后旧自动窗口不得继续生效；task2测模式切换。
5. 无GPU计时、极慢软件帧不能等待无限样本；task2测CPU/帧间隔兜底和时间窗。

## Task 1: 最低档真正停工与运动优先

Files: quality.ts、hd2d/scene.ts、weather.ts/sea.ts/villagers.ts及必要人物材质模块；frontend/town-shared/tests/low-quality.test.mjs。

Consumes: 当前Quality、HdScene API、Villagers预测/插值；Produces: 完整low开关及内部像素限制，原API保持。

- [x] 写行为红测并执行：low直接renderer而非composer，关闭阴影/雾/离屏；tick不调用装饰step；玩家/AI运动仍触发快帧；材质与纹理停工；屋顶立即开合；low→high恢复。
- [x] 最小实现low视觉政策，静态水/简化天气shader/人物素材，停止装饰、逐帧采样与离屏工作。玩法状态/HUD由名册更新，停用装饰look.step；保留点击层及预测语义。
- [x] quality.ts复用pixelRatioCap，增加renderPixelRatio(quality,width,height,dpr)供resize调用，low上限1、最长边1280、像素不超过921600。UI尺寸不改。
- [x] 转绿，运行人物、镜头、草、玩法相关回归及类型检查；报告红绿证据与修改文件。
- [x] 独立任务审查后才能进入下一实现阶段。

## Task 2: 自动持续降级

Files: quality.ts、hd2d/perf.ts、hd2d/scene.ts；tests/auto-quality.test.mjs。

Consumes: Task1 quality/renderPixelRatio与现有setQuality；Produces: renderer检测、稳定自动降级与scene接入。

- [x] 写红测：软件renderer自动low，手动档不动；没有GPU查询仍可降级；3秒预热、2秒+30帧或严重卡顿时间窗口、5秒冷却；背景/隐藏/空闲/主动限帧排除，恢复重新预热；持续慢从high→mid→low且无自动升档。
- [x] perf.ts实现独立可测判定，记录实际渲染CPU及相邻连续活跃帧间隔，GPU可用补充而非唯一来源；scene只在实际可见绘制后采样，清理旧GPU一次性30秒降级。
- [x] 将已创建renderer的信息传自动初始质量，不另建WebGL上下文；更新画质说明，尊重手动选择。
- [x] 转绿并复测task1；独立任务审查。

## Task 3: 软件渲染评估与兼容回退

Files: render.ts、map/residents.ts、必要的平面移动/玩法显示模块与质量设置；相应关键行为测试。

Consumes: 同条件硬件/软件基线及Task1/2实测；Produces: 经过验证的软件方案。

- [x] 比较软件low移动表现；若不达可用参考，记录瓶颈并按规格复用flat，不新建客户端。
- [x] 先红测flat完整路径：玩家AvatarMotion预测/校正→位置→SVG姓名与点击区，AI缓冲插值、朝向/基础步态、角色控制与寻路；flat危险范围与玩法HUD可见；天气文字逻辑保留、装饰禁用。
- [x] 最小接入兼容画面，释放HD资源并恢复投影，保持地图点击/道具/房屋语义；明确进入和恢复方式，手动HD不被擅自改档。
- [x] 转绿并独立审查，逐项可见浏览器实测。无WebGL必须独立通过兼容移动与玩法验收；软件WebGL low实测决定是否也自动切换兼容画面，不能跳过无WebGL缺口。

## 集成验证和交付

- [x] 基线生产构建、初始git状态/差异备份，独立临时manager和固定回复准备；原63000按真实服务处理，不在其中改状态。
- [x] Chrome DevTools MCP前台可见；固定默认地图、2560×1270、DPR1、6人和镜头，分别硬件/软件前后静止、玩家/AI走动、拖动缩放采样；记录实际绘制FPS、帧距、长任务和renderer。
- [x] 实测人物选择、角色接管、点击寻路、道具交互、房屋显隐、天气与玩法关键提示；停用效果采样证明停止工作。
- [x] 全JS回归、两包类型检查、生产构建、verifyClientBuild摘要核验；已有失败明确列出，不改无关业务以掩盖失败。
- [x] 独立全改动审查并修复阻断；更新规格/计划的真实结果与限制，给src启动及用户复验步骤。
- [ ] 等用户最终实机通过后，另派全新子agent检查文档一致性（本轮不提前执行）。


## 审查追加约束

构建不得改写63000在线服务的dist，包含Vite closeBundle摘要副作用；基线和候选用隔离输出/配置，并按候选真实源码核验摘要。无WebGL兼容分支独立必测。玩法采用独立确定性样本，保留静态必要提示，停其装饰step。auto重新选择时重新识别renderer；排除capture/grab/resize采样。


## 当前阶段

实现、三阶段TDD与独立审查、整支修复复审、219项完整JS回归、两包类型检查、隔离生产构建和摘要验证均完成。Chrome DevTools MCP可见RTX3060Ti与WARP固定条件对照及兼容移动/交互/模式验收已执行。具体覆盖范围和未达到表现的剩余瓶颈以规格结果和.local/low-device-20261210/results.md为准；不将初始HUD验收扩称四模式全流程通过。

未提交或替换在线dist，原用户服务由用户自行重启。用户最终验收后的全新文档一致性agent仍待用户通过后执行。
