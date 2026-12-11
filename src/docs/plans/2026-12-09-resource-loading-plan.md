# 必要资源与音乐缓存实施计划

> 使用superpowers:subagent-driven-development；具体代码由子agent以TDD实现，根agent集成与浏览器验证。用户已明确选定方案和执行方法，按本计划直接推进，不另设重复审批。

**目标：** 首访先准备必要图片，音乐按需缓存；设置可主动下载全部音乐、查看进度和清理后重新验证。

**架构：** 沿用图片HTTP长缓存及现有加载层；共享图片准备任务使音乐请求让位。独立IndexedDB保存音乐Blob及元数据，播放器和批量下载复用单曲获取。现有镜像已包含资源，不改变部署。

**技术：** TypeScript、HTMLAudioElement、原生IndexedDB/Blob/ReadableStream/AbortController、现有Node测试与Vite。

**规格：** [资源加载规格](../spec/2026-12-09-resource-loading-spec.md)，补充已有[性能规格](../spec/2026-12-09-town-performance-spec.md)。

## 全局约束

- 分支`codex/resource-loading-cache`；源码、规格、计划和证据均在src，保留既有地形及渲染优化。无新增依赖、无真实模型、无用户存档操作、无ALY部署、无自动提交推送。
- 音乐库以MUSIC_TRACKS及STING_URLS为准；独立数据库`town-2d:music-cache`，上限192MiB；图片并发最多4，单张等待15秒；批量音乐并发最多2。
- 兼容公网HTTP，不依赖Service Worker/CacheStorage安全上下文。失败有界并可回退；只有完成持久化才算已缓存。
- 暂存进度、报告、红绿日志位于被忽略的`src/.local/resources-20261209`；不用计时型单测证明性能。

## 任务一：音乐缓存、下载任务与必要图片准备基础

**创建：** `frontend/town-shared/src/audio/resourceCache.ts`、`frontend/town-shared/src/resources/essential.ts`及必要的同目录单一职责模块；测试`frontend/town-shared/tests/resource-cache.test.mjs`、`essential-resources.test.mjs`。

**接口：**

- 从现有catalog导出唯一音乐目标清单（id/title/url），不复制文件名。
- `acquireMusicSource(url, {signal?}?) → Promise<{url:string, release():void}>`供播放器使用；有效持久缓存返回Object URL，存储/下载失败可回退原网络URL。取消仍抛AbortError，不能转成播放。
- `musicResources`单例提供`state()`、`subscribe(listener)`、`refresh()`、`download()`、`cancel()`、`clear()`；状态含phase、cached/total、storedBytes、currentTitle、receivedBytes、可选currentTotalBytes、error。批量与按需共享URL任务。
- `prepareEssentialImages(urls,{signal?,onProgress?}) → Promise<void>`；`beginEssentialPreparation({signal?}) → release()`登记未知地图文档阶段；`waitForEssentialImages() → Promise<void>`等待当前图片准备阶段。图片进度为done/total/failed，音频不进入必要资源集合。

- [x] 先写红测并执行：完整Blob持久化与新实例读取；统计只读元数据；损坏/拒绝/配额/容量；响应206及截断拒绝；更新URL淘汰旧版；默认不发请求。
- [x] 先写并执行下载流/清理竞态红测：真实分块进度、未知长度、重复触发合并、一个消费者取消不伤另一个、最后取消终止、取消保留完成曲目、清理后晚到不得写回、失败重试跳过有效记录。
- [x] 写图片红测：去重、最多4并发、decode、超时与失败回退、AbortSignal、等待图片先于音频任务；实现最小模块。
- [x] 定向转绿、格式化、自审，输出红绿日志。独立代理按规格及代码质量审查，修复阻断再进入下一任务。

## 任务二：播放器复用与设置音乐下载

**修改：** `frontend/town-shared/src/audio/music.ts`、`settings/sound.ts`；新增最小`settings/musicResources.ts`及样式（需要时）。扩展`music-player.test.mjs`，新增`music-resources-ui.test.mjs`。

**接口：** 消费任务一的acquireMusicSource和musicResources；播放器已有MusicControls/状态不破坏，首页和游戏共用createSoundPage。

- [x] 先写媒体红测：仅当前曲目按需获取，图片完成前无音乐网络，快速切歌/关闭/销毁迟到不播放，所有释放路径回收Object URL，旧混音和授权拒绝语义保留。
- [x] 接入音乐及短提示的缓存来源，取消与释放绑定原媒体生命周期。存储不可用保留可在线播放，不因缓存失败改为永远不能播放。
- [x] 先写设置红测：默认不下载、点击显示进度、重复点击不重复任务、取消/重试、重新打开设置保留状态、成功只来自持久缓存、清理只作用音乐且能重新下载。
- [x] 在共用声音设置增加下载/取消/重试/清理控件和可访问progress/status，展示曲目数和空间，不假报字节总量。
- [x] 运行定向及既有音乐回归，独立审查后修复阻断。

## 任务三：首访资源进度与地图生命周期接入

**修改：** `frontend/town-2d/src/mapRenderers.ts`、`main.ts`、`gameEntry.ts`、`launcher/page.ts`、`launcher/covers.ts`（需要时）、`map/propArt.ts`、`town-shared/src/game/icons.ts`（仅导出现有URL）；最少新`town-2d/src/essentialResources.ts`/加载状态视图模块及样式；相应关键集成测试。

**接口：** 在TownMapSetup增加可选onResourceProgress，沿用signal；`prepareEssentialImages`用现有logo、图集、当前地图propArtwork和封面URL。游戏与选镇加载层显示done/total/failed及地图阶段。

- [x] 先写首访生命周期红测：必要图片集合不含音乐/其他地图、数据URL不发HTTP；图片先启动、地形可并行；旧选图进度及pagehide不覆盖新状态，图片错误可回退。
- [x] 在创建地图前启动必要图片准备并传递进度；选镇初始阶段在创建音乐控制器前开启基础图片准备，游戏页同步启动；只选中的地图补自身图片。
- [x] 复用加载层显示“正在准备必要资源（x/y）”与progress，完成后进入地图阶段；保留已有ready、重试、切图取消和建镇/重演入口兼容。
- [x] 定向转绿并独立审查，确认没有全量下载或新增首次音乐阻塞。

## 集成和交付

- [x] 两包类型检查、所有前端关键回归及相关静态响应/构建测试；修改文件格式检查、生产构建和preview摘要。仅在后端变动时扩大Rust验证。
- [x] 隔离manager/世界/专用浏览器验证首访必要资源进度和网络顺序，未请求全曲库；设置下载、取消、重试、重开状态；完成真实全曲库一次下载；刷新后禁止音乐网络仍播放缓存；清理后重新请求。不操作用户服务。
- [x] 核实生产产物资源包含、HTTP缓存头及音乐范围响应兼容，保留网络/存储/界面证据，不用单测通过代替浏览器验证。
- [x] 更新spec/plan和已有docs/README说明；给用户原命令、自行重启、只清理音乐/图片缓存的步骤及首次/重复访问验证清单，说明浏览器可能回收缓存、首播可能等待完整曲目。
- [ ] 用户最终原环境验收后另派全新agent核对文档一致性；本次不据自动化将用户验收标为通过。

## 审查重点

1. 音乐被禁用、自动播放被阻止、先取消后下载完成等输入不能偷偷播放或全量下载；归属任务二。
2. 非安全HTTP、存储拒绝、未知Content-Length、206/截断/错误页必须有真实行为回归；归属任务一。
3. 下载与播放共享URL时独立取消，清理后旧请求晚到不得重新填满；归属任务一、二。
4. 切地图/窗口离开时图片进度不串台，图片故障仍用现有图形回退；归属任务三。
5. 设置多次打开不积累监听、不重建后台任务，统计不能把118MiB Blob全部读入内存；归属任务一、二。

## 最终交付状态

三个任务及统一集成修复已完成。全量166项中164通过、2跳过；两包类型检查、生产构建、preview摘要通过。独立HTTP浏览器七项缓存功能、游戏入口资源阶段、390px窄屏通过，真实53曲/117MiB已验证完整持久化，禁止音频网络后缓存仍可播放。结果和精确清理/验收步骤见[规格](../spec/2026-12-09-resource-loading-spec.md)。截图及日志在src/.local/resources-20261209，不打包成用户数据。

待用户自行重启并实机验收；通过后按Agent.md另派新agent核对文档。不提交、推送或部署ALY。
