# DfoVibration-V3 (原 SorahkDFO) — 交接文档 (HANDOFF)

## 2026-12-30 · E 影音测试分支

从 PR #56 合并后的主线 `b8a8b19f` 单独开发，正式版本号及发布流程保持原样。详情见 [影音模式与复验](影音模式-20261230.md)。

1. 新增 E 影音和三档预设。完整版、Lite 与极简界面共用选择器。保留旧配置，E 单独保存。E 只调整手柄，播放器的对白照常播放。白名单非空时记得加入实际发声程序。
2. 拆出频谱工作区和会话路由。优化 A/B/C 频段统计与配置读取，D 保留逐块输出。E 使用原始左右声道和设备布局，减轻对白并保留低音、短冲击和环绕方向。
3. E 临时旁路 DFO 混合门控，切回游戏模式后恢复。修复输出策略改变时可能漏发停震。保留马达保护、旧帧拦截和退出停震。真实硬件手感仍需验证。

## 2026-12-29：R2.22 蓝牙自动版（本地测试，替代下方手动蓝牙选项）

基线 `ca5437b`，仍在 `fix/r222-user-feedback-1229`。仅调整蓝牙默认行为和界面，沿用现有 USB / 蓝牙协议、音频算法、Xbox / XInput、自启和下载逻辑。版本号、正式包及上轮测试包不动。

1. 新配置和底层原生输出默认允许蓝牙。`NativeHapticsConfig.bluetooth` 保留字段名和写出位置，但反序列化时固定为 `true`。遇到旧 `false` 时不要求用户改文件，也不为此在读取时重写配置；正常保存后才写回 `true`。原生总开关 `enabled`、音频开关均保留。
2. 完整版和 Lite 共用 `native_output_row`，删掉独立的蓝牙选项和勾选提示。`BackendService::set_native_output_enabled` 只保存原生总开关，失败恢复旧值。保留底层 `set_bluetooth` 接口及停震测试。
3. 触发非零震动时，若尚未打开原生设备，按 USB → 蓝牙扫描；仅维持一个原生连接。新插入 USB 不抢占现有连接。想主动重选，关开原生总开关后点马达自检。与原生通道并行的 XInput 不属于这个单设备限制。
4. 验收步骤见 `docs/反馈验收-20261229.md`。当前未检测到 DualSense / Edge，模拟报告不能证明手感；发版前请用实体手柄核对自检、游戏音频、停震、按键和重连。
5. 本轮验收：E 盘离线编译，`SORAHK_NO_AUTO_INJECT=1`，使用上轮的 `system-allocator` 本机构建参数。`cargo test --profile iter --locked --offline --features system-allocator --tests --no-fail-fast -- --test-threads=1 --skip poller_captures_synthesized_keys --skip stuck_key`：24 个目标，1,429 通过、0 失败、11 忽略、2 过滤（含库和主程序的重复用例，跳过需要实际键盘交互的测试）。覆盖新旧配置和压缩包读写、两版界面、蓝牙直连、双接口优先 USB、USB 握手失败切蓝牙、归零和重启输出。
6. `CARGO_PROFILE_RELEASE_OPT_LEVEL=z`，`cargo build --release --locked --offline --features system-allocator --bin sorahk --bin sorahk-lite`。完整版 9,372,160 字节，MD5 `80507be4aee6fc30dcc735ecf6ff083c`；Lite 6,615,552 字节，MD5 `360cf991a01954dd69f708060aa01ddc`。校验双包、旧版文件及中文路径；用完整版的无头模式渲染两版深浅色界面，共 32 张，未运行正常游戏模式或改动本机自启。

## 2026-12-29：R2.22 用户反馈（本地测试，未发版）

基线 `8d8d653`，分支 `fix/r222-user-feedback-1229`。版本、依赖、配置结构和正式包不动。

1. 原生蓝牙：原有 `native_haptics.bluetooth` 默认关，缺界面入口。`audio_hero` → `BackendService::set_native_output` 先保存再热切换；完整设置弹窗保存回灌实时值。协议、音频算法、USB 优先和 Xbox 输出均不改。蓝牙会切换手柄输入模式，故不替用户默认打开。
2. 登录后台：`backend/startup.rs` 管理当前用户的 `DfoVibration (Tray)` 启动项，需用户自己勾选；同名未知命令不覆盖，两版互换需点击。带 `--start-in-tray` 时先切到程序目录，起引擎和托盘，待显示请求才建 eframe 窗口。托盘失败或丢失时恢复前台。手动启动不变，用户原来自建的启动项需自行停用。测试不改真实启动项。
3. 下载：`Snapshot.download` 独立记录版本、产品和状态。复查清单不丢结果；只用原来下载的版本号准备同版升级。关闭面板不取消，退出程序不支持续传。完成提示可收起，设置中仍有目录入口。手动点升级前不会替换正在使用的程序。

4. 构建：默认分配器不变。本机 Rust GNU + Zig 编译 `libmimalloc-sys 0.1.49` 时忽略 `const_seg`，最小分配程序也返回 `0xc0000005`；开启 `-fms-extensions` 后多线程分配仍卡住。因此只给本次本地验证显式加 `--features system-allocator`，沿用 Rust 的系统分配器。未改默认 CI、依赖版本、`Cargo.lock` 或正式包。Windows GNU 的系统导入库用 GNU `dlltool` 生成，不能混用此前的 Zig 导入库缓存。

验收：见 `docs/反馈验收-20261229.md`。未接实体 DualSense，不把模拟报文当真机实测。不要把此测试包作为 R2.22 正式包覆盖发布。

- 本机 Windows x64 GNU，E 盘独立目录，`SORAHK_NO_AUTO_INJECT=1`。`cargo test --locked --profile iter --features system-allocator --tests --no-fail-fast -- --test-threads=1 --skip poller_captures_synthesized_keys --skip stuck_key`：24 个测试目标，1,428 通过、0 失败、11 ignored、2 filtered（包含 lib / bin 重复执行）。并行编译时 C 模式耗时有一次 12.77 ms 超线；未改测试和算法，单独复测 3.96 / 3.42 / 4.28 ms，串行整套通过。
- `CARGO_PROFILE_RELEASE_OPT_LEVEL=z`，`cargo build --release --locked --features system-allocator --bin sorahk --bin sorahk-lite`。完整版 9,373,184 字节，MD5 `9809318049d2c9d21390c4fc82706d60`；Lite 6,616,576 字节，MD5 `14178aecad35c3d381e53bbcf693e0a4`。两者均低于 11,000,000 字节。完整版的无头模式成功导出 9 张完整版和 7 张 Lite 界面；未运行正常游戏模式、未实际改自启、未执行真实升级或登录重启。
- 关键回归：USB 优先、PS5 / Edge 的 0x31、停震和再次开启、蓝牙勾选的 pack 往返；托盘丢失和退出、启动路径空格与中文；下载至 38% 点击关闭并从右下角重新打开、完成与取消、不同版本隔离。测试目录与正式版分开，若曾开启测试版自启，删除或换目录前先取消勾选。

## 2026-12-28：R2.22 发版交接

- R2.21 后的 #50、#51、#53、#54 一起发版。基线 `98b4ce1`；运行代码仅改 `src/update/mod.rs` 的 `APP_VERSION`，未改依赖或编译参数。说明见 `docs/release/notes/R2.22.md`。
- 两版随包说明已按单文件配置更新。新目录要在首次启动前复制 pack 或旧配置。已有 pack 时不自动导入旧 TOML；回退先备份 pack，再在独立旧目录使用原有配置。
- 走 `build-windows`：分支试打包、PR 校验、合并后在同一棵代码树上建 R2.22 标签。以 Release 附件 `SHA256SUMS.txt` 和各包 `build-info.txt` 核对最终产物。软件测试不能代替真机验收。

## 2026-12-28：原生手柄与扳机路由修复（R2.22）

- 基线 main `a276a19`，保留 #53 与 R2.21 版本号。无新依赖，无配置迁移，不修改音频算法、打包、发布或工作流。完整版和 Lite 共用输出，RawInput / 校准仅完整版。当前仍选一台原生 HID，优先 USB；蓝牙 `native_haptics.bluetooth` 默认关。被 Steam Input 等软件占用时不抢设备，不切换 Valve 键鼠模式。
- PS5 `054C:0CE6/0DF2`：feature 20 的 44..46 小端固件，按 SDL 0224 门槛，读取失败回兼容模式，Edge 恒 V2；蓝牙 31 保留 A2 前缀校验。NS Pro **仅** `057E:2009`：USB 默认波特率握手、保持 USB、两种传输均用 48 01 并检查应答；10 的两侧数据从偏移 2、6 开始。未改灯、IMU 或请求切换输入模式，不涵盖 Joy-Con 或 Switch 2。
- Valve `28DE`：1102/1142 用 8F 短脉冲（每批 ≤32ms，停震不续发），1205 仍用 EB，1302–1305 用 80，接收器另做连接确认。初代触觉不是双马达。Windows 现有 Steam Input 输入路径保留，不新增厂商私有按键映射。XInput 仍可同时输出；Xbox 360 走握把，不承诺独立扳机。北通是否接通以 Windows 实际返回的设备 ID 和输出通道为准，阻力功能保持关闭。
- writer 单槽合并，500ms 无请求自动停震；退出锁外最多等 350ms，不保证挂死的驱动或进程被强杀时一定归零。新旧协议切换按保存基线投影稳定按键，不修改磁盘配置。原先误录入摇杆漂移、计数器和传感器位的绑定无法保证自动识别，按键异常时只重新校对受影响项目。
- 验证：`cargo test --profile iter --lib native_haptics`、`cargo test --profile iter --lib pad_identity`、`cargo test --profile iter --test native_haptics_transport_tests`，再跑 CI 全量门禁与高压测试。传输测试为内存 HID。真机仍需分别在无 Xbox、混接 Xbox 下冷启动，B/C 模式验证单左、单右、持续、静音、切窗、禁用、退出、重连；再测 USB/蓝牙开关与 Steam Input 开关，确认十字八向、右摇杆和扳机互不串键。
- 依据：核对 [Linux HID 驱动](https://github.com/torvalds/linux/tree/a79543c10b2022bbe6bc557a4c2f945f3b959e9e/drivers/hid)、[SDL HIDAPI](https://github.com/libsdl-org/SDL/tree/2393dcee672cf28def3c79a86e5c68bd99a0a67a/src/joystick/hidapi)、[Switch 报告说明](https://github.com/dekuNukem/Nintendo_Switch_Reverse_Engineering/tree/b354f21ae81f7b0d1d060b2b61e66ad0d9bc1756)、[DualSense 样本](https://github.com/nondebug/dualsense/tree/02338358b6b4be2d64dbf661ae2a47842156cfcf) 和 [Valve Steam Input](https://partner.steamgames.com/doc/api/ISteamInput)。依据字段独立实现，未引入这些项目的驱动代码。

## 2026-12-27：#52 Steam Deck（R2.22）

1. Windows 仅筛选 28DE:1205 的震动接口，避免打开同一台 Deck 的键鼠。原 0xEB 命令格式不变，hidapi 2.6.7 windows-native 会按 FeatureReportByteLength 补零。切勿给全部 Valve 设备硬编码长度或接口。回归入口：`cargo test --lib native_haptics`；待 Windows 构建与真机验收。
2. `native_haptics`：开关及代次共用一个原子量。每次接收或 50 ms 空闲唤醒先检查，禁用时清空设备并尽力归零，旧帧在枚举前及发送前拦截。HID 系统调用可能阻塞，50 ms 是空闲轮询周期而非硬时限。需测快速关开、拔插及无新帧停震。

## 2026-12-07：R2.20 正式发版

- 版本号 `src/update/mod.rs` 的 `APP_VERSION` 由 R2.19 → **R2.20**（CI 产物名、tag、Release 均从该常量读取，只改这一处）。
- 汇总自 R2.19 以来的全部改动：D 七档预设校准与 ABCD 模式记忆；dof lx 六版本 DLL 自动注入识别（S1A12/S2A3/Citris60 → S1 体系 `DfoVibration_OLD.dll`，90CNX/95CN/S4A21 → S4 体系 `DfoVibration.dll`，S4A21 采集 DLL 双路径自启）；D 模式改接原版 Xbox 独立算法与逐块输出修复；ACT 舒适版震动参数；按键映射 200 组性能优化；许可协议改 CC BY 4.0（保留原作者 MIT 声明）。
- 发行说明：`docs/release/notes/R2.20.md`；CHANGELOG 顶部新增 R2.20 段。
- 发版走 `build-windows.yml` 的 `workflow_dispatch`（task=release、tag=R2.20）；先 dry_run 验证构建，再正式发布。
- **本次发版由 REST API 直接提交 main**（本地 C 盘无可用空间，无法用本地编辑器与备份），本地工作区不参与。

## 2026-12-07：D预设校准与ABCD模式记忆（测试分支，最终构建全绿）

- 保留当前均衡核心与逐块输出；D七档名称/说明改为直白手感表达，revision1六档重新校准。旧profile revision0保留旧数值，显示旧名alias不写回；用户明确点击新版内置才用新表。
- 新增config/audio_snapshot.rs：ABCD各自快照（预设+20通用+5增强+D身份/版本），现有活动字段为权威；后端保存旧槽/恢复新槽一次完成，公共开关/白名单/音源不回滚。GUI所有自动套D均衡移除，切换后本帧不再使用旧快照写入。
- D稳定ID与revision贯穿配置/运行态/EngineParams，自定义完整保存；首次模式与显式预设应用都遵守同名自定义优先。Lite仅新装默认B并落盘，旧配置保留推导模式。
- 131组候选×25案例已实测，生产126参数+21倍率与定版JSON一致。最终云端run47676782363全成功：24套件1179 passed/0 failed/4 ignored/2 filtered，额外高压5通过；release opt-level=z下8项模式记忆、8项校准、11项输出测试全通过，核心3350/3350输出精确，1帧状态1ULP。
- 证据：外部实验输出（d_presets_20261207）中的 recommended_params.json、summary.csv、revision1_verification。Soft会压掉弱短音效；Full长尾是零PCM测试，不保证无包空闲时拖尾；Crisp不做BGM识别。
- 用户追加名称清理由code-pro完成：13文件21行纯文本更新，相关旧项目名称在源码/注释/文档/测试说明检索无残留；不改变算法及fixture数据，不改许可证或无关第三方引用。
- 最终代码（含引导文案）远程fddc85ffed511115e57efa1be1c304c2155b8f60，本地47507adcaddaddddf162f65bd5fa2b77bceb00d1；云端run47680342412全成功。测试包目录：E:\网页小工具\DfoVibration V3版本\CI测试包_引导文案_20261207。
- 主程序DfoVibration-Sorahk_R2.19.exe：10221056 B，SHA256 f166a4c4dacc126f636d657e69034f397de28b0ba4d8548c3e7ee0e3a86fb84d；Lite为7001600 B，SHA256 8b3ca96c34fdf76a3b92b825a90d036b29d6b06c4cfad8881da1e529a0cd85d6。上一包CI测试包_D预设与模式记忆_20261207保留备查（主程序SHA f209f690…386cd6）。
- ZIP SHA256 d586923850b46e1b2d10e84f21de7f3e3977f568f02b75b04ad90bf9653c989b，与GitHub artifact digest一致；包内build-info/verification核对提交、哈希和大小。
- 无设备headless深浅主题截图已检查七卡/选中/说明/布局，首屏需滚动，不代表真实鼠标交互或实机手感验收。交接：E:\网页小工具\DfoVibration V3版本\交接_D预设校准与模式记忆_20261207.md。未合并主线、未正式发版。
- 新手引导：「不是，仅用连发」改为「不是，仅使用音频震动与连发映射」，说明保留音频震动与连发映射、仅隐藏DFO战斗事件震动页；快速上手补充音频震动入口。行为仍为dfo_player=false只关DFO战斗事件震动，音频震动独立可用。云端run47680342412。

## 2026-12-06：D 逐块输出修复（测试分支，构建全绿）

- 一次1152帧输入的生产记录sink完整收到46260→46260→21331，旧D只返回最后21331。DMode/Analyzer逐块callback经倍率、保护和统一仲裁即时发布，重复值/零块均保留；游戏线程只提交自身贡献，取消旧音频快照覆盖。
- 音频/游戏独立epoch，配置写入串行，倍率有独立token；关闭、切源、模式切换、异常和退出不允许旧块复活。游戏在D音频关闭时继续正常保活。原版Xbox核心公式未改。
- 云端run47665914424全成功，代码远程a1858daf7004ad71c6e2b9e31e3c320bd83ee39b（本地45c58133aaf8d62f3f47fd3b536bbf6492070492）。全量22套件1155 passed/0 failed/4 ignored/2 filtered，额外高压复跑5项通过；release opt-level=z的11项D输出集成测试全部通过。
- release核心oracle3350/3350 u8精确一致，3349/3350全状态字节一致，剩余1帧smoothed差1 ULP。独立回放冒烟通过。
- 最终源码本地edition2024/opt-level=z同样本复验：8类、72秒、384/1152分包共18000个双声道记录sink结果，数量/顺序/u16全等。证据：外部实验输出（d_output_fix_final_z）中的 results.json（SHA256 07e3dde24524e01a0b71b7180d11796da200c64507bf0aaab9b52502f8c76f80）。这是生产纯函数/回调/仲裁对照，不是硬件时序实测；云端集成另覆盖实际共享包装。
- 测试包：E:\网页小工具\DfoVibration V3版本\CI测试包_D逐块输出修复_20261206\DfoVibration-Sorahk_R2.19.exe，10107392 B，SHA256 39448372c2f8b1f1a331ecc4b5758bc41b10b00e48f9c8442f0e42f511f05759。
- 同目录Lite：DfoVibration-Lite_R2.19.exe，6909440 B，SHA256 eeea47a0c7d4f2245ec21f8eea434edad7cd5b9e1950b94f40e14af4b1afe28d。ZIP SHA256 f1fe4cd5a35705c497ef675374b54181d54406b5b72e09957a4548161771a771与GitHub digest一致；两个EXE均核对build-info的提交/大小/哈希，未启动真实硬件。
- 初次本地测试发现DutyGuard零起点前5秒误限幅，已修复；首次云端Rust2024保留字gen编译失败已修复。失败记录保留。
- 未合并主线/发正式Release。详细交接：E:\网页小工具\DfoVibration V3版本\交接_D模式逐块输出修复_20261206.md。实际WASAPI、XInput及手柄机械时序未做A/B，不宣称整个程序与原版完全等价。

## 2026-12-06：独立 Xbox 原版路线测试程序（测试分支，云端全绿）

- 新增独立 bin `haptics-xbox`（产物 `DfoHaptics-Xbox-Test.exe`）：不启动宿主引擎、连发、注入或游戏事件震动；事件驱动读取 WASAPI，按原版 10ms 请求/200ms 等待排空采集包，48k 整数相位重采样，每 384 帧逐块计算并立即写 XInput，不保留最后值、不另设定时发送线程。
- 复用 `xbox_original.rs` 的原版 074240 核心与 `xinput.rs` 动态 XInput 加载；独立配置 `HapticsXbox.toml`，可导入原版 `.conf`，不会改原配置。界面默认停止、默认只选 1 号手柄，参数运行前锁定。
- 云端 run `47642221965` success（commit `74ea3d24`）：22 套件 1133 passed/0 failed/4 ignored/2 filtered；`haptics_xbox_pipeline_tests` 13 项、`haptics_xbox_oracle_tests` 3 项全过；release opt-level=z 原版核心 3350/3350 u8 精确、1 帧 float 1 ULP、非 float 全等；无设备回放冒烟通过。
- 产物已下载并校验：`CI测试包_独立Xbox原版_20261206\DfoHaptics-Xbox-Test.exe`，4,513,280 B，SHA256 `a3a7da95d559919e02da5e9e7d9c8fda1f8930ea12567c47ab515b6b18c8271d`；交付前已本地跑 `--help` 与 `--replay`（不接手柄）。
- 安全差异（刻意，不同原版）：音源失败不回退 Desktop；停止/错误只归零本次选中的手柄（原版显式停止会清全部 4 个）；更严格的错误处理。真实 WASAPI 时序、手柄驱动与实际手感仍需实机验收。
- 分支 `feat/standalone-xbox-original`；未合并、未发版。独立程序不改变现有 A/B/C/D 行为。

## 2026-12-06：D 改为真正的 Xbox 路线（本地修改，未整包编译）

- 撤回此前 layered/FFT“忠实复刻”结论。原版 Xbox 是 `0x140074240` 左右 RMS 独立状态机，不走共享 mb 链；旧 `max(B,D)` 无法压低 B 背景。
- 新增 `src/audio_haptics/xbox_original.rs`；重写 D wrapper/接线，恢复固定48k/384样本、原版线性重采样、SILENT包零采样、空队列输出0但冻结状态；跨D切模式在入样前重建状态。D不使用B/C增强、公共gamma或C旋钮。
- 原机器码差分：合成3,350帧、WAV67,500帧，全部u8输出一致；合计9帧内部单float差1ULP，严格state全等未通过。opt1/opt3一致。最终wrapper/core离线测试9通过，Rust语法解析成功。
- 未完成全项目类型检查、Cargo测试、架构守卫、UI/WASAPI实机及手感验收：本地依赖无缓存，未下载，未push。没有新EXE，旧包不能代表本次源码。
- 仍有发送时序差异：多块PCM仅保留最后控制值，生产者/消费者独立8ms；宿主设备倍率、占空比保护及游戏事件合流保留。不能称完整手感复刻。
- 分支 `feat/audio-d-mode-xbox-preset`，基线 `2c287eeb34f799847c0a37161a6c1bfbb7b299d7`，本地未提交/未发布；Config.toml未改。
- 详细交接：`E:\网页小工具\DfoVibration V3版本\交接_D模式_Xbox真实算法与机器码对照_20261206.md`；验证摘要：外部实验输出中的 `final_summary.json`。
- 注意 `sync_and_build.sh` 仍指向旧 `SorahkDFO源码`；活动源码是 `ws/repo`，不得误构旧版。


## 2026-12-02：云端工作流整合为单一文件（本地已改，待推送验证）

- **起因**：仓库原有 6 个工作流文件，`build-windows.yml` 与 `ci.yml` 每次 push main 都重复跑测试；
  `pause-independent.yml` / `size-matrix.yml` 各只跑过 2 次，绑的是已删除的分支，属历史遗留。
- **决策**：保留 `build-windows.yml` 作为云端唯一入口，重写为四 job 按场景分派：
  - `test` —— PR / push / 手动都跑，全量测试门禁；
  - `build` —— push 分支或手动 `task=build`，出测试包 artifact（PR 不出包、tag 交给 release）；
  - `shots` —— 仅手动 `task=shots`，出 Lite UI 截图（产物名仍 `lite-ui-shots`）；
  - `release` —— 推 `R2.x` tag 或手动 `task=release`，组装发行包并发布。
- **权限隔离**：workflow 级 `contents: read`，只有 release job 提 `contents: write`；
  日常 CI / PR 拿不到发布权限。`dry_run` 默认 true，手动验证发版流程不会真发。
- **维护收益**：工具链版本、缓存 key、编译参数、`APP_VERSION` 解析只在一处；
  四个 job 共用同一份 cargo 缓存（原来四个文件各写各的 key）。
- **删除**：`ci.yml` / `pause-independent.yml` / `size-matrix.yml` / `release.yml` / `ui-shots.yml`。
- **文档**：`ADR-0005` 修订工程基础设施一节；`docs/design/lite-ui.md` 截图命令改为
  `build-windows.yml` → `task=shots`。CHANGELOG / HANDOFF 历史段落保留原样（历史档案）。
- **本地校验**：362 行 / 289 行有效配置，结构、触发、权限、关键行为、活文档引用、目录唯一性全过。
- **已验证**：推送到 main 触发 run `46894438438` —— **success**。GitHub 侧 workflows API
  只剩 1 个文件（`build-windows.yml`）；四个 job 分派完全符合设计：`测试门禁` success、
  `出测试包` success、`发版` skipped、`导出 UI 截图` skipped。测试 16 套件 **1086 passed / 0 failed**
  （与整合前一致，没有因为合并丢测试）；artifact `DfoVibration-Sorahk_R2.19.exe` 正常上传。
  手动 dispatch 的 shots / release 分支未实跑（if 条件与 tag 校验已静态核对）。
  未改 `APP_VERSION`（仍 R2.19）、未动 Release。

## 2026-12-02：R2.19 正式发版（PR #33 已合并 / tag 已打 / Release 已发布）

- **PR**：https://github.com/118coder/DfoVibration/pull/33 —— `fix/r2.19b-lite-tray-independent`
  → `main`，squash 合并提交 `b2fa9bf0bb82bf3a4c273ec14edf971b3477556c`。
- **tag**：`R2.19`，指向上述提交（与 `APP_VERSION` 一致）。
- **Release**：https://github.com/118coder/DfoVibration/releases/tag/R2.19 —— **已正式发布**，
  说明来自 `docs/release/notes/R2.19.md`（简单说明两版区别与下载哪个）。
- **资产**：`DfoVibration-Sorahk_R2.19.zip`（完整版）、`DfoVibration-Lite_R2.19.zip`（简版）、
  `SHA256SUMS.txt`；已下载到 `发行包_R2.19_20261202/`，zip 与包内 exe 哈希均核对一致。
- **发版工作流**：run 46874242754 success（测试 + release 构建 + 自动发布）。
- **分支清理**：远端 14 个分支已删除，只保留 `main`；本地工作区已切到 `main`
  并与远端一致（本地旧分支 `fix/r2.17-delete-key-and-lite` 因 squash 历史未删，内容已并入 main）。
- **未做**：未建 R2.20、未改 `APP_VERSION`（仍 R2.19）；后续改动应从 `main` 新建分支。

## 2026-12-02：R2.19d 经典首档改名 + 首次启动干净无映射（已推送并云端构建通过）

- **用户反馈**：① A 经典模式「人声清晰」改成「音效清晰」；② 第一次启动软件自动
  带上 Q 连发映射，要求默认就是无预设、无映射、无连发。
- **改动**：
  - `mapping::CLASSIC_PRESETS[0]` 改名「音效清晰」，**参数一字未改**；宫格提示、
    `preset_copy`、Lite 使用说明模板同步。A/B/C 模式感知迁移覆盖旧名「人声清晰」
    与 R2.19 误迁名「清晰音效」，切模式不丢选中态。
  - `AppConfig::default()` 的 `mappings` / `presets` 改为空表，删除出厂 `Q→Q`
    连发映射；示例 `Config.toml` 同步删掉 `[[mappings]]` / `[[presets]]`。
  - 只影响新建配置；已有 Config.toml 原样读取，不清用户既有映射。
  - 新增架构守卫 `first_run_has_no_turbo_mapping_or_preset`；
    预设单测覆盖两条迁移路径。决策记录：`docs/adr/ADR-0008-首次启动无连发映射.md`，
    ADR-0007 同步补记改名。
- **云端验证**：push 到 `fix/r2.19b-lite-tray-independent`，远端最终提交
  `746189e872b89c08d88ca70514c045d40b43415e`（本地同名提交 `ac54ea0` + 测试修正
  `23cac7f`，树一致）；首次 run 46870650794 因两处旧测试仍假设"默认有 Q 映射"
  失败，已修正后 run 46871496725 全绿（16 个测试套件 1086 passed / 0 failed）。
- **产物**：`CI产物_R2.19d_首次无映射_20261202/`（两个 exe + SHA256SUMS + build-info），
  zip SHA256 `432d3e815686b7ee1f3bf9f3440c186fa1cb7ff40aab52bbdb85f741139f7705`。
- **未做**：未改 APP_VERSION（仍 R2.19）、未打 tag/Release、未合并 main。
  本机无 crates 缓存，按约定不下载依赖，验证全部走云端。
- **待用户实机验证**：新目录首次启动连发页零映射、按 Q 不再自动连发；
  A 经典首档显示「音效清晰」且手感与改名前一致；A↔B/C 切换选中态正确。

## 2026-12-02：R2.19c 预设按震动模式分表（已推送并云端构建通过）

- **用户反馈**：R2.19 把预设精简成三档时把 A 经典模式的其他档也删了；Owner 的
  要求只是改 B/C 模式。同时要求确认 Lite 的音频震动算法与完整版没有差距。
- **改动**：
  - `mapping.rs` 新增 `CLASSIC_PRESETS`（六档原名+原参数，逐字段抄自 R2.19 之前），
    `PRESETS` 三档只服务 B/C；`presets_for_mode()` 是唯一选表入口。
  - 预设宫格按当前模式显示 6/3 档；主版与 Lite 共用同一张卡片，自动同步。
  - 标签迁移模式感知（`migrate_preset_label(label, mode)`），切模式时同步迁移；
    两个装配根共用；Lite 先 `apply_lite_defaults` 再迁移（仍默认 B）。
  - Lite 线程启动顺序对齐完整版（先 `vibration::run`，再 `audio_haptics::spawn`）。
- **算法核对结论**：两个 bin 编同一份 `audio_haptics/**` + `vibration/**` 源码，
  GUI 卡片同源，状态构造相同；唯一差异是 Lite 首次运行默认 B、完整版默认 A，
  属于产品默认而非算法差异。新增架构守卫
  `lite_shares_full_audio_haptics_engine` + 预设分表单测。
- **决策记录**：`docs/adr/ADR-0007-预设按震动模式分表.md`。
- **云端验证**：push 到 `fix/r2.19b-lite-tray-independent`，远端提交
  `13b60ed0acd5311d6fc7cb53d5903efcdce07f03`（本地树同 SHA，API 提交元数据不同）；
  run 46866944849 全绿（16 个测试套件 1085 passed / 0 failed，新增 3 条守卫均通过）。
- **产物**：`CI产物_R2.19c_预设分表_20261202/`（两个 exe + SHA256SUMS + build-info），
  zip SHA256 `daa2d1f37082a5b6d3aaae2cf451d23a0424ea16c637390a4b96bb8aaea5d8a2`。
- **未做**：未改 APP_VERSION（仍 R2.19）、未打 tag/Release、未合并 main。
  本机无 crates 缓存，按约定不下载依赖，验证全部走云端。
- **待用户实机验证**：A 经典六档齐全、B/C 三档、切模式后预设选中态正确。

## 2026-12-02：R2.19b Lite 托盘独立化（已推送并云端构建通过）

- **用户反馈**：Lite 版点「最小化到托盘」后窗口消失且无法恢复，看起来像直接关闭。
- **根因**：R2.19 的 Lite 复用了完整版 `src/tray.rs`；完整版托盘 `TrayIcon::new()`
  读取全局 `AppState`，而该全局态只在键盘钩子 `KeyboardHook::new()` 中注册。
  Lite 不装键盘钩子 ⇒ 全局态为空 ⇒ `TRAY_INIT Failed to get app state`
  （`SorahkDFO_crash.log` 末行坐实）⇒ 托盘线程未启动 ⇒ 窗口隐藏后无恢复入口。
- **改动**（只动托盘接线，Lite UI/引擎/白名单/设置/更新零改动）：
  - 新增 `src/lite_tray.rs`：`LiteTray` 直接持有 `Arc<AppState>`，不读全局态；
    菜单只有 显示窗口 / 关于 / 退出（无连发暂停）；恢复窗口用 `LITE_WINDOW_TITLE`，
    与 `lite.rs` 的 `with_title` 共用同一常量；启动气泡走 `NIF_INFO`。
  - `src/lite.rs`：托盘改接 `LiteTray`，线程名 `lite-tray`；其余装配不变。
  - `src/lib.rs`：新增 `pub mod lite_tray;`；完整版 `tray.rs` / `main.rs` 未改。
  - `tests/architecture_tests.rs`：新增 `lite_tray_is_independent_from_full_tray` 守卫。
  - 决策记录：`docs/adr/ADR-0006-Lite托盘独立于完整版.md`。
- **后续已做**（补录）：push 到远端分支 `fix/r2.19b-lite-tray-independent`，
  云端 run 46861721299 全绿；产物已下载到
  `CI产物_R2.19b_Lite托盘独立_20261202/`，待用户实机点
  「✕ → 最小化到托盘 → 托盘右键显示窗口 / 关于 / 退出」三条路径。
- **未做**：未改 `APP_VERSION`（仍 R2.19）、未打 tag/Release、未合并 main。

## 2026-11-24：R2.15 正式发布准备（用户已授权 PR、合并与 Release）

- 远程复核：main 仍为 `a7853e4d5f2664cc3c6ddee704d5ad1b00d0c289`，latest 为 R2.14，R2.15 未占用；工作分支 `fix/pause-independent-haptics-20261124`。
- `APP_VERSION` 单点升级 R2.15；正式 `build-windows.yml` 的 release step 设置 `CARGO_PROFILE_RELEASE_OPT_LEVEL=z`，Cargo 默认 opt3 不变。完整功能/字体、FFT SIMD、fat LTO / 1 CGU / strip / unwind 保留；EXE 严格 `<10,000,000B`，记录版本、SHA、字节数及构建来源。
- 清理旧 `verify/minimal-audio-size-r214` 分支的正式构建排除；完整测试和原真实输入 skip 不变。先 PR checks 成功再按 expected head SHA squash merge；正式交付必须重新取合并 main SHA 的云端产物，Release/tag 指向该 SHA。
- 既有 9,904,128B / SHA `438ba412...` 是 R2.14 分支预验包，不作为 R2.15 正式包。下段为历史预验记录；本轮正式测试/发布/公开下载核验在完成后补录。
- 实机边界：此前反馈排查发现仍运行旧包 `c633b4ad...`；root 已新增 PauseFix，但没有完成真实手柄/游戏现场验收。不得声称用户实机通过，不操作运行进程或用户配置。
- 兼容/切换：不新增或改名配置字段；用户更新时自行从托盘完整退出旧实例，再从新的 R2.15 目录启动并确认“关于”版本。不要覆盖运行中 EXE 或旧包别名。

## 2026-11-24：暂停连发与两类震动解耦（独立任务分支预验记录）

- 基线：远程 main / PR26 merge `a7853e4d5f2664cc3c6ddee704d5ad1b00d0c289`。
- 工作区：`E:/dfo_pause_independent_20261124`，分支 `fix/pause-independent-haptics-20261124`；原源码 M/M2 脏改未动。
- 来源：Git 直连超时后，以认证 GitHub API 读取 main ref 和签名 commit payload，Git hash-object 验证实际 commit SHA 完全一致；tree/blob 复用本地已有的同 SHA 对象。脚本独立放 `E:/dfo_work_scripts`，凭据未输出。
- 修复：vibration 生产出口调用 haptic_output_gates；游戏开关与音频开关/自检独立，不读连发暂停。audio 主循环移除暂停分支，自检尊重退出，白名单/设备/静音等待/占空比未改。退出仍 force_zero，并清遥测残留。
- UI：极简底部三通道状态；侧边栏 hover 与托盘暂停文案限定连发/映射，无布局或配置字段变更。
- 验证：真实 AppState 八组合、关闭残留归零、自检退出门；源码守卫锁定生产门控入口与禁暂停依赖、退出 force_zero。现有完整 suite（原真实输入 skip 保留）与 z release 由 pause-independent.yml 执行。
- 构建红线：fat LTO / 1 CGU / strip / unwind、FFT SIMD 均保留；本机不编译。EXE 必须严格小于 10,000,000B，下载后另核 SHA 与 PE 资源。
- 最终结果：云端 [run 45284434636](https://github.com/118coder/DfoVibration/actions/runs/45284434636) test/release-z 均 success；1073 passed / 0 failed / 4 ignored / 2 filtered（保留原真实输入 skip）。云端提交 `dfa87ecb8b28a012b3b389f5a540e109ea33db4b` 与本地实现 `56f18d011810908bb106bd6ea0ff9606c29c7832` 的 tree 均为 `1b38e5c52aa9bc1098dbc666f96c1516beabf797`（API提交元数据不同）。
- 交付：`E:/网页小工具/DfoVibration V3版本/编译输出/R2.14_暂停仅连发_20261124/`，含EXE、云端ZIP、SHA和使用说明交接。EXE 9,904,128B，SHA256 `438ba4123200835d537aa608dbbb69bb41601c63ecb5ae9b40133f7b2c6f7fbd`；PE资源4552B SHA256 `745877da27980cdac31cc5849dd398d04765b1d3ec5915228e182cd46620f71d`，与旧包相同。
- 未做真实手柄/游戏现场验收，未merge main、未创建Release；本段最终结果是构建完成后的本地交接补录，不重新构建同一代码。


> 更新: 2026-09-27 · 目的: 让下一个对话/会话无需翻历史即可无缝接手
> 配套: `docs/开发维护规范.md`(★强制性规范, R1 新增) · `CONTEXT.md`(领域词汇+模块地图, R1 新增) · `docs/adr/`(已定决策) · `design.md`(设计规范) · `docs/DESIGN.md` · `震动系统开发规范_v20.md`(§7.9 时间哨兵 / §9 高级算法纪律 / §十-十二 ACT 体系) · `docs/ACT全职业特调表_v19.md`(逐职业 ACT 参数审阅表)

---

## ⚡ 下一位 AI 快速接手卡 (先读这一节, 5 分钟上手)

- #52：核对 Deck 接口和报告时见文首；Windows 验收需同时检查原生 HID 不可用时的 XInput 输出。

---

## ★v24.53 「音乐（BGM）震动太大 + 音乐识别不准」—— 音乐态条件门 + 幅度拓扑重写 + 云端构筑 (2026-11-09)

**一句话结论**: Owner 的原始反馈是 **BGM 震得太凶**, 不是绝对增益太大。根因是二选一都不对的
门控历史: v24.51 用 YAMNet「是 Music 就整段乘 6%」→ 枪声被连坐成蚊子叫; v24.52 矫枉过正改成
「语义完全不碰冲击」→ BGM 一响, 旋律音一个个全在震。本轮换成**按"这一击像不像音效"分档放行**
的条件门, 顺带修掉幅度公式的地板。

### A. 核心算法替换: 音乐态条件门 (`dsp.rs`)
1. **音乐态估计 (带滞回的状态机, 不是逐帧判定)**
   - 语义路: YAMNet `Music` 概率做 0.35→0 / 0.65→1 的软映射;
   - DSP 路: `1 − 归一化谱平坦度` 的慢速跟踪 (0.8s 升 / 3.0s 降), 打 0.85 折扣;
   - 两路取大 → 上升 0.7s / 下降 2.5s 的一阶状态机。
   - **重要**: DSP 路独立于 ONNX 模型 ⇒ slim / 模型缺失时音乐抑制照样工作。
2. **sfx_like 得分**: `0.45·爆发度 + 0.35·宽带性 + 0.20·超阈值余量`
3. **放行比例**: `w = 1 − bgm·music_state·(1 − sfx_like)`
   - BGM 里的枪声/爆炸: 爆发度高 + 宽带 + 余量大 → sfx_like≈1 → **完全放行**;
   - BGM 的旋律音/鼓点/铺底: sfx_like≈0.2 → 按 bgm 档位压到 20~40%, 基本不震。
4. **门槛抬升**: 音乐态成立时 onset 门槛 `×(1 + 1.2·bgm·music_state)`, 节拍型再叠 `×(1 + 0.6·bgm·periodic)`。
5. **持续音通道**: `×（1 − 0.85·bgm·max(music_state, periodic))`。

这条链的关键性质: **压制强度跟着"音乐态"和"音效相似度"连续变化**, 不再有"要么全震、要么全哑"的悬崖。

### B. 幅度拓扑重写 (顺带治"太凶")
| 位置 | 旧 | 新 |
|---|---|---|
| 冲击幅度地板 | `0.55 + 0.45·strength` (地板 55%) | `0.28 + 0.72·strength` (地板 28%, 余量全给强度) |
| 输出级 | 直接 `clamp(0,1)` | `soft_knee()`: 0.58 以下 1:1, 以上指数饱和到 0.87 |
| 爆发度权重 | 无 | 铺底/渐强只保留 55% 幅度 (`IMP_FLOOR`) |

`soft_knee` 是纯函数 (dsp.rs), 保证任何增益组合 (master 105% × 马达区 100%) 都顶不满占空比,
同时保留"重击 / 轻击"的区分度 —— 旧公式的问题是**动态范围被压到顶端**, 不是增益太大。

### C. 新增判据: 爆发度 (attack-ratio, 与谱通量正交)
快包络 (4ms 攻击 / 35ms 释放) 与慢包络 (80ms 攻击 / 450ms 释放) 的比值:
- 枪声/爆炸/打击: 起音在 10ms 量级, 快包络冲到峰值时慢包络才三成 → 比值 2~5 → 爆发度≈1;
- BGM 铺底 pad、渐强弦乐、长音人声: 慢包络跟得上 → 比值≈1 → 爆发度≈0 → 幅度 ×0.55。
谱通量看的是**频谱变化幅度**, 爆发度看的是**时间包络斜率**, 两者正交, 可以叠加。

### D. 可观测性
`AudioTelemetry` 新增 `music_state / periodic / flatness / impulse / strength`, 「实时监测」面板
画四根判别量进度条 —— 以后调"识别准确率"有据可依, 不用靠猜。

### E. 交付方式改变
按 Owner 要求改成**仓库云端构筑** (`.github/workflows/build-windows.yml`, push 即触发,
三变体 embedded/mod/slim), 不再本地 MinGW 编译。产物命名 v24.53。

### F. 关于"换成三轨源分离模型"的评估结论 (核实过一手资料, 本轮不采用)
| 方案 | 实测事实 | 结论 |
|---|---|---|
| TIGER-DnR (LiteRT) | 12.06s 定长块 / 44.1kHz **单声道**, 三张图各 1.41M 参数, Pixel 8a GPU 上 **~4.5s/块/图** | 延迟以**秒**计, 与 20-40ms 触觉回路差 2 个数量级, 不可用于实时 |
| LiteCASS(-K8) | 真论文 (arXiv 2609.23453), 1.06M 参数 / 0.72G MACs/s, 子带 U-Net 分块 | 分块 U-Net 固有算法延迟数百 ms; 权重未公开; 只能做离线参考 |
| StemgenRT | MIT, ONNX, **11.6ms** 延迟 (128 样本 hop) | 唯一真正实时的分离器, 但 **44.1kHz 限定** + Windows 端实测仍有 underrun; 且 stem 是**乐器类** (鼓/贝斯/人声/其他), 不是"音效"类 —— 游戏音效散落在"其他"里, 分不开 BGM 与音效 |
| FireRedVAD / OmniVAD | Apache-2.0, 2.2MB/588K 参数, **10ms 帧 + 200ms 上下文**, RTF≈0.002, 有 C API + ncnn | 唯一能在预算内用的神经模块, 但只解决"现在有没有人说话", 对"音乐 vs 音效"帮不上忙 |
| Musica | MIT/Apache, 纯 Rust, 0.2ms | SDR 只有 1-5dB (比神经 SOTA 低 5-8dB), 且只做**两源** (人声/伴奏), 类别不符 |

**关键判断**: CASS 类模型全部是"定长块 + 重叠相加", 算法延迟由块长决定 (秒级),
不是"优化一下就能进 20ms"; 而音乐分轨模型的类别体系里根本没有"游戏音效"这个类。
→ 实时回路继续走纯 DSP; 重量级模型的正确定位是**离线**给玩家自己的游戏录音打标签,
再拿标签回来标定 DSP 阈值, 而不是塞进触发回路。

---



## ★v24.52 白名单失效修复 + 音频识别算法换代 (2026-11-09)

**一句话结论**: "开白名单后只有音频震动失效、连发正常" 不是权限/独占模式问题, 是
**音频白名单自己是一份空列表 + fail-closed**; 同时把"分不清 BGM 与音效"的旧算法
(全局谱通量 + 慢速 AGC) 换成 **逐频带自适应白化 + SuperFlux + 自相关节拍检测**。

### A. 白名单根因 (实机日志坐实)
- `[AUDIO] 状态 -> 等待白名单游戏` 反复出现 → 引擎被闸门挡住、主动丢弃采集会话。
- 同一 exe/同一设备在白名单关闭时 `[AUDIO-OUT]` 正常 → 采集链、INT32 解码、权限全都正常。
- 旧实现三处叠加:
  1. `whitelist_processes` 是**独立空列表**, 玩家开开关却不填 → `entries.is_empty()` 被
     当成"一个都不许", 直接全拒 (玩家以为会沿用连发白名单);
  2. 判定依赖 `OpenProcess + QueryFullProcessImageNameW`, 对管理员/受保护进程可能失败,
     失败即 fail-closed, 且**这一路完全没日志** → 表现就是"莫名无效";
  3. 与连发白名单的失败语义相反 (连发拿不到路径 = 放行, 音频拿不到 = 全拒) →
     精确解释"键映射/连发生效, 只有音频不生效"。

### B. 白名单修复
| 位置 | 改动 |
|---|---|
| `src/config.rs` | 新增 `whitelist_source` (默认 `"macro"` = 直接复用连发白名单条目); `whitelist_processes` 语义改为"空 = 不过滤" |
| `src/state/whitelist.rs` | `foreground_probe()` 返回 PID + **路径或文件名**; 路径拿不到时用 `CreateToolhelp32Snapshot` 枚举 exe 名 (不需要打开目标进程句柄, 管理员进程也能拿到); 新增 `process_whitelist_snapshot()` 只读快照 |
| `src/audio_haptics/mod.rs` | 闸门重写: 条目来源可选"连发/自定义"; 空列表 = 不过滤并提示; 3s 宽限防 UAC/加载屏抖动; 判定变化写 `[AUDIO] 白名单: 来源=… 条目=… 前台=… 判定=…`; 进程环回降级写 `[降级]` 提示 |
| `src/gui/audio_page.rs` | 新增"条目来源"选择 + 实时显示"来源/条目数/当前前台/命中或拦截/失败原因/是否降级" |

### C. 算法换代 (`src/audio_haptics/dsp.rs`)
旧算法死穴: 全局谱通量对 BGM 鼓点无免疫 (鼓点本身就是瞬态); 慢速 AGC 把安静 BGM 抬起来
反而更容易触发 —— 两个改动方向互相打架, 所以玩家只能把低频/高频增益手动调 0
(结果连打击通道一起关死, 只剩持续低鸣)。

新链路 (全部纯 Rust + rustfft, 无 GPL/AGPL):
1. **逐频带自适应白化**: 每带维护 1.5s 衰减峰值 `ref[b]`, 用 `ln(1+6·e/ref)` 做压缩激活,
   只在 `e/ref > 1.05` 时才算冲击。稳态 BGM/环境音 `e/ref≈1` → 通量≈0, 且天然音量不变
   (不再需要 AGC)。
2. **SuperFlux**: 通量前对上一帧幅度做频率轴 3-bin 最大值滤波, 抑制颤音/滑音假通量。
3. **谱平坦度软权重**: 宽带冲击 (枪声/爆炸) 保持 100%, 纯音型内容保留 60% (不硬否决)。
4. **自相关节拍检测**: 对冲击包络 2s 历史做自相关 (lag 85ms..1s), 峰值高 = 等间隔鼓点;
   抬高阈值 + 压低幅度, 但按平坦度打折 —— **宽带瞬态 (技能音) 可以逃逸**, 不会被 BGM 连坐。
5. 语义门控 (YAMNet) **只管持续音**, 不再乘在单次冲击上 (0.5-1s 判断窗没资格否决 60ms 瞬态)。
6. 冲击振幅改为"超阈值余量"驱动 (重击/轻击有区别), 包络 `frac^1.6` 更像敲击。

### D. 新增配置 (全部 `serde(default)`, 旧 Config.toml 照常加载)
`bgm_suppress_pct` (0-100, 默认 60), `whitelist_source` ("macro"/"custom")。

### E. 验证
- `cargo build` (iter) 与 `cargo build --release` 均通过 (仓库构筑管线, ASCII 构建目录)。
- 纯逻辑单测: `cargo test --lib audio_haptics` → **20 passed / 0 failed / 1 ignored**
  (ignored 是需要 yamnet.onnx 的冒烟测试)。没有运行任何实机/按键注入类测试。
- 合成对照 (`bgm_beats_suppressed_but_sfx_survives`): 4s BGM (220/330Hz 铺底 + 每 0.5s
  一记 60Hz 鼓点) 在抑制拉满时峰值电平 0.882 → 0.542; 稳态段 0.243, 同段叠一记宽带
  技能音后该窗口 0.575 (≈2.4× 背景), 即"BGM 压下去、音效仍突出"。
- 已知边界: 节拍锁需要约 1.5-2s; 纯音型 BGM 靠平坦度压, 宽带鼓组靠周期性压, 两者都
  不像真实音效时仍可能漏一点; 进程环回在管理员游戏下可能降级为设备环回 (界面会提示)。

---

## ★v24.51 音频震动"引擎运行中但马达无感" —— 已定位根因并修复 (2026-11-09)

**一句话结论**: 不是手柄/XInput/白名单门的问题, 是**音频引擎自己把输出电平算成 0**;
`状态 -> 运行中` 是假象 (旧代码 `finish_tick` 无条件写 RUNNING), 输出链从未收到非零值。

### 根因链 (按拦截顺序, 全部在音频模块内部)
1. **绝对能量门槛 (决定性)**: `dsp.rs` 旧 `total*100 >= silence(默认20)` 要求 5 频带能量和
   ≥0.2 (≈ -14dBFS)。Windows 混音后真实游戏/音乐常为 0.02~0.1 → onset 与 sustain
   **100% 被拦零**。玩家把音量调到 30~70% 必然全哑 (补充池第 1 点 AGC 早已预警)。
2. **RMS 被当增益乘子**: `spatial_l/r = clamp(rms, 0.3, 1.0)` 把电平再乘 0.05~0.3,
   立体声 RMS 本该只用于左右平衡, 不该缩放总强度。
3. **语义门控叠加**: Music 20% × Speech 30% = 6%, 剩下的一点电平又掉进马达可感区以下。
4. **采样格式硬编码**: `Loopback::read` 无条件 `chunks_exact(4)` 当 IEEE-float 解析;
   设备混音格式若是 16/24 位整型 → 样本是乱码/近零 → 全链路恒 0 (换设备才复现的隐藏根因)。
5. **采集范围**: 环回只取默认输出设备; 白名单旧实现复用 `state.is_process_whitelisted()`
   (连发白名单: 开关关/列表空/取不到路径 **一律放行**) → "白名单"实际 fail-open, 且
   即便开启也仍读系统全部声音, 不满足"非白名单应用不读取"。

**日志证据** (`SorahkDFO_vib.log`, ts≥3164900000 窗口共 19 行): 全 0 条 `[XW] NO-PAD`、
0 条 `[INJ]/[MV]`、0 次占空比保护、状态多次"运行中"; 由于 `send_vibration` 只在
`left>0||right>0` 且 4 槽全失败时才打 NO-PAD, 零 NO-PAD 恰恰证明 **音频贡献恒 (0,0)**,
而不是"手柄可见但写失败"。v24.50.1 的"三道门"只解耦了总开关, 没碰电平生成 → 仍然无效。

### 修复 (8 个文件, 539 行增 / 56 行删)
| 文件 | 改动 |
|---|---|
| `src/audio_haptics/dsp.rs` | 慢速 AGC (2s p90 → 目标 0.35, 增益 1..16×, τ≈1s); 静音判据改归一化能量; 立体声改 L/R 平衡系数 (0.6..1.4); 语义门控非零档 30% 保底 (0% 仍是完全过滤) |
| `src/audio_haptics/mod.rs` | `WaveFormat` 校验 + F32/I16/I24/I32 解码; 按 PID 进程环回 + 默认设备环回双轨; 音频专属白名单闸门 (fail-closed); 自检脉冲; 状态"运行中"必须真有信号 |
| `src/vibration/mod.rs` | 全 4 个输出分支补齐 max 合流 (评分测试/DLL 断连也未漏); 自检脉冲临时放行; 每秒 `[AUDIO-OUT]` 日志 |
| `src/config.rs` | `whitelist_enabled` / `whitelist_processes` / `whitelist_mode` / `whitelist_include_tree`; 旧 `whitelist_filter` 保留为遗留别名; Music 门控默认 20→30 |
| `src/state/audio_state.rs` | 独立白名单原子量 + 条目锁 + 自检脉冲时钟 |
| `src/state/whitelist.rs` | 新增 `foreground_process_info()` 返回 (PID, 完整路径), 不碰连发白名单状态 |
| `src/gui/audio_page.rs` | 「应用白名单」面板 + 「马达自检 (0.5 秒)」按钮 |
| `src/gui/mod.rs` | 白名单编辑框缓冲 |

### 设计方案: 三层隔离 + 可关闭白名单
- **L1 采集层** `AudioSource`: 默认设备环回 / 按 PID 进程环回 / 全关。只负责"读什么",
  不认识马达、不认识连发。格式自适应, 失败 5s 重试, PID 变化即重绑。
- **L2 事件源层** `AudioHapState`: 只暴露 `out_l/out_r` 两个原子量 + 状态/遥测。
  默认全零 ⇒ 关闭态与 v24.49 逐字节一致。
- **L3 输出仲裁层** `vibration::run`: `final = max(DLL 通道, 音频通道)` → 唯一出口
  `send_vibration` (v24.41 写入去重不破坏)。暂停键统一静音; 震动总开关只管 DLL 通道。
- **白名单语义** (玩家可完全不启用, `whitelist_enabled=false` 默认): 关 = 全局听;
  开 = **独立列表 + fail-closed** (列表空 / 取不到前台进程 = 不读取、不震动);
  `process` 模式按 PID 精确环回 (Win10 2004+), 非白名单应用的音频根本不进缓冲;
  `foreground` 模式为旧系统降级 (仅前台门控 + 全量环回, 日志明示)。条目支持进程名或
  完整路径, 不读写 `process_whitelist` / `whitelist_enabled` / `whitelist_simple_mode`。

### 兼容性不变量 (静态路径核对)
- **DLL 注入**: 音频不碰共享内存环/引擎 tick/参数槽; 输出端 max 取大, DLL 峰值永不被覆盖;
  DLL 断连分支不再把音频踩零。
- **连发**: 音频不读写 `process_whitelist`、切换键、暂停计数、映射表; 白名单判定走独立
  `foreground_process_info()`; 暂停键仍是全局唯一静音点。
- **非震动模式**: 震动总开关关 / `dfo_player=false` 时, 音频默认关且贡献恒 0; 若玩家显式
  开启音频, 它作为独立事件源继续工作, 不改动任何连发/DLL 行为 (音频页在非 DFO 模式下仍可达)。
- **关闭态**: `audio_haptics.enabled=false` → 引擎空转、采集会话释放、`out=0`,
  L3 的 `max(x,0)=x` 与原逻辑等价。

### 验证 (遵守 §3: 只做编译/链接/静态检查, 未跑任何测试与实机)
- `cargo check --no-default-features` ✓ / `cargo check` (完整 audio-sem) ✓ /
  `cargo build --profile iter` ✓ 链接产出 `sorahk.exe` (82,036,015 B)。
  构建目录必须放在 ASCII 路径 (`CARGO_TARGET_DIR=/e/Sorahk-build/target-verify`),
  中文路径下 MinGW ld 找不到 `.o` (既有环境坑, 非代码问题)。
- 静态链路: `finish_tick → out_l/out_r → audio_on → max 合流 → send_vibration → XInputSetState`
  四处合流点全覆盖; TOML 顶层键集合未变 (契约快照不受影响); 架构允许清单未新增反向依赖。
- **功能/兼容性最终验收仍由 Owner 实机完成**, 不能把构建成功表述为功能通过。
  验收顺序: ①音频页点「马达自检」→ 手柄震 = 输出链通; ②播放声音 → 电平条动 +
  vib.log 出现 `[AUDIO-OUT] L>0` → DSP 链通; ③开白名单 + 填/不填应用 → 状态
  「等待白名单游戏」且不震; ④与 DLL 震动、连发、仅用连发、暂停键四组合交叉验证。
- 已知边界: 进程环回需 Win10 2004+, 目标进程未播放音频时返回静默; 降级为全量环回时
  同设备其它声音仍会被听到 (UI/日志已明示); 默认输出设备 ≠ 实际播放设备仍需玩家自行选择。

---

**当前状态**: 基线 = **云端 main 已归一 (v24.49+v24.50+v24.50.1 经 PR#13/#14/#15 合并);
  本地 main 未同步 (内容已全部在云端, 待用户 `git reset --hard origin/main`); 4 别名仍 v24.47。**
  * ✅ **已结案 (见上方 v24.51 章节): v24.50.1 实机遗留 —— 音频引擎 RUNNING 但马达仍无感** (用户反馈
    "还是无效")。已证 (vib.log + 状态日志):
    - 采集 (48kHz/2ch 环回) ✓、YAMNet 加载 (内嵌) ✓、白名单门已过 (v24.50.1 默认关)、
      状态日志多次 `状态 -> 运行中` 且长时间稳定 (引擎真在处理音频);
    - **测试窗口 (ts>=3164900000) 内 [XW] NO-PAD = 0 条** —— 无"4 槽全 get_state 失败"记录
      (历史上 2730 条 NO-PAD 全在更早窗口: 曾有手柄对 exe 不可见的时段, 注意 HidHide 残留史);
    - 马达区增益 100/100、震动总开关开、dfo_player=true、音频 enabled=true。
  - **剩余嫌疑 (按概率排序)**:
    1. 音频电平本身 ≈ 0: ①**默认输出设备 ≠ 实际播放设备** (环回录的是默认设备, 内容在
       别处播 = 录到空气); ②相对谱通量门控偏严 (FLUX_FLOOR 0.04 + 中位数+k·MAD, k=3) +
       静音阈值 20 —— 音乐/游戏音量小时全部拦零; ③SEM Music 门控 ×20% 再压一道。
    2. 输出链写成功但手柄无感: MSVC 构建 exe 的 XInput 输出路径**从未单独验证过**
       (send_vibration 成功不写日志; 去重窗口正常); 用户手柄平时由 MinGW 版驱动。
    3. 测试时 app 恰处于"已暂停" (日志见过一次 已暂停→恢复; 暂停时音频贡献=0)。
  - **下会话速查步骤 (按序, 每步半分钟)**:
    1. 开音频震动 + 放大音量音乐 → **看音频页 L/R 电平条动不动**: 动 = DSP→输出链通,
       问题在 2; 不动 = 嫌疑 1 (先查默认输出设备 vs 实际播放设备!)。
    2. 灵敏度拉到 8 / 静音阈值 0 / 总强度 200% 再看电平条与马达。
    3. **音频页加"测试脉冲"按钮** (待办, 半小时): 点一下 = 引擎直接产一次满幅脉冲,
       一击区分"马达路径通不通" —— 不用再猜 DSP。
    4. 同一手柄用旧 v24.47 别名验证震动正常 (排除手柄本身/蓝牙)。
    5. 若 1-4 全通仍无感 → 查 MSVC exe 的 xinput 加载 (xinput.rs GetProcAddress 在
       MSVC 构建下的行为) + HidHide 残留 (Get-Service HidHide)。
  - mod 分离版交付件: `源码/DfoVibration-Sorahk_v24.50.1_audio_mod_云端MSVC_20261109.exe`
    (34MB; 模型放 exe 旁 models\ 或 %APPDATA%\SorahkDFO\models\, 缺失降级纯 DSP);
    embedded 版 49.39MB 同目录。三变体 CI 固化 (embedded/mod/slim)。
  * 📌 **本会话收尾状态 (2026-11-09 深夜, 网络波动)**: 本交接块在本地分支
    `release/v24.50.2-handoff` (基于 21e6572, 树=云端 main d7ee9d5da 同内容) 上**尚未推送**。
    下会话第 0 步: `git push origin release/v24.50.2-handoff` → PR 合并到 main
    (云端 main 已是权威线; 若远端已有同内容提交则直接丢弃本分支)。
  * 🆕 **2026-11-09 v24.50.1 音频修复 (三道门)**
  * 🆕 **2026-11-09 v24.50.1 音频修复 (三道门)**: 实机"没反应"诊断 = 引擎正常但输出被拦。
    ①白名单改音频专属开关 `whitelist_filter` (默认关=全局听); ②音频门与震动总开关解耦
    (总开关只管 DLL 通道, else 分支改为输出 audio_l/r); ③状态翻转写日志。
    CI 三变体: embedded/mod分离/slim (mod 版 = 用户要的"模型和宿主分离"形态)。
  * 🆕 **2026-11-09 v24.50 音频震动模式** (分支 `release/v24.50-audio-haptics`, 堆叠于 v24.49 之上; 构筑走 GitHub Actions)。
    - **独立可选事件源, 默认关**: WASAPI 环回 → DSP 快通道 (相对谱通量 onset + 5 频带,
      20-40ms) → 震动线程三处输出点 **max 合流**; YAMNet 语义层 (tract-onnx 纯 Rust,
      纯净反馈门控 + 枪声/爆炸语义震感)。关闭态音频贡献恒 0 → DLL/主模式零影响。
      模块 `src/audio_haptics/{mod,dsp,resample,mapping,sem}.rs` + `src/state/audio_state.rs`。
    - **模型双轨**: build.rs 检测 `models/yamnet.onnx` → 内嵌 (个人版); 无内嵌 →
      exe 旁 `models\` 或 `%APPDATA%\SorahkDFO\models\` (公开版 mod), 缺失自动降级纯 DSP。
      冒烟已验证: 内嵌生效, 加载 615ms / 推理 461ms 每 2s 窗 (iter 档, release 更快)。
    - **⚠ 选型变更**: ort 2.0.0-rc.15 无 windows-gnu 预编译 → **tract-onnx** (调研报告
      §4.3 备选); runner rustup 解析不了全三元 channel → CI 用 `RUSTUP_TOOLCHAIN=1.96.0`
      + `--target x86_64-pc-windows-gnu` (MSVC 宿主 + 自带 rust-mingw)。
    - **⚠ git 分叉真相**: 本地 main 与远端 main **无关历史** (PR #10 后本地历史被重写);
      两条 "v24.48" = 并行线 (远端 HidHide 复活→v24.48d 失败归档 / 本地组合键独占)。
      `release/v24.49-chord-exclusive` 与 `release/v24.50-audio-haptics` 两分支
      = origin/main (PR #11) ⊕ 本地 main 全内容 (堆叠), 树差异仅
      `docs/frozen/hidhide.rs` (保留远端 v24.48d 新归档)。**main 已归一 (PR#13/#14/#15 合并, main=d7ee9d5da+); 本地 main reset 待用户执行**。
    - 测试: 全量 426 passed / 1 failed —— 失败项 `svg_raster` 为环境性 (键盘 SVG 纹理
      2240 > 软渲染上限 2048), 与音频无关; 音频模块 18/18 全绿。
  * ⚙ **本会话新增环境坑 (2026-11-09)**:
    - runner rustup 解析不了 `1.96.0-x86_64-pc-windows-gnu` 全三元 channel ("target tuple
      in channel name") → CI 用 `RUSTUP_TOOLCHAIN=1.96.0` MSVC 宿主直构 (ci.yml 同配方);
      **带 --target x86_64-pc-windows-gnu 时 embed-resource 产出 MSVC 格式 sorahk.lib,
      mingw ld 报 file format not recognized** —— 别再混搭。
    - crates.io 直连超时 → `/e/Sorahk-build/.cargo/config.toml` 局部 rsproxy 镜像 (勿动全局);
      HF 直连超时 → hf-mirror.com; python urllib 在本机 SSL 验证失败 → GitHub API 用 curl。
    - Git Bash heredoc 遇 CRLF 会吞终止符 (<<'EOF' 报 delimited by end-of-file) → 长补丁
      写 work/_patch_*.py 再 `python -I`; `git show 分支:路径` 的冒号会被 MSYS 转换 →
      用 `git cat-file -p <sha>:<path>` 或 `git restore --source=`。
    - 云端产物 = MSVC 构建 (功能等价, 本地交付仍 MinGW); v24.49 4.6MB/v24.50.1
      mod 34MB/embedded 49MB/slim 10.5MB (strip 后 MSVC 体积与 MinGW 差异大, 正常)。
  * ✅ **2026-10-29 v24.49 组合键大扩展 (独占成员键)** —— 已随 release/v24.49-chord-exclusive 上库 (origin 基)。
    - **根因修复**: `chord_solo_bits` 自 v24.37 引入后**从未被赋值**
      (`chord_solo_bits_from_combos()` 有实现有单测但没有调用点) ⇒ 组合成员延迟抑制
      实际从未生效。用户感知的"组合键不能与单键共用按键"就是它的表现。现已在
      `combo_masks` 重建处真正赋值 —— **这是全项目最关键的一处静默失效, 后续不要
      再让"纯函数有单测"代替"确认调用点存在"**。
    - **新功能 `AppConfig::chord_exclusive_keys`**: 列出放弃单键功能的按钮短名
      (`LB`/`X`/`DPad_Up`, 无设备前缀)。运行时 = 该键单独按住也永不派发自己的映射
      (与"延迟抑制"的区别: 抑制会补发, 独占整份放弃)。只在"该键确实在某多键组合里"
      时生效 (勾选 ∩ 组合成员); 切换预设后无该组合 → 自动恢复单键。
    - **切换键共存**: `validate_chord_trigger` 不再因切换键共用而拒绝; 运行时
      切换键若在当前输入已补全某组合时挂起 (`pending_switch` 150ms), 组合成立则不切,
      切换键松开则立即切 (不等满宽限), 到期单独按住才切。
    - 测试 891 passed / 0 failed (基线 867, +24; 含 4 条端到端: 独占单按不派发 /
      独占组合不带出单键 / 不勾独占旧行为不变 / **方向键当独占成员** = 用户 40 键方案)。
    - 无头截图验收: `--headless-shots` 已确认独占勾选区正常渲染
      (深色 1400×2400 有组合键态 + 明亮双主题 1400×1000 空态, 无回归)。
    - **交付 (未部署为 4 别名, 等用户实机确认)**: release exe 9746432 字节
      (**复核轮重新构建后的最终产物**), md5 `d4ad16fc67f3069b70b9beb34cc70813`,
      sha256 `20b2c9ed6d0c3ad29015f6b72cc146770d7a9e6f687f1cffbbd670ffc2289723`;
      项目根 `DfoVibration-Sorahk_v24.49_组合键独占成员键_20261029.exe`
      + `release_backup\SorahkDFO_v24.49_组合键独占成员键_20261029.exe` (与构建产物 md5 逐字节一致)。
      当前 4 别名仍 = v24.47 (用户确认稳定后再覆盖)。
    - ⚠ 已知环境敏感假失败: `sequence::tests::poller_captures_synthesized_keys_end_to_end`
      偶发 (与本次改动无关, HANDOFF 早有记录)。
  * ✅ **2026-10-17 已上库 = v24.41 + v24.42 + v24.43b + v24.44 + v24.45 + v24.46 (同一批)**。
    **PR #10** https://github.com/118coder/DfoVibration/pull/10 已合并 →
    **远端 main = `80cec75b70cf21373d0fb8636a7153176d54c8fb`** (分支
    `release/v24.43b-v24.46-s4-align-whitelist-log` @ `c669c2b`, 远端+本地均已删除)。
    上库内容 = 相对 `b3ed653` (v24.40, PR #9) 的 16 文件差量: 12 改 + 4 新
    (`src/vibration/{core,s1,s4}.rs` 三模块 + `work/_package_r2.py`)。
    CI (`.github/workflows/ci.yml`, run #11) **conclusion = success**。
    ⚙ 工具坑: `work/_gh_pr.py status <sha>` 聚合口径误报 `pending` ——
    以 `api GET actions/runs?head_sha=<sha>` 的 `conclusion` 为准 (本次实际 3.5 分钟即
    跑完, 工具却一直显示 pending 约 18 分钟)。
  * **v24.46 (最新交付, md5 `1e48991b7b880d050db75ea23b1890f3`) = S4 全职业预设对齐 1.61
    (召唤师绝对频率按路线归属) + `[JOB]` 诊断日志 + 震动页宽屏限宽 1180px 居中**;
    **v24.45 (最新, 未单独交付构建) = `vibration/` 拆 core/s1/s4 三模块 + `RouteEngine` 调度器**。
    ⚠ 用户已明确: **"v24.42 改坏了, 不要参考 v24.42"** —— 参照物只有 1.61 / 「大改前」v1.6。
  * **v24.44 (历史, 已被 v24.46 覆盖) = 用户实机反馈三项**:
    1. **白名单设置面板**: 用户实机跑的是 v24.41 (md5 `8b8edc5a`), v24.42 修复从未生效;
       且 v24.42 仍内嵌一层 ScrollArea 与外层抢滚轮 (后 8 条翻不到)。本轮**彻底移除内层
       滚动区** + 行结构改为「文件名粗体 + 路径小字」(与白名单页同构, 同名 DFO.exe 可区分)。
    2. **S4 日志**: `[INJ]`/`[DROP]`/`[MV]` 原被 `if self.legacy` 全挡, 节流丢弃无日志。
       新增 `log_budget()` 秒级采样通道, 覆盖 `[EVT] FONT`/`[INJ] leg=0`/`[DROP] throttle`/
       `[DROP] font_hits=off leg=0`/`[DROP] s=0 leg=0`/`[MV] leg=0`; **S1 日志原样不动 (红线)**。
    3. **S4 对齐 1.61 (无条件)**: 1.61 与「大改前」的 `vibration.rs` **diff = 0 行** (同一基线)。
       残余差异 = V3 独有的高级算法开关层在 1.61 **零命中**; 用户 `pulse_enabled=false` +
       `algo_windows_enabled=false` ⇒ 每帧回写 55/56/57/58 (`150/90/90/30 → 100/0/0/0`) 与
       40-46 窗口组。改为 `route_applies_algo_toggles(legacy)`: **S4 恒 false (参数按保存值
       生效 = 1.61) / S1 恒 true (红线)**。
       ⚠ **`vib_s4_align_v16` 开关已整体删除** —— 用户明确"v24.42 改坏了, 不要参考 v24.42,
       要在现有基础上改"; 该键是为"1.61 ↔ v24.42" A/B 对照而加, 回退侧废弃后即多余。
       现 S4 **无条件**对齐 1.61 (`channel_composites()` = `self.legacy`、总闸中性化、
       衰减下限 10/30ms、开关层不适用), 无任何回退分支。老 `Config.toml` 里残留的
       `vib_s4_align_v16` 行会被 serde 忽略, 零迁移。
    - 测试 873 passed / 0 failed (lib 393 + bin 421 + 集成 59)。
    - 交付 exe 9651200 字节, md5 `2eed78bd804ca1687ca65bca479f77ac`,
      sha256 `301d30badb57399bc138282a8f11450b38074f9caeabfca7da300a8f6bd88be5`;
      项目根 4 别名已全部刷新; v24.41 回滚点
      `release_backup/SorahkDFO_v24.41_部署回滚点_20261017.exe`。
    - **v24.44 待实机验证**: ①设置→白名单 10 条可见可删、滚动顺滑 ②进图 10s 后 vib.log
      出现 `[EVT] FONT` 与 `[INJ] … leg=0`、城镇走路出现 `[MV] … leg=0` ③S4 与 1.61
      逐场景 A/B (注意 `pulse_enabled`/`algo_windows_enabled` 在 S4 下**不影响引擎**)
      ④ACT/S1 手感必须与上一版完全一致。
  * **v24.43b (历史, 已被 v24.44 覆盖) = 基线纠正 + 以「大改前」v1.6 重做 S4+ 对齐**
    (该版引入的 `vib_s4_align_v16` 开关已在 v24.44 删除, 下述描述仅供追溯):
    - **基线纠正**: 上一轮的 v24.43「S4+ 对齐 1.5」整体撤销 —— 用户纠正正确参照物为
      `E:\网页小工具\大改前的最后一个版本` (自称 v1.6, `src/vibration.rs` 1632 行),
      不是 1.5 版 (1771 行)。指纹: v1.6 无 `last_font_ch` / 无 `s_out /= 100.0` /
      无死区迟滞改造 ⇒ v24.43 的 #1(量纲) #4(四路窗) 方向错误, 已回滚
      (含 `vib_s4_align_1_5` 配置键)。v24.41/42 一字未动保留。
    - **对齐实现 (只动 !legacy)**: 新开关 `Config.toml vib_s4_align_v16` (默认 true =
      对齐 v1.6; false = 回 v24.42 行为) + `VibEngine::channel_composites()`
      (S1 恒合成 = 红线; S4+ 对齐态**独占** = v1.6 `vibration.rs:1516-1530`/`1583-1588`
      在分支内不调 `finalize()`) + 总闸 `item_lr[0]/[1]` 对齐态中性化
      (v1.6 `1143-1144` 无此乘子) + FONT 衰减下限回 v1.6 (命中 10ms / 其余 30ms,
      v1.6 `888-898`)。
    - **参数对齐**: `Vibration.toml` 的 `[vibration]` 块与 v1.6 生效值**逐项一致**
      (v1.6 启动无条件回灌内置「默认」预设 —— 见大改前 `src/gui/main_window.rs:896-924`;
      **用户原述的 `master_gain != 0` 分支不存在**)。改动: `font_special 0→80`、
      `font_attack 100→25`、`out_smooth 30→55`、`independent_test true→false`、
      `rank_lr`/`rank_type_gain` 回 v1.6 值。备份 `Vibration.toml.bak_v2443b_pre_align`。
    - **测试**: 871 passed / 0 failed (lib 392 + bin 420 + 集成 59);
      `composite_output_tests` 改锁回退侧, 新增 `s4_align_v16_tests` 6 条。
    - **交付物 (未部署为别名, 刻意不覆盖用户正在用的 4 个别名)**:
      项目根 `DfoVibration-Sorahk_v24.43b_S4对齐大改前v1.6_20261017.exe`
      + `release_backup\SorahkDFO_v24.43b_S4对齐大改前v1.6_20261017.exe`
      (9648128 字节, **sha256 `7b5ac5b88ba219e8b1991b606768f58d1b80ec30d992d2fe2e6af79805314923`**,
      md5 `7bc40813b5c495b3d8459079ac996a9c`; 与 `E:\Sorahk-build\target\release\sorahk.exe`
      三份 sha256 逐字节一致; 二进制内含新序列化键 `vib_s4_align_v16`, 旧 v24.42 exe 不含)。
    - **仍待实机验证**: 见下方"v24.43b 待实机验证项"。
  * ⚠ **2026-10-17 本地待测 (未上库, 等用户口令) = v24.41 + v24.42** (同一批, 见 CHANGELOG 顶部): v24.41 (马达 L/R 分工修复 + XInput 写入去重; 已部署 md5 `8b8edc5a`, 无 CHANGELOG 条目) + v24.42 (**S4+ 合成式输出修复** —— S4+ 的评分/移动出口曾 `if legacy { max } else { 通道独占 }`, 评分窗口内/走路期间根本不调 `finalize()`, 命中·受击·暴击 FONT 被整段吞掉 → 与 1.5 宿主(90US)手感不一致; 现两路线共用 `VibEngine::composite_with_font` = finalize→smooth_out→max。**白名单两处合一** —— 设置→配置面板原 `ScrollArea::max_height(80.0)` 只露 2 行 (10 条里后 8 条不可见), 且改的是 `temp_config` 快照而保存不含该字段 → 回滚白名单页的增删; 现直写同一份 `config.process_whitelist` 即时落盘 + reload)。交付新文件名 `DfoVibration-Sorahk_v24.42_S4合成式与白名单统一_20261017.exe` (md5 `3a06b9b065ed8ed5331abd536dfea5b6`); **项目根 4 个别名仍 = v24.41 (未获用户确认, 刻意不覆盖)**; release_backup 已有 v24.41 对应备份 `SorahkDFO_v24.41_马达LR分工修复_写入去重_20261009.exe` (md5 同 `8b8edc5a`)。857 测试通过 (1 条环境敏感测试 `poller_captures_synthesized_keys_end_to_end` 假失败, 已 `git stash` 对照 HEAD 复现确认无关)。

### v24.43b 待实机验证项 (实机才能定, 不要凭猜改)
1. **独占式 vs 合成式哪个才是用户要的"大改前手感"** —— 对齐态现在严格按 v1.6
   (评分窗口内不跑 `finalize()`), 若实机觉得"命中在评分期被吃掉", 可用
   `vib_s4_align_v16=false` 一键回到 v24.42 合成式对照 A/B。
2. **`font_special 0→80`**: v1.6 生效值 80, 但 V3 90JP 端 DLL 是否发 0x10 特殊攻击
   标记需探针确认 (不发则该项无感)。
3. **`independent_test true→false`**: 评分/移动通道现在会吃 `master×强度上限`
   (≈55%), 若实机觉得评分/走路震动变弱, 这是主因 (与 v1.6 一致, 但和 v24.42 相比是减弱的)。
4. **XInput 写入去重 (v24.41)**: 空闲期一个字节都不写 —— 与"别的震动软件不冲突"
   相关, 但会让"手柄驱动依赖周期重写保震"的机型差异放大 (非 v1.6 行为, 刻意保留)。
5. **`apply_algo_toggle_params`**: 本机各开关全开 ⇒ 不触发; 若用户关掉
   `pulse_enabled`, 参数槽 54-58 会被回写成(0/100/0/0/0), 与 v1.6 生效值
   (0/150/90/90/30) 不同 —— 需要在实机确认是否接受该分歧。
  * 远端 main = `b3ed653` (PR #9); **E 盘 HEAD 领先远端数条 (纯 HANDOFF 记录提交, 无代码差异)** —— 下轮 `python work/_sync_to_d.py` 自动带上。
  * **交付物**: 发行包 **Release R2.0** https://github.com/118coder/DfoVibration/releases/tag/R2.0 (资产 `DfoVibration-Sorahk_R2.0.zip` 7.6MB, exe md5 `3d1a28ef204bc197be6ea9fc1e3761d5`; 旧 R1.1 release+tag 已删全 204; 本地两份 R1.1 旧 zip 已删)。
  * **本地部署**: 项目根 4 别名 (DfoVibration-Sorahk / SorahkDFO / SorahkDFO-新UI版 / sorahk) 全部 = `3d1a28ef`; 版本别名 v24.37/38/39/40/40b/c/d + release_backup 齐全。
  * **测试基线**: 847 全绿。**无未上库代码**, 无进行中任务。
  * ⚠ 环境: E 盘 96% 满; E:\Sorahk-build\target\release 曾出现文件系统损坏口袋 (再遇 os error 433 → chkdsk E: /f)。
  * **构建缓存已彻底清空 (2026-09-28, 用户指示)**: target(含 iter/debug/release) + target2 + .tmp 全删 (~4.3GB → 59MB); 下次构建**冷启动** (--release 约 4-5 分钟, 日常 iter 约 2-3 分钟), sync_and_build.sh 自动重建无需准备。
  * 工具沉淀: `_gh_pr.py` 全套 (api/create-pr/merge-pr/pr-info/delete-branch/status/delete-release/create-release/upload-asset), `_package_r2.py` (发行包配方), `_shot_chord/_shot_seq_nav/_e2e_seq_record` (视觉/契约辅助)。 (2026-09-28: **PR #9** release/v24.40-ui-polish → 合并 `b3ed653`, 分支已删; 用户授权合并; 鼠标映射弹窗方向8向+视觉重制(罗盘居中) · 触发键友好名 · 序列宏按下/抬起图形化+全部20ms · 白名单简易/精细模式; 847 测试全绿; 交付 exe md5 3d1a28ef) · 此前 = **v24.40 本地开发** (2026-09-27: PR #8 已由用户手动合并 (30e65f1, v24.37~39 上库); ✨鼠标映射弹窗补【方向】8向+移除无效左滚/右滚+排版重做 · ✨触发键友好名显示(friendly_input_name: 原始HID哈希名→RT/LB/左摇杆·上/扳机, 仅显示层) · ✨序列宏编辑器 +按下步↓/+抬起步↑图形化 + ⏱全部20ms按钮 · ✨白名单【简易/精细】匹配模式(whitelist_simple_mode, 简易=只认文件名旧版行为) · **847 测试全绿(+2)**) · 此前 = **v24.37~v24.39 经 PR #8 上库** (2026-09-27: 分支 `release/v24.39-seq-chord-macro` → commit `4b2fe39`, **PR https://github.com/118coder/DfoVibration/pull/8 — 用户要求只建 PR 不合并, 分支保留**; 含 v24.37 小键盘/右摇杆/组合键 + v24.38 序列宏修复/录制保真 + v24.39 LB+LT捕获/组合键挂宏; 845 测试全绿; E 盘 HEAD = a2b0e2f, D 盘同步 199 文件) (2026-09-27: 🐛LB+LT 组合捕获只捕到单键修复(DiagonalPriority 对纯按键组合优先级恒同取先 → 组合捕获期间强制 max-inputs 帧选择, capture_prefers_max_inputs 标志) · ✨组合键面板直接挂序列宏(行内折叠区嵌入共享步骤编辑器 + ⚡宏徽章; 槽位多键捕获引导到组合键面板) · 📌优先级语义入界面(组合>单键, 无需设置) · **845 测试全绿(+4)**) · 此前 = **v24.38 未上交** (2026-09-27: 🐛序列宏"录制不生效"修复(录制/加步/清空/改文本只改内存不落盘 → apply_sequence_text 唯一出口即时落盘+热重载; 手柄页无保存按钮=用户实测重灾区; 连发页取消连引擎一起回滚) · ✨录制保真"按下→等待→抬起"(SeqStepMode ↓/↑ + 逐事件重放录制器 + run_sequence 安全网释放; 老序列零迁移) · **841 测试全绿(+12)**) · 此前 = **v24.37 未上交** (2026-09-27: 🐛小键盘2/4/6/8映射修复(scancode bit8 小键盘标记, 注入 E0 统一收口 keyboard_press_flags; DIVIDE 顺手修复) · 🐛右摇杆模拟鼠标修复(无OS重复设备持续移动) · ✨手柄组合键(RB+X=Space: 运行时成员键150ms延迟抑制 + GUI组合键面板/冲突校验; 数据层零新概念) · **829 测试全绿(+35)**; E 盘 HEAD 领先远端; 上传等用户口令) · 此前基线 = **R1.2 已上交** (2026-09-27: 用户向 README+截图、交付部署文档、发行包 R1.1; **PR #7** → 合并 `ac120bf`; GitHub Release **R1.1** 含发行包资产; 此前 PR #6 → `bf5c819`; 794 测试全绿; CI 常绿) · 此前基线 = **架构重构 R1 (2026-09-27, 功能零变化)** · src 从 5.4 万行巨文件时代 → 目录模块化: state.rs(5678行)→state/十文件 · vibration.rs(4131行)→vibration/{mod,params} · 四大 GUI 页目录化(vibration_page/gamepad_mapping/turbo_page 目录 + settings_dialog 六方法) · 震动参数单一事实源 `vibration/params.rs`(P_* 常量 + for_each_named_param! 宏表双向映射, ADR-0002) · hidhide.rs 冻结移至 docs/frozen/ · 构建管线: sync_and_build 默认 iter 档(交付 --release) + run_tests 一遍制 + ASCII CARGO_HOME/TMP 铁律(ADR-0004) · **789 测试全绿(lib 354 + bin 381 + 集成 54; 含 act_variants 校验和与 config 往返), 引擎算法/TOML 字段/参数值零改动** · 详细规范见 `docs/开发维护规范.md` · 此前 = **v24.36 (⚡进页卡顿根治: SVG 纹理后台预热 + 进程级缓存 · 🔧序列宏×目标键冲突审计与修复)** · **v24.35+v24.36 已上交** (2026-09-26: **PR #5** release/v24.36-seq-conflict-and-firstpage-perf → 合并提交 `3dac8ae` 为远端 main 顶端, 分支已删; v24.35 = 序列解析失败不回退/边沿触发/抬起键生效/run 互斥/reload 强制作废/GUI 明示; v24.36 = 实测单帧冻结 870ms → 后台预热 + 缓存命中 16ms, 见日志 87/88; exe md5 49305a5f9576d80c6ce1546c74b1ee78; lib 352 + bin 379 全绿)  · **v24.34 已上交** (2026-09-25: **PR #4** release/v24.34-60us-inject → 合并提交 `276ac29`, 分支已删; exe md5 93d39a8b; auto_inject 进程表+标签+身份判定+3 单测) · **v24.33 已上交** (2026-09-25: **PR #3** release/v24.33-keyboard-quick-card → 合并提交 `acfc4aa`; 键盘.svg 解析重制双主题 102 键; ★点击↔键位错位已修, 见日志 84/85) · **v24.31 已上交** (2026-09-25: **PR #2** release/v24.31-sequence-macro → 合并提交 `2780fe9`; exe md5 b76b0604aa4bb557fc3afd3a7a96f78f; 769 测试全绿; 旧版备份 release_backup\SorahkDFO_v24.31_序列宏锁定抬起日志轮转_20260925.exe) · **v24.29 已上交** (2026-09-21: 远端 main = 1ea68e4; exe md5 0c3b6c39; 用户实测通过 —— DFO60US 场景: 启动器实际拉起 DFO_fixed_v3.exe, 与登记的 DFO.exe 同名不同版本被拦, 加上正确路径后正常) · **v24.28 已上交** (2026-09-15: 远端 main = b6cd37b; exe md5 b81d5c2b) · **v24.26~v24.27 已上交** (远端 main = f453078; exe md5 f1f3885c) · **v24.19a~v24.25 已全部上交** (远端 main = 772c0a0; exe md5 82946cd3) · **v24.11~v24.18 已全部上交** (2026-09-13: 远端 main = `bb94fdd`)。

> **🎨 v24.30 深色配色重制 v5 (2026-09-23, 743 全绿 + 逐页截图验收)**: 用户"深色页面不好看"
> → v4 三阶灰全带紫调整屏发糊、强调紫大面积饱和块、语义色互相打架。本版**只重做深色**
> (亮色不动): 骨架中性冷灰 (bg #0C0F15 / card #1B202B / 层间步进 1.07~1.19), 强调改靛蓝族
> (#818CF8 只作小元素 / **btn_primary #4F55E8 深档承担大面积行动区**)。
> **新增令牌 `on_emphasis`** (深色=近黑): 修掉 31 处"白字压浅色实底" (暂停/恢复/确认/页签滑块/
> 键位徽章/设备弹窗按钮, 原先 ~2:1 看不清), 亮色观感零变化。
> ⚠ 纪律: 改色板必跑 `work/_palette_check.py` (对比度 + 层间步进); 视觉验收用
> `work/_shot_pages.ps1` (PrintWindow 逐页截图, **必须带 SORAHK_NO_AUTO_INJECT=1**,
> 否则会对真机客户端真注入)。规范见 `design.md` §2.1 + v5 附录。

> **🛠 v24.29 白名单结构优化 (2026-09-21, 743 全绿)**: 用户场景 = **两个同名不同版本的
> exe (A 版/B 版 DFO.exe)**, 旧白名单纯进程名列表按名去重 → 第二个被「已在白名单中」
> 挡掉。本版 `process_whitelist` 条目语义扩展 (仍是 `Vec<String>`, **旧配置零迁移**):
> 纯进程名 = 匹配任意路径同名进程 (老语义); **含 `\`/`/` 的完整路径条目 = 只匹配该路径**
> —— 两个版本用「浏览…」各登记一条完整路径, 各自动生效。匹配核心 = `state.rs`
> 纯函数 `whitelist_entry_matches` (回归测试锁定两版本场景); 前台进程缓存
> `cached_process_info` 改存**完整映像路径** (文件名匹配时提取)。UI 两入口
> (白名单页 + 设置对话框) 同步: 浏览存完整路径 / 去重整串忽略大小写 / 白名单页
> 路径条目显示"文件名粗体 + 小字路径"。⚠ 未来重启 hidhide 时其"学习表"按进程名
> 索引, 路径条目不能直接塞 `hidhide_learned_paths`, 需改为按路径学习。

> **⚡ v24.20a 补丁 (2026-09-15)**: 用户决策**不默认管理员运行** —— 交付 exe 撤销
> highestAvailable manifest (`SORAHK_MANIFEST=1` 门槛保留, 默认不开); 90CN 场景改
> **使用说明引导右键管理员** (【特别注意：90CN 客户端】块); auto_inject 访问被拒时
> 提示右键管理员。exe md5 `582ae214b96e33af8625da69730fd988`。

> **🎮 v24.20 多客户端震动适配 + 实时切换 (2026-09-15, 707 全绿)**:
> ① `auto_inject.rs` 重写为**客户端形态表** `CLIENTS`: 老一代 (ACT1/4/5/40JP → OLD.dll,
> 扫 DNF.exe/DNFACT4·5/DNF ACT4·5/ARAD.exe) + 新一代 (90CN → DfoVibration.dll, DNF.exe);
> 路线门控 (只注同代 DLL) + us_extend_dll 自挂载守卫 (90US 不注入) + PID 集合按在场裁剪 +
> `SORAHK_NO_AUTO_INJECT=1` 测试开关。**免管理员方案 v24.20a 改道**: manifest 已撤销 exe 默认普通权限,
> 90CN 靠使用说明引导右键管理员 (v24.20 曾试 highestAvailable 静默提权, 实测可行但用户不要默认提权) —— 原设计: manifest 仅 `SORAHK_MANIFEST=1`
> (sync_and_build.sh 交付构建) 时经 `resources/sorahk_manifest.rc` 嵌入; **普通 cargo
> 构建/测试不带 manifest** (否则测试可执行文件提权才能启动, os error 740 断开发循环)。
> 40JP/90CN 的外部 Loader 全部可退役。② 切换实时生效: `vibration.rs` 线程内 `legacy`
> 曾只读一次 → 每轮刷新。③④ 问号界面推荐标记移到 S1 + 新增"选哪个版本都可以"句。
> ⚠ 教训: ShellExecute 启动无法带自定义环境块 —— 对运行中真机客户端做验证必须用
> 无 manifest 开发构建 + Popen(可带 kill-switch env), 否则会真实注入 (本版冒烟时踩过)。

> **⏸ v24.19b 手柄隐藏暂时下线 (2026-09-14, 707 测试全绿)** — 用户决策: "相关功能和代码
> **全部注释掉, 避免影响主功能**, 未来有空再启用。" **非开关方案**: `src/hidhide.rs` 整文件
> 包 `/* */` (banner 写明 5 处重启接线), lib/main 的 `mod` 行、config 三字段、gui 三处
> 接线、Cargo 三个专用 feature 全部注释 —— 功能彻底退出编译。旧配置的 `hidhide_*` 残留
> 字段 serde 直接忽略 (无迁移); 用户侧无需操作 (实测其配置 hidhide_enabled=false、无
> 快照、驱动状态 S0)。下线版真机验证 4/4 (`work/_e2e_hidhide_off.py`: 旧配置启动正常/
> 全程驱动 S0/进程稳定)。**重启 = 按 hidhide.rs 文件头 banner 的 5 步取消注释**,
> 内容冻结的是 v24.19a 真机 9/9 全 PASS 的实现。

> **🎮 v24.19a 手柄隐藏真机适配补丁 (2026-09-14, 已整体注释冻结)** — 用户装好驱动后"检测不到"+
> 真机 e2e 7/9 的四条根因全修 (详见 CHANGELOG v24.19a / 本档条目 73):
> ① 官方发布版驱动 **1.4.181 无 2056/2057 会话黑名单** (master 才有, 实测 87) → `session_supported()`
> 探测分流, 不支持则**降级持久黑名单 2051** (原黑名单∪手柄实例合并写, 快照恢复兜底, 语义等价);
> ② 驱动按 **NT 映像路径**匹配 (`\Device\...`), 初版学的 WIN32 `C:\...` 永不匹配 →
> `PROCESS_NAME_NATIVE` + `is_native_image_path()` 旧条目清除重学;
> ③ 陈旧"未检测到驱动"报错随驱动到位自动清除 + **自动补开** (意图开而运行态未起, 驱动到位即补开);
> ④ 交付目录旧 exe 重刷。另: 启动路径自动开启后**立即落盘**快照/学习表 (防断电丢自愈依据)。
> ⚠ 手柄须在 **XInput 模式** (北通 X/D 切换: DInput 模式 = VID_20DD 用法页 255, 谁都看不到)。
> **真机 e2e 已 9/9 全 PASS** (真驱动 1.4.181 + 真手柄: 白名单内 1167 看不到 / 白名单外 0
> 正常 / taskkill 崩溃后重启自愈恢复驱动原状 / 配置快照清除), 剧本 `work/_e2e_hidhide.py`,
> 基线探针不过会提示切模式后提前退出。

> **🎮 v24.19 手柄隐藏 (HidHide 整合) (2026-09-14, 新增 `src/hidhide.rs`)**:
> 解决"游戏检测到手柄 → 强制原生手柄模式 → 映射失效"。方案 = HidHide 过滤驱动 + **反向白名单**:
> IOCTL 2055 置 inverse + 2049 白名单=游戏进程**完整路径** → 只有白名单游戏看不到手柄;
> 本软件自身 (RawInput 映射 + XInput 震动都在宿主进程) 与其他程序完全不受影响。
> 设备条目走 **IOCTL 2056 会话黑名单** (MULTI_SZ 实例路径, 属主=本进程 PID, 仅内核内存,
> 退出/崩溃驱动自动清)。待隐藏实例 = RawInput 手柄 VID/PID → SetupAPI 全树扫描
> (盖住 HIDClass + Xbox 的 XnaComposite/XboxComposite 三类栈)。
> inverse/白名单/active 是驱动注册表全局位: 开启前快照存 `Config.toml.hidhide_snapshot`,
> 关闭/退出写回; 崩溃遗留由下次启动 `startup_recovery` 自愈。
> ⚠ 游戏已在运行时要**重启游戏**才生效 (拦的是设备打开, 已开的句柄不受影响);
> ⚠ 白名单匹配按**完整路径** (忽略大小写), 而列表存进程名 → 游戏运行时自动学习
> (`config.hidhide_learned_paths`), 学不到就无法开启 (UI 会列出未定位项)。

> **🐞 v24.18 修「X+A 改 X 不生效」+ 五处体验调整 (2026-09-13, 707 测试全绿)**:
> ① **键位编辑改为替换语义**: 原来确认捕获走追加版 `add_slot_target`(去重合并) → 已有 {X,A} 时再
> 捕获 X 集合不变, 界面看起来"没生效"; 新增 `set_slot_targets()` 整份替换 (鼠标菜单仍保持追加)。
> ② 首次运行默认**完整界面** (`default_classic_mode()` 改 false)。③ **模式记忆**: 实测极简退出→下次
> 仍极简**本来就生效**; 补了两处缺口 —— 设置弹窗保存漏同步 `classic_mode`(开着弹窗切模式会被回滚)
> + `on_exit` 退出时兜底落盘。④ 文案「一键校对」→「**快速**校对」(12 处)。
> ⑤ 震动默认跟随玩家类型: DFO 玩家=开 (向导选"是"/设置切回 DFO 玩家时打开) / 仅用连发=关。
> ⚠ 追加 vs 替换的教训: 同一份数据有两处入口 (键盘捕获 / 鼠标菜单) 时, 语义必须分别写清并各自有测试。

> **📖 v24.17 参数说明全面补齐"高低后果" + 一刀多怪合并默认为开 (2026-09-13, 703 测试全绿)**:
> 119 个可调控件中 112 个的悬浮说明末尾都有 `调高：…；调低：…`(开关类是 `开：…；关：…`)。
> 有说明的在原文后追加; 只有名字的走新增的 `SorahkGui::param_hint(标签)` 单一说明表 + `with_hint()`
> (接线 8 个参数表循环 / 21 个独立滑块 / 5 个开关)。自检脚本 `work/_check_coverage.py`。
> 余 7 个是模式按钮 (调试中/正常模式/震动开关/允许高级调校/显示专家参数/马达分工), 不是参数。
> 「一刀多怪合并」出厂默认本来就是开, 另在 `act1_preset_extras` 里写死 true (用户现场被关过)。
> ⚠ 教训: 这类"批量改字符串"务必按**唯一前缀**定位 + 逐条校验命中数; 直接按出现次数替换会把
> 说明追加到滑块**标签**上 (标签里的 
 会撑坏布局), 也可能插到字面量外面直接编不过。

> **🎛️ v24.16 「ACT1 特供」预设用户调优定稿 (2026-09-13, 702 测试全绿)**: 用户实机手调值已固化进预设 ——
> 60 槽/评分族: 连击增强 p[6] 35→**0** / 命中 0x01 p[16] 65→**36** / 评分点 20→**25** /
> 释放技能 20→**45** / 怪物死亡 45→**40**; 附加标量 (走 `act1_preset_extras`, 应用预设时落地):
> 降温 3→**1 秒** / 震尾切断 25→**60** / 统合衰减期 120→**40ms(并开启)** / 怪物异常 0x04 1→**3%**。
> ⚠ **`act1_base_params()` 改为 v19.5 定稿快照** (原先是"读 ACT1 特供 预设"): 否则改这一个通用预设会连带
> 改掉全部 **39 个职业 ACT 变体** (p[6] 等槽位不被 `act_build_params_from` 重建)。
> 已实测校验和前后逐字节一致 (0xf96350194404a686) —— 职业预设**未动**。要让职业跟动时改那张表。
> 细节见 `docs/震动系统开发规范_v20.md` §十二·补2 与 CHANGELOG v24.16。

> **⛔ v24.15 修掉路线隔离的三个漏口 (2026-09-13, 700 测试全绿, 用探针逐个复现)**:
> ① **职业预设跨路线生效** —— `job_presets::find_class` 是**跨路线**查找, ACT 职业名在 S4 也命中;
> 探针实测 S4 路线被 S1 的 ACT 职业覆盖启动参数 (77→11) 并写进 S4 文件, 直接架空"互不干预"。
> 现用 `find_class_for_route(..., legacy_client)` (只认当前路线名册), 启动兜底/震动页恢复/职业档导入
> 全改; 换路线时清 `vib_job_*` 会话态 (JobVibration.toml 不动, 切回原路线仍恢复)。
> ② 损坏的震动文件原来会让**程序完全起不来** → `load_vibration_tolerantly` 挪成 `.bad` 后按默认继续。
> ③ 保存原为 `fs::write` (先截断) → `write_atomic` (tmp+rename), 杜绝半截文件。
> ④ 老 Config.toml 残留 `[vibration]` 段曾能被读进来当该路线参数 → 字段改 `#[serde(skip)]`,
> 且"路线文件缺失 = 出厂默认"。回归测试 `tests/route_isolation_tests.rs` (4 场景)。

> **✅ v24.14 震动设定「一条路线一个文件」(用户新方案, 取代 v24.13 的快照槽)**: S1 (ACT) 路线读写
> **`Vibration-ACT.toml`**; S4+ 路线读写 `Vibration.toml`。两条路线的**实时参数 + 预设列表**各存一份,
> 彻底互不干预。换算集中在 `AppConfig::vibration_route_path_for`; `save_vibration_to_file` /
> `load_vibration_from_file` 内部按 `vib_legacy_client` 自动选路 —— **70 处调用点一行未改**。
> `vibration_saved_act/_saved_new` 两个快照槽已删。路线切换 = 旧路线文件落盘 → 换标记 → 载入新路线
> 文件 (存在即整份覆盖); 首次使用该路线则置出厂默认, 由 GUI 套该路线内置预设 (S1→「ACT1 特供」,
> S4→「默认」)。`AppState::apply_vibration_config` (v24.13 引入) 仍然在用, 别删。
> **升级迁移**: 老用户仍在 S1 路线时, `load_or_create` 把现有 `Vibration.toml` 整体 rename 成
> `Vibration-ACT.toml` (原文件消失 → S4 首次切换按出厂默认重建, ACT 特调不漏进 S4); 已有 ACT
> 文件则不动。这是 load 路径**唯一**允许的写副作用 (见 `migrate_legacy_vibration_file`)。
> 已用用户真实配置实测 (S1, 16 预设): 完整迁移 + 主窗口正常渲染 (见 CHANGELOG v24.14)。
> **导出预设同步分流**: S1 导出名带 `-ACT` (`vibration_export-ACT_<ts>.toml`; 职业导出因 ACT 名册
> 职业名自带 `-ACT` 自然带), 导出内容注明路线; 导入下拉只列**当前路线**的文件
> (`job_presets::list_export_files_for_route`) —— 不会把 ACT 档位参数导进 S4。
> ⚠ 副作用 (用户要的就是这个): 预设列表也按路线分家 —— 某路线下的自建预设不出现在另一路线。
> 若用户说"我的预设切版本后不见了", 先查另一路线的 `.toml`, 不是丢失。

> **v24.13 方案 B 已被 v24.14 取代**: 两个快照槽删除, 改独立文件。当时遗留的
> "预设下拉 `vib_preset_idx` 是会话字段 (不持久化, 显示名可能与生效参数不一致)"**仍未处理**,
> 属独立小问题。⚠ 与 JobVibration 的交互仍在: `AppState::new` 会把职业预设叠加写进
> `config.vibration`; 换路线时该叠加值随当前这套一起落进本路线的文件, 不按新路线重算。

> **v24.12 计数口径修复**: `vibration.rs` 环形缓冲消费处, S4(非 legacy) 分支原为 `counted = true`,
> 把 `VEV_MOVE`(6ms 续期持续流) 也算进「累计 N 事件」→ 总数暴增。已抽出
> `counts_toward_event_total(etype, legacy, last_injected)` 统一为**两种模式都不计 VEV_MOVE**;
> 移动细分计数 `rank_type_events[11]` 不变。

> **⛔ 红线 (v24.11 新增, 务必遵守)**: `vibration.rs::before(now, deadline)` 是**裸**回绕比较,
> 对 `deadline == 0` 在"负半区"时间戳下**恒真**。任何"可能为 0"的截止时间字段
> (rank_full_until / move_pace_until / 未来新增的 *_until) **必须**用 `rank_window_active()`
> (未过期判定) 或 `expired_or_unset()` (需武装判定) 包一层, 否则对应分支会变成死代码。
> 本次真凶: 评分门 `before(now_ms(), rank_full_until)` 缺守卫 → **移动分支全程未执行**
> (战斗照震、走路不震); 同类问题在移动分支内的 `move_pace_until` 也存在 (被死代码掩盖)。
> 判定法: `before(now,0)` 是否为真取决于 `now` 截断 u32 后的 bit31 —— 只在约 24.8 天窗口内暴露,
> 不能靠"昨天还好"排除它。

> **v24.10 「仅用连发」收口**: `dfo_player=false` 时隐藏全部震动入口 (经典模式震动快捷条 / 连发页 hero 的
> 震动开关 / 右上震动文案), 且**震动默认关闭** —— 首次选择、设置页取消勾选、启动归一化三条路径都会关闭并落盘;
> `AppState` 运行态 = `vibration.enabled && dfo_player`。关于页: 标题改「**DfoVibration-Sorahk**」,
> 「灵感来源: 春日野穹」改「**DOF特化版本，同时也泛用**」。
> **用户当前配置**: `dfo_player=false`(仅用连发) / `classic_mode=false`; Vibration.toml 已被归一化为 `enabled=false`。

> **v24.9 手柄页「一屏放下」**: 实测内容 715px > 可用 599px（窗口 1180×760 逻辑像素）→ 逐块瘦身至 ~590px：
> 状态卡去掉独立「三步引导」行（改挂按钮悬停）与「不再提示」；手柄图宽度上限 400；空状态不再单独成卡、
> 两个入口并排一行；快速连接「连发/震动」并排 + 行距/控件高压缩（interact 26→22, item_spacing 8→4）；
> 映射 chips 11px（新 `Theme::badge_clickable_sized`）+ 两行平衡切分 + 上限两行（超出并「+N」）。
> **结果: 1475×950 下整页一屏显示, 无需滚动。**
> 测量手法: 构建副本临时插桩 `ui.min_rect().height()` 写文件读出各区块高度 (用完即被 sync_and_build 覆盖, 勿留在真源码)。

> **v24.8 手柄页排版**: 修掉主卡两栏的横向溢出 (旧右栏 `set_min_width(available_width())` 撑破窗口 →
> 整页横向滚动、底部 chips 不换行被截断) → 改显式宽度两栏; 删除重复的「怎么用」卡片 (引导并入状态条一行)
> 与空状态里的 ①②③; 手柄图宽度上限 800→620; **底部 chips 改为按 `clip_rect` 手动分行**
> (`horizontal_wrapped` 在宽度不受限的父级里不会换行 —— 这是"还是显示不全"的真因) + 单条 22 字截断悬停看全名。
> **分发包已改名为 `…测试版V2.zip`** (含 DLL/研究资料, 不含 Config.toml); `work/_pack_dist.py` 已同步为
> "存在才替换"。
> **上传状态**: E 盘主线 `1563071`(v24.8) / `1c379d0`(v24.0-v24.7); D 盘 clone 已同步并 push ——
> `github.com/118coder/DfoVibration` 远端 main = **b0bedd4** (含多轮修复 + v24.8), `origin/main..HEAD = 0`。

> **v24.6 重要修复 — 别再启用捕获模式做监听**: 「手柄按键快速映射」的监听态曾用捕获模式,
> 而捕获模式会跳过 `handle_normal_mode_xinput` (奔跑 `run_thr` 注册 + 摇杆方向派发) →
> **进游戏后简易奔跑/重推奔跑失效**。现改为 `AppState::publish_live_xinput` 实时位图匹配
> (`trigger_matches_xinput`), 不碰捕获模式; 只在窗口聚焦时自动选中。
> **红线: 除校准/校键外的任何"识别/监听"都不要 `set_raw_input_capture_mode(true)`。**

> **v24.4/v24.5 UI 收尾**: 新增映射触发键不再默认显示 `A` (未捕获显示「尚未捕获触发键」, 未捕获不可保存);
> 重新校对时触发键若已被别的槽位占用 (**旧数据串位**) → **移到当前槽位**而非拦下 (实机"A 被识别成 X");
> 快速映射走完三步后新增**完成页** (`GpFlow::MapDone`): 提示可继续按其他手柄键 + 【编辑本映射】回第 1 步;
> 经典模式新增「震动快捷条」(预设管理上方: 震动开关/震动预设/震动调校跳转), 并移除「手柄映射」页签。

> **✅ 已结案 (v24.2 双通道 / v24.3 串键+快速映射)**: 手柄校准三个症状都已修 ——
> ① 一次按压被原始 HID + XInput 两条通道各上报 → 按压窗口合并 (v24.2);
> ② 摇杆串键 (按下摇杆时轻轻推动 → 方向/回弹被记进去) → **按槽位类型过滤**: 摇杆槽位优先 XInput,
>    摇杆按下只留 click、方向只留一个方向, 不干净就**提示重按不推进**; 向导里每步直接显示记下的
>    触发键简称 (`✓右摇杆按下=045E_RS_Click`), 串键一眼可见 (v24.3);
> ③ 「手柄按键快速映射」只认原始命名 → 改走捕获通道匹配已校对触发键 (`find_slot_by_trigger`),
>    按手柄键直接进键盘捕获 (v24.3)。
> 窗口值 `PAD_CAPTURE_HOLD_MS = 300` (用户实测: 600 迟纯 / 200 兜不住)。
> 细节 + 回归测试 (`pad_capture_reconcile_tests` 10 条) 见专文 **`docs/交接_手柄按一次出两个.md`**。
> ⚠ 姊妹症状「进游戏按一下出两个动作」(v24.1 新建映射默认不连发) 仍待实机确认; **先校干净再验它**。

**⚠ 工作树状态 (最重要)**: 本轮全部改动**尚未 commit** —— E 盘 `HEAD = 3f93709` (旧 handoff 提交),
工作树有 16 个已跟踪文件改动 + 1 个新文件 `src/hid_layout.rs` (已 `git add` **暂存**, 未提交)。
**上一位 AI 未 push、未 commit, 这是刻意的** (等用户口令【测试通过，上交到仓库】, 流程见第 42 条)。

**构建 / 测试 / 交付 (铁律, 照抄即可)**:
```bash
bash "E:\网页小工具\DfoVibration V3版本\SorahkDFO源码\sync_and_build.sh"   # 同步+构建
cd /e/Sorahk-build && cargo test --release                                  # 必须 0 失败 (当前 651)
taskkill //IM "SorahkDFO-新UI版.exe" //F                                    # 用户可能开着, 不 kill 会锁文件
cp /e/Sorahk-build/target/release/sorahk.exe "E:\网页小工具\DfoVibration V3版本\SorahkDFO-新UI版.exe"
```
⚠ 交付前**必须**验证二进制含新代码: `grep -ac "某新中文字符串" <exe>` (返回 ≥1)。
⚠ `cargo test` 会顺带重编 bin; 之后 `cargo build --release` 可能是 no-op, 属正常。
⚠ 打包双包: `cd "E:\网页小工具\DfoVibration V3版本" && python work/_pack_source.py`;
分发包 `（适配A1手柄震动+映射）DfoVibration-Sorahk1.0-测试版.zip` 只替换 exe/Config.toml/Vibration.toml。

**用户是谁 / 怎么沟通**: DNF 玩家 + 第三方手柄 (20BC:5159, 走 RawInput 的 HID 设备)。
反馈方式 = 截图 + 红框 + 简短中文; 常要求"简化/去术语/别复杂"。**改前先复述意图**,
小改动直接做、别问"要不要我做"。他奋战多日已疲惫, 回复要短、结论先行。

**⛔ 已知待办 / 待修 (按优先级)**:
1. ~~**[功能缺口] 摇杆三区奔跑未实现**~~ **已实现 (v21.0, 第 43 条)**: RawInput 语义轴 +
   `xinput.rs::detect_run_taps` zone+急推状态机 + RunTap 派发全部落地并实测。
2. ~~**[死代码, 安全删] `quick_gamepad_pending` 待确认条**~~ **已删 (v22.0, 第 55 条)**:
   渲染块 + `QuickGamepadPending` 结构体 + 字段全部移除; 手柄页改用 `GpFlow` 状态机。
3. ~~**[死状态, 安全删] `raw_hid_status` 只写不读**~~ **已修 (v22.0)**: 改为顶部识别状态条读取,
   显示"识别中: <设备名>"。`start_identify_first_pad` 同时写它。**手感/震动相关待办不变**:
4. **[体验] 连发页「＋新增映射」默认仍开连发** (`turbo_page::add_new_mapping` turbo_enabled=true,
   历史行为)。★v24.1 后手柄槽位新建映射已默认**不**连发 —— 两条路径默认不一致, 若用户反馈
   "新加映射被连发刷", 把连发页新建也改默认 false 或加快速选择。
5. **[体验] 多手柄支持粗糙**: 删除识别卡后, 识别目标固定取 `raw_hid_pads[raw_hid_selected]`
   (默认 0=第一台); 没有设备切换 UI。用户只有一台手柄时不痛, 需要时再加轻量下拉。
6. **[一致性] 预设切换键捕获仍用 Esc 取消**, 而手柄页已改为"Esc 可记录"。两处语义不同, 用户未提,
   暂不动; 若被反馈再统一。
7. **[体验] 「鼠标映射…」弹窗加了目标后直接生效** (未走【确认】); 用户要求的是显式菜单, 可接受
   (★v24.40b 视觉重制未改此语义)。弹窗只在手柄页渲染, 若开着弹窗切页再回来会重新出现 (标志位未清) —— 小瑕疵。

**⚠ 环境坑 (全部实测, 别再踩)**:
- **锁屏时无法截图验证**: 会话锁定后窗口不参与桌面合成, `PrintWindow` 恒返回空白 PNG。
  `work/offscreen_capture.ps1` (带 -OffX/-OffY) 只在用户**正在使用电脑**时有效。
  替代验证: 纯函数单测 + 二进制字符串 `grep` 校验 + 逻辑推演。
- `work/` 与 `work/_uicheck/` 未跟踪, 不入 git、不入包。
- git-bash 中文路径下 `cp -r src/. /e/Sorahk-build/src/` 可用; 构建必须在 ASCII 目录 `/e/Sorahk-build`。

---

> **═══ 本会话收官快照 (09-12 凌晨 · 651 测试全绿 · 基线 = v24.0) ═══**
> **本轮 = 按用户定调**彻底重构**: 手柄页只当"连发映射页的可视化 UI" (详见第 66 条)**:
> 用户原话: "一键校对手柄按键, 按照原本的连发映射的方式去搞定。不搞任何的方式,
> 把它视为一种连发映射页简易的可视化UI即可"; 并要求加"隐藏的系统备注"关联按键, 备注存在预设里。
> ① **删除全部独立机制**: `SlotBind` / `hid_slot_usages` 校准表 / 原始位组合重建命名 /
>    `slot_trigger_for_now` / `ensure_slot_mapping` / 各种 cleanup —— 一律不要。
> ② **系统备注 = 唯一关联键**: 校对某键 → 写一条普通映射, 备注 = `手柄<标签>（系统）`
>    (例: `手柄A 键（系统）`); 手柄页只按该备注找映射, 读/写它的目标键与开关。
>    不再按 `default_trigger` 或旧备注匹配 (那正是双触发根源)。
> ③ **校对 = 连发同款捕获**: 原始通道抓一次 → `set_slot_trigger(slot, 捕获名)` + 系统备注,
>    与连发映射页完全同构; **未校对的槽位不给设键盘键** (按钮置灰 + 就近提示)。
> ④ **高亮/自动选中** = 直接拿该槽位映射的触发键与当前原始位组合比对 (`trigger_matches_raw`)。
> ⑤ **旧备注一次性迁移**: 进页面时 `手柄·X` → `手柄X（系统）`, 触发键/目标键原样保留、同槽位去重。
> ⑥ 备注随映射存在**当前预设**里 → 有线/USB/蓝牙各自一套哈希时, 换预设即可, 互不冲突。
> **运行验证 (本轮已做)**: 带真实配置启动 → 1475×950 主窗口正常; 迁移生效
>    (`手柄·` 1→0, `（系统）` 0→1)。
> **交付物**: exe md5 **7cced21132953401ab2431287f8d20bb** (9,207,808 字节); 未 commit/push。
> **待用户实测**: 一键校对 24 个热点 → 按各键应"一键一动作"; 再用「手柄按键快速映射」设键位。


> **本轮 = 修复"程序起不来" + 清理历史映射 (用户实测驱动, 详见第 65 条)**:
> 用户实测报错: `Failed to initialize application state: Invalid trigger input:
> GAMEPAD_045E_LS_Left+GAMEPAD_045E_LS_LS_Up` —— 程序完全起不来; 并要求"你要经过验证和运行才行"。
> ① **复现**: 用用户真实 Config.toml 运行 → 弹出 569×385 错误框 (不是主窗口) —— 已确认真实复现。
> ② **根因**: `AppState::create_input_mappings` 对**无法解析的触发键直接 `?` 报错**,
>    且解析在"跳过空目标键映射"**之前** → 一条历史脏数据阻断整个启动。
> ③ **修**: 先跳过无目标键的映射; 坏触发键降级为 **跳过 + eprintln**, 绝不让单条脏数据阻断启动。
> ④ **清理**: `cleanup_slot_mappings` 扩展为 —— 删坏条目; 若有原始校准设备则删所有非原始命名
>    (旧 `GAMEPAD_045E_*`); 同槽位去重 (优先原始命名); **并对每个 `[[presets]]` 施加同样清理**。
>    进手柄页时自动跑一次 (会话内一次) + 校准完成时再跑。
> ⑤ **运行验证 (用户要求)**: 修复后带真实配置启动 → **1475×950 主窗口正常渲染**;
>    运行后配置里坏条目 = 0, 顶层 045E = 1, 生效映射 6 条 (全部原始命名, 含用户背键映射)。
> **交付物**: exe md5 **31d9a3640df6ff574017d483320b720b** (9,214,464 字节); 未 commit/push。
> ⚠ **残留**: 用户**自建预设**里的旧 XInput 命名映射 (自定义 note 如"左摇杆上/背键（左）") 未动 (属其数据);
>    切到那些预设仍可能双触发 —— 需用户重新捕获/重存该预设。
> 📌 **流程教训 (写进纪律)**: 交付前**必须至少启动一次真实程序**(带用户配置), 不能只靠 `cargo test` + 字符串 grep。


> **本轮 = "一劳永逸": 手柄页彻底改为只认连发同款原始通道 (用户拍板, 详见第 64 条)**:
> 用户实测: 方向步仍不过, 且"按一个键会按两个"。拍板: **删掉标准化手柄那套, 直接走连发通道**。
> ① **实锤诊断**: 用户 `Config.toml` 里 91 条 trigger_key 中含 **48 条 `GAMEPAD_045E_*`(XInput 命名)**
>    与 43 条 `20BC`(原始命名) 并存, 且有重复触发键 → 两套通道各中一条 = **按一下触发两个**。
> ② **删除"标准化"整套**: 移除 `slot_standard_usage`(A=1/B=2/…/R3=12 假设)、`slot_axis_dir`
>    (hat/Z-Rz 假设)、`effective_slot_binding`/`usage_to_slot`/`newly_pressed_usage`/`slot_is_live`、
>    `SlotBind::{Button,Axis}`(只留 `Raw`)。这些假设是错位与卡步的根源。
> ③ **全校准/高亮/自动选中/触发名一律走原始位组合**: `gp_calibration_step` 对 24 个热点**统一**
>    "操作一下再松开"→原始捕获; `gp_slot_is_live` = 只比对 `live.raw_position`;
>    `gp_newly_pressed_slot` = 只认原始边沿; `gp_raw_trigger` = 由校准表重建原始命名。
>    **不再臆造 `GAMEPAD_045E_*`** (仅"无原始手柄 + 有 XInput"时兜底官方手柄)。
> ④ **校准完成自动清理**: `cleanup_slot_mappings()` —— 每个槽位只保留一条映射, 优先保留
>    **设备限定原始命名**(`GAMEPAD_<4hex>_<4hex>_..._B...`) 的那条, 删掉重复与旧 XInput 命名条目。
> **交付物**: exe md5 **38576cf2ac8edd1cf98930d6afef42f5** (9,211,904 字节); 未 commit/push。
> **待用户实测**: 跑完整 24 热点校对 → 按各键应"一键一动作" (不再两下); 之后用「手柄按键快速映射」设键位。
> ⚠ **残留提醒**: 清理只作用于当前 `[[mappings]]`; 若历史 `[[presets]]` 内也含旧命名映射,
>    切到那些预设时可能仍双触发 —— 需重新保存该预设 (或删掉重建)。

> **═══ 上一轮快照 (09-12 凌晨 · 665 测试全绿 · 基线 = v22.8) ═══**
> **本轮 = 修复校对卡在十字键 (用户实测, 详见第 63 条)**:
> ① 现象: 走到十字键·上就卡住无法继续; 用户补充"在 X 步按十字键**能识别**" ——
>    说明十字键在**原始通道**里是通的, 只是方向步当时**只查语义 hat/摇杆方向位**;
> ② 修复: 方向步改为**先试语义方向位** (标准手柄, 保留斜向同时点亮), 语义认不出时
>    **用连发同款原始位组合学习这个方向并写入校准表** → 既能过本步, 之后也能点亮/映射;
>    重复推到已记录的方向会提示并停在本步 (不会串槽位);
> ③ 为此 `gp_record_calibration` 由"按 step"改为"按 slot_id"; 方向步提示文案更新。
> **交付物**: exe md5 **581105b056c8eb1e3c7def88f4bfdfcf** (9,214,464 字节); 未 commit/push。
> **待用户实测**: 重跑一键校对, 十字键/摇杆 12 个方向逐个推 → 应能依次通过并完成。

> **═══ 上一轮快照 (09-11 夜 · 665 测试全绿 · 基线 = v22.7) ═══**
> **本轮 = 校准期间隔离其它映射/功能 + 完成项变色 (用户反馈, 详见第 62 条)**:
> ① **真 bug 修复**: 校准中按十字键会**直接弹出"设置键盘映射"面板** —— 根因是
>    `handle_gamepad_flow` 第 ① 段"识别态按下手柄键→自动选中+进入键盘捕获"没有排除
>    `GpFlow::Calibrate`, 把校准状态抢走。已把 Calibrate 并入"不动"分支。
> ② **校准期间抑制所有映射派发** (新 `AppState.gp_calibrating`): 输入线程仍发布实时状态
>    (方向步/SVG 需要), 但**不派发**任何普通映射/语义映射, 也不响应切换键/预设切换 ——
>    校对按键不会被注入游戏或被别的功能影响。标志与状态机每帧同步, 任何异常路径都自动关。
> ③ **完成项变色**: 校准进度行改为 `LayoutJob` 多色文本 —— 已完成**绿色 ✓** / 当前**强调色 ▶** /
>    未完成灰色, 一眼识别还差哪些; 已校对设备的状态条显示**绿色「已校对 · 识别中: …」**。
> **交付物**: exe md5 **87eef13fae80315036ae9bb2404ee486** (9,213,952 字节); 未 commit/push。
> **待用户实测**: 校对时按十字键/摇杆不应再弹映射面板、游戏内不应有按键注入; 完成项应显示绿色。

> **═══ 上一轮快照 (09-11 夜 · 665 测试全绿 · 基线 = v22.6) ═══**
> **本轮 = 改名 + 醒目色 + 向导覆盖全部热点圈 + 文案替换 (用户要求, 详见第 61 条)**:
> ① 「一键校准按键」→ **「一键校对手柄按键」**, 按钮改**实心强调色** (primary, 状态条与空状态都是);
> ② 「开始识别手柄」→ **「手柄按键快速映射」** (动作不变: 读取手柄 → 按手柄键快速设映射);
> ③ 向导从 12 个实体键**扩到全部 24 个热点圈** (12 实体键 + 十字键4 + 左摇杆4 + 右摇杆4), 一次性校完;
>    方向类步骤用**固定语义方向位**判定 ("推到位/按住即可, 不用松手"), 不写厂商校准表;
>    实体键步骤仍走连发同款原始通道并写校准表;
> ④ 空状态文案按用户给定替换为 ①②③ 三步说明; 引导条同步改名;
> ⑤ 新增 `step_is_raw()` 判定与两条单测 (24 热点全覆盖无重复 / 检测方式与槽位类别一致)。
> **交付物**: exe md5 **6fd7754f8039b4c533c7e251491f9f91** (9,212,928 字节); 未 commit/push。
> **待用户实测**: 点「一键校对手柄按键」→ 12 键按钮 + 12 个方向逐个走完 → 完成; 再点「手柄按键快速映射」设键位。

> **═══ 上一轮快照 (09-11 夜 · 663 测试全绿 · 基线 = v22.5) ═══**
> **本轮 = 一键校准改为"必须全部按一遍, 不能跳过" (用户要求, 详见第 60 条)**:
> ① 删除「跳过这个键」—— 必须把 12 个键全部按一遍向导才结束 (保证全覆盖、不漏键);
> ② 新增**完成进度行** (✓已按 / ▶当前 / 未按 + 短名 L3/R3), 一眼看出还差哪些;
> ③ 完成提示改为"一键校准完成 — 12 个键都记住了";
> ④ 修 UI: 进度行原本用 12 个徽章会被面板右缘裁掉, 改单个可换行 label。
> **交付物**: exe md5 **5d338d50dc57be791516cdbd7c093c93** (9,210,368 字节); 未 commit/push。
> **待用户实测**: 点「一键校准按键」→ 全 12 键按完 (不能跳) → 完成提示; 按各键看 SVG 是否都亮对。

> **═══ 上一轮快照 (09-11 夜 · 663 测试全绿 · 基线 = v22.4) ═══**
> **本轮 = 引导式「一键校准按键」向导 (用户选中该方案, 详见第 59 条)**:
> ⚠ **发现并接续了一个非本 AI 写入的半成品**: `src/gui/types.rs` 在 19:55 出现了
>    `GpFlow::Calibrate { step, total }` 变体 (仅此一个文件被改, 其余文件无引用, `slot()` 未覆盖 →
>    当时编译不过)。判断为他人/用户随手起的头; 本轮**沿用其形状**补完 (槽位顺序放常量, 状态机只记进度)。
> ① 状态机新增 `StartCalibration{total}` / `CalibrationStepDone` 事件, 完成后回 `Idle`;
>    `Calibrate` 计入 `is_busy`/`is_capturing` (不可被 chip 跳转, 离开页面即中止), `slot()` 返回 None;
> ② 顶部状态条新增 **「一键校准按键」** 按钮 (识别/未识别两态都有);
> ③ 向导按 `CALIBRATION_ORDER` (A→B→X→Y→LB→RB→LT→RT→Back→Start→L3→R3) 逐个提示
>    "请按手柄上的「X」键, 然后松开", 用**连发同款原始通道**捕获; 每步即时落盘;
>    重复按到已记录的键 → 提示并停在本步; 可「跳过这个键」/「取消校准」(已按的保留);
> ④ 向导进行中 SVG 会高亮当前目标键; 新增 `publish_live_raw` 让**无语义映射时**也能按原始位组合高亮;
> ⑤ 结束提示「一键校准完成 — 手柄键位都记住了」。
> **交付物**: exe md5 **1fab0b084d886c56c343cd2bb30a4044** (9,209,344 字节); 未 commit/push。
> **待用户实测**: 点「一键校准按键」→ 按提示逐个按键(按下再松开) → 完成后按各键看 SVG 是否都亮对。

> **═══ 上一轮快照 (09-11 晚 · 657 测试全绿 · 基线 = v22.3) ═══**
> **本轮 = 用户实测"LT 点/校键都没反应" → 校键改用连发同款原始通道 (详见第 58 条)**:
> 用户原话: "校队手柄输入…应该直接采用连发映射识别那样的, 毕竟连发映射可以精准识别"。
> ① **诊断确认**: 语义 `HidP_GetUsages` 通道对这台手柄的 LT/RT 完全没有事件 (既不是按钮 usage,
>    也没在 Z/Rz 轴上产生可判定的变化) —— 而连发映射走的是"原始报文位组合**哈希**"通道,
>    所以它精准。两套编码命名空间独立, 连发能抓到的语义通道未必抓得到。
> ② **校键改用原始通道**: `begin_set_pad` 不再依赖识别态、直接开原始捕获;
>    `AwaitPad` 从 `try_recv_raw_input_capture()` 收 `InputDevice` (按下→**松开**才完成, 与连发一致);
>    `GenericDevice` 的 button_id 低 32 位即位组合哈希 → 存为 `SlotBind::Raw(u32)` 绑定 + 触发名。
> ③ **高亮也读原始通道**: `LiveHidState.raw_position` 每帧发布当前组合哈希
>    (在 `dispatch_semantic_inputs` 里读 `DeviceHidState.last_button_id`), SVG 高亮比对它。
> ④ **校准后默认表对该设备作废**: `effective_slot_binding`/`usage_to_slot` 只要该设备有任何绑定
>    就不再回落到"微软标准序"默认表 (避免 Back 按下时 LB 一起亮)。
> ⑤ 触发名重建函数 `raw_position_trigger_name` 与 `InputDevice::GenericDevice` 的 Display
>    逐字一致 (bit31→字节级 `_B<n>` / 否则位级 `_B<byte>.<bit>`), 有单测锁定。
> **交付物**: exe md5 **43cb271ac7fabe18afef8c7e665e21da** (9,198,592 字节); 未 commit/push。
> **待用户实测**: 识别手柄 → 点想用的键 → 「校对手柄键位」→ 按一下该键**再松开** → 确认;
>    之后按实体键看 SVG 是否亮对; LT/RT 同样扣一下再松开。若仍抓不到, 请告诉我具体现象。

> **═══ 上一轮快照 (09-11 傍晚 · 653 测试全绿 · 基线 = v22.2) ═══**
> **本轮 = 用户要求"再检查有没有潜在 bug" → 按 diagnosing-bugs 纪律审计并修 4 个真 bug (详见第 57 条)**:
> ① **扳机阈值假阳性**: `trigger_pressed` 原先只按"原始值 > 半量程"判定 →
>    居中/双极轴 (静止=中点) 会**永久判按下**; 现改为**与空闲基线的偏移 > 半量程**,
>    单极扳机与居中轴都正确 (试过环形回绕, 会把单极满量程 255 算成"离 0 一步" → 已否决);
> ② **流程锁被绕过**: 「我设好的映射」chip 点击直接改 `gp_flow`, 捕获/确认中仍能跳槽位;
>    现加 `!is_busy()` 门控;
> ③ **陈旧绑定泄漏**: `gp_pending_bind` 在取消/停止识别/原始报文路径不清 → 下次确认会写入
>    上一次的绑定; 现全生命周期清理 (开始校键/取消/停止/raw 路径/确认 take);
> ④ **空映射污染**: 旧版一按手柄键 (`begin_set_kb`) 就创建映射, 用户最后没按键盘键 (取消/退出)
>    会留下"触发键错位"的空映射; 现**延迟到确认键盘键时**才按正确触发键创建。
> **交付物**: exe md5 **9f7995dd3d8d516b591244f30dee4d99** (9,198,080 字节); 尚未 commit/push。
> **新增单测**: `trigger_threshold_uses_baseline_delta` / `calibration_keeps_single_owner_per_bind`。

> **═══ 上一轮快照 (09-11 傍晚 · 651 测试全绿 · 基线 = v22.1) ═══**
> **本轮 = 用户第二轮手柄页反馈 (流程锁 + 鼠标污染 + 手柄识别错位, 详见第 56 条)**:
> ① **流程锁**: 等键盘键 (第 ② 步) 期间按任何手柄键都**不再改选槽位** (旧版会改选 →
>    把 A 键的键盘键错记到 B 槽位); 必须按键盘键或点「取消」走完流程;
> ② **鼠标污染修复**: 手柄页键盘捕获排除鼠标虚拟键 (LBUTTON 等) —— 旧版点 SVG 热区会被
>    记成"鼠标按键";
> ③ **手柄识别错位根治 (关键)**: 目标手柄 20BC:5159 的 HID 按键顺序**不是微软标准序**
>    (物理 Back 报 usage 5、Start 报 usage 6), LT/RT 是**模拟轴**(Z/Rz) 而非按钮 ——
>    旧版按标准序硬套 → Back 亮成 LB、Start 亮成 RB、LT/RT 完全不亮。
>    **解法 = 按设备校准表**: 「校对手柄键位」现在抓取**原始物理 usage/轴**并写入
>    `Config.toml::hid_slot_usages` (每设备一份), 之后**高亮/自动选中/映射触发名**全部走它;
>    用户对每个想用的键按一次即可永久纠正 (一台手柄一次)。同时新增 **Z/Rz 模拟轴阈值**
>    (超半量程 = 按下), LT/RT 现在能点亮也能映射 (触发名 `..._A50U` / `..._A53U`)。
> **交付物**: exe md5 **83de55326c52950fd0dd86837e52fdcf** (9,197,568 字节); 尚未 commit/push。
> **待用户实测**: ①识别手柄 → 逐个「校对手柄键位」按一次 (Back/Start/LB/RB/…; 扳机也可);
>   ②校准后按实体键看 SVG 是否亮对; ③第 ② 步等键盘键时按手柄键应无反应 (不再错记);
>   ④等键盘键时点鼠标/点 SVG 不应记成鼠标键。

> **═══ 上一轮快照 (09-11 傍晚 · 641 测试全绿 · 基线 = v22.0) ═══**
> **本轮 = 手柄页交互逻辑重构为状态机 (用户选定"方案 B", 要求"一步一步来", 详见第 55 条)**:
> ① 新增 `gui::types::GpFlow` 状态机 (Idle/Selected/AwaitKb/AwaitPad/ConfirmCapture/ConfirmDelete)
>    + 纯函数 `transition()` + 6 个单测 —— 手柄页交互的唯一真相, 取代散落的
>    `gamepad_selected_slot / gamepad_pending_capture / gamepad_delete_arm / QuickGamepad*` 字段;
> ② **「取消」只回退一层**(回 Selected), 不再顺手退出识别; 新增显式「停止识别」入口;
> ③ **修复"识别中途按错一个键就把识别关掉"**(旧 cancel 会 set_live_hid_pad(None));
> ④ **修复未识别时点热区写死 `GAMEPAD_045E_*`** → 第三方手柄得到"永不命中的死映射"却显示成功;
>    现在无识别手柄且无 XInput 时**拒绝建映射**并就近提示先识别;
> ⑤ 「更多设置 (连发/奔跑)」**就地展开**, 不再跳连发页; ⑥ 删除死代码 `QuickGamepadPending`
>    + 整块「⚠ 待确认」渲染 (1160–1284) + `raw_hid_status` 死写 (改作识别状态行读取);
> ⑦ 顶部新增**识别状态条** (识别中: <设备名> · [停止识别]); ⑧ 捕获处理加手柄页门控 (切页不再吃键)。
> **交付物**: exe md5 **f356ab77820d30b5b682b49b3cde76b1** (9,184,768 字节); 尚未 commit/push。
> **待用户实测**: 手柄页走一遍 —— 识别 → 按手柄键 → 按键盘键 → 确认; 取消是否只回退一层;
>   未识别就点图上的键是否给出"请先识别"提示 (而不是假装成功); 更多设置是否就地展开。

> **═══ 上一轮快照 (09-12 凌晨 · 629 测试全绿 · 基线 = v21.9) ═══**
> **本轮 = 捕获加【确认】+ Esc 可记录 + 去鼠标污染 + 识别卡移除 (v21.9, 详见第 53 条)**:
> ① 捕获后先显示「已捕获: X」, 点 **【确认】** 才写入 (新增确认步骤, 防误绑定);
> ② **不再用 Esc 取消捕获** —— Esc 与普通键一样可被捕获并记录; 取消改用面板【取消】按钮;
> ③ **不再从鼠标捕获** (避免映射污染); 鼠标改由新增 **「鼠标映射…」小弹窗**显式选
>    【滚动】(上下左右滚) 或 【点击】(左/右/中键);
> ④ 点【取消】= 退出识别 + 回初始界面; ⑤ **删除「识别我的手柄」卡片** (空状态图标按钮已替代);
> ⑥ 轻提示【知道了】→ **【退出识别】**。
> **交付物**: exe md5 **096d4bb4ac9bb1d123888da58d04af3c** (9,168,896 字节); 两包已刷新; 均未提交/push。
> **待用户实测**: 手柄页走完整流程 (识别 → 按手柄键 → 按键盘键 → 确认) 看是否符合预期;
>    Esc 能否被记录; 鼠标映射弹窗; 取消/退出识别是否回到初始界面。

> **═══ 上一轮快照 (09-12 凌晨 · 629 测试全绿 · 基线 = v21.8) ═══**
> **本轮 = 以"纯小白+手柄玩家"视角重做交互 (v21.8, 详见第 51 条)**:
> **核心两步流**: 点手柄键(或按手柄键) → 按键盘键 → 立即生效 + 轻提示 "十字键·上 → Q";
> 未设过键盘键的键会自动进入"按键盘"捕获并**留在本页** (不再跳连发页)。
> 文案去术语 (触发键→**手柄按键** / 目标键→**键盘按键** / 连发奔跑收进「更多设置」),
> 顶部新增可关闭**新手引导条**, 槽位面板顶部大字给出一句话结论, 识别卡改名**「识别我的手柄」**
> 并上移, 总览改名**「我设好的映射」**且写成「键 → 键」, **删除映射改为二次确认**。
> **交付物**: exe md5 **2571b7b6928badbb47a873aa53daccfa** (9,177,600 字节); 两包已刷新。
> **⛔ 仍未做**: ①三区奔跑 (摇杆轻推/重推, 见第 48 条 F); ②连发默认仍为开, 未加"技能键建议关连发"提示。
> **⚠ 截图验证失败**: 会话锁屏时窗口不参与合成, 离屏 PrintWindow 恒空白 —— 已改纯代码+测试校验,
>    用户醒来建议实机看一眼手柄页。
> **待用户实测**: 手柄页按引导两步走 (选键→按键盘键), 看提示与「我设好的映射」是否正确;
>    删除映射是否二次确认。

> **═══ 上一轮快照 (09-12 凌晨 · 629 测试全绿 · 基线 = v21.7d) ═══**
> **本轮 = 用户第二轮 UX 反馈彻底优化 (v21.7d, 详见第 50 条)**:
> ① 「已配置的按键」卡片巨大 → **根因是徽章逐字换行** (已修, 全局徽章不换行);
> ② 组合键重复按键/顺序 → 全部捕获点**去重 + 按 GUI 顺序**(上下左右)规范排序;
> ③ 槽位面板精简: 删「捕获目标按键」, 「捕获手柄触发键」→**「校对手柄键位」**,
>    新增「编辑映射…」跳连发页编辑面板; 捕获改**累计式组合键**且捕获中**隐去面板**;
> ④ 识别态按下手柄键 → 自动选中该槽位, 未设目标键则**直接打开其映射编辑面板**;
>    开始识别不再批量建空映射 (按需创建, 触发键自动用该手柄语义名)。
> **交付物**: exe md5 **fbdac86a051cb3928dcb275dbd1ca32d** (9,160,192 字节); 两包已刷新。
> **⛔ 仍未做 = 三区奔跑** (方向映射已可用但无奔跑语义; 见第 48 条 F / 50 条末)。
> **待用户实测**: 手柄页「开始识别」→ 按各键看 SVG 亮起与自动弹出的编辑面板 → 设目标键;
>    编辑映射里捕获触发键验证 上+上+空格→上+空格、下+上+空格→上+下+空格。

> **═══ 上一轮快照 (09-11 深夜 · 619 测试全绿 · 基线 = v21.7c) ═══**
> **本轮交付 = 用户三轮反馈 (v21.7 / v21.7b / v21.7c, 详见第 48/49 条)**:
> ① **预设「切换键」输入框无法输入** 修复 → 再改为**键位构建器** (只捕获不手输, 因此不能输汉字;
>    可连续捕获追加组成组合键如 CTRL+F6; 标签可点 × 删除) + 支持手柄按键 + 冲突根治 (不与任何映射重名/同组件);
> ② **方案A 落地但路线实测改道**: 目标手柄 20BC:5159 不支持 IOCTL_HID_GET_REPORT_DESCRIPTOR,
>    改用 Windows 自带 HidP_* 语义 API。**真机实测**: 10 按钮 (A/B/X/Y/LB/RB/LT/RT/Back/Start)
>    + 6 轴 (左右摇杆 X/Y · 扳机·Z · 十字键);
> ③ **「第三方手柄 · 实时识别」(用户否定了"自动生成映射"的鸡肋方案)**: 读取手柄 → **按实体键
>    时左侧 SVG 对应键位实时亮起** (面键/肩键/扳机/Back/Start/摇杆按下 + 十字键 + 摇杆四方向)
>    → 自动绑定空槽位 (目标键留空) → 用户只填目标键。方向键也能设目标键并生效。
> **⛔ 仍未做 = 三区奔跑 (摇杆轻推/重推双击)**: 方向映射已可用但无奔跑语义; 见第 48 条 F / 49 条 B 末。
> **交付物**: exe md5 **7aad3e8b1003ccd85aeda91c9dff6c50** (9,140,736 字节);
>    源码包 (106 文件) 与分发包均已刷新。`src/hid_layout.rs` 已 `git add` 暂存 (未 commit/push)。
> **待用户实测**: ①手柄映射页「开始识别」→ 按手柄各键看 SVG 是否实时亮起 → 给亮起的键位设目标键;
>    ②预设管理切换键: 连续捕获 CTRL、F6 组成组合键并保存 → 游戏内按 CTRL+F6 试切换。

> **═══ 上一轮快照 (09-11 夜 · 597 测试全绿 · 基线 = v21.7) ═══**
> **本轮交付 = 用户两项要求 (v21.7, 详见第 48 条)**:
> ① **修复预设「切换键」输入框无法输入任何键位** (根因 = text_input 用 `id_salt` 注册,
>    与调用方 `Id::new(id)` 不等 → `has_focus` 恒 false → 每帧重置输入; 已改绝对 `.id()`
>    并加离屏回归测试) + 切换键支持**手柄按键** (新增「🎮 捕获」按钮; 手柄类切换键由
>    输入线程检测) + 与连发/组合键映射的冲突根治 (保存时禁止与任何映射触发键重名/同组件)。
> ② **方案A 落地 (手柄映射页新增「第三方手柄 · 一键标准布局」)**: 一键生成
>    A/B/X/Y/LB/RB/LT/RT/Back/Start/L3/R3 整套映射 (触发端, 目标留空待填)。
>    **⚠ 路线经实测改道**: 目标手柄 20BC:5159 **不支持** IOCTL_HID_GET_REPORT_DESCRIPTOR
>    (DeviceIoControl 恒返 ERROR_INVALID_FUNCTION), 故弃"读描述符算 bit 偏移", 改用
>    Windows 自带 **HidP_*** 语义 API (RIDI_PREPARSEDDATA + GetButtonCaps/GetValueCaps/
>    GetUsages)。**本机实测该手柄解析出 10 按钮 + 6 轴** (见第 48 条), 一键生成可用。
>    `hid_layout.rs` 纯描述符解析器保留 (离线单测) 作技术储备。
> **⛔ 方案A 第 3 轮「第三方手柄摇杆轴接入三区奔跑」未实现** (编码/命名/解析已就位,
>    仅差 RawInput 侧轴值解码 + zone 状态机接入; 见第 48 条末"下一步")。
> **交付物 (09-11 夜)**: exe = `SorahkDFO-新UI版.exe` / 分发包内 `DfoVibration-Sorahk.exe`,
>    **md5 2551461b8dc82c58131d7f106dd187ab** (9,115,136 字节);
>    源码包 `DfoVibration-V3-主程序-20260910.zip` (106 文件);
>    分发包 `（适配A1手柄震动+映射）DfoVibration-Sorahk1.0-测试版.zip` 已刷新 (仅换 exe/Config/Vibration)。
>    ⚠ `src/hid_layout.rs` 为新文件, 已 `git add` 暂存 (**未 commit / 未 push**, 等用户口令)。
> **待用户实测**: 手柄映射页「一键生成标准布局映射」→ 填目标键 → 按手柄键验证连发;
>    预设切换键用手柄按键绑定并实机切换。

> **═══ 上一会话收官快照 (09-11 · 557 测试全绿 · 基线 = v21.5 + gilrs 回退 (9f119b5) ═══**
> **exe 已交付回退版 (行为 = v21.5; md5 83b3132a — 与 v21.5 的 1a3f0df2 哈希不同属正常:
> Rust release 构建非 bit-for-bit 可复现, 源码树经 `git diff e7a4e3f` 验证为空)**
>
> **⚠ v21.6 gilrs 手柄兼容层 = 已回退 (同日晚, 用户判定"失败先回退; 仓库的作用正是如此")**:
> 完整调研/实测/回退过程与数据见第 46 条; **替代方案研究见第 47 条 (待用户拍板, 未实现)**。
> 教训: 引入外部库前**先做可用性实测**(本例 WGI 全栈枚举 0 台), 再决定是否落地。
>
> **📦 交接时仓库/交付物状态 (09-11)**:
> * E 盘主线 HEAD = `aa0265a` (含 revert 9f119b5 + 第 46/47 条 + 接手指引更新);
>   **领先 GitHub 若干提交** (v21.6 gilrs 及其回退 + 第 46/47 条 + 接手指引 + 本状态块;
>   以 `git log --oneline origin/main..HEAD` 实测为准) —— 待用户下次口令【测试通过，上交到仓库】
>   一并推送 (流程见第 42 条)。
> * 已交付 exe / 分发包内 exe 同版: 回退版行为 (= v21.5), **md5 83b3132a**。
> * 源码包 `DfoVibration-V3-主程序-20260910.zip` (105 文件) 已含最新 HANDOFF。
> * 截图证据在 `work/_uicheck/` (未跟踪, 不入包/不推 git): 弹窗修复/键帽配色/奔跑行/
>   删除按钮/互斥灰度/gilrs 区块 各阶段离屏截图。
> * 系统环境已还原 (排查用的 GameInputSvc/XboxGipSvc 已停止)。
>
> **⚠ v21.5 = 文案改名 + 两项奔跑互斥 (用户要求)**: 【1×双击】→**【简易奔跑】**、
> 【奔跑】→**【重推奔跑】** (含 i18n 四语言 hover); 两者**互斥** —— 勾选其一另一项
> 灰掉不可勾(编辑面板/快捷确认条/设置弹窗三处), 数据双真时重推奔跑优先并自愈回写。
> 像素级验证: 禁用侧文字明显变淡 (亮度 173→123 / 饱和度 10.5→15), 重推奔跑禁用后
> 该区暗色像素为 0。详见第 45 条。
>
> **⚠ v21.4 = 编辑面板删除按钮移位 (用户误触反馈)**: 「删除该映射」从标题行右端
> 移到**底部操作行最右端** (与 保存修改/取消 同行), 消除"点完列表行的『编辑』按钮
> 后, 同位置再点即误删"的隐患。像素级验证: 红色按钮簇只在底部行 (x 0.97 靠最右),
> 标题行零残留。详见第 44 条。
>
> **⚠ v21.3 = 重推再检测改为「急推判定」(用户功能澄清: 不是语义优化)**: 缓推越过
> 重推线 = 继续走路 (只是走深一点); 在「二次敲击间隔」窗口内从轻推区猛冲过线
> (推进量 ≥ 重推区间一半) = 瞬间推入 → 触发奔跑双击。判定窗口与双击间隔共用
> 同一个参数。8 个新测试 (2 纯函数 + 3 全链路 mock + 3 既有区测试保留)。
>
> **⚠ v21.2 = 双敲节奏优化 (用户实测视觉反馈)**: 再检测序列去掉"松开后先停一个
> 间隔"的空窗 —— 松开长按后**立即**接敲1 (角色脚不停, 视觉=继续走 80ms),
> 「二次敲击间隔」只用在 走→跑 的切换点 (敲1→敲2 之间)。视觉 = 走→走→轻微一顿→跑。
>
> **⚠ v21.1 = 重推阈值再检测 (用户 DNF 实测定案的新开关)**: DNF 的双击判定
> 不把"一直按住"算敲击 —— 走路中推过重推线只补一次松按, 游戏仍判走路。
> 开启后重推时模拟**完整双击**: 松开→敲(80ms)→松开→再按住 → 判定双击→奔跑。
> `run_recheck` 默认 true (编辑面板奔跑行【再检测】勾选), 关 = 回 v21.0 单敲模式。
> 详见第 43 条末尾 v21.1 段。
>
> **⚠ v21.0 = 摇杆三区奔跑 (用户设计的新功能)**: 编辑面板新增【奔跑】勾选 ——
> 轻推摇杆=方向键按住(走), 推过「重推阈值」=自动补一次"松开→间隔→再按住"
> (游戏判定双击→奔跑)。全部新逻辑 gate 在 run_enabled 后 (不勾=逐字节旧行为);
> 顺带修好 1×双击失效根因 (首击 5ms→80ms)。详见第 43 条。
>
> **⚠ v20.9.1 = 键帽配色定稿为描边式 (v20.9 色块式被用户否决"颜色不好看", 选项定稿)**:
> **中性键帽底 + 彩色细描边 + 彩色字** —— 紫=手柄 / 橙=鼠标 / 键盘=完全原样;
> 编辑面板 chips 底色同步减半。实现与色值见第 41 条, **勿回退色块填充风格**。
>
> **⚠ v20.8 = 鼠标方向/滚动弹窗点状塌缩修复 (第 17 条冻结案结案)**: 两弹窗是
> `Theme::modal_window` 构建器的最后两个使用者, 用户实测点击「⌖ 方向」「🎡 滚动」
> 只出 ~24px 小圆点 → 方向永远选不上 → target_keys 恒空 → 列表显示【未设置目标】
> (用户"问题二"实为问题一下游, Config.toml 四条 RS 映射 target_keys=[] 实锤)。
> 修复 = 两弹窗照 about_dialog 内联 egui::Window 样板重写; 构建器改注释 ⛔禁用中+
> #[allow(dead_code)] (零调用者)。红→绿闭环: SORAHK_DEBUG_MOUSE_DIALOG 注入 +
> 离屏截图, 红灯拍到圆点/绿灯两弹窗全尺寸。详见第 40 条。
>
> **⚠★ GitHub 上交流程已启用 (09-10, 用户口令触发, 见第 42 条)**: 用户装了
> GitHub Desktop 并把仓库 clone 到 `D:\Program Files\Gitgub\DfoVibration`
> (remote = github.com/118coder/DfoVibration)。**当用户说【测试通过，上交到仓库】:
> E盘主线 → 同步 D盘 clone → 生成更新记录 → commit + pull --rebase + push**。
> 完整步骤/注意事项必读第 42 条, 勿擅自 push (只在该口令后执行)。
>
> **⚠ v20.6 = 设置弹窗经典窗截断修复 (最新)**: ①弹窗 default/min 随视口收紧 (900×600 里
> 不再顶满截断); ②中部滚动区 max_height 写死 500 改为随弹窗高度走 (截断的真正根因);
> ③完整/经典独立弹窗尺寸记忆; ④temp_config unwrap 改 let-else 双保险 (crash.log 实锤
> 齿轮崩溃 = unwrap None)。截图方法论: 截图前须从用户配置干净重拷 Config.toml。详见第 38 条。
>
> **⚠ v20.5 = 经典窗口完善 + 齿轮崩溃修复**: ①**打开设置必须走共用入口
> `open_settings_dialog()`** (带 temp_config 快照/暂停前置); ②经典标题栏【简】;
> ③窗口 3:2 = 900×600; ④经典页签 5 页 (含手柄/白名单, 与完整版互通);
> ⑤「全局配置」卡可编辑; ⑥键帽长名截断。详见第 37 条。
>
> **⚠ v20.4 = 经典模式独立窗口**: 仿极简模式的 820×600→v20.5 调 900×600 独立窗口,
> 入口 = 完整顶栏【简】旁的**【典】**字按钮, **默认开启** (`config.classic_mode` default
> true; 显式极简优先)。详见第 36 条。
>
> **⚠ v20.1 = 回归修复 (重要)**: v20.0 曾把优先级阶梯/合并降幅泄漏进**经典输出模式 0**,
> 用户实机反馈 "ACT1 特调手感不如上一版" → 现已全部 gate 到 `legacy_output_mode != 0`;
> **经典输出模式 0 与 HEAD 行为等价** (金标测试锁定)。详见第 33 条。
> 默认「经典(输出)」= 手感与升级前完全一致; S4 特调是**玩家自选**, 不自动改变默认手感。
>
> **v20.2/v20.3 = 手柄热点圈恢复 + 连发易用性六连**:
> 摇杆按下热点圈加回 (34); 连发区编辑面板补齐 方向/滚动/连发/1×双击 (1); 手柄捕获确认条加
> 连发/1×双击勾选 (2/3); 新增映射插到列表最前并滚动到位 (2.5); 预设组合键切换+防冲突 (4)。
> 详见第 35 条 (其中"经典模式默认页"已被 v20.4 改为独立窗口)。
>
> **S1 输出引擎模式 + 优先级阶梯 + 合并降幅 + UI 渐进披露 (v20.1, 引擎层合并仅 S1 / 三档模式 / 固定阶梯)**
> - **三档输出模式** `config.vibration.legacy_output_mode` (仅 S1; 默认 0 = 经典管线逐字节不变):
>   0 经典 / 1 S4 纯 / 2 **S4+不丢震动**。模式 2 = S4 输出整形 (迟滞死区真静音 + 重映射在后)
>   + 低于死区的能量**后置携带攒厚再出** (`shape_carry_*`), 不丢击。GUI: 高级调校→输出质感→
>   「S1 输出引擎模式 (S4 特调)」三选一; 模式 1/2 下 S4 的死区%/重映射下限%/重映射开关对 S1 解锁。
> - **优先级阶梯 (仅 S4 模式 1/2, 经典模式 0 不走)**: `VibEngine.hard_cut_l/r` 帧内静音位 ——
>   统合衰减/脉冲落地/单帧脉冲归零后, 爆发保底 (`right.max`) 与输出平滑 (`smooth_out`)
>   不得抬回 (S4 路线恒 false = 红线; 经典模式 0 维持 v19.7 行为)。
> - **合并降幅 (仅 S4 模式 1/2, 经典模式 0 维持相乘)**: S1 命中自适应与持续压制取 `min` 只应用一次。
> - **UI 渐进披露**: 高级区「显示专家参数 (低频微调)」开关 (默认关) —— 关时隐藏群怪/连击的
>   低频滑块 (值不变), 高层旋钮始终可见。
> - **S1 输出引擎模式选择器**上移到高级区顶部 (紧随「显示专家参数」), 默认「经典」。
> - **验证**: 535/0; 离屏截图 (S1 模式 2 选中态 + S4 旋钮解锁; 专家参数关/开两态); 规范 §十三 + 方案文档。
> **用户待实测**: 第八节 G3 + H2。**剩余**: 密度折叠 / merge-hitcap 路径合并 / 死控件清理 (见方案文档 §6)。
>
> **═══ 上一会话收官快照 (09-09 夜 → 09-10 早, HEAD = d92d098 · 521 测试全绿 · exe 已交付 07:55) ═══**
>
> **A. 路线与预设体系 (本轮最大改动; 红线: 所有新行为仅 S1 生效, S4 逐字节零改动)**
> - **路线二选一**: S1(ACT1 老方案)/S4+(新方案) 各自独立视图 ——
>   职业预设: S1 只显示 9 个 "X-ACT" 基础职业 / S4 只显示 14 个原版;
>   通用预设: S1 只显示 ACT1 特供 + 7 个 "X-ACT" + 测试版 / S4 只显示原版。
>   切路线即换整套预设; 已应用职业的恢复快照 `find_class` 两表都查。
> - **ACT 职业特调**: **基底 = ACT1 特供** (用户定稿: ACT1 概念最优先), 再按职业理念覆盖 ——
>   力度档 (原上限 30/33/37/41/46 → ACT 58/63/68/75) + 事件阶梯/衰减 +
>   主反馈 (技能型特殊 / 坦克型受击 / DOT 型持续伤害 / 其余命中) +
>   密度·连击·自适应·移动·窗口·脉冲按职业原型重建 + 马达 ACT 语言
>   (命中偏右 / 受击偏左 / 特殊偏右 / DOT 微轻) + **专属算法保留**。
>   构造链: `config::act1_base_params` + `act_build_params_from` + `act_rebuild_advanced`
>   + `act_motor_item_lr` / `act_rank_lr`; 逐职业参数见 `docs/ACT全职业特调表_v19.md`。
> - **ACT1 名册**: 剔除 鬼剑士（女）/圣职者（女）/魔枪士（男）/守护者（女）/外传
>   五个基类 + 神枪手（男）的合金战士 (剑影/枪剑士/弓箭手本表即无) → 9 个 "-ACT"。
> - **ACT1 特供预设**: 应用即开启高级调校 + 勾选两个风暴静音; 内置管理条目自愈
>   (调乱后点应用即回内置值); "保存为"同名条目 (user_modified=true) 则用户版本优先。
>
> **B. 手感算法 (S1 群怪治理栈 + 风暴体系)**
> - 群怪治理: 命中聚合窗 60ms / 命中限频 6 次/秒 (超额记账) / 脉冲落地 25% /
>   持续压制 3 秒后 -30%; **命中风暴抽样 v16** (默认开): 1 秒内纯命中事件 >10 条 →
>   只保留 50% (丢弃不打锚/不记账/不占限频), 停手 400ms 立即恢复刀刀震。
> - **统合衰减期 v17** (可选, 默认关): 风暴期每击旧包络瞬间消亡 + 重新起振 +
>   固定衰减周期 + 到点硬归零; 开启时抽样/限频/聚合记账/Burst 保底让路。
> - **两个风暴静音开关** (v16.6/16.7, 默认不勾): 风暴期静音 怪物异常反馈 (0x04) /
>   评分点系统 (评分族全部), 零痕迹, 停手自动恢复。
> - **11 个高级算法总开关** (默认全开, 关=回旧行为): 一刀多怪合并 / 命中限频 /
>   命中风暴抽样 / 持续降温 / 脉冲落地 / 连击密度自适应 / 命中自适应 / 走位能量 /
>   自定义衰减时长 / 自定义算法窗口 / 静默·反击·脉冲。
> - 狂战士"持续震"归因结案 (两侧日志实证): 剂量 = 命中链 46% + 移动 26% + 特殊 13%
>   + 受击 11.5%; 怪物异常通道当时滑块实值=4 非 0。
>
> **C. 交互 / UI 修复**
> - **向导弹窗必现 BUG 根因**: 三个向导弹窗共用窗口 ID " " → 同帧新弹窗按钮与刚点击的
>   按钮 ID 重合, 一次点击被吃两遍 → 选「我是 DFO 玩家」后版本询问被瞬间跳过。
>   修复 = 唯一窗口 ID (`dfo_ask_window`/`edition_ask_window`/`guide_window`) +
>   `modal_defer` 延迟一帧串接。
> - **快捷卡 S1 职业行**: 自然流式布局 (转职槽排在职业框真实宽度之后, 间距 5px、上移 3px),
>   消除左右重叠; S4 分支零改动。
> - 信息架构重组 (v16.5): 总阀 = 常用全局旋钮; 高级区 = 群怪·连击·移动·输出·算法窗口·静默·预留。
> - 预设下拉过滤下标错位 BUG (三处): 改真实下标回索引 (`visible_preset_entries`)。
>
> **D. 遗留修复**
> - 60 槽滑块自动落盘 (去抖 1s, 重启不丢) / params[39] 冲突结案 (删死常量) /
>   VIB_RING_INVALID 跳变限频 / E-M-F 算法组哨兵守卫 / 0 强度事件零影响 (不打锚不计密度)。
>
> **用户待实测**: 见第八节 ★09-10 清单 G2。
> **下一个 AI 接手指引 (2026-09-12 更新)**:
> 0. **先读最上面的「⚡ 下一位 AI 快速接手卡」** (含当前状态/构建交付/待办清单/环境坑),
>    再读顶部最新快照。**当前基线 = v21.9 (629 测试全绿)**, exe md5 096d4bb4ac9bb1d123888da58d04af3c。
>    **工作树全部改动未 commit** (HEAD 仍是旧的 3f93709), 新文件 `src/hid_layout.rs` 已暂存。
>    待办优先级见接手卡 ⛔ 列表 (①三区奔跑 ②死代码清理 ③连发默认 ④多手柄 …)。
> 1. 先读本节 + 第八节 + `docs/ACT全职业特调表_v19.md`; 改动铁律见 `震动系统开发规范_v20.md`。
> 2. 用户反馈多为"某处手感/位置差几像素"或"太复杂了给我简化"——按功能名/像素值直接调,
>    改前先复述意图; 用户已连续奋战多日, 回复要短、结论先行。
> 3. 构建: `bash sync_and_build.sh` → `cd /e/Sorahk-build && cargo test --release` (必须 0 失败;
>    当前基线 **629** 通过)。⚠ 改 Cargo.toml 依赖后注意两 crate (lib+bin) 都要能编过。
> 4. 交付: `taskkill //IM "SorahkDFO-新UI版.exe" //F` → cp exe → md5 核对 (当前交付 md5 096d4bb4);
>    **cp 后用 `grep -ac "新中文字符串" <exe>` 验证二进制确实含新代码**。
> 5. 打包 (双包): ①源码包 → 在 `E:\网页小工具\DfoVibration V3版本` 下 `python work/_pack_source.py`;
>    ②分发包 `（适配A1手柄震动+映射）DfoVibration-Sorahk1.0-测试版.zip` → 仅替换
>    exe/Config.toml/Vibration.toml 三项 (python zipfile 重写, 其余条目字节不动)。
> 6. 界面验证: `work/offscreen_capture.ps1 -ExePath .. -OutPng .. -WorkDir "E:\网页小工具\DfoVibration V3版本" -OffX 1000 -OffY 400`
>    (⚠ **用户锁屏时无效** —— 窗口不参与合成, 截图恒空白; 只有用户在用电脑时能截到)。
>    另有 `work/offscreen_capture2.ps1` (不移窗口/ShowWindow, 参数为路径)。截图存 `work/_uicheck/` (不入 git)。
> 7. 上交 GitHub (仅在用户说【测试通过，上交到仓库】后): 完整流程见第 42 条;
>    **443 被阻断时** → 探测 Clash Verge 7897 → `git -c http.proxy=http://127.0.0.1:7897 push`。
> 8. 环境注意: 用户手柄 = **20BC:5159 第三方 HID 手柄** (RawInput 可见, 走 HidP 语义路线;
>    `IOCTL_HID_GET_REPORT_DESCRIPTOR` 在该设备上**不可用** —— 详见第 48 条 D/E)。
>
> **═══ 上一会话收官快照 (09-09 全天马拉松, HEAD = ec3d8dd · 476 测试全绿 · exe 19:59) ═══**
> **主线一 · 群怪爆震彻底治理 (v14.2→v15.3 四层叠加, 全部 GUI 可调大白话)**:
> ① 命中聚合窗 60ms (群怪一刀多事件合并, 一刀一震) ② 命中限频 6 次/秒 (超额记账不丢击)
> ③ 脉冲落地 25% (高负载期尾巴归零, 脉冲间真静音) ④ 持续压制 (打满限速 3 秒自动再降
> 30%, 血之狂暴/狂战士双倍打击降温)。全部仅在 S1 生效, S4 零变化; 用户定性根因 =
> "一刀砍 5 怪 = 5 条错峰命中事件, 瞬间 5 连震"。
> **主线二 · "完全不震"连环案结案**: 绝对频率遗留开启 (保险A/B 已加: 职业切换强制关 +
> 切通用自动停用职业预设×3 路径) + **0 哨兵 bug 家族** (GetTickCount 跨 2^31/开机
> 24.8 天: silence_until/counter_until/hold_until/rhythm_until 四处已修, S4 长开机
> 全静默级 bug 由此发现) + 手柄/注入链/DLL 全部排除。
> **主线三 · 生效性审计 + 可调性最大化**: 全选项审计 (死控件/路线失效/感知压缩三分类);
> 评分通道 thr3 解耦 (评分全灭实锤); S1 重映射下限随 master 缩放 (三闸恢复线性);
> 衰减 0-5ms 单帧脉冲 + ACT1 命中衰减 25ms; 怪物异常反馈独立通道 (默认 1%, 仅 ACT);
> 总闸 L/R 接通; ACT1 马达 L/R 调校; 描述全面大白话化。
> **用户待实测**: 第八节 A2-E2 (群怪治理/衰减/生效性/新通道/回归)。
> **遗留**: 60 槽滑块不自动落盘; 总闸卡 L/R item 1/2/4/5 死; params[39] 冲突 (P1);
> S4 量纲饱和 (红线未动); modal_window 点状 bug (冻结); ownership 竞态 (记录丢失)。
> (明细: 第 26-30 条为本次群怪治理/审计/新通道各轮全记录; 规范新增 §7.9 时间哨兵守卫
> 与 §9 高级算法 GUI 可调纪律, 后续开发强制执行。)

---

## 一、项目是什么

**DfoVibration-V3** (内部标识仍为 Sorahk/SorahkGui, 未改): 基于 [Sorahk](https://github.com/llnut/Sorahk) 的 DNF 游戏工具:
- **连发**: 按键映射 (键盘/鼠标/手柄触发 → 目标键), 多线程涡轮连发
- **震动**: DLL 采集游戏战斗事件 → Xbox 手柄马达, 参数可调
- 技术栈: **Rust + egui 0.33.3 + eframe(glow) + windows-rs**, 单文件 exe

仓库布局 (2026-09-08 拆分为三个独立 git 仓库, 父目录是纯运行时目录):
- `SorahkDFO源码\` — **主程序仓库** (本目录): 全部源码 + docs 全套文档 + UI部件
- `DLL源码\` — **DfoVibration-DLL 仓库**: 采集 DLL 源码 (含 vib_protocol.h ABI 契约)
- `研究文档\` — **逆向研究仓库**: IDA 报告/分析合集/会话记录/00总览(接手必读)
- `SorahkDFO-新UI版.exe` — **最新交付版** (显示名 DfoVibration-V3)
- `Config.toml` / `Vibration.toml` / `JobVibration.toml` — 用户配置 (App 自管理, serde 全字段落盘)

构建目录: `E:\Sorahk-build\` (中文路径 MinGW 链接会失败, 必须用此 ASCII 目录)。
日常快速自测: `cargo build --profile iter` (无 LTO, 增量); **交付一律 `--release`**。

## 二、当前状态 (2026-09-09 02:50)

✅ **430 测试全绿** · HEAD = bea5f11 · exe 已交付 (02:21) · 源码包已刷新
✅ **震动双路线**: S1 ACT1 → 老方案 (老 DLL 事件语义配套: 通道拆分/合成式输出/量纲归一/
   重映射前置/IVL 20/计数只计真实注入+MOVE 排除/评分与移动输出 max 合成), S4+ 新版 → 现行新方案
   (默认, 逐字节不变)。首启三段向导 (DFO 询问→版本询问→使用说明); 设置「DFO 震动功能」下拉切换;
   「?」重跑完整向导。**ACT1 注入链**: 宿主内置 auto_inject (免 Loader, x64→x86 跨位注入,
   DLL 放游戏目录 G:\game\DNF2008_ACT1\Client 即自动注入, 无 DLL 不注入)
✅ **ACT1 特供预设**: 可选预设「ACT1 特供」(默认之下, 仅 S1 路线显示), 参数表按 65535 量纲
   + v20/v21 规范定稿 (命中 70 强/出血 10 极低/评分低/死亡 45 中/后期连击四件套压制/全局 90×75 限幅)
✅ **UI 定稿**: 手柄映射页右栏快捷卡 (连发/映射/震动/职业+版本状态行) · 左侧选项卡带「修改」后缀
   (手柄映射除外) · 显示文案 DNF→DFO · 手柄热点 ABXY/Back/Start 圈内无文字
✅ **潜藏 bug 修复** (18条): avx2 转义 UB+乱码 / 震动导入值上限钳位
⚠ **重大遗留**: params[39] 引擎槽位冲突 (P1, 需 schema 扩容 60→61, 见 18 条③);
   modal_window 点状 bug (冻结, 见 17 条); ownership 竞态 (记录丢失, 见 18 条④)
✅ 设计系统 **v4 "Violet Night"**: 深色 = 深靛夜空紫韵 (bg #0F0F23 / accent #8B5CF6);
   亮色 = **蓝白基调** (bg #F4F5F7 / accent #4F55E8, 用户明确偏好, 勿改紫)
✅ 手柄 SVG 双变体: 深色版黑机身+**白字母**, 亮色版白机身+**深灰字母**;
   **XABY 彩色字母为用户明确要求保留 (不准改!)**; 机身只允许黑白灰
✅ 设计规范: design.md (v3.2 按钮语义层级强制 + v4 配色说明)

### 今日全部成果 (按提交序, 均已验证):
53e4d0d 弹窗收编四窗 (**已回退 by fdc0725, 构建器点状 bug**) · 64fb370 XABY还原 ·
1820f15 main_window(4797行)拆五模块 · e7f927d modal构建器+iter profile ·
6fae285 v4配色 · ed5dbdd 亮色蓝白+手柄纯黑白 · c780794 热点三层重绘 ·
5f41dc2 手柄双主题 · 34d15ab 紫色圆点图标+托盘加固 · 78e1bac 重置真修复(xinput1_3) ·
9b5f1d8 捕获确认/取消 · db1418f Esc绑定 · 1c864f6 白名单页 ·
6930677 DFO引导/?按钮/多DLL · ff30725 托盘隐藏式修复 · 早期: serde配置迁移+卡键P0批次

### 功能清单 (全部已交付): 白名单独立页 / 两段式首启弹窗(DFO询问→使用说明) /
标题栏「?」/ 手柄快速捕获确认取消+Esc绑定 / XInput 多DLL探测+1_3真实重置 /
托盘隐藏式最小化+Win32恢复 / 手柄双主题+热点重绘 / 配置serde全字段落盘+roundtrip

### 遗留 (下一会话按此接):
1. **弹窗收编 (冻结中)**: 前置 = 先查明 modal_window 构建器点状塌缩根因 (见第八节 17 条), 否则不要动
2. **C1 VibrationParams**: ~50 个震动原子收拢为深模块 (触点多, 需独立会话)
3. ~~params[39] 槽位冲突 schema 扩容 (P1)~~ **已结案 (09-10)**: P_DEC_EFFECT 为无读点死常量, 直接删除; 39 号槽唯一语义 = P_MOVE_BOOST_WIN (移动增强窗口), 无需扩容
4. C6 job_presets TOML 数据驱动 / C7 i18n 透传 getter 删除 / 双胞胎弹窗完全合并
5. 待实机验证: 重置蓝牙重连效果 / 国产手柄多DLL适配 / X→托盘→恢复全流程
6. 导入值上限 (已修 18 条②) / avx2 UB (已修 18 条①) / ownership 竞态 (记录丢失, 见 18 条④)
7. ~~60 槽滑块不自动落盘~~ **已修 (09-10, 第 31 条⑤)**: 拖动镜像 config + 主循环去抖 1s 写盘
8. **ACT 预设参数可能还要迭代**: 逐职业 ACT 参数由"ACT1 基底 + 职业理念"推导
   (见 `docs/ACT全职业特调表_v19.md`), 未经逐职业实机打磨。用户反馈"某职业还震/
   太轻/太重"时, 优先调该职业的档位、密度降幅、连击上限、马达偏置, 并同步回该表。
9. ~~**两路线实时参数共用**~~ **已结案 (v24.14, 见第 68 条)**: S1 路线改读独立的
   `Vibration-ACT.toml` (S4 仍是 `Vibration.toml`), 实时参数与预设列表各存一份,
   互不干预; 老数据自动迁移。
10. **S4 红线**: 本轮所有改动都 gate 在 legacy(S1); 动 S1 代码时务必确认 S4 路径
    逐字节不变 (回归测试含"新方案红线"用例)。

## 三、构建与验证流程 (铁律)

```bash
# 1. 修改源码: E:\网页小工具\DfoVibration V3版本\SorahkDFO源码\src\gui\
# 2. 同步+构建 (中文路径 MinGW 链接失败, 必须走 ASCII 构建目录):
bash "E:\网页小工具\DfoVibration V3版本\SorahkDFO源码\sync_and_build.sh"
# 3. 测试: cd /e/Sorahk-build && cargo test --release --lib   (174 全绿)
# 4. 交付: taskkill //IM "SorahkDFO-新UI版.exe" //F   (用户运行中会锁文件)
#    cp /e/Sorahk-build/target/release/sorahk.exe "E:\网页小工具\DfoVibration V3版本\SorahkDFO-新UI版.exe"
```
⚠ **交付纪律**: 构建/测试失败时**绝对不要 cp**(管道 `| tail` 会掩码退出码, 曾两次把旧包当新包交付)。cp 前用 `grep -ac "新功能标记" exe` 验证二进制含新代码。

### 验证手段 (实测结论)
- **离屏截图 ✓**: 窗口移到 (2600,100) 屏外 → PowerShell PrintWindow(PW_RENDERFULLCONTENT=2) 抓帧 → 完整渲染, 全程不扰用户。工具脚本模式在 HANDOFF 历史里, 按需重写 (用户在用电脑时用此法)
- **交互验证 ✗ 不可后台化**: egui-winit 忽略未聚焦窗口的 PostMessage 鼠标点击; SendInput 真实点击与用户鼠标冲突 → 按钮级验证只能**请用户手测** (给清单) 或前台自动化 (需用户允许)
- **遮挡白屏 (上游 bug)**: 启动即被全屏遮挡的实例永不呈现首帧, 永远白屏; 任务栏点击一次即恢复。与代码无关 (旧版同样复现, 已对照实验证明)。规避: 启动时保证窗口可见, 或让用户点一下

## 四、与用户协作的注意事项

- 用户以**截图 + 红框**方式反馈视觉问题, 常为裁剪缩放图 (坐标不可信), 需自行离屏复测精确坐标
- 用户说「对齐」可能指水平或垂直——**画中线/描框调试** (`painter().line_segment/rect_stroke` 临时插入, 离屏截图目测) 是最高效的定位手段, 用户也认可此法
- 用户在用电脑时: 只做离屏验证, 不要抢焦点/前置窗口/移动他们的鼠标
- 微调类需求 (±1px) 直接改代码里的常量 (如 `class_nudge`), 改完交付让用户看
- **直接 Edit 源文件, 不要写 Python 补丁脚本** (脚本叠加曾导致括号错乱/重复字段/失败仍交付, 教训见坑清单末条)

## 五、踩过的坑 (别再踩, 全部实测)

### egui 布局
- **`ui.horizontal()` 是 18px 条带**: 子 Ui 初始高度 = `interact_size.y` 且顶在内容区顶部, 直接放入的控件以条带中心居中, 嵌套容器又各有基准 → 顶栏曾出现四种垂直中心。**标题栏用 `ui.horizontal_centered()`** (占满整条高度再垂直居中, 官方为此设计); 勿嵌在垂直流中间
- **`main_align` 不作用于水平行的摆放** (0.33): 非 wrap 水平布局组件一律贴边放, `with_main_align(Center)` 只影响按钮/Frame 内部文字对齐。行级居中 = 测内容宽 → `allocate_ui_with_layout(定宽, …)` 让 `top_down(Center)` 父级居中; **间隙要算两截: add_space + item_spacing**
- **ComboBox 内嵌 horizontal 且顶部锚定**: 放进居中的行会下沉 (combo_h−18)/2; 同行两控件垂直错位 ~3.6px。修法: 等高显式槽位包裹 (极简全职业两级 combo 即此写法), 或按 combo.rect 用 `ui.put` 反推 label
- **`horizontal_centered` 是 centered_and_justified**: 会垂直占满剩余空间, 嵌套在垂直流中间会把后续内容挤出视口
- **top_down 父级下 `add_space` 是垂直空距**, 不能用来水平定位
- **hit-test 平局**: 同层两可交互区距离同为 0 → 后注册者胜; "薄者优先"只对不被完全包含的薄条生效。**大拖动区必须先注册(垫底), 按钮后注册**, 反了按钮全灭 (`buttons_on_window` 测试即此语义)

### 渲染
- **裸 `egui::Mesh` 会整帧白屏**: Mesh::default 的 texture_id = Invalid。渐变用分层半透明矩形 (`widgets::paint_top_glow`)
- **遮挡白屏**: 见"验证手段"; keepalive 线程 (500ms request_repaint) 只缓解不根治
- **真粗体**: `strong()` 只是变色。Bold 字体族在 fonts.rs (segoeuib + msyhbd.ttc + phosphor + Segoe UI Symbol/Emoji 回退), 用 `Theme::font_bold()`; 族缺 emoji/符号回退会渲染成 "?"
- **中英混排基线错位**: Latin=内置字体, CJK 回退雅黑, 度量不同 → 相邻不同字号 label 各自居中会错位; 用 `LayoutJob` 单 galley 共享基线
- **egui-phosphor**: 0.11 跟随 egui 0.33 (0.13 锁 0.35); 常量在 `variants::regular`

### 配置/持久化
- **`save_to_file` 是手工 format! 模板**, 不是 serde 序列化 — **新增 Config 字段必须同步模板行 + format 参数**, 否则字段静默丢失 (guide_seen 曾中招); Option 字段用条件行 (None 不写)
- serde(default) 字段: 旧配置缺字段时取默认 ✓; 但手工模板不写 = 每次启动都是默认值
- **ViewportInfo 的 inner_rect/outer_rect 已是逻辑坐标** — 不要再除以 ppp (双重换算曾致位置记忆缩小 25%)
- **OuterPosition 与 InnerSize 同批会竞争**: 位置可能被吞 → 进入极简后 12 帧位置锁存持续校正 (`minimal_pos_latch`)

### 其他
- `strong()` = 变色非加粗; `truncate_chars` 防中文按字节切片 panic; 保存失败静默 (`let _ =`) 注意
- Area 无 fixed_rect; ViewportCommand 是 `BeginResize` 不是 `StartResize`
- **工作流教训**: Edit 后文件状态失效需重 Read; 失败的构建绝不能交付; 多次叠加的行级补丁会自我冲突 — 大改用整体重写

### 2026-09-09 深夜会话新增 (全部实测)
- **TOML 手改两连坑**: ① sed 追加的键落在文件尾多行数组括号内 → "wanted string or table" 解析失败弹错误窗;
  ② 同名键插两次 → duplicate key 解析失败宿主起不来。**正确姿势 = 锚点插入法** (插在已知平键行如
  `guide_seen = ` 之后), 且每次改完 `grep -c` 查重。
- **tasklist 映像名截断 25 字符**: `DfoVibration_OLD_Loader.exe` 显示为 `...Loader.e` — 进程匹配
  contains 必须去掉 `.exe` 后缀, 否则恒判不运行。
- **egui 0.33 合成点击不可行**: `ctx.input_mut` 推的 PointerButton 事件会在下一帧 begin_pass 被丢弃
  (InputState::begin_pass 只从 RawInput 重建 events) —— UI 自动化走"直接执行按钮分支 + 状态落盘 +
  外部轮询截图握手" (参考第八节 22 条向导取证)。
- **Config.toml 强度三闸 (attack/master/max) GUI 从不回写、长期为 0**: 真实参数在内置默认预设 +
  JobVibration.toml。启动兜底已前置到 AppState::new (pristine→默认预设→applied 职业覆盖,
  镜像震动页 INIT_DONE), **勿删**; tests/vibration_params_tests.rs 的镜像断言与之绑定。
- **交付纪律强化实例**: 本轮曾测试 2 失败仍 cp (链式命令掩码) — cp 前必须显式核对
  `PASSED=x FAILED=0`; 失败时先修再交, 已修并重写对应测试。
- **windows crate 特性按需补**: 跨位注入需要 `Win32_System_ProcessStatus / Diagnostics_ToolHelp /
  Diagnostics_Debug` (auto_inject 移植时已加 Cargo.toml)。
- **git-bash 中文引号坑**: 内嵌 heredoc 的中文锚点易失配 (铁律三), 长文本 patch 一律写成 .py 文件再跑。

## 六、架构速览

```
src/gui/
├── theme.rs           设计系统 v3.1 唯一来源: 色板(深浅)/字号/间距/圆角 + 卡片/徽章/按钮构建器
│                        (⚠ 强调色等微调常量: class_nudge 在 main_window.rs 职业槽)
├── widgets.rs         组件库: Icon(Phosphor)/nav_item/keycap/status_dot/paint_top_glow
├── fonts.rs           字体: 默认族(Ubuntu+雅黑回退) + "Bold"族(segoeuib+msyhbd+phosphor+emoji回退)
├── types.rs           Page 枚举 + KeyCaptureMode
├── mod.rs             SorahkGui 状态容器 (含极简/矩形记忆/分段状态字段) + 样式缓存 + run()
├── main_window.rs     App Shell + 连发页 + 预设管理卡 + 振动页 + 极简模式 + 自绘标题栏 + 首次指引
├── gamepad_mapping.rs 手柄页 (SVG 热点标定 — 坐标与 viewBox 绑定, 勿动)
└── *_dialog.rs        6 弹窗 (色板已迁移至 theme)
resources/gamepad.svg  无文字手柄图
design.md              设计规范 (新页面必读, 与 theme.rs 同步维护)
```

**关键状态字段** (SorahkGui): `minimal_mode` / `minimal_window_rect`·`normal_window_rect` (位置记忆) / `minimal_pos_latch` (位置锁存帧数) / `minimal_vib_preset_job` (极简预设来源, 持久化) / `preset_combo_h` / `minimal_job_block_w` (跨帧实测宽) / `page_preset_*` (预设管理卡状态)

**预设应用方法** (闭包内用 _in 显式参数版, 避免 E0502 整体捕获):
`apply_general_vibration_preset_in / disable_job_vibration_preset_in / apply_job_vibration_preset_in` (+ &mut self 包装版)

## 七、遗留事项 (P2, 不影响功能)

1. device_manager/mouse_* 少量旧灰阶字面量、部分对话框圆角 14/10 未归一
2. gamepad 热点色为 SVG 对比度特调 (故意保留, 勿"修复")
3. badge_clickable 以 rect 位作 Id, 重叠徽章会冲突
4. 手柄热点坐标与 SVG viewBox 绑定 (22 135 545 401), 改图即错位
5. 无边框窗口无系统圆角/阴影 (Win11) — 用户知晓
6. 可选: 小窗常驻置顶 / 完整 i18n / wgpu 圆角

## 八、用户手测清单 (最新一轮, 等用户反馈)

**★当前待实测: 无 —— v21.3(重推急推判定)/v21.4(删除按钮防误触)/v21.5(简易·重推奔跑改名+互斥)
用户已实机验收通过, 并已上交 GitHub (D 盘提交 0d3f04c)。下一批交付 (如第 47 条方案 A)
完成后在此登记新清单。**

**★2026-09-10 凌晨 待实测 (第 31 条交付, 按优先级)**:
F1. **狂战士复测 (核心)**: 开血之狂暴打群怪 → 命中暴增时进入"风暴"只震一部分
    (默认 1 秒内超 10 条命中 → 保留 50%), 停手半秒再打立即恢复刀刀震。
    觉得还是密 → 「群怪不打手」卡调低"风暴期保留 %"; 觉得太稀 → 调高或把
    "一秒内命中超过几下算风暴"调大; 完全不要 → 该滑块调 0。
F2. **风暴静音怪物异常 (v16.6, 可选开关, 默认不勾)**: 「群怪不打手」→"命中风暴
    抽样"小节勾选"风暴期间暂时关闭怪物异常反馈 (出血/中毒跳字)" → 风暴期出血
    跳字应完全不震且不抢节奏, 停手约半秒恢复; 不勾选时行为与之前完全一致。
    注意该小节在高级调校折叠区内, 需先展开并勾"允许高级调校"。
F3. **风暴静音评分点系统 (v16.7, 可选开关, 默认不勾)**: 同小节勾选"风暴期间暂时
    关闭评分点系统" → 风暴期评分点/评分等级脉冲/怪物死亡等评分族事件应完全不震,
    移动走路不受影响; 停手约半秒恢复。
F4. **风暴静音不再被参数掐死 (v16.8)**: 把"一秒内命中超过几下算风暴"保持默认 10,
    两个静音开关勾上 → 打群怪进入风暴后, 出血跳字与评分族事件应完全不震;
    **把"启用命中风暴抽样"取消勾选 (只检测不抽样) 后, 静音仍应生效** (这是
    v16.6/16.7 的 BUG 复现点)。
F5. **高级算法总开关 (v16.8)**: 各小节标题下的复选框取消勾选 → 对应算法回到旧
    行为 (如取消"启用一刀多怪合并"→ 群怪不再合并; 取消"启用命中限频"→ 每秒
    不再限次数); 重新勾选恢复。默认全部勾选。
F6. **ACT1 特供附加默认 (v16.8)**: 应用「ACT1 特供」预设 → 高级调校自动开启,
    两个风暴静音复选框自动勾选。
F7. **三组补齐总开关 (v16.9)**: 各类事件衰减时长 / 算法窗口时长 / 静默·反击·脉冲
    三组标题下也各有一个复选框; 取消勾选 → 前两组回内置默认值, 静默脉冲组回中性
    (不再静默/不再反击加成/不再发脉冲), 测试强度不受影响。
F8. **统合衰减期 (v17, 默认关, 可选)**: 「群怪不打手」→ 命中风暴抽样小节勾选
    "启用统合衰减期" → 风暴期每一击都重新起振 (旧包络瞬间消失), 衰减统一固定,
    到点硬归零; 连续命中应变成"一击接一击的干净持续震动"而非尾巴叠糊。
    觉得节奏太密/太稀 → 调"统合衰减期 ms" (默认 120, 比命中间隔略长最连贯)。
    开启时抽样/限频/聚合记账对该通道让路 (每一击都震)。
G2. **v19 大任务实测**: ① 点标题栏「?」→ 选「我是 DFO 玩家」→ **必现版本询问弹窗**
    (选完 S1/S4 再进使用说明); ② S1 路线 → 全职业预设页基础职业下拉**只列
    9 个 "X-ACT"** (鬼剑士（男）-ACT 等), S4 原职业全部隐藏; 确认
    **无** 鬼剑士（女）/圣职者（女）/魔枪士/守护者/外传, 且神枪手（男）-ACT 无合金战士;
    ③ S4 路线确认职业下拉回到 14 个原版、ACT 条目全部不可见、原手感不变;
    ④ 通用预设下拉 S1 下**只列 ACT 版** (ACT1 特供 + 各 "-ACT" + 测试版),
    S4 下回到原版且 ACT 条目不可见; ⑤ 下拉选非首项, 确认应用的确实是所选预设
    (原下标错位 BUG)。
G3. **S1 输出引擎模式 (v20.0, 第 32 条交付, 核心)**:
    ① **默认经典模式**: 不切模式时手感应与升级前**完全一致** (零迁移)。
    ② 高级调校 → 输出质感 → 「S1 输出引擎模式 (S4 特调)」选 **S4+不丢震动** → 打群怪:
    应有"一击接一击的干净脉冲"且**每一击都能感觉到** (低于死区的轻反馈攒厚再出, 不消失)。
    觉得轻反馈被吞 → 调低「输出低强度抑制 %」; 觉得太软 → 调高「重映射最小输出 %」;
    脉冲被糊 → 把「输出平滑 %」降到 0-20 (模式 2 下平滑会软化脉冲)。
    ③ 选 **S4 纯** 作对照: 低于死区的轻反馈会消失 (这是预期, 用来对比"丢震动")。
    ④ **优先级阶梯**: 脉冲落地/统合衰减期归零后, 右马达不应被爆发保底抬回
    (持续打群怪验证"脉冲间真静音")。
    ⑤ S4 路线回归: 上述三档模式对 S4 无任何影响 (S4 页不显示该选择器, 手感应与升级前一致)。
H2. **专家参数开关 (v20.0)**: 高级调校 → 勾选/取消「显示专家参数 (低频微调)」→
    取消时群怪不打手的「合成保留%/封顶%/补发窗口」「限频窗口」「风暴统计窗口」
    「统合衰减期 ms」「震尾切断%」与连击自适应的「统计时长/恢复窗口/恢复快慢」
    「斜率/补门槛/恢复间隔/保底」应隐藏, 重新勾选后恢复; **隐藏不影响任何数值**
    (已调好的参数不会被重置)。该开关为会话内状态, 重启软件回到默认关 (更干净)。
F9. **预设回归默认 (v18)**: 把 ACT1 特供调乱后, 下拉选它 → 点"应用"应回到内置
    参数 (命中65/特殊55/受击40 等当前值); 列表里的旧快照会在首次进预设页时自动
    重置。若要保留自己的版本, 用"保存为"填同名"ACT1 特供"保存一次 (之后应用
    就用你的版本; 想再回内置需删除该条目让内置重新插入)。
G1. **怪物异常=0 彻底静默**: 出血/中毒跳字强度调 0 后, 出血洪流不得再影响注入
    节奏 (v16.1: 不再刷新注入窗/不计密度)。
H1. **页面布局走查 (v16.5 用户定稿)**: 震动页自上而下 = 控制中心 → 马达区 →
    **全局总阀** (总调整/攻击频率/强度上限/连击增强 + 随机性 + 移动强度/独立开关/L-R)
    → 伤害飘字 → 评分特效 → 评分衰减 → **高级震动调校** (折叠, 需勾"允许高级调校":
    群怪不打手(S1) → 连击与自适应 → 走路质感与走位能量 → 输出质感 → 算法窗口 →
    静默 → 预留槽位)。
I1. **自动落盘**: 拖动任意 60 槽滑块 (含总闸/飘字/曲线等), 松手约 1 秒后重启软件
    → 数值应保持 (旧版必须点"保存当前"才不丢)。
J1. **ACT1 特供预设**: 重新应用一次 (命中 65/特殊 55/受击 40) 感受收敛后的手感;
    不满意可继续用滑块微调 (现在拖动即自动保存)。

**★2026-09-09 晚 待实测 (上一会话第 28-30 条交付, 按优先级)**:
A2. **群怪综合治理 (v14.2~v15.3 叠加)**: 打群怪一刀只震一下 (命中聚合窗 60ms, 可调
    10-200)、每秒最多 6 记 (命中限频, 可调)、打久自动变轻 (持续压制 3 秒后 -30%, 可调)、
    脉冲间真静音 (脉冲落地 25%, 可调) —— 全部在「群怪聚合」组, 标签大白话。
    血之狂暴 (狂战士双倍打击) 持续 3 秒后自动降温, 停手恢复。
B2. **衰减**: B 区衰减滑块可拉到 0 (0-5ms = 单帧脉冲, 命中帧全幅直出下一帧归零);
    ACT1 预设命中衰减已改 25ms (需重新应用预设)。
C2. **生效性验证**: 调 master/attack/max 滑块应有真实梯度 (重映射下限已随 master 缩放);
    评分事件 (击杀点/闪避等) 应恢复震动 (thr3 已与 S1 解耦); S1 下节流/重映射/低强度
    抑制滑块已禁用并注明"仅 S4"。
D2. **新通道/新调校**: 怪物异常反馈 (0x04 出血/中毒, 默认 1%, 独立于装备特效, 仅 ACT);
    总闸卡"全局总调整"行的 L/R 已接通 (左右马达独立微调); ACT1 预设马达 L/R 已调校
    (命中偏右/受击偏左, 需重新应用预设)。
E2. **回归确认**: 单挑手感不应有任何变化 (所有新算法只在群怪高负载期触发); S4 路线
    理论零变化 (含 0 哨兵修复后的长开机机器)。

**★2026-09-09 凌晨待实测 (第 19-27 条交付, 部分已被上述覆盖)**:
A. **ACT1 实测** (核心): S1 路线 + DfoVibration_OLD.dll 放 G:\game\DNF2008_ACT1\Client →
   开软件 (注入器自动拉起) → 开游戏 (自动注入) → 实战验收: ①攻击每段必震 (IVL 20 修复后)
   ②出血/评分明显变轻 ③怪物死亡中等 ④边走边打/评分期间命中不消失 (v13.37 合成)
   ⑤退出软件重进不进震动页也直接有震动 (启动兜底); 有差异 → 发 SorahkDFO_vib.log ([DROP]/[INJ] 行)
B. **90US 回归**: S4+ 路线 (默认) 手感应与升级前完全一致; 累计震动计数含全部事件 (新方案口径未动)
C. **向导**: 首启/「?」重跑: DFO 询问 → 版本询问 → 使用说明; 选 S1 后通用预设列表出现「ACT1 特供」
   (默认之下), 选 S4 则不出现; 设置「客户端版本」下拉切换即时生效
D. **快捷卡**: 手柄映射页空槽态右栏 (连发/映射/震动/职业 + 版本状态行); 点手柄键进入编辑态时暂时让位
E. **预设列表 + 群怪手感 (09-09 晨新增, 本轮核心)**: ① S1 路线预设下拉: 「ACT1 特供」应在
   「默认」之下第二位 (Vibration.toml 里的错位残留会被自动搬移并落盘, 重启软件后仍在);
   ② **群怪实测**: 单挑/慢速连打手感应与之前完全一致 (记账不介入); 持续打群怪时不再"强烈且
   持续的嗡震", 变成节奏感脉冲 (每击都震、单击略厚、高密度期变疏变轻); 差异 → 发 vib.log
   ([CARRY]/[FLUSH]/[INJ] 行, [DROP] ivl 行应绝迹); ③ 开机超 24.8 天的机器上普通攻击命中
   恢复震动 (0 哨兵修复; 旧版此时会"只有技能震")。

① 首次运行指引 (新配置才弹) → 开始使用 → 不再弹
② 极简 100% 小窗 (多次切换验证)
③ 全职业预设: 基础职业/转职两级选择即点即用; **「鬼剑士」「剑魂」同一水平线 + 行居中** (本轮核心修复)
④ 连发映射页预设管理卡: 保存/切换/重命名/删除双确认
⑤ 设置单齿轮; ⑥ 极简/完整来回切换窗口位置各回各位; ⑦ 剑魂 1px 微调合意度
8. v3.5 (2026-09-07): 新增 DFO 玩家引导 — config.dfo_player (serde default true, 老用户不变); 首启弹窗询问「是否 DFO 玩家」→ false 时隐藏「通用震动」「全职业预设」侧边栏入口 + 极简震动段 (状态行显示已关闭), 设置勾选项 t.dfo_vibration_feature 可随时改; 标题栏新增「?」按钮 (show_guide) 随时重开使用说明; 使用说明重写 (4 步快速上手 + DFO 询问面板 + 国产手柄排查指引); XInput 多 DLL 探测 (1_4/1_3/9_1_0/xinput 顺序, 输入与震动同源, 兜底系统导出) — 国产手柄适配
9. 重构 Phase 1-3 (2026-09-07): main_window.rs 4797 行拆为 gui/{shell(留在 main_window),vibration_page,turbo_page,minimal,guide}; theme 新增 modal_window 构建器 (鼠标×2 弹窗已收编, 新弹窗一律用它); Cargo.toml 新增 [profile.iter] (日常迭代 cargo build --profile iter, 交付仍 --release)。后续大步骤方案: C1 把 ~50 个 vibration_* 原子收进 VibrationParams 深模块 (编译器驱动全量改名); C6 job_presets 14 文件 → include_str! TOML 数据驱动 (JobClass 结构不动); C7 i18n 178 个透传 getter 删除。均未做, 按 HANDOFF 此条即可续作。
10. 白名单独立页 (2026-09-08): Page::Whitelist (TABS 第 3 位, Icon::Shield=SHIELD_CHECK, DFO 门控之外恒可见); config.whitelist_enabled (serde default true) + AppState whitelist_enabled AtomicBool (is_process_whitelisted 首查开关, false=全部放行且列表保留); gui/whitelist_page.rs: 状态胶囊总开关 + 添加(防重名忽略大小写)/浏览(rfd 选 exe)/删除, 实时 save+reload_config; 与设置弹窗编辑同一份列表。首启弹窗已拆两段式: render_dfo_ask_window (第 1 弹) → render_guide_window (第 2 弹, 会话内 dfo_ask_answered 防重复)。
11. 图标 + 托盘加固 (2026-09-08): resources/sorahk.ico 换为主题紫 #6C7CFF 圆角方块 (纯 Python 生成 PNG 条目式 ICO, 16-256 七尺寸, 3.2KB); 托盘四条外部建议核实: V2 cbSize 与 NIM_ADD 检查早已存在、NIF_SHOWTIP 本就不在代码中, 仅采纳 restore_main_window (FindWindowW 按视口标题 "DfoVibration-V3 连发与映射工具" → ShowWindowAsync(SW_RESTORE) → SetForegroundWindow, 托盘双击/菜单"显示窗口"/"关于"三入口调用, 之后仍 request_show_window 双保险); sync_and_build.sh 补 resources/build.rs 同步 (此前漏拷导致图标改动不生效)。
12. 托盘最小化真修复 (2026-09-08): 根因 = 旧实现「最小化到托盘」发 Minimized(true) (最小化到任务栏), 而 winit set_minimized(false) 在 Win11 恢复常静默失效 (上游已知问题)。修复 = 改为 ViewportCommand::Visible(false) 真隐藏 (任务栏按钮消失), 恢复 = 托盘侧 Win32 直连 (restore_main_window) + update 轮询 Visible(true)/Minimized(false)/Focus 三连; FindWindowW 失败会写 TRAY_RESTORE 崩溃日志便于排查。端到端验证: SW_HIDE → 托盘同款 Win32 恢复调用 → 窗口可见且内容完整重绘。
13. 手柄图双主题 (2026-09-08): resources/gamepad-light.svg (亮色变体, 仅 <style> 颜色不同, 几何/viewBox 与 dark 版完全一致 — 热点坐标共用); load_gamepad_texture(ctx, dark) 双变体嵌入, 纹理按主题缓存 (SorahkGui.gamepad_texture_dark 标记, 切主题自动重渲染)。改手柄颜色时两个文件都要改, 且只许动 <style>, 不许动几何。
14. 手柄热点重绘 (2026-09-08): 热点从单层半透明圆改为「玻璃底 + 主环 + 中心点」三层结构; 状态语义: 选中=accent 环+柔光放大 / 已配置=类色 2.0 实线环+实心点 / 空槽=类色 1.4 细线+淡点 / 悬停=柔光+150ms 放大 / 捕获=雷达扩散环; 摇杆按下 (StickClick) 改为隐形热点 (不绘制, 保留命中优先); 文字带微投影且主题感知配色。所有绘制在 gamepad_mapping.rs render_gamepad_svg 内, 几何/命中逻辑未动。
15. 重置手柄真修复 (2026-09-08): 根因 = XInputEnable 在 xinput1_4/9_1_0 (Win8+) 是空操作, 多 DLL 探测选中 1_4 后「重置」退化成清缓存。修复 = xinput.rs 新增 xinput13_enable() (惰性加载 xinput1_3.dll 专取其真实 Enable) + handle_xinput_reset() (1_3 切断电源 → 150ms 断电窗口 → 恢复, 期间清缓存+补发 Released); 回归测试: 1_3 可解析 + 重置接线。
16. 手柄快速捕获确认/取消 (2026-09-08): 捕获不再立即写映射 — SorahkGui.quick_gamepad_pending (槽位 id, is_trigger, 输入名) 暂存捕获结果, 槽位面板顶部渲染「⚠ 待确认」条 (✓ 确认应用 / ✕ 取消, 确认才 save+reload_config); 新捕获开始/Esc 自动丢弃待确认; capture 处理函数 (settings_dialog.rs) 只暂存不再直接落盘。
17. 捕获 Esc 键支持 (2026-09-08): 物理 Esc = 取消捕获 (不变); 槽位面板捕获等待态新增「或直接绑定 Esc 键」按钮 → 结果进待确认条 (确认应用才生效)。ESC 键名在 string_to_vk 已支持 ("ESCAPE"|"ESC")。连发编辑行的 TextEdit 本就可手输键名, 此改动补齐了快速捕获 (无文本框) 这条路径。
16b. 亮色主题回调蓝白 + 手柄纯黑白 (2026-09-08 用户偏好): light() 恢复蓝白基调 (bg #F4F5F7 / accent #4F55E8 电光靛蓝) — 深浅两主题各自成立 (dark=Violet Night, light=蓝白); 手柄双 SVG 移除彩色功能键 (st9-12 字母: dark→#F5F5F5, light→#2B2B2B), 亮色机身蓝灰调全部转纯中性灰。规则: 手柄 SVG 只允许黑白灰。
17. **弹窗收编回退 + modal_window 点状 bug 调查记录 (2026-09-08, 未结案)**: 53e4d0d 把设置/设备/关于/关闭四窗迁到 theme::modal_window 后, 四窗全部塌成 ~24px 点状小窗 (用户实测 + 离屏复现均确认), 已 revert (fdc0725) 回内联样板。调查事实 (全部离屏实测, 复现工具 = work/offscreen_capture.ps1: 启动→移屏外(2600,100)→PrintWindow 抓帧): ① 点确认为经由构建器渲染的弹窗本身 (fill 换红点即变红); ② 二分排除法: id 加 `.with("modal_win")` 后缀 / 标题文本 / radius16+stroke NONE+shadow 三件套 —— 逐项加回内联链全部正常渲染, 与构建器逐字等价却一个点一个全尺寸; ③ 唯一未排除变量 = 「闭包经函数参数转发」(builder 内 `.show(ctx, |ui| add_contents)` vs 内联闭包); ④ 海森堡: 给构建器加每帧文件日志后点状消失, 日志显示此时 egui 布局完全健康 (rect 512×499 居中), 即点状 = 布局正常但绘制塌缩, 与首帧 sizing pass / Area state.size 卡死类机制吻合但未定案; ⑤ egui 源码事实: Window::fixed_size 只作用于内部 Resize 容器 (不设 area.default_size), 窗口可见尺寸实取 Resize::end 的 last_content_size; CollapsingState::show_body_unindented 在 openness≤0 时返回 None (内容不渲染); animate_bool 新 id 首调即返回目标值 1.0。⑥ 鼠标×2 弹窗同用此构建器, 自 e7f927d 起可能一直是点状, 无人开过未察觉。结论: 修复需独立会话专攻 (建议方向: 复现时对比两版的 egui Area state.size / sizing pass 时序), 修复前构建器禁用。
18. **潜藏 bug 修复轮 (2026-09-08 晚, 睡眠时段自主执行)**: 按 diagnosing-bugs 纪律「红灯测试→修复→绿灯」闭环:
    ① **tray.rs xml_escape_avx2 双 bug 修复**: 旧实现 32 字节数据块用 `from_utf8_unchecked` 整块 push (跨块汉字切出非法 UTF-8 = UB), 且尾部兜底按 `byte as char` 处理 (非 ASCII 全变 Latin-1 乱码)。修复 = SIMD 块加纯 ASCII 守卫 (`_mm256_movemask_epi8(chunk)` 高位检查, 混入非 ASCII 即断出), 尾部改 `xml_escape_scalar(&s[i..])` 字符级转义 (i 恒为字符边界)。回归测试 `xml_escape_fast_matches_scalar` (cfg avx2, tray.rs 在 **bin** crate 非 lib, 测试要 `cargo test --bin sorahk` 跑): 红灯确认 case2 跨块汉字不一致 → 修复后 8/8 绿 (RUSTFLAGS="-C target-feature=+avx2")。发布构建未开 avx2 = 此前该路径是死代码, 无线上影响。
    ② **震动导入值上限修复 (job_presets/mod.rs)**: parse_job_export / parse_vibration_export 此前只查数组长度不查数值范围, u32::MAX 级数值直送引擎, rank_lr 负数 `as u32` 回绕。新增 `clamp_params` (60 槽逐一按震动页滑块 hi 钳位, 未列出索引按 % 类 100) + `clamp_signed_u32` (±100 二补码), 两个解析器收口。回归测试 4 个 (越界钳位/合法值不误伤/二补码保留/长度校验) 全绿, 全量 420/0。同时修了一个编译错 (i32 引用上 clamp 需 `(*v)`)。
    ③ **新发现 P1 待办 — params[39] 引擎槽位冲突**: vibration.rs `P_DEC_EFFECT=39` (装备特效衰减) 与 `P_MOVE_BOOST_WIN=39` (移动积累增强窗口, v22 新增) 共用同一槽, 震动页两个滑块写同一位, 后动者覆盖前者; 0..59 无空闲位, 正解需 params 60→61 / advanced 41→42 schema 扩容 (牵动导出格式 len==60 校验 / 内置预设 / config 数组), 需专项会话。
    ④ **旧记录核实**: 「ownership 竞态」细节随旧版 HANDOFF 重写丢失 (全历史 blob 检索只剩一句话), 候选位置 = temp_config 字段级合并 / 原子双写, 无红灯判据不动手; state.rs CaptureMode from_str().unwrap() 为假警报 (Err=Infallible 永不失败); clippy 无 correctness 级新发现 (93 条全是 unused import / cast); rawinput from_raw_parts 越界防护已在 (v1.6 继承)。
19. **震动双路线: S1 ACT1 老方案 / S4+ 新方案 (2026-09-08 深夜, 用户拍板)**: 用户实测老宿主 (`E:\LX\DfoVibration_OLD`, 宿主源码 `C:\srchk_src`) 玩新版客户端"高攻群怪持续震"不爽, 要求兼容新老两客户端 —— 新版走新方案, 老版走老方案。实现 (全部老方案语义 gate 在 `engine.legacy`, 新方案代码路径逐字节不变):
    - **选择流**: 首启 DFO 询问选「是」→ 新增第 1.5 弹「你玩的是哪个版本的 DNF?」(guide.rs `render_edition_ask_window`) → 使用说明; 非 DFO 玩家跳过。设置「DFO 震动功能」新增"客户端版本 (震动方案)"切换按钮 (`add_enabled_ui` 门控 dfo_player)。config 新增 `vib_legacy_client` (默认 false=新方案) + `vib_edition_asked`; state 新增 `vib_legacy_client: AtomicBool` (reload_config 同步, 震动线程每轮读 → 切换即时生效); 设置合并清单补 `vib_edition_asked` (主窗口所有)。
    - **老方案语义 (自 `C:\srchk_src` v13.34/35/27/30 移植, 均用户在老客户端实机验证过)**: ① FONT 通道拆分: 0x60(0x20|0x40, 老 DLL stub10 CC tick)→mode1 hold / 纯 0x20 DOT→mode3 衰减脉冲 / 0x04 怪物 DOT→mode4 脉冲 (V3 的 DLL 现不发 0x40, 0x60 通道待 DLL 侧跟进, 纯 0x20 拆分立即可用); ② update() 合成式输出 (hold/rhythm/decay 三分量取 max, inject 不清共存通道); ③ FONT /100 量纲归一 (+Burst /100 +删 dot_active 0.03 保底); ④ finalize 重映射前置+死区只杀真零 (hi=阈值); ⑤ 分通道注入窗 last_font_ch[4] (补丁A); ⑥ vib_log 诊断日志 ([INJ]/[DROP]/[MV] → exe 同目录 SorahkDFO_vib.log, 老方案专属)。
    - **防倒退红线 (移植时保住的 V3 独有优势)**: before()/wrapping_add 回绕安全、VIB_SHM_VERSION 握手、共享内存环校验、send_vibration 多槽扫描 —— 老宿主均无。
    - **战斗事件统计不动** (用户明确要求"战斗事件不要删掉, 这是要记录的"): 计数在环读取层 (push_event 之外逐条 fetch_add), 与引擎路线无关, 两路线口径一致。
    - **回归测试** (vibration.rs `legacy_route_tests`, bin 目标 4 个): 老方案 finalize 救起 25% 轻反馈 (≥28%)/新方案死区仍归零/老方案 inject 不打断 hold/finalize 两路线同构。全量 428/0。弹窗已离屏截图验证。
    - **验收口径**: 新方案 = 90US 玩起来与升级前完全一致 (默认, 理论零变化); 老方案 = 配老 DLL 在 ACT1 客户端复现 v7 宿主手感。⚠ 老方案在 90US 上 = 用户不爽的"持续震"属预期 (那正是老方案语义), 别当 bug 报。
20. **ACT1 注入器整合 (2026-09-08 深夜, 修"S1 路线无震动"缺失环节)**: ACT1 客户端无 DLL 挂载机制, 依赖 32 位注入器 `DfoVibration_OLD_Loader.exe` 常驻轮询 DNF.exe 注入同目录 `DfoVibration_OLD.dll` (老项目 docs/15_loader注入方案设计.md)。此前 V3 交付缺这一环 → S1 路线无事件源。现整合:
    - **文件**: Loader (84KB) + v13.39 稳定版 DLL 已复制进 V3 运行目录 (与主程序同目录; 注入器按自身路径找 DLL, 自包含)。
    - **生命周期** (`src/legacy_injector.rs`, lib+bin 双注册): S1 路线开启 (首启选择/设置切换/带 legacy 配置启动) → 自动拉起注入器 (CREATE_NO_WINDOW 常驻轮询模式); 路线关闭 (reload_config 单一收口) / 宿主正常退出 (main.rs 收尾) → taskkill 收掉, 防孤儿注入器把老 DLL 注进其他 DNF 进程; 已注入的游戏进程不受影响。
    - **快捷卡状态行** (仅 S1 路线可见): 「ACT1 注入器 · 运行中/未运行」一键启停 + 杀软拦截提示。
    - **坑**: ① tasklist 输出映像名截断 25 字符 (`...Loader.e`), contains 匹配必须去掉 `.exe` 后缀; ② 注入器由宿主 spawn, 宿主被 taskkill 强杀时注入器成孤儿 (优雅退出才走 stop) — 快捷卡按钮可手动收; ③ 双份配置键 (重复 sed 插行) 会让 AppConfig 解析失败宿主不启动, 排查时先查 Config.toml 合法性。
    - **E2E 实证**: legacy 配置启动宿主 → 注入器进程出现 (tasklist); 退出收掉; 快捷卡状态行与真实进程一致 (截图)。注意: 注入器轮询按进程名 `DNF.exe` 无架构过滤, 仅在 S1 路线激活期运行, 切 S4 或退出即收 —— 请勿长期手动裸跑注入器。
21. **ACT1 手感彻底对齐 + 三子代理彻查 (2026-09-09 凌晨, 修"攻击震动丢失/计数狂涨/进页才有震动")**: 用户实测 S1 路线手感与老宿主完全不同。三个并行子代理彻查 + vib.log 实证 (199 条 [DROP] ivl=40), 定案四组根因并全部修复:
    - **根因1 (vib.log 铁证) — 40ms 注入窗吞段**: 老项目 v13.35 定案的"极速连段被宿主注入窗合并"原样复现 (V3 的 font_interval=40)。修复 = 老方案强制 P_FONT_IVL≤20ms (引擎读点 min)。
    - **根因2 (移植 bug, 自查发现) — 分通道窗"先打戳后判定"**: 我移植时把 `last_font_ch[ch]=now` 放在了间隔判定之前, 被丢事件把窗口永远前推 = 通道饥饿。修复 = 打戳移回间隔门之后 (与老宿主一致)。
    - **根因3 — v13.37 两处输出合成未移植**: 评分脉冲/移动通道独占马达, 压掉战斗震动。修复 = 老方案下与 FONT 引擎 finalize 输出取 max (评分窗口内命中、边走边打命中均不再静音); 新方案维持独占。
    - **根因4 — "进震动页才有震动"**: AppState::new 从 config.vibration 恢复 params, 但 attack/master/max 在 Config.toml 恒 0 (GUI 不回写), 真实参数在内置默认预设+JobVibration.toml, 加载代码只在震动页首帧跑。修复 = 启动兜底前置到 AppState::new (pristine→内置默认预设→applied 职业参数覆盖, 含 algo/throttle), 震动页 INIT_DONE 保留作迁移。tests/vibration_params_tests.rs 重写为镜像断言。
    - **老方案输出管线参数内置化**: remap_min=20 强制启用 + 死区 15 + IVL≤20, 不随新方案设置漂移 (死区签名加 thr_pct 参数)。
    - **计数口径 (用户要求"战斗事件要记录"且不影响新版本)**: 老方案下 VEV_MOVE 洪流 (6ms 续期) 不灌"累计震动"总数, rank_type_events[11] 板块照常; 新方案维持全量计数。
    - **注入器改为免 Loader 方案 (老项目 v3 定案移植)**: 移植 `auto_inject.rs` (x64→x86 跨位注入: 枚举目标 32 位模块找 kernel32 → 读 PE 导出表解析 LoadLibraryA → CreateRemoteThread), 宿主内置线程 1.5s 轮询; DLL 定位 = 宿主目录优先、其次 DNF.exe 所在目录 → **用户把 DfoVibration_OLD.dll 丢进游戏目录, 启动映射软件即自动注入, 无 DLL 则不注入 (普通连发玩家零影响)**。`legacy_injector.rs` (spawn Loader 方案) 删除; 运行目录的 Loader/DLL 拷贝已清除 (宿主目录的 DLL 会遮蔽游戏目录的)。
    - **验证**: 全量 426/0 (含重写的 2 个启动参数镜像测试 + 5 个老路线测试); 用户实测路径 = S1 路线 + DLL 放 G:\game\DNF2008_ACT1\Client + 开游戏, vib.log 可复核 ([DROP] ivl 应=20)。
    - **修复批共修 8 个编译错** (windows 特性缺失×3、变量遮蔽、类型转换×2、残留孤块、未用参数) —— 全部构建门禁拦截, 未带病交付。
22. **ACT1 调校定稿 + 计数口径完整移植 + 状态行分流 (2026-09-09)**:
    - **计数口径完整移植 (用户: "战斗事件还在不断地增长")**: 此前只排除了 VEV_MOVE, 本轮移植老宿主的 push_event→bool 口径 (`VibEngine.last_injected` 字段: 入口清零/真实注入置位, 11 处注入点覆盖) —— 老方案计数 = 只计真实注入且排除移动洪流; 新方案维持全量。两路线互不影响。
    - **注入器状态行按版本分流** (快捷卡): S1 → 「ACT1 自动注入 · 已启用 (DLL: 主程序目录/游戏目录)」+ 说明; S4+ → 「S4 震动模块自动注入 · 已启用」; 非 DFO 玩家不显示。两态离屏截图验证。
    - **ACT1 特供调校预设** (`vibration.rs act1_legacy_params/rank_type_gain`): 命中 70 (强) / 出血 0x04=12 (极低) / 评分族 20-30+等级 30 (压低) / 怪物死亡 45 (中等) / 曲线 100 线性 / IVL 20。应用点 = 首启选 S1 与设置切到 S1 时写入共享态 (GUI 滑块随后可微调)。未新增独立 algo (复用现有 v31 框架, algo_id=0 = 纯参数调校)。
    - **排障插曲**: 手改 Config.toml 的 sed 追加落在文件尾多行数组括号内 → TOML "wanted string or table" 错误弹窗 (569×385 小窗) —— 手改配置须用锚点插入法 (guide_seen 行后), 勿裸 append。
    - **验证**: 全量 430/0; 两状态行截图核验; exe 已交付 (01:38)。
    - **遗留提醒**: params[39] 槽位冲突 (第八节 21 条) 在老方案下同样存在, ACT1 调校未触碰 39 号槽。
23. **ACT1 特供调校改为可选预设 (2026-09-09, 用户定稿)**: 应用方式从"路线激活自动应用"改为"**预设列表自选**":
    - ACT1 特供注册进内置预设表 (`config.rs default_vibration_presets` 末尾, 名为「ACT1 特供」, 即默认之下);
      60 参数 = act1 调校表 (命中 70/出血 12/评分低/死亡 45/曲线 100/IVL 20)。
    - **显示门控**: 预设列表三处 (通用震动页/极简模式/快捷卡) 挂 `ensure_act1_preset_listed()` (S1 路线时注册进
      config.vibration_presets, 持久一次) + 过滤器 (`legacy || name != "ACT1 特供"`) —— 仅 S1 路线可见。
    - **应用**: 走既有 apply_general_vibration_preset 链 (内置同名优先), `apply_general_vibration_preset_in`
      加内置 ACT1 兜底查找 (预设不必落在用户列表)。此前的自动应用 (guide/settings) 已移除。
    - 验证: 全量 430/0; 两态截图 (S1 列表含 ACT1/S4 隐藏)。下拉展开态建议用户手测一眼。
    - **位置修正 + 参数表 v2 (2026-09-09, 两子代理调研定稿)**: ① 「ACT1 特供」从列表尾移到「默认」之下
      (default_vibration_presets 顺序 + ensure 插入位置找「默认」+1, 老配置兼容); ② 参数表按
      XBOX360 65535 量纲与 v20/v21 规范重定稿: 命中 0x01=70 强主体 / 技能暴击 0x10=60 分层
      (特殊攻击自带 200ms 静默窗防叠加爆震) / 出血 0x04=10 极低 / DOT 20 / 状态 25 / 受击 45;
      **后期连击压制四件套** (借鉴职业算法的密度/倍率封顶机制, 纯参数实现): 密度自适应启用 (thr45/降40/窗500)
      + 自适应早触发 (thr60/降35/floor30) + 连击 cap 150 + slope 60 —— 前期连击低全不触发 (满强度),
      后期连击暴增自动压; **全局限幅** master 90 × 上限 75 (乘区 ≤67.5%); 死槽 1/2/3/7/8 恒 0;
      **p[39] 勘误: 现为移动积累增强窗口 (引擎已弃 P_DEC_EFFECT), 设 1200, 勿再当装备特效衰减调**。
      评分族按 v27 原则压低 (rank_level 30/各事件 20-45/死亡 45)。算法结论: H 叠层(21)只拖尾不压制、
      B/C/E 加脉冲易过震, 均不借鉴 —— 压制走密度+自适应+倍率封顶三件套 (纯参数, 0 引擎改动)。
24. **预设位置修复 + 群怪聚合 v14.1 参数化 + 0 哨兵修复 (2026-09-09 晨, 终态)**:
    - **预设位置 (已修复保留)**: 根因 = 旧 exe (4249840) 的 ensure 是 **push 到末尾**且已把该条
      持久化进 Vibration.toml 末尾 (第 9 位, v1 参数); bea5f11 只改插入点, "不存在才插"对已存在
      错位条目永不搬动。⚠ 预设列表持久化在 **Vibration.toml** (`[[vibration_presets]]`),
      Config.toml 的 `[[presets]]` 是键位映射, 别看错文件。修复 = 纯函数
      `config::ensure_act1_preset_position(presets, legacy)` (缺失→插「默认」+1 / 错位→搬移 /
      非 S1 不动), `ensure_act1_preset_listed` 变更即落盘自愈。5 测试红灯→绿灯。
    - **0 哨兵修复 (用户确认实锤)**: 用户回退版复测仍"没震动" → 确认 = 开机时长 bug:
      `before(now, deadline) = deadline.wrapping_sub(now) as i32 > 0` 的 0=unset 哨兵在
      GetTickCount 跨 2^31 (开机 **24.8 天**) 后 `0.wrapping_sub(now) as i32` 翻正 →
      `silence_until=0` (从未放技能) 时**普通攻击全部被特殊攻击静默门吞掉 (只有技能震)**,
      `counter_until=0` 时恒入 Counter 态。修复 = 两处 `!= 0` 守卫。**规范第七节新增第 9 条**
      (时间比较守卫纪律) 防复发。本机 uptime 25.4 天实测: 旧版静默, 新版正常。
    - **群怪聚合 v14.1 参数化 (按用户定调重做上车)**: 首版 (012fa6a) 内置常量被回退
      (1c29839) 后, 按新纪律重做 —— **参数全部进 GUI**:
      * 参数链路 (仿 throttle 先例, 独立 config 字段不占 60 槽位): `config.vibration.merge_keep/
        merge_cap/merge_hold` (serde default 80/100/80) → `AppState.vibration_merge_*` 原子
        (state.rs) → run 循环每帧同步引擎 `engine.merge_*` → 生效。
      * **GUI**: 震动页高级区、节流滑块组之后, 「群怪聚合 (S1 高级算法)」三滑块, 仅
        `vib_legacy_client` (S1) 显示: 合并保留 % (0=关闭聚合) / 合并封顶 % (20-150) /
        补发窗口 ms (0=不补发), 拖动即存 Vibration.toml。
      * 引擎语义: 窗内事件不再丢弃 → 按通道记账 (KEEP 边际递减/CAP 封顶×density_scale),
        下一发兑现"单击变厚"; 记账 HOLD ms 到期无注入 → tick max 合成补发收尾脉冲;
        DOT/状态/特效计入密度计数 (v22.4 盲区); Burst 保底×density_scale; legacy 绕过 throttle
        硬限流。**keep=0 = 逐字回到丢弃语义 (+[DROP] ivl 日志回归)**; S4+ 路径逐字节不动
        (font_ch 恒 None 天然不参与)。
      * 测试: 聚合 7 个 (携带/封顶/**keep=0 关闭开关**/hold=0 不补发/DOT 密度/Burst 疲劳/
        新方案红线) + roundtrip 夹具新增 3 字段 (91/92/93)。
    - **新纪律入规范**: `震动系统开发规范_v20.md` 新增第九节「高级算法新增纪律」(GUI 可调
      硬要求/独立 config 链路/默认关闭/双态回归/vib.log 诊断行/文档同步) —— 用户要求:
      **以后增加高级算法和调整都必须照此执行**。
    - 验证: 全量 **454/0** (lib 195 + bin 220 + 集成); 字节验证 [CARRY]/群怪聚合/合并保留
      在交付 exe 内; exe 已交付 (05:11)。
25. **"完全不震"结案 + 双保险 + 命中限频 v14.2 + [GATE] 诊断 (2026-09-09 晨)**:
    - **根因结案 (用户实测确认)**: 「绝对震动频率」(abs_freq_enabled) 被职业预设应用遗留开启
      → 全事件 3s/6 次节流 → "完全不震"。关闭即恢复。v7 老宿主"也不震"是它自己的参数被清零
      (召唤师 font_attack=0 + 主参数 0..18 全 0), 对照组无效; v7 无 0 哨兵 bug (裸比较)。
      注入链/DLL/手柄硬件全部排除 (游戏目录 OLD.dll 采集到 05:49)。
    - **保险A — 职业预设强制关绝对频率**: `apply_job_vibration_preset_in` (vibration_page.rs)
      由 `store(cls.abs_freq_enabled)` 改为强制 false + 立即 save_vibration_to_file;
      两处重启复活路径同步封堵 (vibration_page INIT_DONE 恢复段 + state.rs 启动兜底)。
      **该模式实际退役** (应用/恢复均强制关, 召唤专属复选框只在已开时渲染=不可达);
      需要时手改 Vibration.toml。
    - **保险B — 切通用预设自动停用职业预设**: 快捷卡 (gamepad_mapping.rs) 与极简 (minimal.rs)
      的「通用预设」分段点击处加 `if self.vib_job_enabled { disable_job_vibration_preset(); }`;
      震动页「应用」按钮 (手工拷参路径, 原本绕过 apply_general_preset_in 的自动 disable 链)
      也补 disable —— 职业参数的隐藏复活口全部封堵。disable 参数回滚为内置"默认"预设。
    - **命中限频 v14.2 (仅普通命中通道 ch=3)**: 用户需求"XX 秒内大量命中只生效 XX 次,
      但绝不允许任何普攻没震动"。实现 = IVL 门后、打戳前的翻滚窗限频 (hitcap_max/
      hitcap_win_ms, throttle 同款滚动): 超限命中**全额记账**进 font_carry[3] (不打戳不注入,
      防 IVL 锚点前推=防通道饥饿), 下一发兑现变厚 / merge_hold 到期补发收尾 —— 频率上限
      转化为厚度, 每击必震。计数只在真实注入 +1 (s=0 空枪不占名额, max=0 完全休眠)。
      参数链仿 merge 三件套 (config.vibration.hitcap_max 默认 6 / hitcap_win_ms 默认 1000 →
      AppState 原子 → run 同步 → 引擎); GUI 在「群怪聚合」组内两个滑块 (0=关闭);
      [HITCAP] 日志。新方案 font_ch 恒 None 天然不参与; 密度激活期兑现封顶×density_scale
      联动降温。与 throttle (legacy 已绕过)/密度自适应 (调幅)/v31 算法窗正交无冲突。
    - **[GATE] 输出闸门诊断行**: run 循环内有效输出状态 (总开关/暂停/绝对频率) 翻转即记
      vib.log —— 修"事件消费在总开关之前, 关开关时 [INJ] 照打但马达不动"的排查盲区
      (本次"完全不震"复盘的副产品)。
    - 验证: 全量 **458/0** (lib 198 + bin 223 + 集成; 新增 hitcap 限频记账/关闭态/
      新方案红线 3 测试 + roundtrip 夹具 hitcap 字段); 字节验证 [HITCAP]/命中限频 在交付
      exe 内; exe 已交付 (07:09)。**用户待实测**: 群怪手感 (限频默认 6 次/秒)、
      转职后绝对频率确认为关、主页切通用后职业开关确认为关。
26. **脉冲落地 v15 + 怪物异常反馈独立通道 + tick 0 哨兵修复 (2026-09-09 午)**:
    - **S4/S1 输出差异定调 (先对比后动手, 用户确认)**: S4 群怪手感更优 = 量纲饱和
      (min(1.0) 满幅封顶, 怪再多不更响) + 快衰减 + 28% 迟滞死区真静音 + 全局 40ms 窗;
      S1 的线性量纲/合成式共存/20% 抬底在群怪负载下反转为爆震源。结论: S1 靠
      v14.2 限频 + 本次"脉冲落地"向 S4 质感靠拢; S4 保持零变化。
    - **脉冲落地 v15 (仅 S1)**: 高负载期 (density_active 或 hitcap 咬合 count≥max) 衰减
      尾巴降到**本脉冲峰值**的 tail_land_pct% 即归零 → 脉冲间真静音。实现: inject/inject_hold/
      inject_rhythm/FLUSH 四处记录 tail_peak (FLUSH 不刷新会把小收尾脉冲当帧误杀 —
      有回归测试), 落地门插在 tick legacy 合成块衰减分量之后、max 合成之前 (只清衰减
      分量, hold/rhythm 不受影响)。参数: config.vibration.tail_land_pct (默认 25,
      **0=关闭**), GUI「群怪聚合」组"脉冲落地阈值 %"滑块 (0-60)。engine new() 默认 0
      (run 循环同步覆盖)。
    - **怪物异常反馈独立通道 (仅 S1, 用户定稿"ACT 版本限定")**: 0x04 通道在 ACT 里
      100% 是怪物出血/中毒跳字 (DLL 取证: hooks_old.c stub8 L319-326 怪物侧 DOT 唯一
      出口改道 0x04/v13.29; 游戏原生 0x04=回复数字已改发 0x08; 装备特效从不产生伤害
      数字 → 老宿主从未采集过)。实现: font_pick legacy is_effect 分支改用
      `monster_abnormal` (独立强度, 默认 1%), S4 分支维持 p[15]; GUI 事件类型细分组:
      S1 隐藏"装备特效反馈 (0x04)"行 + 新增"怪物异常反馈 (0x04) 出血/中毒/感电跳字"
      行 (独立 config 字段 monster_abnormal_gain + item_lr[8] 权重沿用); S4 两不变。
      ⚠ 文案: 旧 hint "装备触发效果(特效等), 例如天域之类的" 是历史误称。
      ⚠ 重映射 20% 抬底: 强度 1 实感约 20% 满幅 (UI 已注明), 0=完全关闭。
    - **tick 0 哨兵修复 (写测试时本机复现, S4 全静默级)**: tick 两分支的
      `before(now, self.hold_until)` / `before(now, self.rhythm_until)` 裸调用 ——
      hold_until/rhythm_until=0 (inject 后/初始) 在 GetTickCount 跨 2^31 机器上恒真
      → **S4 分支每帧用 hold_l=0 覆盖输出 = S4 FONT 全静默** (legacy 是 max 合成
      无感)。修复 = 两分支四处加 `!= 0` 守卫。至此 before() 哨兵家族已修:
      silence_until/counter_until (25 条) + hold_until/rhythm_until (本条)。
    - 验证: 全量 **468/0** (lib 203 + bin 228 + 集成; 新增落地密度激活/关闭对照/
      FLUSH 防误杀/S4 红线/怪物异常拆分 5 测试 + roundtrip 夹具 2 字段); 字节验证
      脉冲落地阈值/怪物异常反馈 在交付 exe 内; exe 已交付 (09:01)。
      **用户待实测**: ① S1 群怪 (命中限频 6/s + 落地 25% 应有"脉冲-静音"节奏感);
      ② 单挑不变; ③ 出血/中毒跳字应极轻 (怪物异常反馈 1%), 装备特效滑块在 S1 不再
      出现 (S4 不变); ④ S4 若在本机测, FONT 震动应恢复 (0 哨兵修复)。
27. **全选项生效性审计 + P0 修复 (2026-09-09 午后, 回应"调了没调一样")**:
    - **审计方法**: 子代理全量清点每个 GUI 选项的 数据载体→GUI 写点→引擎消费点 链路,
      按三分类: 链路断裂 / 路线条件失效 / 感知压缩。
    - **链路断裂 (死控件, 本轮标注/部分处理)**: ① params[5]"衰减时间"从无消费点
      (死槽 ★新发现, GUI 有滑块) → hint 已改"(预留槽位未接入)"; ② 总闸卡 L/R 权重
      item 0/1/2/4/5 五对死控件 (引擎只消费 item 3 衰减缩放与 item 6-12 飘字) — 未动;
      ③ p[39] "装备特效衰减 ms"滑块 (真实语义=移动增强窗, 双绑定) → 已从 B 区删除;
      ④ 衰减速度滑块浮点截断 (4.5→4) → 改整数步进。
    - **路线条件失效 (S1 被绕过/覆盖)**: remap_min/remap_enabled (S1 硬编码)、
      out_threshold (S1 FONT 硬编码 15)、throttle 三滑块 (S1 绕过) → UI 已按路线
      禁用并注明"仅 S4"; **★实锤事故: out_threshold=60 经评分通道 thr3 泄漏,
      用户配置下 (rank_level_gain=30 → 脉冲 20%<50% 门) 整个评分通道全灭** →
      thr3 已与 S1 解耦 (legacy 固定 15% 只杀真零)。
    - **感知压缩 (最大元凶, 已修)**: S1 硬重映射 [20%,100%] 把 master/attack/max
      三闸可动范围压到 10-13 个百分点 (master 90→100 仅 +1.5 点)。修复 =
      **抬底下限跟随全局总调整**: mn = 20%×(master/100), scale = 1-mn —— master=90
      时 18% 与原手感几乎一致, 调低则地板同步下沉恢复线性。master=0 仍由早退拦住。
    - **感知压缩放大器 (未动, 记录)**: out_smooth=35 低通削短脉冲峰值 15-45%;
      random_gain=20 抖动与灵敏度同量级; 60 槽滑块改后需点「保存当前」才落盘
      (重启回滚 —— 高频痛点, 建议后续做自动落盘)。
    - **60 槽死槽清单**: 1/2/3/5/7/8 (5 为新发现); 39 双绑定 (P1 遗留)。
    - **S4 饱和影响范围 (红线未动)**: FONT 8 滑块 >~4 全饱和; Burst 保底
      bm×p[16] 未归一 (p43 滑块 S4 实际无效); ghost/密度对 S4 FONT 幅度无效。
    - 其他: ACT1 预设 p[35] 60→25ms (用户"命中后立刻衰减/一顿一顿"); 怪物异常行
      移入事件类型细分网格 (插在装备特效行之下, 装备特效行恢复显示+ACT 注记,
      未删除任何选项)。
    - 验证: 全量 **468/0**; 字节验证 预留槽位/仅S4/脉冲落地阈值; exe 已交付 (15:24)。
      **用户待实测**: 调 master/attack/max 滑块应有真实梯度; 评分事件 (击杀点/闪避
      等) 应恢复震动; 重新应用 ACT1 特供预设以获得 25ms 命中衰减。
28. **衰减 0ms/单帧脉冲 + 总闸 L/R 接通 (2026-09-09 傍晚, 用户"继续优化")**:
    - **衰减支持 0ms (单帧脉冲模式)**: B 区四个衰减滑块下限 15/10 → **0**; 引擎
      decay ≤5ms 走"单帧脉冲": inject/FLUSH 布防 (instant_armed) → 当帧 tick 保持
      全幅直出 → 下一帧硬归零 = "命中后立刻衰减"的最极端形态。6ms 起维持指数衰减。
      修复前衰减常数被 .max(10/.max(30) 钳死且首帧即衰减 60-80% (tick 在 push 之后),
      小衰减值形同虚设。踩坑记录: 落地门条件初版写成 `decay_l > 0.0 && <= 5.0`,
      把 0ms 恰好排除 (测试抓到, 改 `<= 5.0`)。
    - **总闸 L/R 接通 (item_lr[0]/[1])**: 原为死控件 (引擎零消费)。接通为左右马达
      独立总闸微调: finalize `l_raw ×= gate_lr_l` / `r_raw ×= gate_lr_r` (±100% →
      ×0..×2, 与 master 叠乘); run 循环从 vibration_item_lr[0]/[1] 原子同步
      engine.gate_lr_l/r。GUI 无需新增 (总闸卡"全局总调整"行的 L/R 即此)。
    - 其余死端口评估结论 (未接, 避免伪语义): item 1/2/4/5 的 L/R 无自然语义
      (攻击频率/上限/连击是全局系数, 强拆 per-motor 意义牵强); 死槽 1/2/3/7/8
      无 GUI 绑定。如需更多可调项, 优先做"60 槽自动落盘"与 p[39] 槽位扩容 (P1)。
    - 验证: 全量 **470/0** (lib 205 + bin 230 + 集成; 新增单帧脉冲直出/归零 +
      总闸 L/R 独立缩放 2 测试); 字节验证 单帧脉冲 在交付 exe 内; exe 已交付 (16:02)。
      **用户待实测**: B 区衰减拉到 0-5 感受单帧点击感 (最脆); 总闸卡"全局总调整"行
      的 L/R 现在可独立压左/抬右。
29. **命中聚合窗 v15.2 + ACT1 马达 L/R 调校 (2026-09-09 晚, 用户定性群怪根因)**:
    - **用户观察 (群怪爆震真正机制)**: "攻击群怪命中 1 次 = 命中事件 5 次 = 瞬间震
      5 下; 攻速高 → 命中几次但震动几十下"。即群怪时**每怪一条命中事件**且错峰
      到达 (25ms+ 间隔), 20ms 旧聚合窗拦不住 → 瞬间多连震。
    - **命中聚合窗 (hitmerge_ms, 仅 S1 ch=3)**: 普通命中通道专属更宽聚合窗
      (默认 40ms, IVL 计算处 `hitmerge > ivl 则覆盖`), 窗内事件全额记账合并
      (能量不丢) → **一刀砍中几个怪都只震一下 (更厚)**; 单挑慢速攻击 (>40ms)
      完全不受影响; 密度激活期 ivl 翻倍仍可叠加其上。GUI「群怪聚合」组
      "命中聚合窗 ms" 滑块 (10-200, 调大合并更彻底, 10=回到旧行为)。
      参数链: config.vibration.hitmerge_ms (serde default 40) → state 原子 →
      run 同步 engine.hitmerge_ms。
    - **ACT1 特供马达 L/R 调校 (用户: "只改了参数没调马达参数")**: item_lr 从
      [0;26] 改为定制: 命中 (item 11) L-10/R+10 偏右清脆; 受击 (item 12)
      L+15/R-10 左马达低吼; 玩家 DOT (item 7) L-5/R-5 微轻; 特殊 (item 10)
      R+15; 怪物异常 (item 8) 中性 (独立 1% 通道)。rank_lr: 移动 (event 11)
      L-15/R+10 走路低频感, 其余中性。**需重新应用 ACT1 特供预设生效**。
    - 测试坑 (记录): 聚合窗测试的时间戳必须"每次注入前按目标间隔拨锚"
      (`now_ms()-30`), 不能链式从首帧偏移 (真实时钟会流逝, gap 变 970ms)。
    - 验证: 全量 **474/0** (lib 206 + bin 231 + 集成; 新增聚合窗合并/兑现/关闭
      对照/更厚断言); 字节验证 命中聚合窗 在交付 exe 内; exe 已交付 (16:49)。
      **用户待实测**: ① 群怪一刀 = 一下更厚的震 (默认 40ms); ② 重新应用 ACT1
      特供预设感受马达 L/R (命中偏右/受击偏左); ③ 觉得合并不够就把聚合窗调大。
30. **持续压制 v15.3 + 描述大白话化 (2026-09-09 晚, 用户反馈"聚合窗还得调大 +
    狂战士血之狂暴双倍打击仍然很震")**:
    - **聚合窗默认 40→60ms** (用户"聚合怪还得调大点")。
    - **持续压制算法 (仅 S1 ch=3)**: 场景 = 狂战士血之狂暴普攻变 2 段 + 攻速翻倍,
      命中限频虽封顶 6/s 但每发都是满幅合并脉冲 → 仍感"很震"。机制 = 长窗
      (sustain_secs×1000) 统计真实命中注入次数, 达到 **限速上限 × 秒数** (持续
      打满限速) 后, 命中震动自动 ×(1-sustain_reduce%) (默认 3 秒后 -30%);
      降速/停手 → 长窗滚动 → 计数跌破阈值 → 自动恢复。参数: config.vibration.
      sustain_secs (默认 3, **0=关闭**) / sustain_reduce (默认 30) → state 原子 →
      run 同步 → GUI「群怪聚合」组两滑块 ("打群怪几秒后自动降温 (秒, 0=关闭)" /
      "自动降温幅度 %")。设计演变记录: 首版"咬合计时"语义有缺陷 (hitcap 窗滚动
      会重置咬合状态, secs>win 永不触发) → 改为长窗注入计数 (无此问题)。
    - **描述大白话化 (用户要求所有调校描述可直读)**: 群怪聚合组全部标签/hover
      ("群怪不打手"、"合成一下时保留多少力度"、"每秒最多震几下 (0=不限制)"、
      "打群怪几秒后自动降温"等); A4 密度自适应 6 行 ("多快算太密"/"太密时减轻
      多少 %"/"最轻不低于原来的 %"等); D 区命中自适应 7 行 ("打多快算太快"/
      "打太快时减轻多少 %"等); (总闸卡/B/C 区此前已白话)。
    - 验证: 全量 **476/0** (lib 207 + bin 232 + 集成; 新增持续压制 满载降档/
      满强度对照/恢复 3 段测试 + roundtrip 夹具 2 字段); 字节验证 自动降温 在
      交付 exe 内; exe 已交付 (19:59)。
      **用户待实测**: ① 狂战士开血之狂暴打群怪: 3 秒后命中自动变轻 30%;
      ② 普通角色单挑无感 (永不触发); ③ 觉得降得不够 → 调"自动降温幅度"。
      **测试坑 (记录)**: 事件时间戳必须"注入前按目标间隔拨锚"; 拨限频/持续压制
      窗口起点时, 两套窗口 (hitcap_start/sus_start) 要分别拨, 否则一个事件先被
      限频吞掉根本到不了压制层。
31. **命中风暴抽样 v16 + 狂战士归因 + 信息架构重组 v16.3 + 遗留修复 (2026-09-10 凌晨,
    用户三指令一轮完成: "组合起来井然有序 + 参数调整 + 命中暴增只读一部分震动")**:
    - **狂战士"持续震"日志归因 (三路子代理并行取证, 数据先于假设)**: ① 怪物异常
      通道当时滑块实值=4 非 0 (W19 20:11-20:15 共 300 条 [INJ] a6=4 s_out=0.040);
      调 0 后的 W20 时段 0x04 零流量零 [DROP] —— 该通道不是"调 0 仍震"的原因。
      ② 剂量归因: 命中链 35%+FLUSH 11% (限频超额→记账→CARRY/FLUSH 在攻击间隙
      补发) / **移动通道 26%** (0.1 幅度常驻正弦、63% 秒覆盖、最长连续 86s、
      不走 [INJ] 日志 = 排查盲区) / 特殊 13% / 受击 11.5%。③ 血之狂暴自掉血
      已被 DLL 按指纹过滤 (不震)。④ 配置漂移警告: 20:31 落盘的 Vibration.toml
      不是当晚全程参数快照 (rank11 文件 40 vs 日志 25 = 当时应用的是剑魂职业预设)。
    - **命中风暴抽样 v16 (用户定稿算法, S1 默认开启, 规范 §9 例外)**: 1 秒窗
      (storm_win_ms) 内**纯命中事件** (0x01; 受击 0x02/DOT/状态/特效/特殊全部
      排除) 超过 storm_thr=10 条 → 进入风暴, 确定性抽样 (每 N 条保留 1 条,
      N=100/storm_keep_pct, 默认 50%) —— **被丢弃的事件整条跳过: 不打 IVL 锚点/
      不进聚合记账/不占限频名额** (与 merge/hitcap 的"记账不丢击"互补: 风暴期宁可
      少震不要节拍堆叠); 距上一条纯命中超过 storm_pause_ms=400 → 立即退出风暴,
      恢复刀刀震动 (用户原话"暂停命中后恢复刀刀震动")。参数链仿 §9 先例:
      config.vibration.storm_thr/storm_keep_pct/storm_win_ms/storm_pause_ms
      (serde default) → AppState 四原子 → run 循环每帧同步 → 引擎; GUI 在
      「群怪不打手」卡"命中风暴抽样"小节四滑块; 诊断行 [STORM] 开启/停顿恢复。
      新方案 (!legacy) 不进此分支 (红线); 回归测试 5 个 (抽样丢弃+锚点/记账零痕迹/
      停顿恢复/关闭态旧行为/受伤类排除/新方案红线)。
    - **v16.6 风暴静音怪物异常 (可选开关, 用户追加需求)**: 「命中风暴抽样」小节新增
      复选框"风暴期间暂时关闭怪物异常反馈 (出血/中毒跳字)"。勾选后风暴期 0x04
      零痕迹丢弃 (不注入/不打锚/不计密度/不进记账), 恢复用**时间窗判定**
      (`now - storm_last_hit <= storm_pause_ms`, 停手即恢复, 无需等下一发命中);
      玩家 DOT 0x20/状态 0x08/特殊 0x10 不受影响; **默认 false = 旧行为** (规范
      §9.3)。参数链 config.vibration.storm_mute_abnormal (bool serde default)
      → AppState AtomicBool → run 同步 → 引擎; 每个风暴期首条静音记一次
      `[STORM] 风暴期静音怪物异常反馈`; 回归测试 2 个 (开启零痕迹+DOT 不受影响+
      停顿恢复 / 关闭态照常)。全量 494/0。
    - **v16.1 零强度事件零影响 (审计发现的 0 值副作用)**: ① legacy 分通道戳从
      "间隔门后"再后移到 **s>0 门后** —— 怪物异常=0 时的出血洪流不再刷新注入窗
      (否则紧随其后的真实 DOT/状态/特效被挤进记账补发 = FLUSH 节拍感);
      S4 全局戳原位不动 (红线)。② 0 强度 DOT/状态/特效事件不再计入密度统计
      (font_pick 强度即注入强度, 单一事实来源)。测试: 0x04 洪水零痕迹 + 对照组。
    - **信息架构重组 v16.3→v16.5 (用户"全局系统和多数配置组合在一起难控难调难感知",
      布局经用户两轮定稿)**: 首版 (v16.3) 把群怪/连击/移动/输出质感提升为顶层卡片,
      用户实测否决 ("布局不行"), 定稿 v16.5 = **总阀只留常用全局旋钮, 高级算法与
      细调全部收进高级折叠区**。最终顺序: 控制中心 → (召唤专属) → 马达区 →
      **全局总阀 (总调整/攻击频率/强度上限/连击增强 + 随机性 + 移动持续震动强度/
      独立开关/L-R; 衰减时间 p5 预留死槽迁高级区)** → 伤害飘字 (开关文案修正:
      原"默认关闭"与实际相反; hint 改为"只管伤害飘字, 评分/移动不受影响") →
      评分特效 → 评分动态衰减 → **高级震动调校** (折叠; 勾"允许高级调校"后:
      **群怪不打手(S1, 13 滑块四小节) → 连击与自适应 (上限/斜率/密度/命中自适应,
      连击增强行已回总阀) → 走路质感与走位能量 (A2/A3, 移动强度已回总阀) →
      输出质感 (波形/平滑/节奏感/马达分工/衰减+衰减 L/R/S4 管线) → 算法窗口 C →
      静默脉冲 E → 预留槽位 p5**)。总阀卡攻击频率/强度上限行的死 L/R 不再渲染
      (引擎无消费点; item0 左右总闸保留)。离屏截图逐节验证 (总阀卡/高级区四小节/
      职业页/S4 页; 构建副本临时改初始页+滚动偏移 env 注入, 源码不动)。
    - **60 槽滑块自动落盘 v16.2**: 所有 60 槽滑块 change 分支在非职业模式下
      `sync_vib_config_from_params` 镜像进 config + 置 `vib_params_dirty_since`,
      主循环 (main_window update) 静默 1 秒后统一写 Vibration.toml —— 修"拖动
      滑块不点保存 → 重启回滚"高频痛点; 职业模式维持 JobVibration 快照链不变。
      页面提示同步改为"拖动即生效, 松手约 1 秒后自动保存"。
    - **小修批**: ① P_DEC_EFFECT 死常量删除 (params[39] 冲突 P1 结案, 无需 schema
      扩容); ② E/M/F 算法组 algo_state[0] 补 `== 0.0` 显式开窗守卫 (规范 §7.9);
      ③ VIB_RING_INVALID 只在 ring_ok→invalid 跳变记一条 (DLL 重启期不再刷
      crash.log; 环校验逻辑本身经审计确认正确, 8 条 = 8 次游戏重启)。
    - **ACT1 特供参数收敛 v16.4**: 命中 70→65 / 特殊 60→55 / 受击 45→40 (按剂量
      归因的三个最响通道各降 7-11%; 单挑手感基本不变, 高攻职业连打更耐听)。
      用户若不合意可随时用滑块微调 (现已自动保存) 或重新应用预设。
    - **验证**: 全量 **489/0** (lib 211 + bin 236 + 集成 42; 新增风暴 5 测试 +
      0 强度零影响 1 测试 + roundtrip 夹具 4 字段); 字节验证 命中风暴/群怪不打手/
      连击与自适应/移动与走路/输出质感/停顿恢复/自动保存 均在交付 exe 内;
      exe 已交付 (00:54, md5 d603c9b5...), 旧版备份 release_backup/。
    - **测试坑 (记录)**: ① 拨锚断言的锚点必须在拨锚之后取样 (拨锚本身会改写
      被断言的字段); ② carry_engine 不设 p[P_FONT_HIT], 受击类测试要显式给强度;
      ③ PowerShell `-File` 模式下类型字面量解析早于 Add-Type → System.Drawing
      需用 `-Command "Add-Type ...; & script.ps1"` 预加载; ④ PrintWindow 截图
      窗口高度受屏幕钳制, 滚动位置用构建副本临时 env 注入验证;
      ⑤ **断言要直接比对计数器, 别用可达性差的派生量** —— red-light 验证时
      "density_active==false" 在阈值 45 下用 10 条事件永远为绿 (弱断言),
      改为 density_hits==0 才红灯。
    - **复盘补记 (09-10 凌晨, diagnosing-bugs 纪律自查)**: ① **v16.2b 退出前
      强制落盘** —— 去抖落盘在 `should_exit` 早退之后, 拖完滑块 1 秒内关软件
      会丢最后一次改动; 修复 = 退出分支内强制写盘 (不等去抖窗口)。② **red-capable
      验证**: 在构建副本临时还原两处修复, 回归测试分别红灯 (注入窗戳断言 / 密度
      计数断言), 证明测试确实能抓住对应 BUG 而非碰巧通过。③ **全职业预设页与
     S4 页补验证**: 职业页共用卡片/事件网格/每项 L/R 渲染正常; S4 页群怪卡不
     渲染 (页面高度差约 1000px 佐证), 预设清单正确隐藏 ACT1 特供。

32. **S1 输出引擎模式 + 优先级阶梯 + 合并降幅 v20.0 (2026-09-10 上午, 用户三问一轮落地)**:
    - **背景 (用户原话)**: "S1 里很多高级参数概念和意思都相近, 调控的参数太多了... 概念
      相近的要不要整合在一起? 然后给高级参数定义一下优先级, 比如去解决持续震动的理所当然
      优先级要高一点, 避免其他的数值压过" + "给 S1 增加 S4 算法特调, 但也要保证玩家不丢失
      震动... 最重要的还是可以让玩家自由调整"。拍板 = 引擎层合并(仅 S1)/三档输出模式/固定阶梯。
    - **参数重叠盘点 (代码证据)**: S1 高级区 77 个可交互控件 (群怪不打手 22); 至少 9 组概念
      重叠, 三组共用同一份状态 (merge/hitcap 共用 `font_carry_s[3]`/`merge_cap`/`merge_hold`;
      hitmerge 与 hitcap_win 同通道双窗; 统合衰减期架空抽样/限频/聚合)。死控件: `p[5]` 预留
      衰减、S1 上不可达的 `p[15]` 装备特效。明细见 `docs/S1参数整合与S4特调方案_v1.md`。
    - **① 优先级阶梯 (仅 S1)**: 新增 `VibEngine.hard_cut_l/r` (帧内, tick 开头清零)。统合
      衰减/脉冲落地/单帧脉冲归零马达时置位; 爆发保底条件由"仅排除统合衰减期"推广为
      `!(legacy && hard_cut_r)`; 输出平滑三处调用收敛为 `VibEngine::smooth_out()` —— 硬归零
      的马达直接复位平滑状态 (不让一阶低通把静音尾巴拖回来)。S4 `hard_cut_*` 恒 false =
      逐字节不变。测试 3 个 (落地后爆发保底不得抬回 / S4 恒 false / 平滑复位)。
    - **② 三档输出模式 `legacy_output_mode` (0 经典/1 S4 纯/2 S4+不丢)**: 仅 S1 生效;
      默认 0 = 经典管线逐字节不变。模式 2 = S4 输出整形 (迟滞死区 + 重映射在后) +
      `shape_carry_and_filter` (低于死区的能量转入后置携带, 攒到阈值释放成厚脉冲, 无输入时
      ×0.9 泄放, 上限 2×阈值) = "轻反馈攒厚再出, 不丢击"。参数链: config(serde default 0)
      → AppState AtomicU32 → run 循环 `.min(2)` 同步 → engine。GUI: 输出质感区
      「S1 输出引擎模式 (S4 特调)」三选一; 模式 1/2 下死区%/重映射开关/重映射下限% 对 S1 解锁。
      测试 3 个 (模式 1 丢弃 / 模式 2 携带 / S4 红线)。
    - **③ 合并降幅 (仅 S1)**: 命中自适应与持续压制原为相乘叠加 (过压), 改为取 `min` 只应用
      一次; S4 维持逐项相乘。测试 1 个 (取强者非相乘)。
    - **④ UI 渐进披露 (v20.0, 用户"参数太多"的直接解法)**: 高级区新增「显示专家参数
      (低频微调)」复选框 (`SorahkGui.vib_show_expert`, 会话内瞬态, 默认关)。关时隐藏
      低频滑块 (**值不变, 只是不显示**): 群怪不打手的合并保留/封顶/补发窗、限频窗、风暴
      统计窗、统合衰减 ms、震尾切断%; 连击与自适应的密度 统计时长/恢复窗/恢复快慢
      (p30/32/34) 与命中自适应 斜率/补门槛/恢复间隔/保底 (p48/49/52/53)。高层旋钮 (开关+
      触发+降幅+保底+静音开关) 始终可见。离屏截图两态验证。
    - **验证**: 全量 **535/0** (lib 230 + bin 255 + 集成 50); 离屏截图 (S1 模式 2 选中态 +
      S4 旋钮解锁 / 节流仍禁用; 专家参数关=隐藏 / 开=恢复); 规范新增 §十三; exe 已交付
      (v20.0, md5 85a6a994...; 旧版备份 `release_backup/SorahkDFO-新UI版_v19.7_20260910.exe`)。
    - **剩余**: ① 密度 `density_scale` 折叠进合并降幅 (会改 S1 手感, 需实机试听后再动);
      ② merge/hitcap/hitmerge 引擎路径合并 (行为保持型, 不减少旋钮); ③ 死控件清理 (需确认)。

33. **v20.1 回归修复: 新算法泄漏进经典模式被彻底封堵 (2026-09-10 上午, 用户实机反馈
    "ACT1 特调手感差距有点大, 不如上一个版本")**:
    - **根因 (三段泄漏)**: v20.0 的优先级阶梯 (`hard_cut` 抑制爆发保底 + 输出平滑复位) 与
      合并降幅 (自适应/持续压制取 min) 都只写成 `if self.legacy`, 而**经典模式 0 也是
      legacy** → 三处行为全部泄漏进默认路径:
      ① 群怪 Burst 期右马达保底被抑制 (少一层 body);
      ② 输出平滑在落地帧被硬复位 (尾巴被削, 更干);
      ③ 降幅由相乘改取 min (压得更轻 = 更震, 与"治持续震"方向相反)。
    - **修复**: 三处全部 gate 到 `legacy && legacy_output_mode != 0`:
      爆发保底在模式 0 恢复 v19.7 原条件 `!(legacy && storm_unified_enabled && storm_active)`;
      `smooth_out` 模式 0 恢复纯一阶低通; 合并降幅模式 0 恢复逐项相乘。
    - **验证**: 逐行审计 `git diff` 确认所有行为改动均已 gate (经典模式 0 与 HEAD 等价);
      新增模式边界金标测试 3 个 (`legacy_mode0_burst_floor_still_applies_after_tail_land` /
      `legacy_mode0_smooth_out_ignores_hard_cut` / `legacy_adapt_sustain_merge_only_in_s4_mode`
      的模式 0 分支); 模式 2 补能量守恒测试。全量 **541/0**。
    - **测试坑 (记录)**: ① 手工置 `state=Burst` 的测试必须设 `last_event`, 否则 tick 的
      空闲判定把状态打回 Idle → 爆发保底断言"假绿"; ② 爆发保底每帧把 right 抬回地板,
      若地板 ≥ 落地线则落地永不触发 —— 测试参数须让地板低于落地线
      (P_BURST_MIN=30 / P_FONT_ATTACK=65 / tail_land_pct=50) 才可达。
    - **UI**: 「S1 输出引擎模式 (S4 特调)」选择器上移到高级区顶部 (紧随「显示专家参数」),
      默认仍是「经典」; exe 已交付 (v20.1, md5 6aa6e7db...)。
    - **教训入规范**: 规范 §13.1/13.3 补"生效范围"条款 —— 经典模式 0 是 ACT1 特调手感基线,
      任何新算法不得泄漏进该路径; 新增 legacy 行为必须先问"经典模式会不会也走这里"。

34. **v20.2 手柄热点恢复: 摇杆按下 (StickClick) 热点圈加回 (2026-09-10, 用户要求)**:
    - 根因: c780794 (09-08 热点重绘) 把「左摇杆·按下」「右摇杆·按下」改成了隐形热点
      (不绘制, 仅保留命中), 用户要求加回。
    - 修复: `gamepad_mapping.rs` 去掉 `if !is_click` 对绘制块的排除 —— 摇杆按下热点恢复
      与其余槽位同款「玻璃底 + 主环 + 中心点」样式 (捕获态雷达环同步生效); 中心点条件
      扩展为 `short 单字符 || is_click`。标签仍不绘 (short 为空, 天然如此)。
    - 验证: 离屏截图 `work/_uicheck/stickfix.png` (两摇杆热点圈可见); 541/0。
    - exe 已交付 (v20.2, md5 5be4cb5a...)。

35. **v20.3 连发易用性六连 + 经典模式默认页 (2026-09-10, 用户六条需求一轮落地)**:
    - **① 连发映射区补齐设置弹窗能力**: 内联编辑行新增 【1×双击】checkbox / 【⌖ 方向】
      【🎡 滚动】按钮 (设置弹窗同款对话框, 关闭回调按 `show_settings_dialog` 分流 ——
      弹窗开着写 temp_config 暂存, 关着直接写 config + save + reload_config) / 移动速度
      DragValue (普通钳 100、含 SCROLL 目标钳 1200, 与设置一致); **静态行**新增快捷操作
      ⚡连发 / 1×双击 (点击即翻转并热重载) + 方向/滚动按钮。至此连发区不再需要进设置弹窗。
    - **②+③ 手柄捕获确认条加勾选**: `quick_gamepad_pending` 从 `(usize, bool, String)` 元组
      升级为 `gui::QuickGamepadPending { slot_id, is_trigger, input, turbo, double_tap }`;
      确认条渲染 【⚡连发】(默认勾, 沿用旧 set_slot_trigger 硬编码 true 行为) 与 【1×双击】
      (默认不勾), 「✓确认应用」在 set_slot_trigger/add_slot_target 之后按
      `find_slot_mapping_index` 回填两开关。「或直接绑定 Esc 键」路径同步升级。
    - **②.5 新增映射置顶**: `add_new_mapping` 从 `push` 改为 `insert(0, …)` —— 新映射的
      编辑面板出现在列表**最前** (它本就是内联面板不是弹窗, "置顶" = 插到列表头) +
      `scroll_to_edit_row` 标志让 ScrollArea 滚到编辑面板 (`ui.scroll_to_cursor(TOP)`)。
    - **④ 预设组合键切换**: `Preset` 新增 `switch_key: String` (serde default, 旧配置兼容);
      预设管理卡新增「切换键」行 (选预设 → 输入如 `F6`/`CTRL+F6` → ✓保存/清除);
      校验三重防冲突: 键名可解析 (`parse_switch_key` 非 None) / 不与其他预设重复 /
      不撞「连发切换键」(`config.switch_key`), 冲突红字提示不落盘。
      轮询: `handle_preset_switch_keys` (update 每帧, 紧随 `handle_keyboard_input`) —
      GetAsyncKeyState 全局热键 + `preset_switch_key_states` 逐预设边缘检测, 触发
      `switch_to_turbo_preset` (切换即落盘 + reload_config + 同步弹窗暂存)。
      同名覆盖保存/重命名路径保留已绑键; 输入框未聚焦时回显所选预设当前键。
    - **⑤ 经典模式 (默认页)**: 新 `Page::Classic` (TABS 首位, `active_page` 默认值改它,
      Icon::Sliders) + 新文件 `gui/classic_page.rs` —— 顶部「连发映射 / 通用型震动设定 /
      全职业预设」三页签 (老版 1.5 布局), **页签内容全部复用现有渲染器** (tab0 =
      `render_turbo_page` 全套, tab1/2 = `render_vibration_full_page(false/true)`),
      零重复实现 → 六条新功能自动同步出现在经典模式。非 DFO 玩家只显示连发映射页签。
      `classic_tab` 为会话内状态。
    - **验证**: 541/0 (roundtrip 测试补 `switch_key` 字段); 离屏截图三张
      (`work/_uicheck/v_classic.png` 经典页+切换键行 / `v_turbo.png` 行内快捷操作 /
      `v_pending.png` 确认条勾选); exe 已交付 (v20.3, md5 1dea19a9...)。
    - **遗留**: 预设切换键暂为手输键名 (未做按键捕获, 组合键手输更可靠); 切换键在
      软件内输入框聚焦时也会触发 (与既有连发切换键同语义); 经典页签选择不持久化。

36. **v20.4 经典模式改为独立窗口 + 行内按钮收敛进编辑面板 (2026-09-10 下午, 用户三条修正)**:
    - **③ 行内按钮撤除**: v20.3 塞在映射静态行的 ⚡连发/1×双击/⌖方向/🎡滚动 四颗按钮
      全部撤掉 (用户定稿"是补在编辑里面, 不是直接塞进一整行"), 静态行恢复只有「编辑」;
      这些控件全部保留在**内联编辑面板**里 (编辑面板现有: 触发/目标/间隔/时长/连发/
      1×双击/方向/滚动/移动速度/备注)。
    - **①+② 经典模式 = 独立窗口 (仿极简模式)**: 撤销 v20.3 的 `Page::Classic` 导航页
      (types/TABS/render_shell 分支/classic_page.rs 全部回退, active_page 回手柄映射),
      新文件 `gui/classic_mode.rs` 实现 `set_classic_mode` + 经典标题栏 + 页签 + 内容:
      * **尺寸复刻老宿主 1.5** (其 main.rs `with_inner_size([820.0, 600.0])`):
        进入时 InnerSize(820×600) + **MinInnerSize(820×600)** (可放大不钳死, 同老宿主
        min_inner_size 语义); 退出时 MinInnerSize 归零并精确还原完整模式矩形。
      * **标题栏** = 拖动区 + 品牌 + 「经典模式」标 + 预设快切下拉 (老宿主同位) +
        设置/主题/说明/设备/关于 + 「⤺ 完整界面」返回键 + 窗控。
      * **三页签** 110×26 按钮 (连发映射 / 通用型震动设定 / 全职业预设; 非 DFO 玩家只有
        连发), 内容复用 `render_turbo_page` / `render_vibration_full_page(false|true)`。
      * **入口**: 完整顶栏【简】旁新增**【典】**字按钮 (进入前若在极简则先退极简);
        **默认开启**: `config.classic_mode` serde default **true** (旧配置也生效);
        启动冲突规则 = 显式 minimal_mode 优先 (双真时经典让位)。
      * **互斥**: set_classic_mode(true) 清极简标记, set_minimal_mode(true) 清经典标记
        并解除 MinInnerSize (否则极简 430×520 缩不下去); 经典窗矩形记忆
        `classic_window_rect` / `config.window_rect_classic`。
    - **验证**: 541/0; 编译零错误。**离屏截图本次全黑 (环境问题, 非代码)** —— PrintWindow
      对经典窗/完整窗/未改动路径均截到纯黑 (0,0,0), 进程存活 (直接运行 8s 无 panic,
      vib 引擎正常), 判定为用户侧全屏程序遮挡导致"永不出首帧"的上游已知问题;
      已知遮挡复现手段失效, **经典窗口的像素级验证待用户实机目检** (经典模式为默认页,
      重启即见)。渲染路径与已验证的极简模式同构, 页签内容全部是已验证的既有渲染器。
    - exe 已交付 (v20.4, md5 2bdac101...)。

37. **v20.5 经典窗口完善 + 齿轮崩溃修复 (2026-09-10 深夜, 用户睡前的补 Night 批次)**:
    - **★BUG 修复: 经典模式点设置齿轮必崩**。根因: 完整顶栏的设置按钮在打开弹窗前做了
      四步前置 (记录暂停状态 + 暂停连发 / `temp_config = Some(config.clone())` 快照 /
      清理预设重命名暂存), 经典齿轮最初只设了 `show_settings_dialog = true`, 弹窗渲染
      直接解包 `temp_config` (None) → panic。修复 = 抽出共用入口
      `SorahkGui::open_settings_dialog()` (main_window.rs, 四步前置齐全),
      完整顶栏与经典标题栏都走它。**教训: 打开设置弹窗必须走 open_settings_dialog,
      不许直接置 show_settings_dialog = true。**
    - **经典标题栏加【简】**: 齿轮旁新增极简入口 (set_minimal_mode(true), 互斥逻辑自动
      退经典); 至此三种模式两两可达: 完整 ⇄经典 (【典】/⤺完整界面), 完整 ⇄极简 (【简】/
      ⤺完整界面), 经典 →极简 (【简】)。
    - **窗口比例 3:2**: CLASSIC_SIZE 820×600 → **900×600** (用户定稿"横向拉长、竖向收一点、
      比例保持 3:2"); MinInnerSize 同步; 启动即经典时也发 MinInnerSize (与按钮进入同语义)。
    - **经典页签补齐 5 页 (与完整版互通)**: 连发映射 / 通用型震动设定 / 全职业预设 /
      **手柄映射 / 白名单** (后两个 v20.5 新增)。页签用稳定索引 (1/2=震动页, 非 DFO 玩家
      隐藏这两页), 内容全部复用同一渲染器 —— 完整版新算法/新功能自动同步出现在经典窗口。
    - **「全局配置」卡从只读改可编辑** (render_turbo_params, 连发页与经典页共用):
      输入超时/默认间隔/默认时长 DragValue + 托盘/通知/**置顶** checkbox, 改动即保存 +
      reload_config, 置顶实时 WindowLevel 命令 —— 玩家不再需要跑设置弹窗
      (标签先 clone 再进闭包, 避免 &self.translations 与 &mut self.config 冲突)。
    - **UI 打磨**: 映射行键帽长名截断 (触发 20 字符 / 目标 35, 老宿主口径, 悬停看全名),
      编辑面板目标 chips 同口径截断 —— 修 GAMEPAD_045E_02E0_DEVC… 超长键名把行撑爆。
    - **验证**: 541/0; 字节验证 (改动即时生效并自动保存/窗口置顶/切换键 等标记在 exe 内)。
      **离屏截图今晚全程纯黑 (0,0,0)**: 截屏管道对照正常、进程存活、窗口在屏内正常位置
      (833,326), 唤醒显示器仍黑 —— 判定 = **锁屏会话** (锁屏下 GL 窗口不出帧, PrintWindow
      必黑; 此前下午用户活跃时同一脚本可正常截图)。**经典窗口像素级目检由用户晨起完成**
      (经典模式为默认页, 重启即见)。**注意**: 锁屏期间离屏截图一律不可信, 勿据黑图改代码。
    - exe 已交付 (v20.5, md5 28a5b147...)。

38. **v20.6 设置弹窗经典窗内截断修复 + 崩溃根因实锤 (2026-09-10 深夜, 用户实拍截图反馈)**:
    - **现象**: 经典模式开设置, 弹窗上下顶满 900×600 窗口被截断 (底部保存按钮+提示被切)。
    - **根因 (两处, 缺一不可)**: ① 弹窗 `default_size [800,600]` / `min_size [780,560]` 写死,
      900×600 视口里垂直顶满; ② 中部内容 `ScrollArea::max_height(500)` **写死** → 弹窗固有
      高度 ≈ 标题+500+底栏 ≈ 620+, 超过视口。egui Window 实际尺寸 = max(默认值, 内容固有
      高度) —— 只 clamp 默认值不够, **必须连滚动区一起收紧**。
    - **修复**: default/min 随视口收紧 (留 48px 边距, 下限 640×440) + 完整/经典**独立窗口 id**
      (`settings_dialog_window_classic`, 防完整模式拉大的记忆尺寸在经典窗溢出) +
      滚动区 `max_height(scroll_max)` 随弹窗高度走 (`def_h - 170`, 下限 220)。
      其他弹窗排查: 设备管理 700×530 fixed / 关于 500×550 fixed / 向导 480 宽 / 鼠标子窗
      380×320 —— 均在 900×600 内, 无需处理。
    - **崩溃根因实锤**: 临时构建复现 "弹窗开 + temp_config=None" → crash.log 实录
      `panicked at settings_dialog.rs:299:65: Option::unwrap() on None` —— 与第 37 条推断
      完全一致。顺手把该 unwrap 改为 **let-else** (无快照静默关弹窗, 双保险)。
    - **验证**: 541/0; 离屏截图 `work/_uicheck/q_settings.png` —— 设置弹窗在经典窗内完整
      显示 (标题/开关键/预设管理/全局配置/保存取消/生效提示全部可见, 四周正常留边)。
      **截图方法论修正**: 离屏截图会把自己的位置写进 config 窗口记忆 → 下次启动"屏外出生"
      不出首帧 = 全黑; 且锁屏会话同样全黑。正确姿势 = **每次截图前从用户配置干净重拷
      Config.toml** (用户配置的窗口位置在屏内) + 需交互态时往临时构建里塞无条件的
      show_settings_dialog/temp_config (注意成对, 只开弹窗不给快照 = 复现崩溃)。
    - exe 已交付 (v20.6, md5 55508f5f...)。

39. **v20.7 显性输入框 (2026-09-10 深夜, 用户截图反馈"不知道这里可以输入")**:
    - theme.rs 新增 `Theme::text_input(ui, text, hint, width, id_salt)` —— 白底/深底 +
      accent_soft 描边 1.3 + 圆角 8 的显性输入框 (内部 TextEdit frame(false))。
    - 替换四处裸 TextEdit: 预设卡「保存预设」名称、「切换键」键名、「重命名预设」新名称、
      白名单页「添加进程名」。焦点查询沿用 id_salt (`ui.memory.has_focus`) 不变。
    - 验证: 541/0; 离屏截图 `work/_uicheck/r_inputs.png` (两个输入框描边清晰可辨)。
    - exe 已交付 (v20.7, md5 6ee0a27b...)。
    - **打包与衔接 (本会话收官)**: git 已提交 (18 文件, +2126/-180, 单提交覆盖 v20.0-v20.7);
      源码包 `E:\网页小工具\DfoVibration-V3-主程序-20260910.zip` 已按 `work/_pack_source.py`
      重打 (105 跟踪文件 + 运行时 Config.toml, 含 classic_mode.rs/HANDOFF/方案文档);
      分发包 `V3版本\（适配A1手柄震动+映射）DfoVibration-Sorahk1.0-测试版.zip` 已原结构刷新
      (仅替换 DfoVibration-Sorahk.exe= v20.7 / Config.toml / Vibration.toml 三项, 其余条目
      字节不动; 双 DLL+研究资料保持用户原样)。

40. **v20.8 鼠标方向/滚动弹窗点状塌缩修复 (2026-09-10 深夜, 用户两图反馈; 第 17 条冻结案结案)**:
    - **现象 (用户截图)**: ① 连发页内联编辑面板点「⌖ 方向」「🎡 滚动」不弹窗, 只出现
      ~24px 小圆点; ② 映射列表四条 RS 摇杆映射显示【未设置目标】, "鼠标设置没显示"。
    - **根因 (一因两果)**: 两弹窗是 `Theme::modal_window` 构建器 (e7f927d 引入) 仅存的
      使用者 —— 构建器点状塌缩 bug (第 17 条, Heisenberg 未定案) 使弹窗渲染塌成圆点,
      九宫格/按钮从未可见 → 方向永远选不上 → `add_target_key` 从未执行 → target_keys
      恒空 → 列表 `(未设置目标)`。**问题二是问题一的下游, 显示逻辑本身无 bug**:
      用户 Config.toml 实证四条 RS 映射 `target_keys = []`, 全文件零 MOUSE_*/SCROLL_*。
    - **修复**: `mouse_direction_dialog.rs` / `mouse_scroll_dialog.rs` 照 about_dialog.rs
      内联样板重写窗体脚手架 (`egui::Window::new(名).id(名_window).title_bar(false)
      .collapsible(false).resizable(false).fixed_size(原尺寸).anchor(CENTER_CENTER)
      .frame(fill+圆角16+无描边+投影)`, 内容闭包逐字未动); theme.rs 构建器文档改
      **⛔禁用中** + `#[allow(dead_code)]` (零调用者; 修清根因前不许再上)。
    - **反馈回路 (红→绿闭环, 可复用)**: main_window.rs 临时注入
      `SORAHK_DEBUG_MOUSE_DIALOG=direction|scroll` 无条件开弹窗 (验证后已删) +
      `work/offscreen_capture.ps1` 离屏截图。红灯 = 修复版构建前拍到圆点 (经典窗
      两卡之间); 绿灯 = 修复后方向 380×380 九宫格 / 滚动 320×380 三按钮全尺寸,
      样式正常。**坑**: 截图脚本不收进程, 重拍前必须 taskkill sorahk.exe, 否则
      cp 报 "Device or resource busy" 且拍到旧实例 (本轮真实踩到, 已靠 cp 失败拦截)。
    - **字节验证注记**: 本修复无可靠 grep 标记 —— `egui::Id::new("…_window")` 的
      字面量被 LLVM 常量折叠不落盘 (grep -ac = 0), `Window::new("mouse_…_dialog")`
      标题串新旧版同名。交付证据链 = 构建↔交付 md5 一致 (7471d9cc) + 与 v20.7
      (6ee0a27b) 不同 + 541/0 + 绿灯截图出自同一修复源码。
    - **用户待实测**: ① 连发页编辑面板点「⌖ 方向」→ 九宫格弹窗 → 选向 → 目标键出现
      (如 MOUSE_UP) 且保存生效; 「🎡 滚动」同理; ② 设置弹窗内两处鼠标入口同款弹窗
      应一并恢复 (同组件); ③ 之前四条 RS 映射需**重新选一次方向** (旧数据从未写入,
      非显示丢失); ④ 选完列表行目标键帽正常显示、【未设置目标】消失。
    - exe 已交付 (v20.8, md5 7471d9cc...)。**遗留**: 第 17 条构建器点状根因调查仍冻结
      (现在零调用者, 可安全冷处理或专攻); theme.rs 构建器待根因结案后再决定删除/修复。

41. **v20.9 连发映射键帽按设备类型上色 (2026-09-10 深夜, 用户看截图提需"装配一下颜色方便识别")**:
    - **配色语义 (明暗两套, 设计系统内新增四色)**: **紫 = 手柄** (GAMEPAD_ 前缀, 快速捕获
      长名/摇杆) / **橙 = 鼠标** (MOUSE_* 八向 + SCROLL_* + LBUTTON/RBUTTON/MBUTTON/
      XBUTTON1/XBUTTON2) / **键盘 = 中性键帽原样式** (extreme 底, 不打扰)。列表行的触发
      与目标键帽、编辑面板的触发键帽全部生效; 编辑面板目标 chips 同步按类型上色
      (键盘键保持原天蓝目标色, 保留"可点击移除"认知)。
    - **实现 (三小件, 调用点仅 4 处全在 turbo_page)**: ① theme.rs Theme 新增
      `gamepad_fg/gamepad_bg/mouse_fg/mouse_bg` (dark: #C4B5FD 紫字+紫40α底 /
      orange-300 字+orange 32α底; light: #3F45D0 靛蓝字+靛蓝30α底 / orange-700 字+
      orange 30α底); ② gui/utils.rs 新增 `KeyKind{Gamepad,Mouse,Keyboard}` +
      `key_kind(name)` 前缀/精确名分类 (mod.rs 的 utils 改 pub(crate)), 单测
      test_key_kind_classification; ③ widgets.rs 新增 `keycap_typed(ui,th,text,kind)`
      (Keyboard 分支直接转调原 keycap, 原函数保留 —— 预设卡「切换键」仍用中性)。
    - **★v20.9.1 描边式定稿 (同日, 用户否决色块式"颜色不好看", 二选项定稿)**:
      keycap_typed 改为 **中性键帽底 (th.extreme) + 1.3px 彩色描边 (fg γ0.8) + 彩色字**,
      键盘键完全原样; theme 的 gamepad_bg/mouse_bg 仅剩编辑面板 chips 在用且 α 减半
      (dark 18/16, light 14) —— 键帽不再有色块。**用户在"描边式/轻着色/色点式"三选一里
      拍板描边式, 鼠标保持橙色 (紫+橙对比)**。验证: 543/0; 明暗两主题离屏截图
      `work/_uicheck/outline_{light,dark}.png`。
    - (已弃用) v20.9 首版色块式截图: `work/_uicheck/keycolor_{light,dark}.png`。
      **截图技巧 (新)**: 经典窗视口矮、映射列表在折叠区下, PrintWindow 整窗截图拍不到
      → 本次在**构建副本** (E:\Sorahk-build\src, 非真源码) 临时让 render_turbo_page
      只渲染映射列表卡, 截完 `sync_and_build.sh` 重新 sync 即自然清除 (grep SHOT-ONLY=0
      已验证); 改工作副本 Config.toml 窗口高度无效 (egui 钳到屏幕)。
    - exe 已交付 (v20.9.1, md5 581da914...)。

42. **★GitHub 上交流程 (2026-09-10 启用; 2026-09-23 改为分支 + PR 流程, 用户指定)**:
    - **触发口令**: 用户说**【测试通过，上传到仓库】/【测试通过，上交到仓库】** → 执行本节
      流程。其余任何时刻都不要 push (用户实测确认后才上传)。
    - **★绝对守则 (2026-09-23 用户明令)**: **一律走「分支 + PR + 合并 + 删除分支」，
      禁止直接 push/commit 到 main**。理由 (用户原话): "比起直接提交, PR 感觉更好" ——
      PR 有变更集边界、可回看、可在 GitHub 上留痕。合并完成后**必须删除该分支**
      (远端 + 本地), 保持仓库只有 main 一条活跃线。
      ⚠ 唯一例外: 用户本人经 GitHub Desktop 的操作 (不干预)。
    - **环境事实 (09-10 实地考察 + 09-23 复核)**:
      * GitHub Desktop exe: `C:\Users\12290\AppData\Local\GitHubDesktop\GitHubDesktop.exe`
      * GitHub 仓库: `https://github.com/118coder/DfoVibration` (origin, 用户本人账号)
      * **D 盘 clone ("本地仓库")**: `D:\Program Files\Gitgub\DfoVibration`
        (注意 Gitgub 是用户目录实际拼写, 勿"纠正")
      * **E 盘开发主线** (`E:\网页小工具\DfoVibration V3版本\SorahkDFO源码`): **无 remote**,
        是唯一事实来源 (source of truth); 所有开发 commit 在这里。
      * **gh CLI 未安装** → 建 PR/合并走 **GitHub REST API + curl**; **09-26 实战补遗
        (照做, 少走弯路)**:
        * **token 获取**: `git credential fill` 在会话沙箱下会挂起/返回空 (即使 push
          刚刚成功过)。token 实际存于 **Windows 凭据管理器**, 用 Python ctypes
          `CredReadW` 读 target `GitHub - https://api.github.com/118coder`
          (**blob 是 UTF-8**, gho_ 开头, 直接可用); 另一条 `git:https://github.com`
          是 UTF-16 blob (x-access-token)。现成工具: `work/_gh_pr.py`
          (token 经 curl `--config -` 走 stdin, **不落盘不回显**; 子命令
          create-pr / merge-pr / pr-info / delete-branch / api)。
        * **网络**: 直连 github.com 时通时不通 (schannel: server closed abruptly /
          OpenSSL UNEXPECTED_EOF_WHILE_READING); **本机代理 `http://127.0.0.1:7897`
          稳定** —— git push 用 `git -c http.proxy=http://127.0.0.1:7897 -c
          https.proxy=http://127.0.0.1:7897 push …`, REST 调用 curl 加 `-x`。
          ⚠ Python urllib 走该代理 TLS 会断 (UNEXPECTED_EOF), REST 一律 curl。
          push 后必须 `git ls-remote` 实证分支存在, 不轻信单次输出。
    - **上交流程 (口令后逐步执行)**:
      1. E 盘主线确认干净: `git -C <E盘repo> status --short` 应为空 (未提交改动先按
         惯例 commit)。
      2. **同步到 D 盘 clone**: `python work/_sync_to_d.py` (按 E 盘 `git ls-files`
         清单逐文件覆盖 + 删多余文件; 用 `git -C <D盘> status` 检查增删符合预期)。
         ⚠ D 盘在 "Program Files" 下, 写文件可能要管理员权限。
      3. **生成更新记录**: ① `CHANGELOG.md` 顶部追加本次版本段 (标题 = 版本号+日期,
         要点按 Feature/Fix 分组, 中文); ② commit message 完整记录本次变更;
         ③ `docs/HANDOFF.md` (含本条) 随源码一并上传。
      4. **开分支提交**: `git -C <D盘> checkout -b release/vX.Y-主题` →
         `git add -A` → `git commit -m "..."`。
         (分支命名: `release/vX.Y-主题` 用于交付版, `feat/…`/`fix/…` 用于中间改动)
      5. **推分支**: `git -C <D盘> push -u origin release/vX.Y-主题`。
      6. **建 PR**: `POST /repos/118coder/DfoVibration/pulls`
         body = {title, head: <分支>, base: "main", body: <变更要点>}。
      7. **合并 PR**: `PUT /repos/118coder/DfoVibration/pulls/<n>/merge`
         body = {merge_method: "merge"} (保留合并提交, 便于回看变更集) → 记下 merge SHA。
      8. **删除分支**: `DELETE /repos/118coder/DfoVibration/git/refs/heads/<分支>`
         → `git -C <D盘> checkout main` → `git pull origin main` →
         `git branch -D <分支>` (本地) 。
      9. **回写 E 主线**: HANDOFF 快速接手卡更新"已上交 (远端 main = <merge SHA>)"→
         E 盘 commit 一条 `HANDOFF: 更新上传状态` (本地主线留档, 下次随内容同步)。
      10. **回执**: 汇报 PR 号 + 合并 commit + 更新记录要点 + 仓库链接。
    - **分支名注意**: 实际执行时先 `git -C <D盘> branch --show-current` 确认主分支名
      (main/master 以实际为准, 上文按 main 书写)。
    - **为什么中转 D 盘而不给 E 盘加 remote**: 用户明确要求"更新到本地仓库然后使用
      拉取推送的方式"; D 盘 clone 归 GitHub Desktop 管 (用户可在 GUI 里看到历史),
      E 盘 repo 保持无 remote 纯主线, 两边职责清晰。
43. **v21.0 摇杆三区奔跑 + 1×双击失效修复 (2026-09-11 凌晨, 用户提出方案并实测定案双击根因)**:
    - **用户设计 (原话提炼)**: "把摇杆分成三个区——死区、轻推区、重推区。进入轻推区时触发
      一次方向键, 进入重推区时模拟松开再按下一次" + "只适用于勾选【奔跑】后, 避免和现有
      设定冲突"。另实测发现: 1×双击在 DNF 奔跑无效 = "游戏里按两下方向键是有间隔的,
      瞬间两次方向无效"。
    - **实现 (全 gate 在 `run_enabled`, 不勾选 = 逐字节旧行为)**:
      * **数据**: KeyMapping + `run_enabled`(default false) / `run_threshold`(default 80,
        clamp 50-95); serde 纯序列化自动落盘。57+3 处测试夹具批量补字段。
      * **state**: InputMappingInfo 透传; **互斥压制** = 勾奔跑时 turbo_enabled/double_tap_enabled
        构建期强制 false (奔跑语义=按住+补敲, 与连发节奏/首按双击冲突);
        `InputEvent::RunTap(device)` 新事件变体。
      * **xinput (三区状态机)**: `check_analog_sticks_fast` 增加幅度输出表 `axis_mag[8]`
        (i32 中转防 i16::MIN 取负溢出); XInputDeviceState + `stick_zones[8]`(0死/1轻/2重) +
        `run_thr[8]`(阈值绝对值缓存, 与 combo_masks 同生命周期: 空时按映射表重建/配置重载
        清零) + `run_tap_last[8]`(200ms 冷却); `detect_run_taps` 每帧跑 (幅度变化不改变
        active 集合), zone 带迟滞 (重推退出线 = 阈值×7/8), 轻推→重推跳变派发 RunTap。
      * **keyboard (RunTap 处理)**: 补足首击时长(≥80ms, 快速甩杆时轻推区停留太短游戏认
        不出第一击) → simulate_release → 停 double_tap_gap_ms → simulate_press 按住。
        device_states 缓存 tuple 扩第 6 元素 run_gap; 背压合并时 RunTap 降级 Pressed
        (极端积压下丢一次补敲可接受)。
      * **★1×双击失效修复**: 双击模拟首击从 event_duration(默认 5ms) 改为常量
        `DOUBLE_TAP_FIRST_TAP_MS=80` —— 5ms 短敲游戏不计数是失效根因 (用户实测定案)。
        间隔仍用 double_tap_gap_ms。
    - **UI 三处**: ① 连发页编辑面板新增【奔跑】行 (勾选 + 重推阈值 50-95% + 二次敲击间隔
      20-200ms, 间隔与 1×双击共用 double_tap_gap_ms); ② 设置弹窗映射行 1×双击旁新增
      🏃奔跑开关按钮 (同款样式, 阈值指引去编辑面板); ③ 手柄快捷捕获确认条新增 🏃奔跑
      勾选 (Pending 结构 + run 字段, 应用回填 run_enabled)。
    - **测试抓到真 bug**: 区状态机单测暴露 `thr*7/8` 在 i16 上溢出回绕成负数 → 迟滞线
      恒满足 = 重推区永远退不出来 (一次触发后再也跑不了第二次); 修为 i32 中转。
      新增 3 个 zone 测试 (无映射两态退化/轻推→重推→迟滞带→退回→再武装/回死区);
      **549/0 全绿**。
    - **验证**: 编译 0 error; 离屏截图 `work/_uicheck/run_ui.png` (编辑面板奔跑行:
      勾选+80%+50ms 渲染正常); 构建副本 [SHOT-RUN] 注入编辑态截图, sync 覆盖即清
      (grep=0 已验证)。
    - exe 已交付 (v21.0, md5 0e4b917a...)。
    - **用户待实测**: ① 摇杆映射编辑面板勾【奔跑】→ 轻推走路/推过 80% 起跑;
      ② 觉得误触 → 调高重推阈值; 跑不起来 → 调高二次敲击间隔或调低阈值;
      ③ 1×双击 (键盘/手柄键双击跑) 现在应有效 (首击 80ms);
      ④ D-pad (十字键) 映射不走三区 (无幅度概念), 勾奔跑无效果属预期。
    - **遗留**: Raw Input 手柄 (GAMEPAD_20BC_*) 的摇杆走 generic 按钮通道, 无轴值幅度,
      三区奔跑暂不覆盖 (XInput 045E 手柄完整支持); 需要时在 rawinput.rs 做同款检测。
    - **★v21.1 重推阈值再检测 (同日, 用户 DNF 实机测出判定规则)**: 用户实测
      "按住方向键走路时, 把摇杆推到重推尽头角色仍是走路; 必须松开摇杆再一次性重推
      才能跑" —— 即 DNF 双击判定不把"一直按住"算敲击序列, v21.0 单敲模式
      (松开→按下) 只产生一次敲击 → 构不成双击。新增 `run_recheck`(serde default
      **true**): 重推时模拟**完整双击序列** 松开→敲(80ms)→松开→再按住; 关 = 退回
      v21.0 单敲 (双击判定宽松的游戏用)。实现: keyboard RunTap 分支按 run_recheck
      分两路 (双敲路径无需首击补足 —— 长按在松开时即被游戏重置), tuple 扩第 7 元素;
      编辑面板奔跑行加【再检测】勾选; roundtrip 夹具取非默认 (false) 覆盖序列化。
      549/0; 离屏截图 `work/_uicheck/recheck_ui.png` (奔跑行四控件齐全)。
      exe 已交付 (v21.1, md5 679fd07a...)。
    - **★v21.2 双敲节奏优化 (同日, 用户实测"再检测瞬间停止, 视觉顿挫不好")**:
      原序列 = 松开 → 停间隔 → 敲1(80ms) → 停间隔 → 敲2, 松开后的前置空窗让角色
      先站一拍。改为 **松开后立即接敲1** (无空窗, 角色继续走 80ms), 「二次敲击间隔」
      只用在 走→跑 切换点 (敲1→敲2) —— 视觉 = 走→走→轻微一顿(可调)→跑。
      hover 文案同步 ("视觉顿挫感明显 → 调小")。549/0; exe 已交付 (v21.2, md5 a0b7734c...)。
    - **★v21.3 急推判定 (用户功能澄清, 同日)**: 用户明确 "不是语义优化而是功能优化:
      轻推区缓慢推进 = 一直走路; 缓慢推进中**突然瞬间推到重推区**才进奔跑; 首要判定
      那个瞬间"。原实现只要越线就触发 → 缓推走深会误触发奔跑。实现:
      * XInputDeviceState + 轴值历史环形缓冲 (`axis_hist[32][8]` + 时间戳 + len);
        每帧先判定后压入 (判定用历史不含当前帧)。
      * 越线帧 (zone 1→2, 或 0→2 一帧跨两区) 且冷却过 → 回看 `run_gap_ms` (即
        「二次敲击间隔」) 窗口前的轴值 v_old → `is_sudden_surge(v, v_old, thr)` =
        窗口内推进量 ≥ (重推阈值-死区)/2 → 才派发 RunTap; 缓推过线只进区保持走路。
      * `run_gap_ms[8]` 缓存随 run_thr 同生命周期重建/清零; 「二次敲击间隔」由此
        **双重作用**: 双击序列间隔 + 急推判定窗口 (UI hover 已注明)。
      * 测试 8 个: is_sudden_surge 边界 (含整数取整的 ±1 断言) / 缓推过线零派发 /
        急推派发 (mock EventDispatcher 记录事件断言 button_ids) / 无映射方向零派发;
        **测试时序坑**: zone 从 0 起步时第一帧只到 1 (下一帧才判定 1→2), 用例须模拟
        两帧; 历史帧距要贴近真实轮询 (~8ms), 稀疏帧会高估窗口推进量。
      * 557/0; exe 已交付 (v21.3, md5 a4109012...)。
      * **实现教训 (重犯 HANDOFF 五节老坑)**: 本轮又用 python 脚本改 turbo_page 的
        hover 文案, 多行字符串转义写坏引号导致 11 个编译错 —— 文案/代码改动一律
        直接 Edit, 只有成批同模式的机械插入才用脚本 (且必须编译验证)。

    - **★首次执行实绩 (09-10 深夜, 流程已验证)**: 口令触发 → E 盘先补 CHANGELOG
      v20.8-v20.9.1 中文段 (主线 commit 3d58379) → python 按 ls-files 同步 105 文件
      到 D 盘 + 删 1 个多余 .bak → D 盘 commit `4b1c556` → `pull --rebase` (远程无新
      提交, no-op) → `push` 成功 (661987d..4b1c556)。**实测注意事项**:
      ① Program Files 下 git-bash python 可正常写入 (无需管理员提权);
      ② push 走 HTTPS 凭据直接成功 (GitHub Desktop 已存的凭据管理器复用, 无交互);
      ③ E 盘的 .github CI 配置与 .gitignore 会随清单一并推上 (D 盘原本没有);
      ④ CHANGELOG 记录写进 E 盘主线再同步, 保持主线唯一事实来源。
    - **第二次上交实绩 (09-11, v21.0-v21.2)**: CHANGELOG 中文段 (b327a9b) → 同步
      105 文件 (0 删除) → D 盘 commit `c1b87c9` (14 文件) → push 成功
      (4b1c556..c1b87c9)。流程稳定复用, 全程无障碍。
    - **第三次上交实绩 (09-11, v21.3-v21.5) + ★网络阻断处置 (重要)**: D 盘 commit
      `0d3f04c` 已就绪 (10 文件, 两盘 105 文件 md5 全等) 但 **push 报 443 超时**
      (DNS 正常解析 20.205.243.166, TCP 443 被阻断 —— 大陆访问 GitHub 的典型波动)。
      **排查路径 = 探测本机代理**: `tasklist | grep -i clash` 找到 Clash Verge 在跑 →
      逐端口探测 (`timeout 2 bash -c "cat < /dev/null > /dev/tcp/127.0.0.1/$p"`,
      常见 7890/7897/10809/1080) → **7897 开放** →
      `git -c http.proxy=http://127.0.0.1:7897 -c https.proxy=http://127.0.0.1:7897 push`
      **成功** (c1b87c9..0d3f04c)。⚠ 用 `-c` 一次性传参, 不改用户全局 git 配置。
      **下次 push 失败先走这套**: ① 探测 7897 (Clash Verge 混合端口) ② 带代理重试
      ③ 仍失败则告知用户开代理/稍后重试 (网络时通时断, 前两次直连均成功)。

44. **v21.4 编辑面板「删除该映射」移位防误触 (2026-09-11, 用户截图反馈"太容易误触")**:
    - **现象/隐患**: 删除按钮原在编辑面板标题行**右上角** —— 而映射列表静态行的
      「编辑」按钮也在行尾右侧, 点击「编辑」展开面板后, 删除按钮几乎落在同一位置,
      连续点击/手快即误删 (且删除不可恢复)。
    - **修复**: 移到**底部操作行最右端** (与「保存修改」「取消」同一行, right_to_left
      推到最右) + 悬停提示"删除这条映射 (不可恢复)"; 标题行只留「编辑映射 #N」。
      用户从三选项中定稿此位置 (底部操作行最右)。
    - **验证 (本次无法目视截图, 改用像素级程序化验证)**: 离屏截图后用 Pillow 扫描
      danger 色 (#E11D48) 像素簇 —— 结果: 唯二红簇 = (y28-36, x1430-1438, 17px,
      窗口关闭按钮) 与 (y556-586, x1304-1414, 2685px = 删除按钮本体, 靠最右 x/w=0.97);
      **编辑面板标题行区域零红色残留** ✓。证据 `work/_uicheck/del_btn_moved.png`。
      ⚠ 教训: 当前会话模型不支持图像输入, Read 截图看不到内容 —— 改用像素扫描/
      颜色簇包围盒做程序化验证 (可靠且可留证), 比"猜图"稳。
    - 557/0 (纯 UI 位置调整, 无逻辑变更); exe 已交付 (v21.4, md5 76e5b4dc...)。

45. **v21.5 奔跑文案改名 + 简易/重推奔跑互斥 (2026-09-11, 用户两条要求)**:
    - **文案改名 (用户定稿)**: 【1×双击】→**【简易奔跑】**(按一次自动补一次敲击, 键盘/
      手柄键均可, 旧"双击跑"语义); 【奔跑】→**【重推奔跑】**(摇杆三区, 重推触发)。
      覆盖: 连发页编辑面板 checkbox / 手柄快捷捕获确认条 checkbox / 设置弹窗按钮
      (开启态 `简易奔跑:开`·`🏃 重推奔跑:开`) / 全部 hover 文案与代码注释 /
      **i18n 四语言** (简中·繁中·英·日 的 DoubleTapOn/OffHover → Easy-run/簡易奔跑/
      簡易ダッシュ)。字段名 (double_tap_enabled / run_enabled) 与配置键**未改**
      (零迁移风险)。
    - **互斥灰掉 (用户要求: "勾选一项时另一项灰掉不允许勾选")**: 三处 UI 全部改用
      egui `add_enabled_ui(!other, …)`:
      ① 连发页编辑面板 (简易奔跑 enabled=!run_enabled; 重推奔跑 enabled=!double_tap);
      ② 手柄快捷捕获确认条 (同款, pending 两开关互斥);
      ③ 设置弹窗两个按钮 (add_enabled_ui(...).inner.clicked())。
      禁用态 hover 说明原因 ("已勾选「重推奔跑」, 两者互斥 —— 取消后可勾选")。
      **双真自愈**: 历史数据若两项同时为 true (旧版本可能存下) —— 编辑面板局部副本
      按"重推奔跑优先"取值 (`double_tap = dtap && !run`) 并回写 config 清除简易奔跑,
      避免两项互相禁用导致 UI 死锁; 确认条应用时同样强制 `dtap && !run`。
      (注: 引擎侧 v21.0 起本就压制, 本次只是 UI 语义对齐。)
    - **验证 (像素级程序化)**: 构建副本 env 注入两场景 (run 勾 / dtap 勾) 离屏截图
      `work/_uicheck/mutex_{run,dtap}.png`; Pillow 采样 —— 【简易奔跑】禁用侧文字
      暗像素均值 (173,176,184)/饱和度 10.5 vs 启用侧 (123,128,138)/15.0 (明显变淡);
      【重推奔跑】禁用后该区**暗色像素 0 个** (复选框近乎消失)。差异条带定位到
      x680-765 (简易奔跑) 与 x360-392 (重推奔跑) 两处 checkbox, 与预期完全一致。
    - 557/0 (纯 UI 行为, 无引擎变更); exe 已交付 (v21.5, md5 1a3f0df2...)。
    - **踩坑 (再次)**: 又尝试用 python 脚本一次改三处 checkbox (含 `add_enabled_ui`
      包裹与 hover 文案), 第三处锚点 `
\` 多行字符串匹配失败 → 脚本整体未落盘
      (好事, 无残留); 改为 Edit 逐处修改一次通过。**结论: 涉及多行字符串/闭包结构的
      改动一律 Edit, 脚本只用于纯词替换 (本轮改名 44 处短词替换用脚本, 安全)。**

46. **v21.6 gilrs 手柄兼容层 — 接入→实测→回退全过程 (2026-09-11, 用户提供 gilrs-master.zip)**:
    - **动机**: 用户"装手柄适配 API, 兼容更多第三方手柄"。gilrs 0.11.2 + gilrs-core 0.6.8
      能力: SDL2 映射库/热插拔/力反馈/电量; 依赖上 windows `>=0.44,<=0.62` 命中项目
      0.62.2 (复用同一份), rustc 1.96 ≥ MSRV 1.84, crates.io 可拉 —— 硬条件全满足。
    - **两后端编译期互斥** (`compile_error!`): `wgi` (WinRT Windows Gaming Input)
      vs `xinput` (winapi + rusty-xinput), 只能二选一。
    - **实测结论 (关键, 决定了回退)**:
      * **WGI 全栈枚举 0 台**: GUI 进程里 gilrs(wgi) count=0; 直接调 WinRT
        `Gamepad::Gamepads()` 与 **`RawGameController::RawGameControllers()` 也都是 0**
        (Raw 是 WGI 专给通用 HID 手柄的类, 带按钮标签/VID:PID —— 它也为 0 说明
        WGI 整条路对本机硬件不可用)。排查: GameInputSvc/XboxGipSvc 原为 Stopped →
        提权启动 Running 后**仍 0** → 非服务问题; 根因 = 本机手柄为**第三方接收器
        模拟的 360 设备** (XnaComposite "支持 Windows 的 XBOX 360 手柄"), WGI 不枚举
        此类; 蓝牙 Xbox Wireless Controller 当时可能休眠。→ **需 GIP 认证的原生手柄
        (Xbox One/Series) WGI 才可见**。
      * **xinput 后端可用但增益有限**: 识别 1 台 (`"Xbox Controller"`, vid:pid=0000:0000,
        mapped=false, ff=true, 17 标准按键 + 4 轴); 无名称/VID:PID/SDL 映射, 且与项目
        现有 xinput.rs 通道**完全重叠** (同为 XInput 设备) → 对"兼容更多第三方手柄"
        几乎无贡献。
      * **代价数据**: 引入 gilrs 使 exe 9,047,552 → 9,378,304 字节 (**+323 KB, +3.7%**)。
      * 诊断方法备忘: console (`cargo test`) 无 COM 初始化, WGI 诊断必须看 **GUI 进程**
        (用"probe 结果落盘 + GUI 截图流程"取真实数据); WinRT `Gamepad` 无 DisplayName
        (那是 RawGameController 的属性); `windows::Win32::System::Com` 特性项目未启用。
    - **回退**: `git revert 8f94592` → 提交 `9f119b5`; 移除 gilrs 依赖 + gamepad_probe.rs
      + 设备管理弹窗识别区块; **源码树经 `git diff e7a4e3f --stat` 验证为空** (与 v21.5
      完全一致); 557/0; exe 重新交付 (行为 = v21.5, md5 83b3132a); 双包已刷新。
      环境还原: 排查中启动的 GameInputSvc/XboxGipSvc 已提权停止 (回到 Stopped)。
    - **无损性结论 (回答用户提问)**: 代码语义**无损** — v21.6 是"纯新增只读模块",
      未触碰 xinput/rawinput/state/keyboard/vibration 任何路径, 双通道逐字节不变;
      代价是 **exe +323KB** 与一次系统服务启停 (已还原), 无功能副作用。
    - **保留价值**: 若用户日后入手 GIP 认证手柄 → 值得切 `wgi` 后端重验 (届时名称/
      VID:PID/电量/SDL 映射全开); gilrs 接入代码在历史提交 8f94592 中可随时 cherry-pick。

47. **★第三方手柄兼容方案研究 (2026-09-11, 用户要求"发挥能力找更好的方案, 先提出"; 未实现)**:
    - **现状盘点 (为什么第三方手柄不好用)**:
      * 通道1 `xinput.rs`: 覆盖 XInput 兼容手柄 (Xbox 系 + 国产手柄的 XInput 模式),
        有标准按键/轴/震动 —— **仅限于 XInput 模式**。
      * 通道2 `rawinput.rs`: Raw Input 能拿到**任意 HID 手柄的原始报文** (用户配置里
        `GAMEPAD_20BC_5158_DEV..._B25996.57944` 即此类), 但: ① button_id 是原始 HID 码
        **无语义** (不知道哪个是 A/B/X/Y/LB/RB); ② **不解析摇杆轴** (三区奔跑 v21.0
        只对 XInput 摇杆生效); ③ 用户必须**逐个按键手动捕获**才能建映射。
      * WGI/gilrs 路线已实测不可用 (第 46 条)。
    - **方案 A (推荐) — HID 报告描述符解析 + 通用布局约定 (自主实现, 零新依赖)**:
      * 原理: Windows 自带 `hid.dll` 的 HidP_* API 可**通用地**解析任意 HID 手柄的报告
        描述符: `HidP_GetCaps` (按钮/值数量、报告长度) / `HidP_GetButtonCaps` (按钮
        UsagePage=0x09 Button, UsageMin..Max = 按键号) / `HidP_GetValueCaps` (轴:
        UsagePage=0x01 Generic Desktop, Usage X=0x30/Y=0x31/Z=0x32/Rx=0x33/Ry=0x34/
        Rz=0x35/Hat=0x39, 含 LogicalMin/Max 范围) / `HidP_GetUsageValue` /
        `HidP_GetButtons` 从报文取值。
      * 布局约定 (DirectInput/Windows 游戏手柄通用惯例, 绝大多数 HID 手柄遵循):
        Button1=A(下位) 2=B(右) 3=X(左) 4=Y(上); 5=LB 6=RB 7=LT 8=RT;
        9=Back 10=Start 11=L3 12=R3; 轴 X/Y=左摇杆 Rx/Ry=右摇杆 Z/Rz=扳机 Hat=十字键。
      * 落地路径 (与现有架构融合, 不新增输入通道):
        ① `rawinput.rs` 对已识别的 HID 手柄调用 HidP_* 解析描述符 → 得到结构化
           "设备能力" (按钮位图布局 + 各轴 usage/范围);
        ② 设备的每个原始 button_id → 映射为 **逻辑序号** → 按约定给出标准布局名;
        ③ UI: 现有"按键捕获"旁新增「**按标准布局自动填充**」——选设备 → 一键生成
           A/B/X/Y/LB/RB/LT/RT/Back/Start/L3/R3/十字键 的完整映射, 用户只需微调;
        ④ 轴解析接入 → **第三方手柄也能用三区奔跑** (把 v21.0 的 zone 状态机从
           xinput.rs 抽为共用, 供 HID 轴复用);
        ⑤ 描述符解析是纯函数 → 可单测 (喂样本描述符字节, 断言按钮/轴布局)。
      * 优点: 覆盖**任意遵循 HID 约定的第三方手柄**; 不依赖 WGI/GIP/厂商驱动/第三方库;
        与现有 RawInput 通道天然同源 (无需三路去重); 可测试、可离线、可预测。
      * 风险/成本: 描述符解析边界较多 (Report ID 前缀/多 report/协议差异/Hat switch
        中性值) —— 需稳扎稳打 + 单测; 少数手柄不遵循约定 → **保留手动捕获作为兜底**
        (现有能力不回退)。工作量估: 3 轮交付 (①解析+能力展示 ②一键标准布局 ③轴+奔跑)。
    - **方案 B (方案 A 的补充) — 内置 SDL 映射数据库**:
      * 嵌入 SDL 社区维护的 `gamecontrollerdb.txt` (数千条 GUID→布局映射), 按
        VID:PID + 设备名匹配; 命中时优先于方案 A 的通用约定 (修正非标准手柄)。
      * 价值: 覆盖"不遵循通用约定"的手柄; 成本: 数据库体积 (~100-200KB)、GUID 生成
        规则 (SDL 自定义) 需简化实现、数据维护。**建议在 A 落地后再评估是否值得**。
    - **方案 C (条件性可选) — 重新评估 gilrs/WGI**: 仅当用户使用 GIP 认证手柄
      (Xbox One/Series 原生) 时 WGI 才可见; 届时切 `wgi` 后端可拿到名称/VID:PID/
      电量/SDL 映射, 且 `RawGameController` 还带**按钮标签** API。作为"未来选项",
      不是当前主线。
    - **不推荐路线**: DirectInput (dinput8) —— 遗留 API、与 HID 同源 (会重复识别)、
      语义并不比 HID 描述符更强; 独立 HID 库 (hidapi/sdl2 crate) —— 引入依赖却仍需
      自己做布局约定, 收益同方案 A 却多一层依赖。
    - **推荐**: **方案 A 为主线 (自主、覆盖最广), 视需要叠加方案 B 的特殊手柄表;
      方案 C 留给未来换手柄的场景**。等用户拍板后按 3 轮节奏实施 (每轮可独立验收)。

48. **★v21.7 用户两项要求落地 (2026-09-11 夜, 597 测试全绿) —— 预设切换键修复/手柄化 + 方案A 一/二轮**:

    **A. 预设「切换键」输入框无法输入任何键位 (用户截图反馈, 根因已定位并修复)**
    - **根因 (确定)**: `gui/theme.rs::text_input` 用 `TextEdit::id_salt(id)` 注册控件,
      egui 实际 id = `ui.make_persistent_id(id)` (随所在 Ui 层级/子 Ui 变化), 与调用方传入的
      `Id::new("preset_switch_key_input")` **不相等** → 调用方
      `ui.memory(|m| m.has_focus(input_id))` 恒为 **false** → 该输入框的"未聚焦时回显预设值"
      逻辑每帧执行 → 用户刚敲入的字符立刻被重置回原值, 表现为"完全无法输入任何键位"。
      (其他输入框无此回显逻辑, 所以只有切换键中招。)
    - **修复**: `theme.rs::text_input` 改 `.id(id)` (绝对 id, 兑现原文档契约)。
      四个调用点 id 唯一且互斥页面渲染 (完整/经典/极简三选一), 无 id 冲突。
    - **验证 (红→绿闭环)**: 新增 `gui/theme.rs` 离屏测试
      `text_input_uses_absolute_id_so_focus_query_works` —— 用 `egui::Context` 跑两帧,
      `request_focus(id)` 后断言 `has_focus(id)`; **把实现临时改回 `id_salt` 该测试失败**
      (已实测), 改回 `.id()` 通过。

    **B. 切换键支持手柄按键 (用户要求)**
    - 新增「🎮 捕获」按钮 (连发页预设管理切换键行): 点击后按**键盘任意键或手柄任意键**
      即自动填入 (键盘走松开判定, 手柄走 RawInput/XInput 捕获通道), Esc 取消; 捕获即尝试保存。
    - 校验放宽: 由"仅键盘 `parse_switch_key`"改为 `AppState::is_valid_input_name`
      (键盘/手柄组合/原始 HID 设备名/鼠标键均可)。
    - 运行时检测: **键盘**切换键仍由 GUI `GetAsyncKeyState` 轮询; **手柄**切换键由输入线程
      全速检测 —— `AppState::set_preset_switch_bindings` 在配置变化时接收绑定表
      (签名比对, 仅变化时写), XInput (`handle_normal_mode_xinput`) 与 RawInput
      (`process_hid_input_fast`) 各自做按压边缘检测, 命中经 `pending_preset_switches` 队列
      回到 UI 线程执行真正的切换 (落盘+热重载只能在 UI 线程)。

    **C. 切换键与连发/组合键映射的冲突 —— 用户提问"有没有办法解决" → 以构造根治**
    - **保存时硬校验** (`find_preset_switch_conflict_in`, 纯函数+8 单测): 切换键不得与
      **任何预设的任何映射触发键** ①完全相同 或 ②构成 `+` 组合键的任一组件
      (例: 映射 `CTRL+F6` 与切换键 `F6` 亦冲突; 手柄映射 `GAMEPAD_x_A+B` 与
      `GAMEPAD_x_A` 亦冲突)。带连发/组合性质的映射给出明确红字说明。
      另有既有校验: 不与其他预设切换键重复、不与「连发切换键」重复。
    - **运行时优先**: RawInput 手柄路径里, 命中切换键的按键会从映射派发中剔除 (切换键优先),
      即使将来放开校验也不会双触发。因保存已禁止冲突, 这条是防御性兜底。
    - **理由 (回答用户)**: 切换键与连发/组合键同键在语义上必然二义 (按一下到底切预设还是
      发技能?), 靠运行时仲裁会留下"按键粘滞/注入键悬空"风险; 因此在**保存期禁止**这种绑定,
      是最稳的解法。

    **D. 方案A 第 1 轮 —— HID 报告描述符纯解析器 (`src/hid_layout.rs`, 零新依赖)**
    - 纯函数 `parse_report_descriptor(&[u8]) -> HidLayout`: 解析 HID Item 流
      (Main/Global/Local, Push/Pop, Report ID, UsageMin/Max, Logical Min/Max, Constant 填充,
      Hat switch), 输出按钮 (usage + 位偏移) 与轴 (usage + 位偏移/位宽/逻辑量程)。
    - 通用布局约定 `standard_button_name`: 1=A 2=B 3=X 4=Y 5=LB 6=RB 7=LT 8=RT
      9=Back 10=Start 11=L3 12=R3 13=Guide; 轴 X/Y=左摇杆 Rx/Ry=右摇杆 Z/Rz=扳机 Hat=十字键。
    - 9 个单测: 标准手柄/Report ID 偏移/Hat+Z 轴/Push-Pop/编码往返等。
    - **保留价值**: 离线可测的技术储备; 对"不遵循通用约定"或需 bit 级精度的设备仍可用。

    **E. ★方案A 第 2 轮 —— 第三方手柄「一键标准布局」(已在真机验证解析可用)**
    - **⚠ 路线改道 (本轮最重要的实测结论)**: 计划中的
      `IOCTL_HID_GET_REPORT_DESCRIPTOR` 在本机目标手柄 **20BC:5159 (A1 手柄) 上不可用** ——
      CreateFile 成功但 `DeviceIoControl` 恒返回 `ERROR_INVALID_FUNCTION(1)`
      (HID_CTL_CODE(0)/(1) 与 GENERIC_READ/access=0 两种权限都试过, 均失败)。
      → 无法拿到描述符字节, 无法自己算 bit 偏移。
    - **替代路线 (已实测可行)**: Windows 自带 `HidP_*` 语义 API ——
      `GetRawInputDeviceInfoW(hDevice, RIDI_PREPARSEDDATA, ...)` 拿到 preparsed 数据拷贝
      (无需 CreateFile/保持句柄), 再 `HidP_GetCaps` / `HidP_GetButtonCaps` /
      `HidP_GetValueCaps` 得到按钮 usage 列表与轴量程; 运行时用 `HidP_GetUsages` 直接从
      每帧原始报文读出"当前按下的按钮 usage"(语义), 由 Windows 负责处理 Report ID/bit 打包。
    - **真机实测结果** (cargo test smoke, --nocapture): 20BC:5159 解析为
      **10 按钮 = A/B/X/Y/LB/RB/LT/RT/Back/Start**,
      **6 轴 = 左摇杆 X/Y · 右摇杆 X/Y · 扳机·Z · 十字键**, 报文 15 字节。
    - **落地**:
      * 触发键名 `GAMEPAD_<VID>_<PID>_<SER|DEV%08X>_H<usage>` (语义按键);
        轴方向预留 `..._A<usage><L|R|U|D>`。button_id 用标记位区分命名空间
        (语义按键 `0x4000_0000|usage`, 语义轴 `0x2000_0000|(usage<<8)|dir`), 与
        bit-hash (任意 32 位)/字节级 (`0x8000_0000|x`) 互不重叠 →
        **两套映射可共存, 各匹配各的事件, 不双触发**。
      * `state.rs::parse_device_with_handle` / `InputDevice::Display` 已支持新后缀
        (往返无损, 有单测)。
      * RawInput 热路径 `dispatch_semantic_inputs`: 仅当配置里存在语义触发键时才启用
        (`AppState::has_semantic_hid_mappings`, 否则零开销); 每设备缓存 preparsed 数据;
        `HidP_GetUsages` 返回的所有按键与上一帧求差 → 派发 Pressed/Released(GenericDevice)。
      * **卡键防线 (重要)**: 全松开时 `HidP_GetUsages` 返回 `HIDP_STATUS_USAGE_NOT_FOUND`
        (0xC0110004) —— 这是"空集"不是错误, 必须按空集处理; 若当错误提前 return,
        `last_usages` 永不更新 → 注入键永久悬空。
    - **UI** (手柄映射页底部新卡「第三方手柄 · 一键标准布局」): 列出原始 HID 手柄
      (每 3s 自动刷新/可手动刷新) → 显示能力 (按钮数/轴/报文/含左摇杆) →
      「⚡ 一键生成标准布局映射」把标准按键 (触发端) 追加进当前映射列表 (目标键留空,
      引擎侧对空目标映射安全跳过), 用户只需填目标键。
    - **测试**: 597 全绿 (基线 557 + 40); 新增含"生成的名字必须能被 input_name_to_device
      解析回同一 button_id"(否则映射永不可命中) 的关键单测。

    **F. ⛔ 第 3 轮未完成「第三方手柄摇杆轴接入三区奔跑」**:
    - 已就位 (本轮预留): 轴方向命名 `..._A<usage><L|R|U|D>`、编码/解码
      (`semantic_axis_position` / `semantic_axis_decode`)、名称解析与 Display 往返、单测。
    - 待做 (下一会话, 有真机可验):
      ① RawInput 侧按描述符/`HidP_GetValueCaps` 的轴量程从报文解出左摇杆 X/Y 归一到 i16;
      ② 复用/复制 xinput.rs `detect_run_taps` 的 zone+急推状态机 (建议抽为纯函数共享并单测);
      ③ 生成 4/8 个轴方向映射 (run_enabled=true) 并 dispatch Pressed/Released/RunTap;
      ④ 与 `KeyboardWorker` 的 RunTap 路径对接 (device_states 需先有 Pressed 才有 run_gap)。
    - 注意: 摇杆 Y 轴正负方向 (HID 惯例 positive=下) 与个别手柄反向需真机确认;
      现有 `SKIP_BYTES=5` 只在 bit-hash 通道相关, 语义通道不受其影响。

49. **★v21.7c 用户第二轮反馈落地 (2026-09-11 深夜, 619 测试全绿) —— 切换键构建器 + 手柄实时识别**:

    **A. 预设「切换键」改为键位构建器 (用户: 能输汉字 / 捕获只能一个键 / 想追加组合)**
    - **只捕获不手输**: 移除该行的文本输入框 (`preset_key_input` → `preset_key_parts: Vec<String>`)。
      从根上禁止汉字/非法内容输入 (theme.rs 的 text_input 绝对 id 修复仍保留, 它服务于其他输入框)。
    - **键位标签**: 每个键一个标签 (点 `×` 单独删除); 「🎮 捕获」点一次捕获一个键并**追加**,
      可连续捕获组成组合键 (先 CTRL 再 F6 → `CTRL+F6`); 同名去重; 另有「⌫ 删除末键」「清除」。
    - **正/反分解 (纯函数+单测)**: `compact_switch_key_parts` / `decombo_switch_key` ——
      同一手柄多键合并为 `GAMEPAD_<VID>_A+B`; 修饰键 (CTRL/SHIFT/ALT) 保存时自动前置;
      往返无损且结果必过解析器 (有测试锁定)。
    - **新增校验**: ①组合键不能只有修饰键 (CTRL+SHIFT 永远触发不了, 拦下);
      ②手柄多个按键暂不支持合成一个切换键 (语义键是一次一个, 明确提示)。
    - 说明: 语义 HID 手柄键 (…_H1) 之间的组合暂不支持 (设备模型是单键 GenericDevice);
      XInput 手柄组合 (GAMEPAD_045E_A+B) 与键盘组合均正常。

    **B. 「第三方手柄 · 一键标准布局」→ 重做为「第三方手柄 · 实时识别」(用户: 原方案鸡肋)**
    - 用户期望的是: **读取手柄 → 按实体键 SVG 对应键位实时亮起 → 只填目标键**, 而不是自动生成映射。
    - **实时亮起链路**: RawInput 语义通道每帧发布 `LiveHidState { vid,pid, buttons位图, dpad, ls, rs }`
      (`AppState::publish_live_hid`, 仅当该设备是 GUI 选中的识别对象); GUI `slot_is_live(slot_id, live)`
      判定 (纯函数+单测), SVG 该槽位画白环+高亮填充。
      * 按钮 (A/B/X/Y/LB/RB/LT/RT/Back/Start/L3/R3) → `HidP_GetUsages` usage 位图
      * 十字键 → `HidP_GetUsageValue(Hat=0x39)` 1..8 → 四方向 (含斜向同时亮)
      * 左右摇杆 → 与**空闲基线**的原始值偏移判定 (30% 死区), 不依赖轴的符号/量程约定
        (基线来自 rawinput 已存的 baseline_data; 这样正负方向/量程都无需猜)
    - **方向键也能设目标键并生效**: 方向位变化 → `axis_dir_transitions` → 语义轴事件
      (`semantic_axis_position(usage,dir)`, 触发名 `..._A<usage><L|R|U|D>`) → 与按钮同一派发通道。
    - **开始识别**: 「🎮 开始识别 (读取该手柄)」→ 显示识别到的标准键位清单 + 自动把**空槽位**绑定到
      本手柄 (触发键=语义名, 目标键留空); 已绑别的手柄且设过目标键的槽位**不覆盖** (计入 skipped 提示)。
      「■ 停止识别」关闭。若按键无反应, 提示先在设备管理里激活该手柄 (需要空闲基线)。
    - **仍未做**: 三区奔跑 (摇杆轻推/重推双击) —— 即第 48 条 F 的 Round 3; 方向映射已可用但无奔跑语义。

    **C. 交付**: exe md5 **7aad3e8b1003ccd85aeda91c9dff6c50** (9,140,736 字节);
    两包已刷新; 619 测试全绿。⚠ 交付时用户正在运行旧版, 已 taskkill 替换 (用户需重新启动)。

50. **★v21.7d 手柄映射页 UX 彻底优化 (2026-09-11 深夜, 629 测试全绿, 用户睡眠中委托)**:
    用户原话: 手柄 SVG 界面还有"很多很多毛病", 要求彻底优化操作流程让新手第一次就能上手 +
    5 条具体反馈。逐条落地如下。

    **1)「已配置的按键」卡片被撑得极高 (图一) —— 根因是徽章逐字换行**
    - 根因: `theme::badge` / `badge_clickable` 用 `ui.label` 渲染, 在 `horizontal_wrapped`
      行尾剩余宽度不足时**逐字换行** (「右摇杆·左」竖成一列), 卡片高度暴涨。
    - 修复: 两处改 `egui::Label::new(...).wrap_mode(egui::TextWrapMode::Extend)` 一律不换行。
      全局生效 (所有徽章), 是本次"卡片过大"的真正原因。
    - 另: 总览只列**已设目标键**的槽位 (真正生效的映射), 未设目标的用一行提示带过
      (避免识别后 22 个空条目把卡片塞满)。

    **2) 组合键重复按键 / 顺序不规范 (用户反复澄清: 允许捕获重复键, 但映射必须按 GUI 顺序)**
    - 新增纯函数 (util.rs): `key_combo_parts` / `compact_key_combo` / `normalize_combo_parts`
      / `normalize_key_combo` —— **忽略大小写去重 + 规范排序**:
      修饰键(CTRL/SHIFT/ALT/WIN) → 上/下/左/右 → 手柄语义按键(按 usage) →
      手柄语义轴方向(按 usage+上下左右) → XInput 按键 → 其余按键(按名)。
    - 应用点: 编辑映射的**触发键捕获**、`KeyMapping::add_target_key` (目标键)、
      手柄槽位 `set_slot_trigger`、预设切换键保存。
    - 效果: `上+上+空格 → 上+空格`; `下+上+空格 → 上+下+空格`; `F6+CTRL → CTRL+F6`。
    - 注意: `compact_key_combo` **保持输入顺序**(利于规范序传递), 排序职责在
      `normalize_combo_parts`; 有幂等/边界单测锁定。

    **3) 槽位面板精简 + 专注捕获态 (点 3/4/5)**
    - 删除「② 捕获目标按键 (键盘/鼠标)」; 「① 捕获手柄触发键」→ **「校对手柄键位」**。
    - 新增「编辑映射…」按钮: 一键跳到连发页内联编辑面板 (目标键/连发/奔跑都在那里)。
      槽位无映射时**按需创建**, 且若正在识别第三方手柄, 触发键自动取**语义名**
      (`semantic_trigger_for_slot`), 保证映射真的命中; 否则用当前/默认触发键。
    - 「校对手柄键位」改**累计式**: 连续按键拼组合键, 显示已捕获标签 (点 × 移除),
      行尾「⌫/清除」; 捕获期间**隐去面板其余内容**(`is_capturing_trigger` 分支直接 return),
      只留"已捕获 + 完成/取消" —— 满足"原本的捕获界面要隐去, 避免影响判断"。
    - 识别态下按手柄键 → `newly_pressed_slot(prev, now)` 自动选中该槽位; 若还没设目标键
      则**直接打开它的映射编辑面板**(按下即进入设置)。已设过目标键的不跳转, 避免频繁跳页。
    - 「开始识别」不再批量建空映射 (旧 `bind_pad_slots` 已删): 只开启实时识别; 映射按需创建。

    **4) 交付**: exe md5 **fbdac86a051cb3928dcb275dbd1ca32d** (9,160,192 字节); 两包已刷新;
    629 测试全绿 (基线 557 + 72)。⚠ 交付时用户正在运行旧版, 已 taskkill 替换。

    **5) 踩坑记录 (重要)**: 两次用 Python `src.index(a)..src.index(b)` 按"起始锚点..下一个锚点"
    删函数, 因两锚点之间还夹着别的函数而**误删大段代码** (文件从 1686 行掉到 774 行),
    两次都靠 `/e/Sorahk-build/src/` 里上一次同步的副本恢复。**教训: 删函数必须用
    函数自身的起止特征 (签名行 → 其后第一个 `    }`) 或 Read+Edit, 不要用"下一个函数锚点"**。

51. **★v21.8 以"纯小白+手柄玩家"视角重做交互 (2026-09-11 深夜, 629 测试全绿)**:
    用户要求: 把自己当成纯小白+手柄玩家, 重新设计交互逻辑; 参考 ui-ux-pro-max 技能。
    已加载该技能并查询其 UX 规则库 (onboarding/空状态/删除确认/错误就近/不换行徽章等)。

    **核心洞察 (设计前提)**: 新手心智 = **"手柄上的某个键 → 键盘上的某个键"**, 两步就该完成。
    其余概念 (触发键/目标键/连发/重推/RAW HID/usage) 对新手全是噪音, 必须隐藏或翻译成人话。

    **A. 两步流 (最大改动)**
    - 点手柄图上的键 (或识别态下按手柄键) 且该键**还没设键盘键** → **自动进入"按键盘"捕获态**
      并**留在本页** (v21.7d 是跳去连发页编辑面板, 体验割裂; 现改为原地完成)。
    - 按下键盘键 → **立即生效** (不再走"待确认"条) + 顶部轻提示 "已设置: 十字键·上 → Q" (4s 淡出)。
    - 兜底: 正在等键盘键时用户又按了手柄键 → 视为"改选这个键", 自动取消并改选新键
      (否则用户会觉得"按了手柄没反应")。点已设好的键只选中、不触发捕获。

    **B. 文案全面去术语 (新手可读)**
    - 顶部新增可关闭引导条: "怎么用: 两步设好一个键 — ① 点左边手柄图上的按键 (或直接按手柄上的键)
      → ② 按键盘上你想让它代替的键。第三方手柄请先点下面「识别我的手柄」。"
    - 槽位面板新增**一句话结论** (最大字号): "十字键·上 键 → 键盘 Q" (未设则橙色"还没设键盘键")。
    - 「触发键」→**「手柄按键」**; 「目标键」→**「键盘按键」**; 「连发/简易奔跑/重推奔跑」收进
      「更多设置 (连发 / 奔跑)…」按钮 (渐进披露); 主按钮变为
      **「① 按键盘键 (设置要代替的键)」** + 「校对手柄键位」。
    - 捕获等键盘键时, 面板只剩一句 "② 现在按键盘上你想让它代替的那个键" + 取消, 其余按钮隐去。
    - 识别卡改名**「识别我的手柄」** (提示: 第三方手柄先点这里; 官方 Xbox 手柄可跳过)。
    - 总览卡改名**「我设好的映射」**, 每条写成 **「十字键·上 → Q」** (原来只有键名+数字, 看不懂)。

    **C. 安全与规范 (来自技能规则库)**
    - **删除映射改为二次确认** (第一次点变红字"⚠ 再点一次确认删除", 旁边出现"取消");
      原来一键即删且不可恢复, 违反"不可逆操作先确认"。
    - 空状态文案全部改为**给下一步动作** ("还没有可用的映射 — 点左边手柄图上的按键, 再按键盘上
      要代替的键, 两步即可")。
    - 识别卡上移到"我设好的映射"之前 (第三方手柄必须先识别, 位置对应流程顺序)。

    **D. 已知限制**
    - 连发默认仍为开 (历史行为); 面板上不直接暴露, 需进「更多设置」改。若用户反馈"技能被连发刷",
      可考虑给"技能键建议关连发"的提示 (未做)。
    - 离屏截图本次无法验证: **会话处于锁屏状态, 窗口不参与桌面合成**, PrintWindow 恒空白
      (前几轮能截到是因用户在使用电脑)。已改为纯代码+测试校验; 用户醒来后建议实机看一眼。

    **E. 交付**: exe md5 **2571b7b6928badbb47a873aa53daccfa** (9,177,600 字节); 两包已刷新。

52. **★v21.8.1 用户"语义过于复杂"再简化 (2026-09-11 深夜, 629 测试全绿)**:
    用户反馈"语义和功能过于复杂", 4 条明确要求, 全部照做:

    1. **删掉槽位面板的「改成别的键」按钮** (手柄按键那一行右端的快捷按钮) —— 少一个入口。
    2. **「校对手柄键位」只允许一个手柄键**: 取消累计式组合键捕获 (之前的"已捕获标签+完成"
       整块 UI 已删)。按下第一个手柄键即完成并落盘 + 轻提示 "已校准: 十字键·上 键"。
       理由 (用户): 校对的目的是确认"这个槽位是哪个键", 组合键是给键盘映射用的。
       ⚠ 预设「切换键」的键位构建器仍保留组合键 (那是另一处需求, 用户此前明确要过)。
    3. **「改键盘按键」文案 → 「本键位键盘映射修改」** (主按钮, 进入键盘/鼠标目标捕获)。
    4. **空状态改造成「开始识别手柄」入口**: 原来只有一句"点击左侧手柄上的任意按键开始"
       + ①②③ 说明, 图标是灰色的 (不可点)。现在:
       * 手柄图标改成**可点击** (强调色 + 悬停放大 12% + 手型光标);
       * 图标下方新增描边按钮 **「开始识别手柄」** (同色强调, 一看即知可点);
       * 说明文字改为 "① 点「开始识别手柄」(第三方手柄必须; 官方 Xbox 手柄可跳过)
         ② 按手柄上想用的键 → ③ 按键盘上要它代替的键, 完成; 也可以在左边手柄图上直接点按键";
       * 点击后 = 枚举并开始识别当前选中的第三方手柄 (`start_identify_first_pad`),
         找不到手柄时给出明确提示。

    代码清理: 删除 `gamepad_capture_parts` 字段 / `commit_quick_trigger_capture` /
    `render_slot_empty_state` 内部的旧占位; `cancel_quick_gamepad_capture` 保留并简化。
    **交付**: exe md5 **14739aa207888560aeb8b3c3d1902295** (9,170,432 字节); 两包已刷新。

53. **★v21.9 捕获加"确认" + Esc 可记录 + 去鼠标污染 + 识别卡片移除 (2026-09-11 深夜, 629 测试全绿)**:
    用户 7 条要求, 全部落地:
    1. **捕获后先暂存, 点【确认】才写入**: 新增 `gamepad_pending_capture: Option<(slot_id,is_trigger,键名)>`;
       捕获后捕获态立即结束, 面板显示「已捕获: X」+ **【✓ 确认】/【✕ 取消】**;
       `confirm_gamepad_capture()` 才写 Config.toml + 热重载 + 轻提示。
    2. **不再用 Esc 取消捕获**: 删掉 `handle_quick_gamepad_capture` 里的 Esc 分支 ——
       **Esc 现在与普通键一样可被捕获并记录** (`format_captured_keys` 把 0x1B 记为 "ESCAPE",
       解析器接受)。取消改用面板的【取消】按钮。
       ⚠ 预设「切换键」的捕获仍保留 Esc 取消 (那是另一处交互)。
    3. **不再捕获鼠标** (避免映射污染): 删除 handler 里 LBUTTON/RBUTTON/MBUTTON/XBUTTON 的
       `pointer.button_clicked` 捕获分支。鼠标改由显式菜单。
    4. **点【取消】= 退出识别 + 回初始界面**: `cancel_quick_gamepad_capture()` 现在还会
       `set_live_hid_pad(None)` + `gamepad_selected_slot = None`。
    5. **新增「鼠标映射…」小弹窗** (面板里的小按钮): 明确让用户选 **滚动**(上/下/左/右滚) 或
       **点击**(左/右/中键), 点选即加入该键位映射 (`render_mouse_map_dialog`, 无捕获、无污染)。
    6. **删除「识别我的手柄」卡片**: 空状态的图标按钮已替代其功能 (用户明确要求)。
       `render_raw_hid_standard_layout` 整函数已删; 引导条文案同步改为指向「开始识别手柄」。
       (原卡片里的 刷新/设备列表/能力展示 一并移除; 多手柄暂用首个。)
    7. **轻提示的【知道了】→【退出识别】**: 点击即停止识别并回到初始界面 (同第 4 条语义)。
    **交付**: exe md5 **096d4bb4ac9bb1d123888da58d04af3c** (9,168,896 字节); 两包已刷新。

54. **★交接文件索引 (v21.7–v21.9 全部改动在哪, 给下一位 AI 导航)**:
    本轮 (v21.7→v21.9) 全部改动**未提交** (HEAD 仍是 3f93709)。改动文件与职责如下,
    按需跳读, 不必通读全文。

    **新增**
    - `src/hid_layout.rs` **(新文件, 已 git add 暂存)**: HID 报告描述符**纯解析器**
      (`parse_report_descriptor` / `HidLayout` / `HidButton` / `HidAxis` / `standard_button_name`)
      + 标准布局约定 + **语义编码与命名** (`semantic_button_position/usage`、
      `semantic_axis_position/decode`、`format_semantic_button_name/axis_name`、`device_tag`)
      + `HidAxisKind`。9 个单测 (含描述符字节样本、名称往返)。**零新依赖**。
    - `src/util.rs`: **组合键规范化** `key_combo_parts` / `compact_key_combo` /
      `normalize_combo_parts` / `normalize_key_combo` / `combo_part_rank` (去重 + 规范排序:
      修饰键→上下左右→手柄按键→手柄轴→XInput→其余) + 4 个单测。

    **改动 (按重要性)**
    - `src/rawinput.rs`: **HidP 语义通道** 主战场 ——
      `enumerate_raw_hid_gamepads` (RIDI_PREPARSEDDATA + HidP_*)、`capability_from_preparsed`、
      `axis_specs_from_preparsed`、`build_standard_layout_entries`、`semantic_trigger_for_slot`
      (在 gamepad_mapping)、`RawInputHandler::dispatch_semantic_inputs` (每帧翻译报文→语义按键/轴方向
      + 发布 `LiveHidState`)、纯函数 `stick_dirs_from_delta` / `dpad_bits_from_hat` /
      `axis_dir_transitions`、`SemanticDeviceState` 缓存、预设切换键检测 (GenericDevice)。
      **注意**: `IOCTL_HID_GET_REPORT_DESCRIPTOR` 路线已放弃 (该手柄不支持, 见第 48 条)。
    - `src/state.rs`: `PresetSwitchBinding` + `pending_preset_switches` (手柄切换键→UI 线程);
      `LiveHidState` + `publish_live_hid/live_hid_pad/live_hid_state`; `input_name_to_device` 与
      `InputDevice::Display` 支持 `_H<usage>` / `_A<usage><dir>` 语义后缀;
      `config_has_semantic_mappings` / `has_semantic_hid_mappings` 热路径开关; `is_valid_input_name`。
    - `src/gui/gamepad_mapping.rs`: 手柄页全部新交互 —— `slot_is_live` / `newly_pressed_slot` /
      `slot_standard_usage` / `slot_axis_dir`; `render_gamepad_guide` (引导条+轻提示);
      `render_slot_empty_state` (可点击图标=开始识别); `render_gamepad_slot_panel`
      (待确认条[死代码, 见接手卡] / 确认-取消 / 本键位键盘映射修改 / 校对手柄键位 /
      鼠标映射 / 删除二次确认); `render_gamepad_overview` (我设好的映射);
      `render_mouse_map_dialog`; `auto_arm_target_if_needed` / `start_identify_first_pad` /
      `open_slot_mapping_editor` / `live_pad` / `semantic_trigger_for_slot`。
    - `src/gui/settings_dialog.rs`: `handle_quick_gamepad_capture` (**单次捕获→暂存待确认**,
      无 Esc 取消、无鼠标捕获)、`confirm_gamepad_capture`、`cancel_quick_gamepad_capture`
      (取消=退出识别+回初始界面)、`start_quick_trigger/target_capture` (v21.8 保留 v21.7d 的旧捕获分支
      `QuickGamepadTarget` 仍在用)。
    - `src/gui/turbo_page.rs`: 预设「切换键」**键位构建器** (只捕获不手输; 标签 ×/追加/删除末键;
      `decombo_switch_key`/`compact_switch_key_parts` 委托 util); 冲突校验纯函数
      `find_preset_switch_conflict_in` (+8 单测); 触发键捕获后 `normalize_key_combo`。
    - `src/gui/theme.rs`: `badge`/`badge_clickable` **不换行** (修卡片撑高, 全局);
      `text_input` 改绝对 id (修 has_focus) + 离屏回归测试。
    - `src/gui/main_window.rs`: `handle_preset_switch_keys` (键盘轮询 + 消费手柄切换请求 +
      推送 `sync_preset_switch_bindings`)。
    - `src/xinput.rs`: 预设切换键 (手柄) 边缘检测 + 请求。
    - `src/gui/types.rs` / `src/gui/mod.rs`: `KeyCaptureMode::PresetSwitchKey` + 全部新状态字段。
    - `src/config.rs`: `KeyMapping::add_target_key` 去重 + 规范排序。
    - `src/lib.rs` / `src/main.rs`: 注册 `mod hid_layout`。
    - `Cargo.toml`: **未改动** (曾临时加 Win32_System_IO/Storage_FileSystem, 后因放弃 IOCTL 路线已移除)。

    **验证现状**: 629 测试全绿 (lib 277 + bin 302 + 集成 50); exe md5 096d4bb4…; 两包已刷新。

55. **★v22.0 手柄映射页交互逻辑重构为状态机 (2026-09-11, 641 测试全绿, 用户选定"方案 B")**:
    用户原话: "SVG 手柄界面的交互逻辑漏洞百出, 还是有必要重构一下"; 选定方案 B, 补充要求
    "我个人希望用户可以一步一步来"。本轮把散落的十几个状态字段收敛为一个显式状态机,
    并修掉 4 个结构性漏洞。

    **A. 状态机 (`src/gui/types.rs`)**
    - 新增 `GpFlow`: `Idle` / `Selected{slot}` / `AwaitKb{slot,keys}` / `AwaitPad{slot}` /
      `ConfirmCapture{slot,kind,value}` / `ConfirmDelete{slot}`; `GpCaptureKind::{Trigger,Target}`。
    - 事件 `GpEvent`: `SelectSlot / BeginSetKb / BeginSetPad / KbCaptured / PadCaptured /
      AddAnotherKey / ConfirmCapture / RequestDelete / ConfirmDelete / Cancel / Reset`。
    - **纯函数 `GpFlow::transition(&self, ev) -> GpFlow`** (非法事件状态不变, 不 panic) +
      `cancel()` / `slot()` / `is_capturing()` / `is_busy()`。6 个单测 (两步流/取消只回退一层/
      触发键规范化/组合键追加/非法事件/忙标志)。
    - **核心原则**: ①「取消」永远只回退一层 (回 `Selected`), 只有 `Reset`(/「停止识别」) 才回 `Idle`;
      ② 槽位绑定写在状态里, 捕获过程不改 `selected_slot` 语义。

    **B. 结构性修复 (旧版真 bug)**
    - **取消惩罚过重**: 旧 `cancel_quick_gamepad_capture()` 会 `set_live_hid_pad(None)` +
      清 selected —— 取消一次捕获 = 退出识别 + 踢回初始页。现改为 `cancel_gp()` 只回退一层;
      "退出识别"独立成 `stop_identify()` (顶部状态条 [停止识别])。
    - **识别中途按手柄键会把识别关掉**: 旧 `render_gamepad_page` 顶部对新按下键调
      `cancel_quick_gamepad_capture()` (见上) → 之后按手柄不再亮。现 `handle_gamepad_flow`
      **绝不触碰识别开关**, 等键盘键时按了别的手柄键 = 改选该槽位 (识别保持开启)。
    - **未识别时点热区写死 `GAMEPAD_045E_*`**: 旧 `auto_arm_target_if_needed` 在无 live pad 时
      回落 `slot.default_trigger` (微软 VID), 第三方 HID 手柄 (20BC:5159) 的语义名不匹配 →
      **映射永不命中却显示设置成功**。现 `slot_trigger_for_now()`: 优先语义名, 其次
      `xinput::any_connected_static()` 为真才用标准名, 否则 `None` → `ensure_slot_mapping()`
      拒绝建映射并 `set_gamepad_warn("还没识别到你的手柄…")` (就近提示)。
    - **切页后仍吃键**: 捕获 handler 只要设置弹窗关着就每帧跑。现加手柄页门控
      (`active_page == Page::Gamepad`), 离开页面时结束进行中的捕获。

    **C. 一步一步流 (右栏按状态只呈现一件事)**
    - 顶部 `render_gamepad_status_bar`: 识别状态条 (识别中: <设备名> · [停止识别] / 未识别 · [开始识别手柄])
      + 就近警告 (橙) + 成功提示 (绿, **不再挂"退出识别"按钮**) + 步骤引导 (可关)。
    - 右栏按 `GpFlow` 分派: `Idle`(空状态/快捷卡) · `Selected`(第 1 步: 现状 + 唯一主按钮
      "第 ② 步: 按键盘键" / "修改键盘键") · `AwaitKb`(第 2 步: 按键盘键) · `AwaitPad`(第 2 步: 校键) ·
      `ConfirmCapture`(第 3 步: 确认 / ＋再加一个键 / 取消) · `ConfirmDelete`(删除二次确认)。
    - `step_header()` 画出「第 N 步」徽章; 已选槽位同时显示类别徽章 (`SlotKind::legend`)。
    - 「更多设置 (连发 / 简易奔跑 / 重推奔跑)」改为 `render_slot_advanced()` **就地 CollapsingHeader**
      (写同一批映射字段 + 保存热重载), **不再跳连发页** (旧 `open_slot_mapping_editor` 已删)。
    - 「＋ 再加一个键」: `AddAnotherKey` → 回 `AwaitKb{keys:[已捕获值]}` → 下一个键 join + 规范化
      (如 CTRL → 再加 F6 → `CTRL+F6`)。

    **D. 代码清理**
    - 删: `gui::QuickGamepadPending` 结构体 + `gamepad_selected_slot` / `gamepad_pending_capture` /
      `gamepad_delete_arm` / `quick_gamepad_pending` 字段; `KeyCaptureMode::{QuickGamepadTrigger,
      QuickGamepadTarget}` 两个变体; 整块「⚠ 待确认」渲染 (旧 1160–1284); `open_slot_mapping_editor` /
      `auto_arm_target_if_needed` / `start_quick_target_capture` / `start_quick_trigger_capture`。
    - `settings_dialog.rs` 的三个手柄捕获函数 (`handle_quick_gamepad_capture` /
      `cancel_quick_gamepad_capture` / `confirm_gamepad_capture`) 整体迁入
      `gamepad_mapping.rs::handle_gamepad_flow` (在 `gamepad_mapping` 内可直接调私有辅助方法)。
    - 新增: `set_gamepad_warn` (橙警告) + `gamepad_warn` / `gamepad_warn_until`; `select_slot` /
      `select_slot_autostep` / `begin_set_kb` / `begin_set_pad` / `cancel_gp` / `stop_identify` /
      `gp_confirm_capture` / `gp_add_another_key` / `gp_confirm_delete` / `ensure_slot_mapping` /
      `slot_trigger_for_now`。
    - `main_window.rs` 调用点: `handle_quick_gamepad_capture` → `handle_gamepad_flow`。

    **E. 验证与交付**
    - `bash sync_and_build.sh` 通过; `cargo test --release` **641 全绿**
      (lib 283 / bin 308 / 集成 48 / doctest 2; GpFlow 6 个单测在 lib+bin 各计一次, 由 629 → 641)。
      新增代码零 warning (残留的 allocate_new_ui/mut c 等均为旧代码既有警告)。
    - 二进制字符串校验 (exe 内 `grep -ac`): "一步一步来" / "再加一个键" / "还没识别到你的手柄" /
      "第 ② 步: 按键盘键" / "停止识别" 均 ≥1。
    - 交付: exe md5 **f356ab77820d30b5b682b49b3cde76b1** (9,184,768 字节); **未 commit / 未 push**
      (等用户口令【测试通过，上交到仓库】)。
    - **未能离屏截图验证** (用户锁屏时 PrintWindow 恒空白, 见接手卡环境坑); 已用纯函数单测 + 二进制校验
      + 逻辑推演替代, 请用户醒来实机走一遍上面的"待实测"清单。

    **F. 已知遗留 (本轮未动)**
    - 三区奔跑 (摇杆轻推/重推双击) 仍未实现 (第 48 条 F)。
    - 多手柄仍固定取 `raw_hid_pads[raw_hid_selected]` (默认 0); 顶部状态条已显示设备名,
      但**没有"换一台"下拉** (用户只有一台时不痛, 需要时再加)。
    - 第三方语义手柄的"手柄按键"徽章仍显示原始语义名 (如 `GAMEPAD_20BC_5159_..._H1`), 对新手是噪音;
      槽位名 (如 "A 键") 已足够友好, 后续可考虑隐藏原始名或映射成短名。
    - 连发默认仍为开 (历史行为)。

56. **★v22.1 手柄页第二轮修正 (2026-09-11, 651 测试全绿) —— 流程锁 / 鼠标污染 / 识别错位根治**:
    用户三连反馈: ①等键盘键时按别的手柄键会错记; ②等键盘键时点鼠标切换 SVG 键会被记成鼠标键;
    ③手柄识别错位 (Back→LB, Start→RB, LT/RT 不亮), 但连发映射区正常。

    **A. 流程锁 (用户要求"保证用户按照流程完成")**
    - `handle_gamepad_flow` 第 ① 段重写: 等键盘键 (`AwaitKb`) 期间**任何手柄键边沿都被忽略**,
      不再"改选槽位"。旧行为 (v22.0 的 `select_slot_autostep(id)`) 会让用户把 A 键的键盘键
      错记到 B 槽位。现在必须按键盘键, 或点「取消」回上一步。
    - `AwaitKb` 面板文案补一句"本步只认键盘键 —— 想换手柄键请先点「取消」回到上一步"。
    - 点 SVG 热区在忙态 (`is_busy()`) 本就忽略, 不再改选。

    **B. 鼠标污染修复**
    - 根因: `poll_all_pressed_keys()` 会把鼠标虚拟键 (0x01/0x02/0x04/0x05/0x06) 也算作"按键",
      手柄页等键盘键时点一下 SVG/任意处 → 松开即被 `format_captured_keys` 记成 LBUTTON。
    - 修复: 新增纯函数 `is_mouse_vk()`, `handle_gamepad_flow` 的 `AwaitKb` 轮询与已捕获集合
      都过滤掉鼠标键 (鼠标映射仍走显式「鼠标映射…」弹窗)。有单测。

    **C. 手柄识别错位根治 —— 按设备校准表 (本轮核心)**
    - 根因 (真机实测推断): 20BC:5159 的 HID 描述符**不是微软标准序** ——
      物理 Back = usage 5、Start = usage 6 (标准序里 5/6 是 LB/RB); LT/RT 是**模拟轴** Z/Rz,
      根本不是按钮。旧版 `slot_standard_usage` 按标准序硬套 → Back 亮 LB、Start 亮 RB、
      LT/RT 永远不亮。连发映射区"正常"是因为它按 usage 走, 与标签无关。
    - **数据**: `AppConfig.hid_slot_usages: Vec<String>` (serde default 空), 条目格式
      `"<VID>:<PID>|<slot_id>|<B|A>|<usage>"` (如 `20BC:5159|20|B|5` = 该手柄 Back 槽位是 usage 5;
      `20BC:5159|0|A|50` = LT 是 Z 轴)。**新增字段走纯 serde 序列化, 无需改手工模板**
      (save_to_file 早已改为 `toml::to_string_pretty(self)`)。
    - **纯函数** (`gamepad_mapping.rs`, 有单测): `device_key` / `SlotBind::{Button,Axis}` /
      `parse_slot_bindings` / `format_slot_binding` / `slot_binding_override` / `usage_to_slot`
      (校准优先, 被校准的槽位不再吃默认表 → 避免一个物理键点亮两个槽位) / `effective_slot_binding`
      (校准优先, 否则默认按钮表) / `set_slot_binding` (同设备同槽位唯一, 同一物理键唯一) /
      `newly_pressed_usage`。
    - **校键改为抓原始绑定**: `gp_capture_pad_binding()` 取这一帧新按下的**原始 usage**
      (或扳机轴边沿), 生成 `..._H<usage>` / `..._A<usage>U` 语义触发名; 确认时
      `set_slot_binding()` 写入校准表 + `set_slot_trigger()` 更新映射触发键。
      **不再经过默认 usage 表** —— 这正是纠正错位的关键。
    - **全链路走校准表**: `gp_slot_is_live` (高亮) / `gp_newly_pressed_slot` (识别态自动选中) /
      `gp_semantic_trigger` (建映射/校键用的触发名) 全部以校准表为优先, 默认表仅作回落。
      按钮槽**不**回落默认表 (否则校准后旧 usage 会重复点亮别的槽位); 只有方向槽 (4..=15) 走固定语义。

    **D. LT/RT 模拟扳机支持 (新)**
    - `LiveHidState.lt/rt: bool`; `hid_layout::trigger_pressed(raw, bits)` = 原始值 > 半量程
      (纯函数+单测)。
    - `axis_specs_from_preparsed` 纳入 Z/Rz; `dispatch_semantic_inputs` 每帧读 Z/Rz → 阈值判按压 →
      越阈值时派发 `semantic_axis_position(Z/Rz, 2)` 的 Pressed/Released (与方向键同通道),
      `SemanticDeviceState.prev_triggers` 做边沿检测。
    - `slot_axis_dir` 新增 `0 => (Z, 2)` / `2 => (Rz, 2)`; 高亮在按钮缺失时回落 `live.lt/rt`;
      `gp_semantic_trigger` 在按钮不存在时回落轴名 → LT/RT 现在**能点亮、能映射**。

    **E. 验证与交付**
    - `cargo test --release` **651 全绿** (lib 288 / bin 313 / 集成 48 / doctest 2);
      新增单测: 校准解析往返 / 校准覆盖默认且不双亮 / 校准按设备隔离 / `newly_pressed_usage` /
      `is_mouse_vk` / `trigger_pressed`。
    - 二进制字符串校验: "程序会记住这个槽位" / "本步只认键盘键" / "按一个手柄物理键 (扳机也可以)" /
      "已校准" 均 =1。
    - 交付: exe md5 **83de55326c52950fd0dd86837e52fdcf** (9,197,568 字节); **未 commit / 未 push**。
    - ⚠ 离屏截图本次为空白 (用户离开后会话锁定, PrintWindow 恒空白, 见接手卡环境坑) ——
      逻辑由纯函数单测 + 二进制校验兜底; 请用户实机按"待实测"清单走一遍。

    **F. 使用说明 (给用户/下一位 AI)**
    - **每台手柄校准一次**: 识别手柄 → 点左边手柄图上想用的键 → 点「校对手柄键位」→ 按一次
      对应的实体键 → 点「确认」。同一个实体键只需在某一个槽位上校准一次。
    - 校准表存在 `Config.toml::hid_slot_usages`; 想重来可手删对应条目 (或整行清空)。
    - **校准只影响该 VID:PID**; 换手柄不会串。
    - 未校准的槽位仍用默认标准序 (官方 Xbox / 标准第三方手柄开箱即用)。

57. **★v22.2 潜在 bug 审计与修复 (2026-09-11, 653 测试全绿, 用户要求"再检查有没有潜在 bug")**:
    按 `diagnosing-bugs` 纪律 (先做红-capable 纯函数测试, 再改) 审计 v22.0/v22.1 新代码,
    确认并修掉 4 个真 bug; 另有若干已确认不可复现/风险极低的点记录在 F。

    **A. 扳机阈值假阳性 (真 bug, 影响所有"Z/Rz 是居中轴"的手柄)**
    - 旧: `trigger_pressed(raw, bits) = raw > max/2`。若某手柄的 Z/Rz 是**居中/双极轴**
      (静止 = 中点 128), 则静止即判"按下" → LT/RT 永久按下。
    - 新: `trigger_pressed(raw, baseline, bits)` = **|raw - 空闲基线| > max/2** (无基线时回落半量程)。
      单极扳机 (基线≈0) 与居中轴都正确。
    - **试错记录**: 一度改成"环形最短距离"(想兼容双极回绕与单极), 结果单极满量程 255 被算成
      "距 0 只有 1 步" → 不判定; 已否决, 回归平直绝对差 (扳机不是环形轴)。
    - 测试 `trigger_threshold_uses_baseline_delta` (单极/居中/10 位/无基线/无轴)。

    **B. 流程锁被右侧总览 chip 绕过 (真 bug, 用户明确要求"按流程完成")**
    - `render_gamepad_overview` 的 chip 点击**直接** `gp_flow = Selected{slot}`, 没查 `is_busy()`
      → 等键盘键/确认/删除中仍可点"我设好的映射"跳走, 流程被带偏。
    - 修: chip 点击加 `&& !self.gp_flow.is_busy()`。

    **C. `gp_pending_bind` 陈旧泄漏 (真 bug)**
    - 该字段承载"本次校键抓到的物理绑定", 但只在 `gp_capture_pad_binding` 里写、在 Trigger 确认里读。
      取消 / 停止识别 / 原始报文 (XInput) 路径都不清 → 下一次确认可能把**上一次的绑定**写进校准表。
    - 修: `begin_set_pad` / `cancel_gp` / `stop_identify` / raw 兜底路径全部清空;
      `gp_confirm_capture` 开头 `take()` (一次确认即消费)。

    **D. "按了手柄键又取消"留下的空映射 (真 bug, 映射污染)**
    - 旧版 `begin_set_kb` 直接 `ensure_slot_mapping` 建映射 → 用户只是点了个手柄键、最后没按键盘键
      (点取消/退出识别), 就留下一條**触发键按默认表写死**的空映射。对非标准手柄这条触发键是错的,
      且日后校准会让同一物理键出现两条映射 → **双触发**。
    - 修: `begin_set_kb` **只校验"能确定触发键"**, 不建映射; 映射延迟到
      `gp_confirm_capture` 的 Target 分支用 `ensure_slot_mapping` (正确触发键) 创建。
    - 残留风险 (未修, 已记录): 用户**手工**建过同名语义触发键的映射时仍可能双触发; 因涉及删用户数据,
      未做自动清理, 由「我设好的映射」可见并手动删。

    **E. 验证与交付**
    - `cargo test --release` **653 全绿** (lib 289 / bin 314 / 集成 48 / doctest 2)。
    - 新增单测: `trigger_threshold_uses_baseline_delta` / `calibration_keeps_single_owner_per_bind`
      (同一物理键只能有一个槽位归属)。
    - 交付: exe md5 **9f7995dd3d8d516b591244f30dee4d99** (9,198,080 字节); 未 commit / 未 push。

    **F. 审计过但判定"非 bug / 不值得改"的点**
    - `parse_slot_bindings` 每帧对 24 个槽位各调用一次 → 有几条 String 分配; 量级可忽略。
    - `gp_slot_is_live` 对方向槽 (4..=15) 不做校准覆盖、只走固定语义 —— 方向键/摇杆本来就是固定语义,
      校准按钮类槽位不受影响 (已在代码注释说明)。
    - `dispatch_semantic_inputs` 若某帧 `HidP_GetUsages` 返回真错误会 `return` 且不刷新 lt/rt
      (上一帧态保留一帧), 属瞬态抖动, 无实际影响。
    - `gamepad_mouse_menu` 标志在切页时不重置 (v21.9 遗留); 只在手柄页渲染, 无副作用。
    - 校准后其他槽位会暂时变暗 (其默认 usage 已被校准占用) —— 这是**设计如此** (宁可暗也不误亮),
      用户按需继续校准即可。

58. **★v22.3 校键改走"连发同款原始通道" (2026-09-11, 657 测试全绿, 用户实测驱动)**:
    用户实测: 点 LT 无反应; 进校键后扣 LT 也无反应。并明确指出"应该直接采用连发映射识别那样的,
    毕竟连发映射可以精准识别"。结论正确 —— 本轮照做。

    **A. 为什么语义通道抓不到 LT**
    - 两套编码并存 (handoff 第 48 条): ① 语义通道 `HidP_GetUsages/GetUsageValue` → `_H<usage>` /
      `_A<usage><dir>`; ② 原始通道 `detect_hid_changes` → **位组合 FNV 哈希** (`..._B<byte>.<bit>`)。
      连发映射用的是 ②, 与运行时派发同一编码, 所以任何物理按键/扳机(模拟轴变化也是位变化)都能抓到。
    - 该手柄的 LT/RT 在 ① 里没有任何可判定事件 (不是按钮 usage, 也没落在我判定的 Z/Rz 阈值上) →
      旧校键 (走 ①) 必然无反应。**不是阈值调参能解决的, 是通道选错了。**

    **B. 改动 (gamepad_mapping.rs 为主)**
    - `begin_set_pad`: 不再要求识别态、不再预建映射; 直接 `set_raw_input_capture_mode(true)`。
    - `handle_gamepad_flow` ③: `AwaitPad` 轮询 `try_recv_raw_input_capture()`; 收到
      `InputDevice::GenericDevice` → `SlotBind::Raw(button_id as u32)` (位组合哈希低 32 位) +
      触发名 = `device.to_string()`; 其它通道 (XInput 等) 不写绑定。**按下后松开才完成** (与连发一致)。
    - 删除旧的语义抓取 `gp_capture_pad_binding` (避免两套并存)。
    - `SlotBind` 新增 `Raw(u32)`; 校准表新增 kind `R` (`dev|slot|<hash>|R`)。
    - `LiveHidState.raw_position: u32`: 在 `dispatch_semantic_inputs` 里读
      `DeviceHidState.last_button_id` (detect_hid_changes 同帧先跑) 并发布;
      `gp_slot_is_live` 对 `Raw` 绑定比对它; `gp_newly_pressed_slot` 加 raw 边沿 (自动选中)。
    - `usage_to_slot` / `effective_slot_binding`: **该设备只要有任何绑定, 默认标准表即作废** ——
      否则校准了 Back 之后, 按 Back 仍会让"默认 usage 5 = LB"的 LB 一起亮。
    - `raw_position_trigger_name(pad, pos)`: 与 `InputDevice::GenericDevice` 的 Display 逐字一致;
      用于校准后重新生成映射触发键 (有单测)。

    **C. 验证与交付**
    - `cargo test --release` **657 全绿** (lib 291 / bin 316 / 集成 48 / doctest 2)。
      新增/更新单测: `calibration_parse_and_format_roundtrip` (含 R)、
      `raw_binding_lookup_and_disables_default_table`、`raw_trigger_name_matches_bit_level_format`。
    - 二进制字符串校验: "再松开" / "与连发映射同一套识别" 均 =1。
    - 交付: exe md5 **43cb271ac7fabe18afef8c7e665e21da** (9,198,592 字节); 未 commit / 未 push。

    **D. 给下一位 AI 的提醒**
    - 语义通道 (`_H`/`_A`) 与原始通道 (位组合哈希) 是两套命名空间, **不要混用**:
      非标准手柄的"识别/校准"一律走原始通道; 语义通道只剩"标准手柄开箱即亮"的兜底价值。
    - 原始通道要求设备**已激活** (有基线); 未激活时 校键 会像连发一样弹激活对话框。
    - LT/RT 若是模拟轴, 位组合哈希会随按压行程变化 → 高亮/映射只在"与校准时相同的位组合"下命中;
      连发同样如此 (用户已验证可用), 故不作为 bug。
    - 若用户后续反馈"某个键校不准", 优先看: 该校准动作是否**按下并松开**、设备是否已激活、
      以及 `Config.toml::hid_slot_usages` 里对应条目是否存在。

59. **★v22.4 引导式「一键校准按键」向导 (2026-09-11, 663 测试全绿)**:
    用户认可方案: "点一次「校准手柄按键」→ 按提示请按 A → 请按 B → … 连续走完 (约 10 秒),
    自动填好整张表", 把"逐个手动选槽位 + 校键"变成一次流程。

    **A. 先说明一个异常 (重要, 下一位 AI 注意)**
    - `src/gui/types.rs` 在 **19:55** 被写入一个 `GpFlow::Calibrate { step: usize, total: usize }`
      变体 + ★v22.4 注释, 但**只有这一个文件被改**: 没有事件、没有转移、`slot()` 的 match 也没覆盖它
      (当时 `cargo build` 必失败)。其余源文件 mtime 均早于该时刻, 无并发编辑迹象。
    - 处置: 判断为"他人/用户起的头", **沿用其形状**补完 (符合其注释"状态机不依赖具体槽位表"),
      未推翻重设计; 槽位顺序放在 `gamepad_mapping::CALIBRATION_ORDER` 常量里。

    **B. 状态机 (types.rs)**
    - `GpFlow::Calibrate { step, total }`; 事件 `StartCalibration { total }` / `CalibrationStepDone`;
      `CalibrationStepDone` 推进 step, 越过最后一步 → `Idle`。
    - `Calibrate` ∈ `is_busy` (总览 chip 不可跳转) 与 `is_capturing` (离开手柄页即中止);
      `slot()` 对 Calibrate 返回 None; `cancel()` 回 Idle。
    - 单测: 逐步推进/完成/取消/忙标志/total=0 退化。

    **C. 抓取与落盘 (gamepad_mapping.rs)**
    - `CALIBRATION_ORDER = [19,18,16,17,1,3,0,2,20,21,22,23]` (A,B,X,Y,LB,RB,LT,RT,Back,Start,L3,R3);
      `calibration_slot(step)`; 单测校验无重复且都是有效槽位。
    - `start_calibration()` → 进 `Calibrate` + 开原始捕获通道 (与连发/校键同款)。
    - `handle_gamepad_flow` 第 ④ 段: `try_recv_raw_input_capture()` → `gp_record_calibration(step, device)`:
      `GenericDevice` → `SlotBind::Raw(button_id as u32)` + 触发名 = `device.to_string()` (与连发逐字一致);
      其它通道只写触发名不写校准表。**按到已属于其他槽位的键 → 提示并停在本步** (不推进)。
      每步 `save_to_file` + 热重载 → 中途取消不丢已校准部分。
    - 设备键 `device_key_from_button_id` 从 display-info 缓存取 VID:PID (未识别也能写校准表)。

    **D. 高亮**
    - `gp_selected_slot()`: 选中槽位或**向导当前目标键** → SVG 高亮目标; 总览 chip 同源。
    - `AppState::publish_live_raw(vid,pid,pos)`: 语义通道没在跑 (未识别/无语义映射) 时也能让
      已校准槽位按原始位组合点亮; `rawinput` 正常路径在 `detect_hid_changes` 之后发布。

    **E. 界面**
    - 状态条 (识别/未识别两态) 都有「一键校准按键」; 已在校准中则隐藏该按钮。
    - 向导面板: 「一键校准」徽章 + `N/总` + 大字 "请按手柄上的「X」键, 然后松开" +
      「跳过这个键」/「取消校准」; 完成/取消提示 toast。

    **F. 验证与交付**
    - `cargo test --release` **663 全绿** (lib 294 / bin 319 / 集成 48 / doctest 2)。
    - 二进制字符串校验: "一键校准" ×4 / "请按手柄上的" ×2 / "跳过这个键" / "取消校准" /
      "手柄键位都记住了" 均命中。
    - 离屏截图验证向导面板渲染正常 (work/_uicheck/v224_wizard.png; 当时用户在用电脑, 截到了)。
    - 交付: exe md5 **1fab0b084d886c56c343cd2bb30a4044** (9,209,344 字节); 未 commit / 未 push。

    **G. 后续可选 (未做)**
    - 向导目前覆盖按钮类 12 键; 方向键/摇杆方向走固定语义 (无需校准)。
    - "内置已知型号布局表" (同型号用户零操作) 未做 —— 需要用户确认型号布局后再固化。

60. **★v22.5 一键校准改为"必须全部按一遍, 不能跳过" (2026-09-11, 663 测试全绿)**:
    用户要求: "一键校对向导应该要求把所有的手柄按键都走一次流程, 这样才可以保证精准判定, 减少遗漏"。

    - **删掉「跳过这个键」**: 向导只有"取消校准"一个退出, 必须把 `CALIBRATION_ORDER` 的
      12 个键全部按一遍才会结束 → 保证全覆盖。`GpEvent::CalibrationStepDone` 现在只在
      **成功记录**后发出 (重复键会提示并停在本步, 不推进)。
    - **完成进度行**: 单个可换行 label, `✓已按 / ▶当前 / 未按` + 短名 (22→L3, 23→R3,
      避免"左摇杆·按下"被拆行)。放在面板里, 用户随时看到还差哪些键。
    - **完成提示**: "一键校准完成 — 12 个键都记住了" (带数量)。
    - **UI 修正**: 进度行最初用 12 个 `th.badge` 实现, 在窄面板里**不换行、被右缘裁掉**
      (截图实证 work/_uicheck/v225_wizard.png → v225_wizard2.png 修复后);
      改为单个 `ui.label` (默认按宽度换行)。
    - **兜底说明**: 若某手柄确实没有 L3/R3 等键, 用户可点「取消校准」退出 (已按过的键保留) ——
      这是唯一的"走不完整"出口, 属预期 (用户要的是"默认必须走完", 不是"物理上不可能也要卡死")。
    - 未改状态机形状 (沿用 v22.4 的 `Calibrate { step, total }`); 测试仍 663 全绿
      (本版本未新增测试, 仅 UI/交互约束变化 + 一处纯 UI 修复)。
    - 交付: exe md5 **5d338d50dc57be791516cdbd7c093c93** (9,210,368 字节); 未 commit / 未 push。

61. **★v22.6 改名 + 醒目色 + 向导覆盖全部热点圈 + 文案替换 (2026-09-11, 665 测试全绿)**:
    用户三点要求: ① 改名并让校准按钮显眼; ② 向导要覆盖**全部热点圈**一次性校完;
    ③ 空状态说明替换为给定文案。

    **A. 改名 / 配色**
    - 「一键校准按键」→ **「一键校对手柄按键」**; 按钮从 `secondary_button` 改为
      **`primary_button` (实心强调色)** —— 状态条两态 + 空状态主按钮都是实心, 最显眼。
    - 「开始识别手柄」→ **「手柄按键快速映射」** (动作不变: `start_identify_first_pad` 读取手柄,
      之后按手柄键→自动选中→设键盘键)。所有提示语里的旧名同步更新
      (warn 文案改为"请先点「一键校对手柄按键」完整校对一次")。
    - 空状态: 未校对时并排两个入口 —— 实心「一键校对手柄按键」(第一步) +
      描边「手柄按键快速映射」(第二步); 已校对态保留"点左边手柄图上的按键"。

    **B. 向导覆盖全部 24 个热点圈 (核心)**
    - `CALIBRATION_ORDER` 由 12 项扩为 **24 项**: 12 实体键 (A,B,X,Y,LB,RB,LT,RT,Back,Start,L3,R3)
      + 十字键 4 方向 (4,5,6,7) + 左摇杆 4 (8..11) + 右摇杆 4 (12..15)。
    - **两种检测方式** (`step_is_raw(slot_id)`: `slot_standard_usage().is_some()` → 原始通道):
      * 实体键/扳机: 连发同款原始位组合通道, 写 `SlotBind::Raw` 校准表 (与 v22.4 相同);
      * 方向类: **固定语义方向位** (相对空闲基线的 X/Y/Rx/Ry 增量 + hat), 只需"推到位/按住"即通过,
        不写厂商数据 —— 因为方向判定本来就不依赖厂商 usage 表, 没有可校准的东西 (属"推动确认")。
    - `handle_gamepad_flow` ④ 按步类型分流: 方向步先 `set_raw_input_capture_mode(false)` 恢复实时状态,
      再读 `gp_slot_is_live` 判定; 实体步收原始捕获。
    - 实体步成功记录时顺手 `set_live_hid_pad` 把该手柄设为识别目标 (方向步的实时状态需要它)。
    - 完成提示: "一键校准完成 — 24 个热点全部校对过了"。
    - 进度行短名扩充: L3/R3 + 十字↑↓←→ / 左摇↑↓←→ / 右摇↑↓←→。

    **C. 文案替换 (用户给定)**
    - 空状态说明改为:
      ① 新手请点击「一键校对手柄按键」进行完整校对
      ② 完成之后, 再点击「手柄按键快速映射」进行键位的映射或者更改 (如有遗漏可以点击一次进行修改)
      ③ 如有遗漏或者失误, 则再次点击「手柄按键快速映射」对应的手柄按键进行重新修改。
    - 顶部引导条同步: ① 先校对 → ② 再映射 → ③ 有遗漏再点一次重改。

    **D. 验证与交付**
    - `cargo test --release` **665 全绿** (lib 295 / bin 320 / 集成 48 / doctest 2)。
      新增单测: `calibration_order_covers_all_hotspots_without_duplicates` (24 项 = SLOTS.len(),
      每个热点都被覆盖且无重复)、`calibration_step_detection_mode_matches_slot_kind`。
    - 离屏截图验证: 空状态 (work/_uicheck/v226_idle.png) 与向导方向步 (v226_wizard_dir.png) 均正确。
    - 交付: exe md5 **6fd7754f8039b4c533c7e251491f9f91** (9,212,928 字节); 未 commit / 未 push。

    **E. 已知小瑕疵 (未修, 无功能影响)**
    - 24 项进度行在窄面板里换行时, 个别短名可能被从中间断开 (如"左摇→"分成两行) —— CJK 可任意断行所致,
      信息完整, 无功能影响。

62. **★v22.7 校准期间隔离其它映射/功能 + 完成项变色 (2026-09-11, 665 测试全绿)**:
    用户反馈两点: ① 校对期间按十字键会直接弹出"设置键盘映射"(被其它流程抢走);
    ② 完成校对后对应文字要变色, 方便识别。

    **A. 真 bug: 校准中按手柄键被"自动选中"抢走状态**
    - 根因: `handle_gamepad_flow` 第 ① 段的 else 分支 (识别态 `gp_newly_pressed_slot` →
      `select_slot_autostep`) 没有排除 `GpFlow::Calibrate`。校准中按十字键/摇杆 →
      被判定"新按下槽位" → `select_slot_autostep` → `begin_set_kb` → 弹出"按键盘键"面板,
      **校准状态被替换**。
    - 修复: 把 `GpFlow::Calibrate { .. }` 并入"等确认/删除时不动"分支 —— 校准期间按手柄键
      不触发任何自动选中/键盘捕获。

    **B. 校准期间抑制普通映射派发 (新开关)**
    - `AppState.gp_calibrating: AtomicBool` + `is_gp_calibrating/set_gp_calibrating`。
    - `rawinput.rs` 正常模式: `let calibrating = self.state.is_gp_calibrating();`
      * 切换键 / 预设切换键检测块: `&& !calibrating`;
      * GenericDevice 映射派发: `&& !calibrating`;
      * `dispatch_semantic_inputs`: 发布实时状态后 `if is_gp_calibrating() { return; }`
        (实时状态照发 —— 方向步判定与 SVG 高亮需要它; 只是不派发)。
    - **方向步的例外**: 方向步需要实时状态, 所以会关掉原始捕获模式 (`set_raw_input_capture_mode(false)`);
      此时正常模式会跑, 但被上面的 `gp_calibrating` 抑制, 所以不会注入游戏。
    - 标志与状态机**每帧同步** (`handle_gamepad_flow` 开头比对 `Calibrate` 态), 并在
      `end_calibration` 显式关闭 —— 任何异常路径都不会漏关, 不会卡在"输入被吞"。

    **C. 完成项变色**
    - 进度行改用 `egui::text::LayoutJob` (单段可换行 + 多颜色):
      已完成 `✓`**绿色** (`th.good`) / 当前 `▶`**强调色** (`th.accent`) / 未完成**灰** (`th.hint`)。
      (之前是单个 `RichText` 单色, 看不出哪些已完成。)
    - 状态条: 已校对设备显示 **绿色「🎮 已校对 · 识别中: <名>」** (`device_has_bindings` 判定)。

    **D. 验证与交付**
    - `cargo test --release` **665 全绿** (本轮为行为/UI 修复, 未新增纯函数测试)。
    - 离屏截图 (work/_uicheck/v227_colored.png): 进度行分色正确 (绿/蓝/灰)。
    - 交付: exe md5 **87eef13fae80315036ae9bb2404ee486** (9,213,952 字节); 未 commit / 未 push。
    - 踩坑: 注释里写 `/**校准中**/` 触发了 Rust 嵌套块注释 → `unterminated block comment`;
      改掉中间的 `/*` 即可 (Rust 的块注释可嵌套, 写文档时注意)。

63. **★v22.8 修复"校对卡在十字键无法继续" (2026-09-12 凌晨, 665 测试全绿)**:
    用户实测: 一键校对走到「十字键·上」就卡住, 无法进入下一步;
    并补充关键线索 —— "在配置 X 的时候按下十字键, 是可以识别的"。

    **A. 根因**
    - v22.4~v22.7 的方向步只查**语义方向位**: `gp_slot_is_live` → `slot_is_live` →
      十字键要求 `live.dpad ∈ {1,2,8}` (来自 `HidP_GetUsageValue(0x39 Hat)`),
      摇杆要求 `live.ls/rs` 方向位 (来自 X/Y/Rx/Ry 与空闲基线之差)。
    - 这台手柄 (20BC:5159) 的十字键/摇杆在**语义通道**里不产生上述信号 (十字键很可能不是标准 hat,
      而是普通按钮/别的 usage) → 判定恒 false → **永久卡在该步**。
    - 用户"在 X 步按十字键能识别"证明: 该信号在**原始位组合通道**里是存在的
      (与连发映射同一编码) —— 是检测通道选错了, 不是设备不支持。

    **B. 修复 (hybrid: 语义优先 + 原始学习)**
    - 新增 `gp_calibration_step(slot_id)` 统一处理单步:
      * 实体键/扳机 (`step_is_raw`): 保持"原始通道捕获, 按下→松开完成, 写 `SlotBind::Raw`";
      * 方向类: **①** 先 `gp_slot_is_live` (标准语义方向位) → 通过且**不写绑定**
        (保留标准语义与斜向判定); **②** 语义认不出但 `live.raw_position != 0`
        (用户确实推了/按了) → 用**原始位组合**学习该方向并 `set_slot_binding(Raw)`, 然后通过。
        这样非标准手柄的方向也能校对成功, 且之后**能点亮** (raw 高亮) / **能映射** (raw 触发名)。
      * 重复推到"已记给别的槽位"的原始组合 → 提示"松开换正确方向"并停在本步 (防串槽位)。
    - 为此 `gp_record_calibration` 签名由 `(step, device)` 改为 `(slot_id, device)`。
    - 方向步提示文案: "十字键按一下 / 摇杆推到位即可 (按住或松开都行); 若推了没反应, 松手后重新推一次"。

    **C. 为什么不用"任何按键就通过"**
    - 那样会"假装成功"却学不到方向 → 之后方向仍然不亮/不能映射 (本项目一直避免的反模式)。
      现在的做法是**要么语义已识别 (无需学), 要么真的把该方向的物理信号学下来**。

    **D. 验证与交付**
    - `cargo test --release` **665 全绿** (行为修复, 纯函数未变; 既有 raw 绑定查找/方向检测模式单测仍过)。
    - 二进制字符串校验: "松手后重新推一次" / "系统会自动记住这个方向" 均 =1。
    - 交付: exe md5 **581105b056c8eb1e3c7def88f4bfdfcf** (9,214,464 字节); 未 commit / 未 push。
    - **未截图验证**: 该修复依赖真实手柄输入 (无法离屏模拟), 逻辑由通道编码一致性 + 单测兜底;
      请用户实测确认 12 个方向能依次通过。

64. **★v23.0 "一劳永逸": 手柄页删掉标准化假设, 全部改走连发同款原始通道 (2026-09-12 凌晨, 657 测试全绿)**:
    用户原话: "还是不行, 甚至出现了我按下一个键, 会按两个的情况。这样吧, 一劳永逸, 删掉标准化手柄什么的。
    手柄校对直接走类似于连发映射那样的通道, 既然连发映射没有问题, 那么直接彻底解决。"

    **A. 实锤诊断 (直接读用户 Config.toml)**
    - 91 条 trigger_key 中: **48 条 `GAMEPAD_045E_*`** (XInput 默认命名, 旧版 slot_trigger_for_now 的
      `any_connected_static()` 回落产物) 与 **43 条 `20BC:5159`** (原始命名) 并存; 并有**重复触发键**。
    - 机制: 两套命名空间由**不同输入通道**派发 (XInput 通道发 `GAMEPAD_045E_*`, RawInput 通道发
      `GAMEPAD_20BC_..._B...`)。同一物理键各中一条映射 → **按一下触发两个**。
    - 这正是"标准化/XInput 兜底"与"原始通道"并存的结构性后果 —— 只能二选一, 不能混。

    **B. 删除整套"标准化"假设 (gamepad_mapping.rs)**
    - 移除 `slot_standard_usage` (A=1,B=2,…,R3=12 的微软标准序表)、`slot_axis_dir`
      (hat / Z/Rz 扳机轴假设)、`step_is_raw`、`effective_slot_binding`、`usage_to_slot`、
      `newly_pressed_usage`、`slot_is_live`、`axis_bind_live`。
    - `SlotBind` 只剩 `Raw(u32)`; `parse_slot_bindings` 只认 `|R` (旧 `|B`/`|A` 条目自动忽略)。
    - **理由**: 这些假设对非标准手柄必错 (20BC:5159 的 Back=usage5、无标准 hat), 且与原始通道并存即双触发。

    **C. 统一走原始通道**
    - **校准**: `gp_calibration_step` 对 **24 个热点一视同仁** —— "操作一下再松开", 由
      `try_recv_raw_input_capture()` 取原始位组合, `set_slot_binding(Raw)` + `set_slot_trigger(捕获名)`。
      (`gp_record_calibration` 只按 `slot_id`; 不再有方向/实体之分。)
    - **高亮**: `gp_slot_is_live(slot_id, live)` = `slot_binding_override == Raw(p) && live.raw_position == p`。
      未校准 → 不亮 (必须先校对)。
    - **自动选中**: `gp_newly_pressed_slot` = 只认 `raw_position` 边沿 → `raw_position_to_slot`。
    - **触发名**: `gp_raw_trigger` 由校准表 + 手柄信息重建 `GAMEPAD_<vid>_<pid>_<tag>_B...`。
    - **`slot_trigger_for_now`**: 只返回原始命名; 仅当"无原始手柄 + 有 XInput 连接"时才回落
      `default_trigger` (保证纯官方 Xbox 手柄仍可用)。

    **D. 校准完成自动清理 (cleanup_slot_mappings)**
    - 对每个 `note == 手柄·<标签>` 的槽位: 只保留**一条**映射, 优先保留**设备限定原始命名**
      (`is_device_qualified_gamepad_name`: `GAMEPAD_<4hex>_<4hex>_..._B...`) 的那条, 其余删除。
    - 校准完成时自动执行并落盘 → 一次性清掉历史累积的重复/旧 XInput 命名条目。
    - **局限 (已记录)**: 只处理当前 `[[mappings]]`; `[[presets]]` 内的旧命名映射需用户重新保存预设。

    **E. 验证与交付**
    - `cargo test --release` **657 全绿** (lib 291 / bin 316 / 集成 48 / doctest 2)。
      测试同步重写: 删除标准 usage/语义方向相关用例; 新增
      `raw_slot_lights_only_when_calibrated_and_matching`、
      `cleanup_removes_duplicate_and_stale_slot_mappings`、`device_qualified_name_detection`、
      `raw_binding_lookup`; 原 24 热点全覆盖用例保留。
    - 交付: exe md5 **38576cf2ac8edd1cf98930d6afef42f5** (9,211,904 字节); 未 commit / 未 push。
    - **未截图验证** (依赖真机输入); 逻辑由纯函数单测 + 通道编码一致性兜底。

    **F. 下一位 AI 必读 (红线)**
    - **第三方手柄的"识别/校准/高亮/映射"一律走原始位组合通道**; 不要重新引入 usage/hat/轴语义假设 ——
      它们是本项目三次返工的根源 (v21.7 标准化 → v22.x 各种补救 → v23.0 全部删除)。
    - 原始通道的已知特性: 模拟摇杆/扳机的位组合随**按压行程**变化 → 必须"推到底/扣到底"才能稳定命中
      (连发映射同样如此)。这是可接受的取舍, 不是 bug。
    - `Config.toml::hid_slot_usages` 现在只有 `|R` 条目; 旧条目读取时被忽略, 用户需重新校对。

65. **★v23.1 修复"程序起不来" (坏触发键阻断启动) + 历史映射清理 (2026-09-12 凌晨, 663 测试全绿)**:
    用户实测: 启动报 `Failed to initialize application state: Invalid trigger input:
    GAMEPAD_045E_LS_Left+GAMEPAD_045E_LS_LS_Up`; 并强调"你要经过验证和运行才行啊"。

    **A. 复现 (按用户要求, 真跑)**
    - 用 `work/offscreen_capture.ps1` 带**用户真实 Config.toml** 启动 → 截图尺寸 **569×385**
      (错误对话框尺寸, 见环境坑), 而主窗口是 1475×950 → **真实复现**。
    - 坏条目在 `Config.toml` 第 293 行, note = `手柄·十字键·右`, target_keys 为空。

    **B. 根因 (两处叠加)**
    - `src/state.rs::create_input_mappings` 用
      `.ok_or_else(|| anyhow!(\"Invalid trigger input: {}\"))?` —— 无法解析的触发键**直接报错**;
    - 且该解析发生在 `if target_keys.is_empty() { continue }` **之前** ——
      一个**空目标键**的坏映射 (本就该跳过) 也能阻断启动。

    **C. 修复**
    - 顺序调整: **先判空目标键并跳过**, 再解析触发键;
    - 坏触发键降级为 `eprintln!` + `continue` (映射构建不再返回 Err)。
      单条脏数据**永不再阻断启动**。
    - 回归测试: 重写 `test_create_input_mappings_invalid_trigger` (由"断言报错"改为"断言跳过且有效映射仍加载")
      + 新增 `invalid_trigger_mapping_is_skipped_not_fatal`。

    **D. 清理 (与 v23.0 的 cleanup 合并增强)**
    - `cleanup_slot_mappings` 现做三件事: ① 删**触发键无法解析**的条目;
      ② 若配置里**存在原始校准设备** (`hid_slot_usages` 非空) → 删所有**非设备限定原始命名**的
      手柄槽位映射 (即历史 `GAMEPAD_045E_*`); ③ 同槽位只留一条 (优先原始命名)。
    - **同时作用于每个 `[[presets]]`** (预设里同样存着历史映射, 切换预设会带回来)。
    - 触发时机: **首次进入手柄页** (会话内一次) + **校准完成**时; 有改动即落盘 + 热重载。
    - 新增测试: `cleanup_removes_unparseable_trigger_mappings`、
      `cleanup_drops_stale_xinput_names_when_raw_device_calibrated`。

    **E. 运行验证结果**
    - 修复后带真实配置启动 → **1475×950 主窗口正常渲染** (截图 work/_uicheck/v231d_start.png)。
    - 运行后实测: 坏条目 0 条; 顶层 `045E` 从 55 → 1; 生效映射 6 条, 全部为原始命名
      (含用户自建「背键（左）→Y / 背键（右）→H」)。
    - 测试 **663 全绿** (lib 294 / bin 319 / 集成 48 / doctest 2)。

    **F. 残留 (需用户处理)**
    - 用户**自建预设**里的 41 条旧 XInput 命名映射**未删** (note 为用户自定名, 如"左摇杆上/背键（左）"),
      属其数据不宜自动删。这些在其原始手柄上已失效, 且切到该预设时可能双触发 →
      **建议重新捕获/重存这些预设** (或告知后由 AI 迁移)。

    **G. 纪律更新 (重要)**
    - **交付前必须实际启动一次程序 (带用户真实配置)**, 确认能进主界面;
      `cargo test` 全绿 + 二进制字符串 grep **不能**替代运行验证 —— 本轮即为反例。
    - 建议固定动作: `work/offscreen_capture.ps1 -WorkDir "<V3目录>"` → 截图尺寸应为 ~1475×950;
      若为 **569×385** 即命中错误对话框 (启动失败)。

66. **★v24.0 手柄页彻底改为"连发映射的可视化 UI" + 系统备注关联 (2026-09-12 凌晨, 651 测试全绿)**:
    用户定调 (原话): "一键校对手柄按键, 按照原本的连发映射的方式去搞定。不搞任何的方式,
    把它视为一种连发映射页简易的可视化UI即可。…加一个隐藏的备注系统, 例如玩家按下手柄X键时,
    系统自动记录备注为【手柄X（系统）】…当玩家按【手柄按键映射】想改键位时, 直接读取该备注…
    (国产手柄连线/USB/蓝牙哈希不同) 这一套隐藏可以视为保存在预设里面, 减少冲突。稳定最重要!"
    背景: 用户选 (a) 删配置重新捕获后**仍双触发** → 决定彻底划清界限。

    **A. 删除的东西 (这是本轮核心, 别再补回来)**
    - `SlotBind` 枚举、`hid_slot_usages` 校准表 (config 字段保留但**已停用**, 仅兼容旧文件)、
      `parse/format_slot_bindings`、`slot_binding_override`、`device_has_bindings`、
      `set_slot_binding`、`raw_position_to_slot`、`raw_position_trigger_name`、`device_key*`、
      `is_device_qualified_gamepad_name`、`cleanup_slot_mappings`/`cleanup_mapping_vec`、
      `slot_trigger_for_now`、`ensure_slot_mapping`、`gp_raw_trigger`、`gp_pending_bind` 字段。
    - **判定双触发的最终结论**: 手柄页自造触发键 (`default_trigger` = `GAMEPAD_045E_*`) 与
      原始通道命名并存 → 两条映射各中一条。**只要"页面自己造名字", 就必然复发** —— 故整条路径删除。

    **B. 新模型 (极简)**
    - **系统备注** `slot_note(label) = 手柄<label>（系统）`; `find_slot_mapping_index` **只按备注**匹配。
    - **校对** (`gp_record_calibration`): 原始通道捕获 → `set_slot_trigger(slot, device.to_string())`
      (= 一条普通映射, 触发键就是连发的命名) + 备注写系统备注; 同键已属别的槽位则提示并停在本步。
    - **高亮 / 自动选中**: `trigger_matches_raw(触发键, vid, pid, live.raw_position)` —— 直接比对
      该槽位映射自己的触发键, 与连发映射同一套编码。
    - **未校对 = 没映射**: 主按钮置灰 + 「这个键还没校对」; 不再臆造触发键。
    - `slot_trigger_display` 未校对返回空串; `add_slot_target` 找不到映射则不动作 (调用方提示)。
    - **迁移** (`migrate_slot_notes`, 进页面一次): `手柄·X` → `手柄X（系统）`, 保留触发键/目标键,
      同槽位去重。已运行验证 (1→0 / 0→1)。

    **C. 为什么这样就"不双触发"**
    - 手柄页产生的映射**只有一种命名来源**: 捕获到的那条原始名。没有第二套命名空间可言。
    - 且同一物理键被 `gp_record_calibration` 的互斥检查挡住, 不会同时属于两个槽位。
    - XInput 通道即使活着, 也没有任何 `GAMEPAD_045E_*` 映射可中 (页面不再造)。

    **D. 交付与验证**
    - **651 测试全绿** (lib 288 / bin 313 / 集成 48 / doctest 2; 减少是因为删掉了绑定机制的旧测试)。
      新增: `slot_note_is_system_format`、`find_slot_mapping_matches_only_system_note`、
      `migrate_slot_notes_renames_and_dedupes`、`trigger_matches_raw_requires_same_device_and_position`。
    - **实际运行验证**: 带用户真实配置启动 → 1475×950 主窗口正常; 备注迁移生效。
    - 交付: exe md5 **7cced21132953401ab2431287f8d20bb** (9,207,808 字节); 未 commit / 未 push。

    **E. 给下一位 AI 的红线**
    - 手柄页**只是连发映射的视图**: 一个槽位 = 一条普通映射 (靠系统备注关联)。
      **绝不要**再引入"校准表/标准 usage 表/hat 轴假设/自造 XInput 命名" —— 那是四轮返工的根源。
    - 需要"某槽位当前按下的物理键是谁": 读该槽位映射的 `trigger_key`, 与 `live.raw_position` 比对。
    - 备注带 `（系统）` 后缀, 与用户自建备注可区分; 迁移代码只认旧前缀 `手柄·`。

67. **★v24.1 手柄"按一次出两个"定位 + 交接专文 (2026-09-12 凌晨, 651 测试全绿) —— 未结案**:
    用户反馈 v24.0 后仍"按一个键出两个"; 并表示本对话到极限, 要求整理交接。本轮做两件事:

    **A. 找到最可能真凶 (H1, 待实机验证)**
    - `set_slot_trigger` 新建手柄映射时字面量写死 **`turbo_enabled: true`** → **每个校对出来的键默认连发**;
      全局 `interval = 5ms` → 按一下**立刻补发一次** → 游戏端就是"按一个键出两个"。
    - 这解释了为什么 v22.x→v24.0 的四轮**命名重构都没用**: 那些改动解决的是"识别错位/死键/双命名空间",
      而本症状是**一次按压变成两次输出**, 与命名无关。
    - 本轮已把新建映射默认改为 **`turbo_enabled: false`** (需要连发的键可在「更多设置」勾选)。
      **⚠ 尚未经用户实机验证。**
    - 另注意: `KeyMapping` 的 `turbo_enabled` 默认有**两处**来源 —— `config.rs::default_turbo_enabled()`
      与 `set_slot_trigger` 里的字面量; 改默认值时两处都要看。

    **B. 交接专文 (本轮最重要交付)**
    - 新建 **`docs/交接_手柄按一次出两个.md`**: 症状 / 已确证事实 / 假设排序 (H1 连发, H2 一次按压两事件,
      H3 同键两槽位, H4 双通道, H5 双击) / **插桩取证步骤 (打点位置含 file:line, 判据)** / 红线 / 构建交付 / 文件地图。
    - **下一位 AI 必须**: ① 先让用户用 v24.1 重跑校对+映射验证 H1; ② 若仍复现, **按专文第五节插桩**,
      不要继续靠猜。③ 交付前**必须实际启动** (截图 569×385 = 启动失败)。

    **C. 关键事实 (免重查)**
    - 用户当前 `Config.toml` (~2KB) **没有任何手柄映射**: 仅 `Q→Q` (`turbo_enabled=true`), 预设
      `默认`(空)/`测试`(Q→Q), `current_preset="测试"`, `hid_baselines=[]`, `device_api_preferences={}`,
      `hid_slot_usages=[]` → **不构成复现样本**, 需要用户复现时的配置或插桩日志。
    - 已封死的旧路径: 页面自造 `GAMEPAD_045E_*` 命名 (v23.0)、历史条目清理 (v23.1)、
      独立校准表/标准 usage/hat 假设 (v24.0, 见第 66 条红线)。

    **D. 交付**
    - 651 测试全绿; **实际运行验证**通过 (1475×950 主窗口)。
    - exe md5 **a66ff53bbae3a964ec3275d46c82b25a** (9,207,808 字节); 未 commit / 未 push。

---

68. **★v24.14 震动设定「一条路线一个文件」+ 导出预设按路线分流 (2026-09-13, 695 测试全绿, 用户新方案)**:

    **A. 用户原话与意图**
    "我想到了新的方案, ACT 版本那么就使用 Vibration-ACT.toml 的读取好了, 这样就可以保证互不干预。
    然后导出预设也是, 如果检测到用户使用的 ACT 版本, 那么就导出 -ACT 的预设。"
    → 取代 v24.13 的"两个内存快照槽"方案: 两条路线**各读写自己的文件**, 连导出档也带路线标记。

    **B. 实现 (文件与入口)**
    - `src/config.rs`
      * `VIBRATION_FILE` / `VIBRATION_FILE_ACT` 两个常量 + `vibration_route_path_for(base, legacy)`
        (S1 → `Vibration-ACT.toml`; S4+ → `Vibration.toml`)。只换文件名, 保留目录。
      * `save_vibration_to_file` / `load_vibration_from_file` 变成**路由器**: 入参是基路径,
        内部按 `self.vib_legacy_client` 选路。→ 全部 70 处调用点**一行未改** (这是本次改动的关键收益)。
      * 新增 `save_vibration_exact_file` / `load_vibration_exact_file(path, force)`:
        不做换算、显式指定文件; 仅路线切换与测试用。`force=true` 绕过"pristine 才覆盖"的启动保护
        (切到空文件时必须整份覆盖, 否则会留着上一条路线的参数)。
      * `switch_vibration_edition_to(base, from, to)`: ① 旧路线落盘 ② 换 `vib_legacy_client`
        ③ 载入新路线文件 (存在即覆盖) / 否则置出厂默认 + 内置预设表, 返回 false 让 GUI 套预设。
      * `migrate_legacy_vibration_file(base)`: 升级迁移 (见 C)。
      * 删除 `vibration_saved_act` / `vibration_saved_new` 两个字段 (v24.13 引入)。
        `AppState::apply_vibration_config` **保留** —— 仍是换路线后同步运行态的唯一入口。
    - `src/job_presets/mod.rs`: `is_act_export_name` (文件名含 `-ACT`) +
      `list_export_files_for_route(prefix, legacy)` (只列当前路线的导出档)。
    - `src/gui/vibration_page.rs`: `export_prefix(base, legacy)`; 通用导出前缀
      `vibration_export[-ACT]`; 两处导入下拉改用路线过滤; 导出文件头注明路线与对应设定文件。
    - 职业导出无需额外处理: ACT 名册的职业名自带 `-ACT` (`builtin_jobs_act`), 文件名自然带标记。
    - ⛔ **顺序红线**: `save_to_file` 会按 `vib_legacy_client` 选路写震动文件。凡是"先改
      `vib_legacy_client` 再落盘、参数稍后才换"的地方 (设置页客户端版本下拉就是),
      **必须**用 `AppConfig::save_config_only` (只写 Config.toml), 否则会用
      "新路线标记 + 旧路线参数"的错配把新路线原有的那套覆盖掉。
      回滚测试: `config::tests::save_config_only_does_not_touch_vibration_files`。

    **C. 升级迁移 (老用户数据不能丢)**
    `load_or_create` 里调用 `migrate_legacy_vibration_file`: 当前在 S1 路线、`Vibration-ACT.toml`
    不存在、`Vibration.toml` 存在时, **`fs::rename` 整体搬过去** (同目录 = 原子)。
    这样 S4 侧的 `Vibration.toml` 消失 → 用户首次切 S4 时按出厂默认重建, ACT 特调不漏进 S4。
    已有 ACT 文件时不动 (不会被 S4 侧的文件反向覆盖)。
    ⚠ 这是 load 路径**唯一**允许的写副作用 (第 31 条⑤ 的"load 不得写盘"红线在此有一处刻意例外,
    已由 `migration_*` 两个单测覆盖)。

    **D. 实测证据 (用户真实配置, 非仅单测)**
    复制用户 Config.toml/Vibration.toml/JobVibration.toml 到 `E:\vib_route_check` 跑新 exe →
    ① `Vibration.toml` 消失, `Vibration-ACT.toml` 生成 (22,902 字节 = 原文件同尺寸);
    ② 16 个预设 (默认 / ACT1 特供 / 各 `-ACT` 变体) 与调参 (attack_gain=100 / master_gain=90 /
    rank_duration=250) 全部保留 (python 校验 UTF-8 + 预设名列表);
    ③ 主窗口 1475×950 正常渲染, 左栏"通用震动修改/全职业预设修改"可见、预设下拉 =「ACT1 特供」。
    验证完删除 scratch 目录, **未动用户真实配置** (用户下次自己启动时执行迁移)。

    **E. 交付前评审修复 (自审 + 双轴 review 后落地)**
    - `migrate_legacy_vibration_file`: rename 失败 (文件被占用/第二实例) 时**退化为 copy**
      —— 宁可原文件多留一份, 也不能让 ACT 侧读不到数据而静默回出厂默认。失败打 eprintln。
    - `load_vibration_exact_file(force=true)` 原先把预设列表写在 `!is_empty()` 里 → 目标文件
      无预设时会残留另一条路线的预设, 并被下一次保存写进本路线文件。现按"整份覆盖"处理:
      无预设即回内置表 (启动路径的非 force 语义不变)。新增回归测试
      `force_load_does_not_keep_other_route_presets`。
    - 设置页顺序: 原先先 `reload_config` 再切路线 → 有一帧"新路线标记 + 旧路线参数"的错配灌进
      运行态。现改为**先切路线** (switch 内部自己 reload), 路线没变时才直接 reload。
    - 统一走基路径助手: `switch_vibration_edition` 与 `gui::mod` 里裸写的 `"Vibration.toml"`
      改用 `vibration_path_for` (震动系统开发规范 §二 的规范形式); 导出前缀规则移到
      `job_presets::export_prefix` (与 `list_export_files_for_route` 同处, 可单测);
      导出内容里的文件名改用 `VIBRATION_FILE*` 常量。
    - 未采纳 (有意的): ①导出档内容里再加 `edition=` 字段 —— 导入下拉已按文件名过滤, 手选不到
      另一路线的档, 该字段是死代码; ②旧版无标记的导出档 (`vibration_export_<ts>.toml`) 在 S1
      路线的导入列表里看不到 (用户当前无此类文件), 需要用就手工改名加 `-ACT`。

    **F. 实测与迁移状态**
    - ⚠ **用户真实配置已经跑过迁移** (2026-09-13 02:43, 交付版第一次启动):
      `Vibration.toml` → `Vibration-ACT.toml` (16 预设 + attack_gain=100 / master_gain=90 全在,
      Config.toml 24 条映射未动)。之后再次启动**不会**重复迁移 (ACT 文件已存在)。
    - 分发包 `…测试版V2.zip` 已刷新: exe = 最终构建, 并**新增** `Vibration-ACT.toml` 条目
      (老包没有这个文件)。`_pack_dist.py` 因此加了"允许新增"白名单 —— `Config.toml` 仍刻意不入包。
      包内旧的 `Vibration.toml` (22,902 字节, 与 ACT 档同内容) **保留未删** —— 是否清掉由用户定
      (删了 = 新装默认只有 ACT 档那套预设)。

    **G. 交付**
    - 699 测试通过 / 0 失败 (v24.13 基线 688 → 删 2 条旧测试 + 新增 7 条 config 单测 + 1 条
      `act_variants_tests::act_export_names_and_route_filter`)。
    - exe md5 **08ff1d13a6539a904094b7a6cf4bc7cc** (9,253,376 字节); 二进制含新串
      `Vibration-ACT.toml` (3) / `vibration_export` (1) / `客户端路线` (3)。
    - **未 commit / 未 push** (等用户口令【测试通过，上交到仓库】; v24.11~v24.14 一并交)。

    **H. 沿用注意**
    - 预设列表现在**按路线分家**: 某路线下的自建预设不出现在另一路线 (用户要的"互不干预"即此)。
    - 若用户说"导出预设没看到我的文件": 先确认导出时所在路线与文件名里的 `-ACT` 是否一致。

---

69. **★v24.15 路线隔离的三个漏口 (2026-09-13, 700 测试全绿, 用户要求"再检查一下潜藏的 bug")**:

    **方法**: 不靠读代码猜 —— 先写探针 (`tests/zz_probe_tmp.rs`, 独立进程 chdir 到临时目录)
    驱动真实启动路径 (`AppConfig::load_or_create` + `AppState::new`), 拿到实测数值再改;
    修完把探针转成常驻回归测试 `tests/route_isolation_tests.rs` (4 场景, 防回归 + 防修过头)。

    **A. ① 职业预设跨路线生效 (最严重 —— 直接架空 v24.14 的"互不干预")**
    - 根因: `job_presets::find_class` **跨两条路线**查找 (`builtin_jobs() + builtin_jobs_act()`),
      而两条路线名册互不相交 (S1 全是 `*-ACT`) —— 所以 S1 选的 ACT 职业在 S4 路线照样被找到并生效。
      调用点: `state.rs` 启动兜底 / `vibration_page.rs` 震动页 INIT_DONE 恢复 / 职业档导入 (3 处)。
    - 实锤 (探针输出): S4 路线 + `JobVibration.toml` 记着 ACT 职业 applied=true →
      `AppState::new` 后 `vibration_params[0] = 11` (S4 文件是 77)。且震动页会把职业参数写回
      `self.config.vibration`, 之后的任一 `save_to_file` 就把它**写进 S4 的 Vibration.toml**。
      注意 `AppState::new(config.clone())` 是 clone —— 污染走的是"GUI config + 后续保存"这条路。
    - 修: 新增 `job_presets::find_class_for_route(base, name, legacy_client)` (只认当前路线名册,
      返回该名册下标 —— 顺带修好 `vib_job_base/class` 的跨名册下标错位); 三处调用点全改走它;
      `SorahkGui::switch_vibration_edition` 换路线后重算职业会话态
      (`job_applies = applied && find_class_for_route(...).is_some()`), 不适用就清
      `vib_job_enabled/active/loaded` —— 否则界面仍显示"已应用职业预设"、再动滑块会把旧职业快照
      当新路线参数写进 JobVibration.toml。
      **JobVibration.toml 本身不改写** (切回原路线仍恢复原职业), 也不做"自动停用"式的破坏性回滚。
    - 反例测试 (防修过头): S1 路线 + 同一个 ACT 职业 → 参数必须仍是职业的 (33)。

    **B. ② 损坏的震动文件让程序完全起不来**
    - `load_or_create` 里 `load_vibration_from_file(...)?` → 解析错误直接冒泡 → main.rs 弹错误框并退出
      (与 v23.1 修的"坏触发键阻断启动"完全同类)。触发面比原来大: 现在有两个震动文件,
      且用户会手改。
    - 修: `load_vibration_tolerantly` —— 解析失败把该路线的文件 rename 成 `<名>.bad`
      (已有 .bad 则加时间戳后缀) 并 eprintln, 按出厂默认继续。数据留档可手工修回。

    **C. ③ 保存不是原子写 (半截文件 → 配上 ② 就是起不来)**
    - `fs::write` 先截断再写: 崩溃/断电/两个实例同时写同名文件都会留半截。
      ⚠ 本仓库**没有单实例保护**, 双击两次就能跑两个实例 → 真实可触发。
    - 修: `write_atomic` = 同目录写 `<名>.<pid>.<n>.tmp` 再 rename 覆盖 (Windows 走
      MoveFileEx(REPLACE_EXISTING))。临时名带 pid + 进程内序号 —— 第一版只加 `.tmp`,
      结果并行测试共写 temp 根的同一个 `Vibration.toml` 时互相 rename 掉对方临时文件而报错
      (`test_load_or_create_existing_file` 等 2 条测试红了), 已修。

    **D. ④ 老 Config.toml 残留 `[vibration]` 段的跨路线通道**
    - `vibration` / `vibration_presets` 原为 `skip_serializing` (不写) 但仍可**读**。共用一份参数的
      年代可能把参数写在 Config.toml 里; 探针实测: 路线文件缺失 + Config.toml 有 `[vibration] 55`
      → 该路线参数变成 55 (继承旧路线的调参)。对用户当前 Config.toml 不适用 (无该段)。
    - 修: 两字段改 `#[serde(skip)]` (读写都不经 Config.toml) + `load_from_file` 里补回内置预设表
      (skip 后反序列化为空表, 会让预设下拉整个空掉); `load_or_create` 里"该路线文件缺失 = 出厂默认"。
    - 保留: `find_class` 跨路线查找本身**不删** (职业档导入的兼容/工具场景仍可能用),
      改为在文档里标注"判断生效性必须用 `find_class_for_route`"。

    **E. 实测与交付**
    - 700 测试通过 / 0 失败 (699 + 1 条四场景回归测试)。
    - 用户真实配置跑修复版: 主窗口 1475×950 正常, 预设「ACT1 特供」; **TOML 深比较**
      (`tomllib`) 证明一次运行后 `[vibration]` 逐字段 (含 60 槽与数组) 与 16 个预设**完全不变**。
    - exe md5 **f370d2d46cea85904165b0a5a630afcd** (9,266,176 字节); 分发包已刷新。
    - **未 commit / 未 push** (等口令)。
    - 📌 观察 (非本改动引起): 用户 02:58 左右自己的一次会话里, `Vibration-ACT.toml` 的**实时段**
      被换成了某个内置预设的参数 (storm_unified_enabled 转 true 等), 同时 JobVibration.toml 变
      `applied=false / base_job=""` —— 与"启用过职业预设后切回通用预设 (自动停用+参数回滚)"一致;
      **16 个预设逐字段未动**。用户手感不对时: 重新应用他的预设即可。

    **F. 已知未修 (报告项, 未动代码)**
    - **无单实例保护**: 两个实例会互抢 `Vibration-ACT.toml`/`Config.toml`/`JobVibration.toml` 与手柄钩子。
      原子写只保证"文件不会半截", 不保证"后写的赢的是对的那份"。要根治需加命名互斥体 (单实例)。
    - `vib_preset_idx` 仍是会话字段 (下拉显示的"当前预设"可能不等于实际生效那套) —— v24.13 起的旧账。
    - 分发包里旧的 `Vibration.toml` (22,902 字节, 与 ACT 档同内容) 仍留 — 用户定夺是否删。

---

70. **★v24.16 「ACT1 特供」预设用户调优定稿 + 职业基底冻结 (2026-09-13, 702 测试全绿)**:

    **A. 用户原话**
    "优化一下 ACT1 特供算法预设: 连击增强 (渐进至上限) 改为0 / 打群怪几秒后自动降温 (秒,0=关闭) 调成1秒 /
    震尾多快切断 % (0=自然衰减) 调成60% / 统合衰减期 ms (越大越连贯,40-400) 修改成40% / 评分点 调成25% /
    怪物死亡 调节成40% / 玩家命中反馈 (0x01) 调整成36% / 怪物异常反馈 (0x04) 出血/中毒/感电跳字 调整成3% /
    释放技能 调整成45%。只需要调整参数即可, 这是我手动调优出来的参数。同时你要记录在文档里面。"

    **B. 逐项落点 (标签 → 字段, 别猜错)**
    | 用户说法 | 落点 | 类型 |
    |---|---|---|
    | 连击增强 (渐进至上限) | `params[6]` 35→0 | 60 槽 (预设自带) |
    | 玩家命中反馈 (0x01) | `params[16]` 65→36 | 60 槽 (预设自带) |
    | 评分点 / 释放技能 / 怪物死亡 | `rank_type_gain[0]/[9]/[14]` 20→25 / 20→45 / 45→40 | 预设自带 |
    | 打群怪几秒后自动降温 (秒) | `sustain_secs` 3→1 (+`sustain_enabled=true`) | 标量, **不进预设** |
    | 震尾多快切断 % | `tail_land_pct` 25→60 (+`tail_land_enabled=true`) | 标量, **不进预设** |
    | 统合衰减期 ms | `storm_unified_ms` 120→40 (+`storm_unified_enabled=true`) | 标量, **不进预设** |
    | 怪物异常反馈 (0x04) | `monster_abnormal_gain` 1→3 | 标量, **不进预设** |
    - 标签→槽位对照来源: `vibration_page.rs` 的 rows/rank_names 表 (评分点 idx0 / 释放技能 idx9 /
      怪物死亡 idx14; 0x01 = params[16]; 0x04 = `monster_abnormal_gain`, 该行 `pidx=usize::MAX` 说明"不占 60 槽")。
    - 标量**不接受**预设表承载 (VibrationPreset 只有 params/item_lr/rank_lr/rank_type_gain/
      rank_level_gain/rank_duration/out_smooth), 所以放 `config::act1_preset_extras`
      —— v16.8 就是为"ACT1 特供附加默认"建的钩子, 本轮沿用。
    - ⚠ `storm_unified_enabled` 默认 **false**: 只写 `storm_unified_ms` 滑块不生效, 必须一起打开
      (用户实机配置里本来就是 true, 所以这条是他手调状态的一部分)。
    - `sustain_reduce`(降温幅度, 用户实机 60) 与 `hitcap_max`(命中限频, 用户实机 1) **本轮未动** ——
      用户没点名, 且这两个是"应用预设时不会被覆盖"的标量 (extras 不写它们), 所以不写进 extras 反而
      保住了用户当前值。若用户要求连它们一起定稿, 加进 `act1_preset_extras` 即可。

    **C. ⛔ 职业基底冻结 (本轮唯一机制性改动, 别改回去)**
    - `act1_base_params()` 原先 = `default_vibration_presets()` 里「ACT1 特供」的 `params`。
    - `act_build_params_from(base, src, ...)` 只重建 0/4/9/11/12-17/35-38 + `act_rebuild_advanced`
      的组; **p[5]/[6]/[10]/[18]/[19]/[20] 等槽位原样继承 `base`**。所以"把 ACT1 特供 的连击增强
      改成 0"会经基底**静默改掉全部 39 个职业 ACT 变体** (探针实测: 剑魂-ACT 的 p[6] 本来就是 35,
      直接继承自该预设)。
    - 用户只要求调这一个预设 → `act1_base_params()` 改为 **v19.5 定稿快照** (p[6]=35 / p[16]=65 等)。
      验证手法: 改动前后打印"39 个转职 params+rank_type_gain 的 FNV 校验和"比对 ——
      **0xf96350194404a686 前后完全一致**。
    - 回归锁: `tests/config_roundtrip_tests.rs::job_act_base_is_frozen_snapshot`
      (含 `ACT1 特供 表 != 基底` 与 剑魂-ACT p[6]==35 两条断言)。
    - 反过来, `act_ladder()` 的"Extreme 档 = 75/65/55/40/20/25/10"锚点**仍然成立** (它锚的是职业
      基底, 不是预设当前表) —— 已在 `act_ladder` doc 注释里写明, 免得下一位 AI 拿预设表去"校准"它。

    **D. 交付与实测**
    - 702 测试通过 / 0 失败 (700 + 新增 2 条; `act1_preset_extras` 测试扩到覆盖全部新标量)。
    - 真机实测 (用户真实配置): 启动后持久化的「ACT1 特供」条目被 `ensure_act1_preset_position`
      自愈为定稿值 (`params[6]=0 / [16]=36 / rank_type_gain=[25,20,30,30,30,20,20,20,20,45,20,40,20,20,40]`),
      用户当前的实时标量 (sustain 1 / tail 60 / unified 40 开) 原样保留; 职业预设不变。
      → 用户**不用重新点应用**, 下次启动预设列表里的「ACT1 特供」就是定稿值; 点一次"应用"才会把
      标量也按 extras 重写 (含 `monster_abnormal_gain` 5→3)。
    - exe md5 **7ad5d0f5fbe7b7c511dec9dcd792fcb9** (9,265,664 字节); 分发包已刷新。
    - **未 commit / 未 push** (等口令)。
    - 📌 顺手记录: v24.16 只在 S1 路线有意义 (ACT1 特供 仅 S1 显示); S4 红线不动, 回归全绿。

---

71. **★v24.17 参数说明全面补"高低后果" + 一刀多怪合并默认为开 (2026-09-13, 703 测试全绿)**:

    **A. 用户原话**
    "一刀多怪合并 (群怪一刀只震一下) 默认为开 / 然后再修改一下所有参数的描述, 告诉用户, 调高了会怎么样,
    调低又会怎么样, 让用户知道高低有一个明确的概念。"

    **B. ① 一刀多怪合并**
    - 该开关的**出厂默认本来就是开** (`#[serde(default = "default_vib_true")] pub merge_enabled` +
      `VibrationConfig::default()` 里 `merge_enabled: true`) —— 没有需要改的默认值。
    - 但**用户现场配置里是 `false`** (他以前自己关过), 所以按"预设应带出完整手感"的口径, 在
      `config::act1_preset_extras` 里写死 `vib.merge_enabled = true` —— 点一次「ACT1 特供 → 应用」
      即恢复为开。
    - 回归锁: `tests/config_roundtrip_tests.rs::merge_enabled_defaults_to_on` +
      extras 测试里"反向设 false 必须被拉回 true"。

    **C. ② 参数说明补高低后果 (本轮工作量主体)**
    - 口径: 每条说明末尾加 `调高：<后果>；调低：<后果>。`; 开关类用 `开：<...>；关：<...>。`
    - 两类参数两种做法:
      * **已有说明** (on_hover_text / 元组表里的说明列): 在**原文末尾追加**, 不覆盖原文。
      * **只有名字** (label-only 的滑块/开关, 原本悬浮无任何提示): 新增
        `SorahkGui::param_hint(name) -> &'static str` 单一说明表 + `with_hint(resp, name)`
        包装控件返回值。接线 34 处 = 8 个参数表循环 (`with_hint(name)`) + 21 个独立滑块 +
        5 个开关 (`with_hint(ui.checkbox(...), "标签")`)。
      * 注意: 表循环里是 `for (name, idx, lo, hi) in X_rows` —— **没有说明列**, 所以只能用
        `name` 去 `param_hint` 查; 独立滑块的标签必须与 `param_hint` 的 key **逐字一致**
        (踩过: "移动持续震动独立于全局强度" vs 带 " (默认开)" 后缀的真实标签)。
    - 覆盖: 119 控件 → 112 有高低说明; 余 7 个是模式/分段按钮 (调试中/正常模式/震动开/震动关/
      允许高级调校/显示专家参数/马达分工), 不是参数, 有意不加。
      ⚠ 这 7 个里有"允许高级调校 / 显示专家参数"两个**视图开关**, 若用户以后也想加说明, 直接
      在它们的 `checkbox` 处补 `.on_hover_text("开：…；关：…")` 即可。
    - 工具 (留在 work/, 未跟踪不打包):
      * `work/_apply_desc_hilo.py` —— 全部说明文本的**事实来源** (标签/说明前缀 → 高低句)。
      * `work/_check_coverage.py` —— 覆盖率自检, 列出仍没有高低说明的控件。
      * `work/_dump_surface.py` —— 每个 slider/checkbox 是否带说明的来源分析。

    **D. ⛔ 本轮踩坑 (批量改字符串的纪律, 下一位别再踩)**
    1. 直接"按出现次数"替换会把高低句追加到滑块的**标签**上 (例如 `("移动步频 ms (自然步频 ~380)", 23, ...)`
       这种 4 元组的最后一个中文字面量就是标签) → 标签里出现 `\n` 会撑坏布局。
       **必须**先判定目标是不是"说明" (行内有 on_hover_text, 或元组行有 >= 2 个中文字面量)。
    2. 前缀若是**另一个标签的子串** (如 "最轻不低于原来的 %" 是 "减弱后最轻不低于原来的 %" 的子串)
       → 命中 2 次, 脚本必须报错退出而不是硬改。
    3. 插入点要用"前缀之后的第一个未转义引号", 若前缀本身**跨到字面量外面** (以 `, 33,` 结尾),
       插入点会落到下一个字面量的开引号上 → 直接编不过。所以校验必须包含"改完能编译"。
    4. 改完**必须**跑一次 `sync_and_build.sh` 再跑测试; 本轮曾把 3 个 `});` 结构写错, 靠编译抓出来。

    **E. 交付**
    - 703 测试通过 / 0 失败。
    - exe md5 **c7b25c85501ec552d34f039599468d85** (9,286,656 字节)。
    - 实测: 把启动页临时改到「通用震动」跑离屏截图 → 整页正常渲染、无 panic; 核对后**已还原**
      (源码里无插桩残留)。
    - ⚠ **分发包未能刷新**: `…测试版V2.zip` 被其它进程占用 (`os.replace` → WinError 5 拒绝访问;
      用户 06:00 刚重做过这个包, 367 条目, 新增 ACT4-DLL/ACT5-DLL/DOF手柄适配研究资料)。
      exe 已放进交付目录, **用户关掉压缩包后重跑** `python work/_pack_dist.py` 即可替换
      (脚本会替换 exe + Vibration-ACT.toml, 不动其它条目)。
    - **未 commit / 未 push** (等口令)。

---

72. **★v24.18 修「X+A 改 X 不生效」+ 五处体验调整 (2026-09-13, 707 测试全绿)**:

    **A. 用户原话**
    "已发现一个问题: 在手柄映射界面的编辑功能中, 若将键盘键位从【X+A】重设为【X】, 修改不会生效,
    仍然显示为【X+A】。另外请调整: 首次运行默认界面=完整界面; 增加退出时的模式记忆;
    「一键校对手柄按键」改成「快速校对手柄按键」; DOF 玩家状态震动默认开; 连发玩家状态默认关。"

    **B. 🐞 真凶: 追加语义用在了"设置"场景**
    - `gp_confirm_capture()` 的 `GpCaptureKind::Target` 分支原来调 **`add_slot_target()`**
      → `KeyMapping::add_target_key()` 是"拆分 + 去重 + 规范排序"的**追加**:
      已有 {X,A} 时再捕获 X → X 已在集合里 → 集合不变 → 界面照旧显示「X+A」。
      (若原集合是 {Y,A}, 追加还会变成「A+X+Y」—— 同一根因的另一面。)
    - 捕获流程本来就是"完整目标键": `types.rs` 的 `GpFlow::AwaitKb{keys}` + `E::KbCaptured`
      把 `keys+k` 合成完整组合, `E::AddAnotherKey` 用 `keys: vec![value]` 继续累加 →
      确认时的 `value` 即该槽位应当拥有的**全部**目标键 ⇒ 必须**替换**。
    - 修: 新增 `set_slot_targets(config, slot, target)` —— 先 `clear_target_keys()` 再
      `add_target_key()` (仍复用拆分/去重/规范排序), 比较前后判定"是否发生修改"。
      调用点改为它; **「鼠标映射…」保持 `add_slot_target`**(其 UI 文案就是"选一个即加入")。
    - 回归测试: `gui::gamepad_mapping::pad_capture_reconcile_tests::
      set_slot_targets_replaces_instead_of_appending`(先用 add 造出 X+A, 再替换成 X 必须只剩 X;
      并覆盖"未校对槽位不动"与"内容相同返回 false")。
    - ⛔ **教训写进纪律**: 同一份数据有两处入口 (键盘捕获 / 鼠标菜单) 时, 追加与替换必须分别命名
      (`add_slot_target` / `set_slot_targets`) 并各自有测试, 不能共用一个"看着都行"的函数。

    **C. 首次运行 = 完整界面**
    - `default_classic_mode()` 由 `true` 改 `false`(v20.4 的"经典默认开"是旧定稿, 现按用户要求改),
      同步改了字段 doc 注释与 `gui::mod.rs` 里"经典默认开"的注释。
    - 影响面: 只有 Config.toml **缺** `classic_mode` 键的配置(全新安装/pre-v20.4 老配置)会变;
      老用户配置里有键, 行为不变。老用户 Config.toml … 实测用户自己那份本来就是
      `classic_mode = false`, 无影响。
    - 实测: 全新空目录启动 → 窗口 1475×950 完整界面 + 首启向导, 生成的 Config.toml
      `classic_mode=false / minimal_mode=false` ✓。

    **D. 模式记忆: 本来就生效, 补两处缺口**
    - 实测 (改前就成立): 把 Config.toml 设成 `minimal_mode=true` 启动 → **极简小窗 538×650**
      (430×520 逻辑 @125% DPI), 说明"以极简退出→下次仍极简"**原本就工作**
      (`set_minimal_mode` / `set_classic_mode` 结尾都会 `save_to_file`)。
    - 缺口①: 设置弹窗保存时从运行时同步回来的字段列表里**漏了 `classic_mode` 与
      `window_rect_classic`**(只同步了 minimal 那两行)。弹窗是非模态的, 用户开着弹窗点「典」再点
      保存 → classic_mode 回滚成开弹窗那一刻的值 = "模式没记住"。已补两行。
    - 缺口②: `on_exit` 只调 `app_state.exit()`, 不落盘。现加 `save_to_file("Config.toml")` 兜底
      (点 × 只是收进托盘, 不走 on_exit, 不影响"托盘常驻"语义)。
    - ⚠ 提醒: 模式字段**没有**"退出时才写"的语义 —— 切换即写。新增字段时记得同时加进
      settings_dialog 的同步列表, 否则会出现同类"回滚"。

    **E. 文案**
    - 「一键校对手柄按键」→「快速校对手柄按键」, 全源码 12 处 (按钮/悬停/警告/徽标/注释)。
      二进制校验: 新串 4 处、旧串 0 处。
    - 分发包里的新手《使用说明》也要同步改字 (说明文件正文提到了这个按钮名)。

    **F. 震动默认跟随玩家类型**
    - DFO 玩家 = **开**: ① 首启向导选「是, 我是 DFO 玩家」时 `config.vibration.enabled = true` +
      运行态置位 (原来只设 dfo_player: 用户先前关过震动就不会恢复); ② 设置里从「仅用连发」
      切回「DFO 玩家」时打开 —— 用新加的 `player_from` 判断"类型真的变了"才动, 免得用户手动关掉
      震动后随便保存一下又被打回开。
    - 仅用连发 = **关**: v24.10 已有(向导选"不是" / 设置切到仅用连发 / 启动归一化三条路径) ✓ 未动。
    - 现场配置: 用户 `Vibration-ACT.toml` 的 `enabled` 原为 `false`(早先"仅用连发"时期的残留),
      已按本条请求改为 `true`(只动这一个布尔, 其余字段逐个核对无变化)。

    **G. 交付**
    - 707 测试通过 / 0 失败 (703 + 2 条新增)。exe md5 **ebc7c149ca11ad33ba5bf46224f819e9**
      (9,287,168 字节)。
    - **未 commit / 未 push** (等口令)。

73. **★v24.19 手柄隐藏 (HidHide 驱动整合) (2026-09-14, 723 测试全绿, 新增 `src/hidhide.rs`)**:

    **A. 用户规格 (2026-09-14, 逐条落实)**
    - 目标: 整合手柄隐藏能力, 解决游戏检测到物理手柄后强制进原生手柄模式、映射失效
      (提高进程优先级无效 —— 只影响 CPU 调度, 不影响设备检测顺序)。
    - 方案: HidHide 过滤驱动做**设备层**隐藏。作用域: 仅白名单游戏生效。生命周期:
      **会话黑名单 IOCTL 2056**, 条目仅存内核内存, 软件退出自动清除, 不写注册表。
      整合接口: 本软件是 Rust, 走 `\\.\HidHide` 直发 IOCTL 路线 (功能号 2048-2056;
      .NET 的 NuGet 路线不适用)。约束: 不改系统/游戏文件、不全局劫持、关软件即恢复
      (不卸载不重启)、玩家可自由开关 —— 全部满足。

    **B. 驱动侧事实核对 (源码级, 走代理浅克隆 nefarius/HidHide 逐文件读)**
    - 契约: `Shared/HidHideIoctlContract.h` — 设备类型 **32769**, 2048-2057 全部
      METHOD_BUFFERED / FILE_READ_DATA。2056=`ADD_SESSION_BLACKLIST`(输入 MULTI_SZ
      设备实例路径, 记录调用方 PID 为属主), 2057=`CLR_SESSION_BLACKLIST`(清本进程条目,
      无缓冲)。进程退出回调 `SessionBlacklistCleanupForPid` 自动清条目 (Logic.c:105)。
    - 裁决链 (Logic.c `OnDeviceFileCreate`): pid≠4 && active && 设备在黑名单(含会话) &&
      **不在白名单** → ACCESS_DENIED。所以: ① 驱动 Active 位必须开; ② 白名单进程永远可见。
    - 挂载: `Setup/install.cmd` 用 devcon 把 HidHide 注册为 **HIDClass + XnaComposite +
      XboxComposite** 三类上层过滤 → Xbox 手柄的 XInput 栈也在过滤范围。
    - 白名单匹配: **完整映像路径**, 忽略大小写 (Config.c `RtlCompareUnicodeString TRUE`) →
      我们配置里存的进程名 (dnf.exe) 不能直接用, 必须解析成全路径。
    - 控制设备 SDDL = `...WORLD_RWX` → **普通权限即可**, 宿主无需管理员。
    - **本机未安装 HidHide** (服务/目录/注册表全无) → 功能做了"未装即引导"降级,
      用户验收前需自行安装。

    **C. 方案选型: 反向白名单 (inverse) 而非"自家加白 + 全局隐藏"**
    - 关键架构事实: **震动从宿主进程发** (`vibration.rs::send_vibration` 扫 XInput 槽 0..4),
      映射输入也在宿主 (RawInput) → 若走"全局隐藏 + 把宿主加进白名单", 游戏之外的一切
      (Steam/其他软件) 也会在开隐藏期间看不到手柄, 违反"仅白名单游戏生效"。
    - inverse 模式 (2055=true + 白名单=游戏全路径): **只有列表内进程被拒**, 其余全部
      原样 —— 宿主的 RawInput/XInput 一根汗毛都不动, 作用域由驱动按进程强制执行,
      无需前台轮询。代价: inverse/白名单是驱动全局位, 会被我们临时改写 → 用快照恢复兜底;
      与其他同时操控 HidHide 的软件 (如 DS4Windows) 会互抢, 关软件即还原 (UI 有说明)。
    - 设备条目: RawInput 枚举手柄 (UsagePage 1 / usage 4·5) 取 VID/PID →
      `sweep_instances_by_vid_pid` 用 SetupAPI `DIGCF_PRESENT|DIGCF_ALLCLASSES` 全树
      扫 `VID_xxxx&PID_xxxx` → HID 兄弟设备 + USB/XnaComposite 栈一并入会话黑名单。

    **D. 生命周期 (enable / disable / 崩溃自愈)**
    - enable 顺序: 快照(active/inverse/whitelist)→`hidhide_snapshot` 落盘 →
      set_inverse(true) → set_whitelist(游戏全路径) → add_session_blacklist(实例) →
      (若原本 inactive) set_active(true)。中途失败尽力回滚快照再报错。
      顺序保证任何时刻不出现"条目已生效而作用域未就位"。
    - disable / `on_exit`: clear_session_blacklist(2057) → 按快照写回白名单/inverse/active
      → 清快照。关软件 = 手柄立即对所有人恢复可见。
    - 崩溃: 条目驱动自动清; 全局位遗留是**惰性**的 (无黑名单设备时无任何效果), 下次启动
      `startup_recovery` 读残留快照写回并清掉。
    - 手柄热插拔: 白名单页每帧节流扫描 (10s), 实例集合变化时 2057+2056 重写。

    **E. 配置与界面**
    - 新增 `AppConfig` 字段: `hidhide_enabled`(意图) / `hidhide_snapshot`(Option, 崩溃自愈) /
      `hidhide_learned_paths`(进程名→完整路径学习表, 游戏运行时自动学)。
    - 白名单页新增卡 3「手柄隐藏 (HidHide)」(**单一入口**, 不在设置弹窗重复):
      开关药丸 + 驱动在场红点提示 + 未定位进程名清单 + 生效中统计 + 原理说明。
    - 前置校验: 白名单空 / 驱动未装 / 游戏全路径未定位 / 手柄未连接 → 拒开并给出引导文案。

    **F. 测试与验证**
    - 新增 8 条单测: IOCTL 黄金值逐码对账 / MULTI_SZ 双 NUL 编解码 (空列表=[0,0]) /
      VID-PID 匹配串 / 快照 TOML 往返 / 无驱动时 toggle 行为 / 默认值。
    - 723 通过 / 0 失败 (lib+bin 双目标; 8 条新测试计入两次)。
    - 离屏截图 (临时把启动页切到白名单页, 拍完还原): 像素结构验证卡 3 渲染
      (底部内容带 y=909/950 + 1123 个文字边缘像素); 本会话模型无图像输入, 视觉复核交给用户实测。
    - cargo features 追加: `Win32_Devices_DeviceAndDriverInstallation` /
      `Win32_Storage_FileSystem` / `Win32_System_IO`; lib.rs **和** main.rs 都要注册模块
      (bin 目标的 `crate::` 与 lib 是两个 crate root —— 漏一边编不过)。

    **G. 交付**
    - exe md5 **62f7f16b98f68c7bdf9cbf8cea3fbac0** (9,337,856 字节), 已覆盖
      `E:\网页小工具\DfoVibration V3版本\SorahkDFO-新UI版.exe`。
    - **未 commit / 未 push** (等口令)。用户验收前需先装 HidHide 驱动 + 重启游戏一次。

    **H. ★v24.19a 真机适配 (2026-09-14, 用户装好驱动后"检测不到" + e2e 7/9 → 全修)**
    - **① 发布版驱动无会话黑名单**: 用户装的 HidHide 1.4.181 (github Releases) 实测 2056/2057
      返回 **87** —— 会话黑名单是驱动 master 分支功能, 未发布。→ `session_supported()`
      (零缓冲 2057 试探) 分流: 支持=2056 会话路线; 不支持=**降级持久黑名单 2051**
      (`set_blacklist(merge_blacklist(快照原黑名单, 手柄实例))`, 忽略大小写并集)。
      语义等价 (配合 inverse 白名单依旧只屏蔽列表内游戏), 区别仅是条目落在驱动注册表 →
      退出/崩溃靠快照恢复兜底。**快照扩 `blacklist` 字段** (serde default, 兼容初版快照),
      disable/on_exit/startup_recovery 连黑名单一起还原。
    - **② 白名单必须写 NT 映像路径**: 驱动把 `PsSetLoadImageNotifyRoutine` 回调里的
      **NT 路径** (`\Device\HarddiskVolumeX\...`) 存进白名单 BST 做比对; 初版学的是
      `QueryFullProcessImageNameW(WIN32)` 的 `C:\...` → **永不匹配** (e2e 实测: 屏蔽进程
      仍能看到手柄)。→ 改 `PROCESS_NAME_NATIVE`; 新增 `is_native_image_path()` (\Device\
      前缀判据), 学习表旧格式条目在进程不运行时自动删除重学。
    - **③ 陈旧报错 + 自动补开**: 驱动探测有 10s 节流缓存, 且 false→true 不清旧错误 →
      用户装完驱动回页面红字仍挂着, 以为"还是检测不到" (即用户反馈的直接成因)。
      → 扫描发现驱动到位时清掉"未检测到 HidHide"报错; 加**自动补开**: `hidhide_enabled`
      开而 `runtime_on` 关 (装驱动前就开了开关的场景), 驱动到位后自动 enable 一次
      (`auto_retrying` 标志防 enable→scan_now→enable 递归)。
    - **④ 启动路径落盘**: `restore_intent` 只改内存, 崩溃时磁盘无快照则自愈失效 →
      gui/mod.rs `new()` 里启动自动开启后**立即** save_to_file (快照或学习表脏即写);
      自愈**消费**快照后也立即回写 (e2e 第 9 项暴露: 不回写则磁盘留陈旧快照,
      每次启动都弹"已自动恢复"提示)。
    - **⑤ 交付目录旧 exe**: 说明书指向的 `DfoVibration-Sorahk.exe` 还是 09-10 版 (无此功能)
      → 本版重刷全部交付 exe。
    - **真机 e2e** (`work/_e2e_hidhide.py`): 真驱动 1.4.181 + 北通 X360 手柄 (VID_20BC);
      剧本=基线探针→启动自动开启→python(白名单内)看不到/powershell 看到→taskkill 崩溃
      →残留验证→改意图重启→自愈恢复 S0→配置快照清除。**终轮 9/9 全 PASS** (覆盖用户全部
      验收线: 白名单内检测不到 / 白名单外不受影响 / 退出即恢复 / 崩溃可自愈)。
      脚本坑: XInput 未连接码是 **1167** (非 1161); 基线探针非 0 直接退出并提示
      (手柄掉线或 **DInput 模式** —— 北通 X/D 切换后枚举为 VID_20DD 用法页 255,
      XInput 与本软件全都看不到; 软件会正确报"未检测到已连接的手柄", e2e 崩溃日志实证)。
    - 测试: 新增 4 条 → hidhide 模块 12 条 (1 条真机诊断 ignored); 全套
      **729 通过 / 0 失败 / 6 忽略**。
    - 交付: exe md5 **a5bf5dbfb3be8f1eeeaf18c1b4e88f53** (9,346,560 字节); 三个交付名
      (`SorahkDFO-新UI版.exe` / `DfoVibration-Sorahk.exe` / `SorahkDFO.exe`) 全部重刷
      (用户「副本」备份未动); 分发包 zip 重打包并校验 (369 条目)。**未 commit (等口令)**。

    **I. ★v24.19b 功能暂时下线 (2026-09-14 用户决策: "代码全部注释掉, 避免影响主功能")**
    - **非开关方案**: `src/hidhide.rs` 整文件包 `/* */` 块注释 (Rust 块注释可嵌套, 内层
      注释无损), 文件头 banner 写明重启的 5 处接线步骤; `lib.rs`/`main.rs` 的 `mod hidhide;`、
      `config.rs` 三字段 + Default 三条、`gui/mod.rs` 字段/启动块/初始化、
      `whitelist_page.rs` 调用+整函数、`main_window.rs` on_exit 块、`Cargo.toml` 三个专用
      feature (grep 确认无他用) —— **全部注释, 功能退出编译**。中途曾试过
      `FEATURE_ENABLED` 常量开关方案, 用户澄清后已撤, 恢复了 v24.19a 原状再整体注释。
    - 兼容: 旧配置残留 `hidhide_*` 字段/小节被 serde 忽略 (无 `deny_unknown_fields`),
      实测正常启动; 用户侧无需操作 (其配置 hidhide_enabled=false、无快照、驱动实测 S0)。
    - 测试: hidhide 22 条 (lib+bin 各 11) 随模块移除 → 全套 **707 通过 / 0 失败 / 4 忽略**;
      零新增警告、源码零残留引用。下线版真机验证 `work/_e2e_hidhide_off.py` **4/4**
      (旧配置启动存活 / 全程驱动 S0 / 关闭后仍 S0)。
    - 交付: exe md5 **4a4be8c9bb1d39d33de4679248671237**; 交付名重刷 + zip 重打包。
      **未 commit (等口令)**。重启功能时: 按 hidhide.rs banner 5 步取消注释 → 重建 →
      重跑 `work/_e2e_hidhide.py` (真机 9/9 基线)。

74. **★v24.20 多客户端震动适配 + S1/S4 实时切换 + 问号界面文案 (2026-09-15, 707 全绿)**:

    **A. 用户规格 (逐条落实)**
    1. 震动适配: 目标 `E:\DOF LX\DfoVibration_OLD_40JP` (客户端 ARAD.exe) 与
       `E:\DOF LX\DfoVibration_90CN` (客户端 E:\Game\90CN\DNF.exe); 参照 ACT1/ACT4
       实现方式; **不强制管理员**。2. 问号界面: S4 按钮「(推荐)」摘除; S1 按钮加「· 推荐」。
       3. S4 说明句下新增「选哪个版本都可以，算法不同，都是通用的。」
       4. S1↔S4 问号界面切换实时生效 (算法+震动反馈)。

    **B. 现状盘点 (动手前的关键事实)**
    - ACT1/ACT4/ACT5 早已实现: ACT4 客户端目录同时有 DNF.exe (宿主按名注入即覆盖);
      ACT 系 install_*.bat 都把各版 DLL 统一改名部署成 `DfoVibration_OLD.dll`。
    - 40JP: DLL (build_40jp.bat → DfoVibration_40JP.dll) 已完成, install 后以 OLD.dll
      名部署; 缺的只是宿主认识 ARAD.exe (现由 DfoVibration_40JP_Loader.exe 注入)。
    - 90CN: DLL 生产版 v6.0 已部署 (`E:\Game\90CN\DfoVibration.dll`, 协议 v2 shm
      与 90US 完全同构); 缺的只是宿主注入 (现由嵌 requireAdministrator 的
      DfoVibration_90CN_Loader.exe 注入 —— 正是"强制管理员"的来源)。
    - **提权实测**: 90CN 客户端外挂 manifest=highestAvailable → 游戏进程已提权
      (OpenProcess PROCESS_ALL_ACCESS err=5); 非提权宿主注入必败。
    - **highestAvailable 静默性实测**: ShellExecuteEx + SEE_MASK_FLAG_NO_UI 对带
      highestAvailable 外部 manifest 的探针 exe **成功启动** = 本机 (管理员账户,
      ConsentPromptBehaviorAdmin=5) 静默提权无 UAC 弹窗。

    **C. 实现 (全部在宿主 `SorahkDFO源码`)**
    - `auto_inject.rs` 重写: `CLIENTS` 形态表 (进程名 × 路线 × DLL 名) —— 老一代
      (OLD.dll): DNF.exe / DNFACT4.exe / DNF ACT4.exe / DNFACT5.exe / DNF ACT5.exe /
      ARAD.exe; 新一代 (DfoVibration.dll): DNF.exe。路线门控只注同代;
      客户端目录含 `us_extend_dll\DfoVibration.dll` (90US 自挂载) 绝不注入
      (顺带修掉旧版 S4 路线把 OLD.dll 注进 DNF.exe 的双采集器隐患);
      INJECTED_PIDS 按本轮在场裁剪 (重启重注入/失败重试); DLL 定位宿主目录→客户端目录;
      `SORAHK_NO_AUTO_INJECT=1` 测试开关。
    - **宿主 manifest highestAvailable** (`resources/sorahk.manifest` +
      `sorahk_manifest.rc`): 管理员账户静默随权 → 注入通 + SendInput 对提权客户端通
      (UIPI 隐患一并修); 标准账户不提权 = 永不强制管理员。**仅 SORAHK_MANIFEST=1
      (sync_and_build.sh) 时嵌入** —— 普通 cargo 构建/测试不带 (否则测试可执行文件
      os error 740 提权才能跑, 开发循环断; GNU 工具链也没有 /MANIFEST:NO)。
    - `vibration.rs`: 线程内 `legacy` 曾线程启动读一次 (2332 行) → `let mut` +
      每轮循环顶刷新; 切换 ≤6ms 生效 (参数槽/引擎字段本就每帧同步)。
    - `guide.rs` + `settings_dialog.rs`: 推荐标记互换 + 新增一句 (4 处文案字节验证入包)。

    **D. 教训**
    - **ShellExecute 启动无法携带自定义环境块**: 冒烟测试用 ShellExecute 起交付构建,
      kill-switch (SORAHK_NO_AUTO_INJECT) 没传进去 → 对运行中的 90CN 客户端真实注入了
      一次 (生产 DLL 与用户 Loader 同路径文件, 无害但越权; 遗留一个提权宿主实例需用户手关)。
      **规矩: 真机客户端在跑时, 验证一律用无 manifest 开发构建 + Popen (可带 env)。**

    **E. ★v24.20a 修订 (2026-09-15 用户决策: 不默认管理员运行)**
    - 交付 exe 撤销 highestAvailable manifest (回到 asInvoker; `SORAHK_MANIFEST=1`
      门槛保留但默认不开 —— 恢复路径写进 build.rs/sync_and_build.sh 注释)。
    - 90CN 场景 = 使用说明引导: 新增【特别注意：90CN 客户端】块
      「如果要在90CN里面使用本软件适配震动，请务必右键管理员运行」; 其余版本无需管理员。
    - auto_inject 注入遇访问被拒 (E_ACCESSDENIED) → 明确提示右键管理员运行。
    - exe md5 **582ae214b96e33af8625da69730fd988**; 三交付名 + 分发包重刷校验通过。
    - 90CN 侧联动: 90CN会话交接_20260915.md §八已补注 (v24.20a 改道版)。
    - **未 commit (等口令)**。真机验收清单: ① 90CN: **右键管理员运行宿主** + 客户端 →
      日志 `[auto_inject] DNF.exe pid=… injected …DfoVibration.dll (路线=S4+)` 震动通;
      ② 40JP/ACT 系: 普通双击即可 (ARAD.exe 无 manifest 不提权); ③ 问号界面切 S1↔S4 →
      算法立即换 (无需重启); ④ 两处按钮文案 + 新增句。



75. **★v24.21 手柄编辑面板「完成修改」按钮 (2026-09-15, 709 全绿)**:
    用户附截图反馈: 点图上的键进入单键编辑面板 (第 1 步) 后没有明确出口。新增
    `GpEvent::FinishEdit` (任意编辑子步骤 → Idle, 与 Cancel 只回退一层语义分离,
    单测锁定) + Selected 面板底部全宽主按钮「✓ 完成修改」(悬停提示可随时再点键进来改);
    捕获临时状态清理提取 `gp_capture_cleanup()` (取消/完成共用)。exe md5
    `eb5f49ac51f54f3d49eb3e3112122c9c`。未 commit (等口令)。

76. **★v24.22 🐞修 v24.20 注入回归 (2026-09-15, 721 全绿, diagnosing-bugs 流程)**:
    症状: 90CN (本机) + ACT4 (远端用户) 全部「未连接」, 管理员无效。根因: v24.20 路线门控
    —— 只注入与所选路线同代的 DLL, 路线设错 (= 本机 S1 路线玩 90CN; ACT4 用户停在默认
    S4) → 整条注入被跳过 (旧版无条件注入所以从未暴露)。修复: `pick_dll_to_inject` 纯函数
    + 六场景单测 (先复刻缺陷看红 3 处, 再改**部署真值优先**: 客户端目录部署哪代注哪代,
    路线仅定优先级; 90US 自挂载不注入; 宿主目录只兜底 OLD.dll —— 新一代文件名跨客户端
    共用, 宿主目录同名文件不可信); 注入日志落盘 vib.log (eprintln 在无控制台 GUI 全丢,
    本次排查无迹可寻的教训); 代次与路线不一致打【提示】。判定环纪律: 红(S-A/S-B/S-D)
    → 绿(6/6) → 全套 721。exe md5 `647d3bf8e2c0e9c2d0efb2682c0e5681`。未 commit (等口令)。

77. **★v24.23 注入智能识别 (2026-09-15, 735 全绿)**: 同名 DLL 免改名 —— 各 profile 构建
    内嵌 target= 身份串 (实测 ACT1/ACT4/ACT5/40JP/90CN 各自命中且互不串扰), `dll_profile_tag`
    读字节辨身份; 客户端身份 = 进程名直判 + DNF.exe 借目录 (单代在场才采信标签, 两代并存=
    歧义交路线优先); 注入规则 = 匹配注入 / 全无标签按部署 (提示未验证) / **冲突拒绝且不退回
    无标签候选**。13 场景单测。事故: 切片脚本误删文件中段 + sync 覆写构建副本 → 从 git 原件
    全量重建 (work/_rebuild_auto_inject.py); 教训已录 CHANGELOG。exe md5
    `7db9a7014225201eba84d7f4a0adb779`。未 commit (等口令)。

78. **★v24.24 路线与 DLL 彻底解绑 (2026-09-15, 739 全绿)**: 用户要"S4 客户端 + S1 预设"。
    现状确认: v24.22 起 DLL 注入跟部署走、与路线无关, 切路线即换预设/算法 (DLL 不动)。
    本次移除最后一处路线影响: 同目录两代 DLL 并存且身份不明 → **拒绝 + 日志指引**
    (原按路线裁决 = 版本绑定 DLL 且盲选可能注错崩游戏)。选择顺序: 身份匹配 → 目录
    无标签 (部署真值优先) → 明确冲突拒绝 → 标签互相矛盾拒绝 → 两代**无标签**并存的
    退化平局才按路线排序。15 场景决策单测。exe md5 `e71dd964ab88dbb38f3e6458fbea9a32`。
    未 commit (等口令)。

79. **★v24.25 收官排查 (2026-09-15, 739 全绿 + 沙箱 10/10)**: 通读重建后的 auto_inject.rs
    + 沙箱全链路实测 (work/_sandbox_chain_test.py: 32 位替身客户端 + 真版 DLL)。修 3 处:
    拒绝警告每实例一次 (原 ~40 行/分钟刷 vib.log)、注入失败按 (pid,错误) 去重、注释错挂。
    实证: 90CN 标签识别→跨位注入→shm 握手→PID 去重 全链路通; ARAD+ACT4 版冲突→拒绝+
    节流。记录在案: LoadLibraryA ANSI 路径依赖系统代码页 (预先存在, 中文系统实测可用)。
    exe md5 `82946cd38de0573be5bc74276731bd11`。未 commit (等口令)。

80. **★v24.26 目标键允许重复 (2026-09-15, 743 全绿, diagnosing-bugs 判定环)**:
    用户报「↓+Z+Z 设不上」(第二个 Z 被 v21.7d 去重吞掉, set_slot_targets 判"没变化"
    拒绝)。修复 = **去重移除但两个旧修复全保**: v24.18 替换语义不动 (回归测试原样绿)、
    v21.7d 规范排序保留 (稳定排序, 重复键保持捕获顺序)、大小写规范化保留。
    运行时: 连发回放执行器按"组内无重复"拆先后和弦 (↓+Z+Z = ↓+Z 同按 → Z 再按;
    split_chord_groups 纯函数 + 单测); 按住模式不拆组 (重复 KEYDOWN/KEYUP 无害)。
    旧测试按授权更新 2 处。exe md5 `25833682425870b4a015a0902f4c04a4`。
    ⚠ 分发包被用户改名 V4正式版 (内含旧 exe), 重打包成品暂存 .zip.tmp 等占用解除;
    repack 脚本已改指 V4。未 push (等口令, 随下一条一并上交)。

81. **★v24.27 组合键模拟手速 (2026-09-15, 741 全绿)**: 用户实测 ↓→→Z 出 ↓→Z (v24.26
    拆组组间仅 1ms, 游戏分辨不出两次 →), 要求模拟人类手速。查证: 现有 interval=整组
    重发周期非键间隔 → 新增 `combo_key_gap_ms` (默认 40ms, 0=旧同按): gap>0 时
    MultipleActions **逐键顺序执行** (按下→保持 event_duration→弹起→gap);
    AppState 原子实时读 (spinner 即改即生效); v24.26 拆组 (split_chord_groups) 被取代
    移除。连发页新 spinner「组合键每键间隔」。exe md5
    `f1f3885c94526755930ee6721c532c77`。未 push (等口令)。

83. **★v24.29 白名单结构优化 (2026-09-21, 743 全绿, 用户实测通过) + ★v24.30 深色配色重制 v5
    (2026-09-23, 743 全绿, 逐页截图验收) —— 两次均经 GitHub PR 流程上交**:
    - **v24.29 (白名单)**: 旧结构 = 纯进程名列表按名去重 → 同名不同版本 exe (A/B 版 DFO.exe)
      第二条加不进去。现条目语义扩展 (仍 `Vec<String>`, 旧配置零迁移): 纯名 = 任意路径同名进程;
      含 `\`/`/` 的完整路径 = 只匹配该路径。匹配抽纯函数 `state::whitelist_entry_matches`,
      前台进程缓存改存完整映像路径; 两 UI 入口 (白名单页 + 设置对话框) 浏览登记完整路径、
      去重整串忽略大小写。判据 = 新增两版本场景回归测试。**用户实测通过** —— 顺带定位到
      其真实场景: DFO60US 启动器实际拉起 `DFO_fixed_v3.exe` (启动器二进制内引用 3 次),
      而白名单登记的是同目录另一个 `DFO.exe` (2010 原版) → 版本不同名同, 正是本版解决的场景。
    - **v24.30 (配色)**: 用户"深色页面不好看" → v4 三阶灰全带紫调 (色相 250°/饱和 25%) 整屏糊、
      强调紫大面积饱和块、语义色互斗。v5 "Graphite Indigo": 骨架中性冷灰 (bg #0C0F15 /
      card #1B202B, 层间步进 1.07~1.19), 强调靛蓝族 (亮档 #818CF8 只作小元素 /
      **深档 #4F55E8 承担大面积行动区**); 新增令牌 **`on_emphasis`** 修掉 31 处
      "白字压浅色实底" (暂停/恢复/确认/页签滑块/键位徽章/设备弹窗按钮, 原 ~2:1 看不清);
      亮色主题零变化。工具: `work/_palette_check.py` (对比度 + 层间步进核算) +
      `work/_shot_pages.ps1` (PrintWindow 逐页截图, **必须带 SORAHK_NO_AUTO_INJECT=1**)。
    - **上传流程改为分支 + PR** (用户 09-23 指定, 见第 42 条绝对守则): 开
      `release/vX.Y-主题` 分支 → push → API 建 PR → merge → 删分支 (远端+本地)。
82. **★v24.28 🐞修中文目录注入失效 (2026-09-15, 741 全绿 + 沙箱判定环)**: 玩家报
    宿主放中文目录 → 震动接收失效。判定环: 沙箱 --dir-suffix 参数化, 中文目录红
    (injected 假成功 + 无 shm; ASCII 同代码 10/10) → 差异变量锁定路径编码。根因:
    LoadLibraryA + Rust as_bytes 的 UTF-8 字节, 远程按 GBK 解码成乱码 → 静默加载失败,
    且不查远程线程退出码 (假成功)。修复 = **LoadLibraryW + UTF-16LE 路径 + 退出码
    校验** (0 → 报错重试)。更正 v24.25 的错误结论 (当时沙箱实际在 ASCII 的 %TEMP%)。
    exe md5 `b81d5c2be9c8eb1d4567e6644babcd91`。未 push (等口令)。

84. **★v24.33 🐞修键盘卡片点击↔键位错位 (2026-09-25, 全量测试 0 失败, 等口令)**: 用户实测
    「点 G 选中 H」(且 S 的绿标错画在 D)。根因 = 键位表生成器把浮点格式化成 1 位有效
    数字 (Python `{:.1}` 对浮点 = g 通用格式 → `2e+02`, 不是 `{:.1f}`!), 102 键坐标全损坏
    —— H 表值 300 vs SVG 335 → 热区左移一个键位盖住画出的 G; D 表值 200 == SVG 200 纯属
    舍入巧合, 所以错位只在部分键上肉眼可辨。修复 = `work/_fix_kb_table.py` 以 SVG rect
    为唯一真值逐键回填 (102/102 精确一致; 期间 v1 修复脚本同样踩 `{:.1}` 假修 —— 写盘后
    "文件没变"其实是坏格式生成的字符串与原值相同, 加 fsync+读盘断言才定位); 新增回归
    守卫 `keys_table_matches_svg_geometry` (双主题 SVG vs 表逐键断言, 键位漂移即红)。
    离屏静默验证 (临时默认页 Turbo + 自造 S→S/X→X 配置, 零前台干扰): 绿标精确落在画出的
    S、X 键上 (证据 work/_kbverify/)。工具新知: **winit 0.30 的输入消息无法 PostMessage
    合成** (WM_KEYDOWN 空操作 / 鼠标事件被吞; WM_CLOSE 可达 → 关闭确认框能弹) —— UI
    交互 E2E 只能真点击 (扰焦点) 或「临时默认页 + PrintWindow 截图」
    (`work/_verify_kb_click.ps1`; ps1 必须 UTF-8 BOM 否则 PS5.1 按 ANSI 读中文注释炸解析)。
    exe md5 `fb6f967cdb75e5d54a2ba18ab9bca8de` (四交付名重刷: SorahkDFO-新UI版 /
    DfoVibration-Sorahk / SorahkDFO / dist\Sorahk\Sorahk.exe)。本地已 commit 未 push (等口令)。

85. **★v24.33 键盘卡片追加: 点绿键 = 移除同名连发 (2026-09-25, 全量测试 0 失败, 等口令)**:
    用户需求「再次点击绿色的按键映射则可以删除」。绿键原先不可点, 现点击直接删除该映射
    并弹绿色反馈条 (「✓ 已移除 S→S 连发 — 点错了? 可撤销」+ 撤销恢复/知道了); 撤销按
    原索引插回**完整原映射** (自定义间隔/时长等参数不丢), 若该触发键已被重新占用则撤销
    自动作废 (不产生重复触发键)。悬停提示改为「点击移除 (可撤销)」。纯函数
    `remove_same_name_mapping` / `restore_removed_mapping` + 单测 (大小写不敏感/原索引
    插回/占用作废/不存在键)。注意 `AppConfig::default()` 自带出厂 Q→Q 映射 —— 单测构造
    配置时须先 `mappings.clear()` (首写踩坑)。exe md5 `7110aa507415f2312e3349108e215439`。
    **同日二次迭代 (用户要求改暂存模型)**: 「确认添加连发」更名**「确认修改连发」**;
    点绿键不再立即删, 改为**标记移除** (红描边 + 「待移除」红 chips, 再点取消),
    所有增删由确认键一次批量生效 (`apply_pending_changes`: 先移除后添加, 单次落盘
    热重载, 已占用触发键跳过防重复; 无暂存变更时按钮置灰)。撤销条/restore 助手
    随之删除 (暂存可反悔, 无需 undo)。交付: SorahkDFO-新UI版 / SorahkDFO /
    dist\Sorahk 已重刷; DfoVibration-Sorahk.exe 用户运行中锁文件, 待其关闭后补刷。
    **三次迭代**: 确认键隔壁加「取消修改连发」(清空已选+待移除+冲突询问, 不碰配置,
    无暂存时置灰)。exe md5 `5be53e7952a36f17f48c6ec829021ea8` (四交付名重刷:
    上一轮 DfoVibration-Sorahk.exe 被用户运行锁定, 本轮用户关闭后补刷成功)。
    已上交: PR #3 合并 acfc4aa (2026-09-25)。

86. **★v24.34 60US 老版客户端震动适配接入 (2026-09-25, 方案A 宿主接管注入, 全量 0 失败, 等口令)**:
    用户指定接入 `E:\DOF LX\DfoVibration_OLD_60US` (60US 采集 DLL 项目, 与 ACT4/ACT5 同类)。
    两轮后台探查定案: (1) 60US DLL 与 ACT1 同源 (`common/vib_protocol.h` 逐字节一致), shm v2
    协议/事件枚举/去抖节奏全同, 宿主消费层零改动; (2) DLL 自做四路分流发归一化 ACT1 语义
    标志位 (0x01 命中/0x02 受击/0x04 特效/0x10 特殊/0x20 DOT), 宿主 FONT 分类零改动;
    (3) 部署版 `E:\Game\DFO\DfoVibration_OLD.dll` 字节含 "60US"x3 无其他标签,
    `dll_profile_tag` 身份判定干净。实现: `auto_inject.rs` 进程名表 += DFO.exe/DFO_fixed_v3.exe
    (后者为 v24.29 白名单轮实测真身; 启动器误注由 DLL 8 字节签名守卫兜底拒装),
    PROFILE_TAGS += 60US, `client_kind_from_process` 直判 "60US"; 决策单测 +3 (身份匹配/
    冲突拒注/进程直判), 注入模块 18 全绿。震动参数/预设走 S1 (ACT 老方案); 独立 Loader 可退役
    (共存亦无害)。已知边界 (上游现状非回归): 玩家对象未定案 → 移动/走位事件本就不发;
    ACCUM/VOICE/RESULT/FINALE/ATHIT/COMBOUI 锚点未定位 → 对应通道暂无事件。
    exe md5 `93d39a8baa3b06b0057e1f7ea5130fdf` (四交付名重刷)。已上交: PR #4 合并 276ac29 (2026-09-25)。
87. **★v24.35 序列宏 × 目标键/连发 冲突审计与修复 (2026-09-25, 全量 0 失败, 已上交 PR #5)**:
    用户提问"设了目标键又设序列宏, 会不会先按目标键再跑序列?"。核查结论: **引擎本就是
    "序列接管输出"** (`keyboard.rs` 慢路径序列分支派生 seq-runner 后立即 return, 目标键永不
    模拟), 不会双按; 但实锤 6 处**静默冲突**并全部修复:
    (1) **解析失败不再回退目标键** — 旧行为退回普通模式只写 eprintln, 用户视角"连招变单按"
    且 GUI 仍显示旧序列; 更糟: 目标键为空 + 序列坏时占位 `KeyboardKey(0)` 会真被
    `simulate_press` 注入 (scancode 0 down/up)。现在整条映射不生效 + 日志 + GUI 红条。
    (2) **序列条目边沿触发一次** — 旧行为序列条目不建档, 按住触发键期间键盘自动重复每次
    走慢路径、上一轮跑完立即重跑 = **变相连发** (与"序列停用连发"自相矛盾)。现在登记占位
    `DevRuntime{is_sequence:true}`, 快路径 `if rt.is_sequence { return }` 吞掉重复。
    (3) **抬起映射在序列模式下生效** — 旧行为 Released 查无条目 → `release_targets` 静默
    失效; 现在序列条目 Released 只发 release_action 不松占位键 = 「按下出连招、抬起收招」;
    暂停/退出 drain 对序列条目跳过补松开。
    (4) **重推奔跑与序列互斥补漏** — turbo/double_tap/lock 都有 `&& sequence.is_none()`,
    唯独 run_enabled 漏了 (运行时虽死但数据双真 → GUI 误显示)。
    (5) **配置 reload 强制作废占位条目** — 自查补修: 一次丢失的"抬起"会让该触发键永久被
    快路径吞掉 (序列再也触发不了), 现按修订号移除。
    (6) **GUI 明示** — 连发页序列非空时目标键行「🔒 已由序列宏接管」+ 捕获按钮灰掉
    (chips 仍可移除), 连发/锁定/简易奔跑/重推奔跑全灰 + 提示; 抬起键显示"序列模式下生效";
    序列编辑器顶部**解析失败红条** (引擎不回退了, 必须当场可见); 手柄页槽位提示区分
    "已接管"/"解析失败"(红字, 该槽位映射已死)。
    回归测试 +4 (解析失败整条跳过 / run 门控 / 序列条目建档-重复吞掉-抬起移除生命周期 /
    reload 后占位条目清除)。exe md5 见 v24.36 条目 (v24.35/v24.36 同一 PR 上交)。
    已上交: **PR #5** 合并 `3dac8ae` (2026-09-26)。
88. **★v24.36 首次进连发映射页卡顿根治 (2026-09-25, 全量 0 失败, 已上交 PR #5)**:
    用户反馈"每次打开软件切到连发映射页会卡一下, 之后就正常; 本软件定位极致流畅"。
    **实测定位 (分段计时, 非猜测)**: 首次进页那一帧在 **UI 线程**同步做完键盘 SVG 全链路 =
    `load_system_fonts()` 全系统字体扫描 **425ms** (键盘 SVG 有 102 个 `<text>` 键帽字形,
    resvg 必须解析字体才能成形) + usvg 解析 (含逐字成形) **407ms** + 真实像素渲染 **12ms**
    ≈ **单帧冻结 870ms**。六项修复:
    ① **后台预热** (`gui/mod.rs` 新增 `svg-prewarm` 线程 + `PrewarmTex` channel +
    `ensure_texture_prewarm/poll_texture_prewarm`, main_window 每帧非阻塞驱动;
    `egui::Context` 本就 Send+Sync 可跨线程 `load_texture`, 完成时 `request_repaint` 唤醒) →
    页面首帧**冻结 0ms**;
    ② **进程级缓存** (`keyboard_quick.rs`: `SYSTEM_FONTDB` = `Arc<fontdb::Database>` +
    `TREE_LIGHT/TREE_DARK` = `Arc<usvg::Tree>`) → 缓存命中 **870ms → 16ms**, 主题切换不再冻结;
    ③ **删除无用字体扫描** (`gamepad_mapping.rs`: 手柄 SVG 无 `<text>` 却同样扫了全系统字体)
    → 该页首帧 **800ms+ → 6ms**;
    ④ **预乘直通** `ColorImage::from_rgba_premultiplied` (tiny_skia 输出即预乘) — 省掉 750 万
    像素的"反预乘再预乘"往返, 顺带修半透明边缘精度;
    ⑤ **主题切换不空白**: 纹理按主题缓存, 切换期间继续显示旧纹理, 后台渲染完自动替换;
    ⑥ **键盘卡片削减每帧分配**: 102 个键的悬停提示由"每帧无条件 format!"改为仅悬停时构造
    (60fps 下每秒省 6000+ 次分配)。
    回归测试 +1 `svg_raster_is_correct_and_thread_ready` (尺寸断言 + **预乘不变量**
    channel≤alpha, 误喂未预乘数据立刻红 + 跨线程建纹理可用性 + 缓存耗时上限守护;
    `--nocapture` 打印冷/热分段数据供后续对照)。exe md5 `49305a5f9576d80c6ce1546c74b1ee78`
    (DfoVibration-Sorahk_v24.36_进页卡顿修复版.exe)。已上交: **PR #5** 合并 `3dac8ae` (2026-09-26)。
89. **★架构重构 R1: A+B+C+D+G 一口气落地 (2026-09-27, 功能零变化, 789 测试全绿, 未上交)**:
    用户需求 = 保留全部功能下重构/拆分, 解决①编译测试慢②代码杂乱耗 token; 另立标准规范。
    方案评审报告选定 A(管线)+B(state 拆分)+C(GUI 拆分)+D(参数单一事实源)+G(导航卫生),
    E(workspace)与 F(i18n) 明确不做 (E 缓期见 ADR-0001)。
    - **A/管线**: `sync_and_build.sh` 默认 `--profile iter` (opt-1/无LTO/增量; 改→测 6-30s,
      交付才 `--release`) + 同步先删后拷 + `run_tests.bat` 4遍制→1遍制 (ADR-0004)。
      实战补遗: 沙箱 CARGO_HOME 重定向到中文路径 → MinGW ld `cannot find -lwindows.0.53.0`
      (中文路径铁律变体), 脚本内置 ASCII CARGO_HOME; 会话内手动 cargo 还需 ASCII TMP/TEMP
      (doctest 对象文件同病); `| tail` 掩码退出码的坑再踩一次, 全部写进 ADR-0004 与规范。
    - **G**: `src/hidhide.rs`(1005行冻结实现) 移出编译目录 → `docs/frozen/hidhide.rs`
      (banner 增"步骤0 移回 src" + lib/main/config 注释指向新路径); 侦察所称 4 个"低引用
      pub fn" 经核实均为真实跨模块引用或本就私有 → 不做收窄 (数据先于假设)。
    - **B**: `src/state.rs`(5678行, AppState 122字段+3086行单impl) → `src/state/` 十文件
      (mod/types/events/turbo/inject/mappings/key_names/whitelist/vib_mirror/tests);
      纯搬家, `Arc<AppState>` 接缝不变; 内嵌测试(1580行)归位 tests.rs。
    - **C**: 四大 GUI 热点页拆解 — `vibration_page.rs`(3577)→目录五文件 + 2770行单函数
      →主编排+10分区方法; `settings_dialog.rs`(2610)→主编排+6分区方法(各段内部自取
      temp_config 快照, should_cancel 经返回值回传); `gamepad_mapping.rs`(3178)→目录九文件;
      `turbo_page.rs`(2410)→目录五文件。方法可见性 pub(super)→pub(in crate::gui)/pub(super)
      与拆分前严格等价; 教训: egui 闭包内长借用 (`let p=&self.app_state…`) 与整 self 方法
      调用互斥, 抽方法需整体一步到位; 顺带清掉两个历史遗留孤儿 doc。
    - **D**: 震动 60 槽参数单一事实源 (ADR-0002) — `vibration/params.rs`:
      P_* 常量 + `for_each_named_param!` 宏表 (0-18 具名槽位) 唯一生成
      `params_from_config`/`config_from_params` 双向映射 (19-59=advanced 位置段);
      state.vib_mirror 与 gui.sync 改为委托; 引擎算法/TOML 字段/参数值零改动;
      +2 守卫测试 (特征值往返逐字节恒等 / P_* 对账), act_variants 校验和 + config_roundtrip
      全绿 = 手感等价性证明。
    - **规范交付**: `docs/开发维护规范.md`(强制性: 构建/流程/代码/测试/发布) +
      `CONTEXT.md`(领域词汇+模块地图) + `docs/adr/`(ADR-0001..0004) + AGENTS.md 重写。
    - **R1 终验 (2026-09-27)**: 全量 789 测试全绿 (lib 354 + bin 381 + 集成 54, 0 失败);
      release 交付构建通过 (3m53s, 与 v24.36 的 3m59s 同级; exe md5 `bafbbc67f0de554b112b88b3396783bd`,
      E:\Sorahk-build	arget
elease\sorahk.exe, 未覆盖项目根交付别名); 冒烟视觉验收通过
      (work/r1_smoke_default.png: 新 exe 离屏启动渲染正常 —— 侧边栏/SVG 热点/震动状态/向导弹窗,
      SORAHK_NO_AUTO_INJECT=1, 全新工作目录未触碰用户真实配置); **逐页交互走查 + 真机连发/震动
      手感回归 = 待用户实测** (重构为纯结构搬家, 渲染次序逐块保序)。环境敏感测试
      (`poller_captures_synthesized_keys`) 在锁屏/无人值守会话会假失败 —— 对照 HEAD 复测定性,
      属环境非回归。
    - 每步独立 commit (fa6bb05..6ef1742 共 21 个), 可单独 revert。已上交: **PR #6** 合并 `bf5c819` (2026-09-27), CI 首次全绿。
90. **★R1 防冲突复审 (2026-09-27, 应用户"以防万一"要求, 全部通过)**: 用 diagnosing-bugs
    纪律建了**红绿灯反馈环**再审计, 防止"看起来没问题"的自我确认:
    - **工具**: `work/_r1_equiv_check.py` (留存, 可随时重跑) — ①多重集校验: 6 次拆分的原始
      文件 vs 新文件全体, 归一化(剥可见性修饰/括号行/use/属性)后逐行对账; ②序列级校验:
      C1b/C2 动过手术的 16 个区块, difflib 逐行对比 (多重集抓不到相邻行对调!)。
    - **红绿灯证明**: --mutate 注入"马达区相邻两行对调"变异 → 校验器立刻 ✗ 精确定位;
      还原后 16/16 复绿。工具本身红-绿能力已实证。
    - **结果**: LOST 52 行全部对上已知编辑 (D2 委托 43 + 设置 guard 重写 1 + include 路径
      2 + cargo fix 冗余消除: .clone()/_i/_is_release — 均编译器证明行为等价); ADDED 199 行
      全部对上已知新增 (方法签名/调用点/前导行/mod 声明/再导出/D2 宏表)。16 个手术区块
      内容行序列与原始**逐行一致**, 渲染次序保序实锤。
    - **冲突语义矩阵全绿**: 预设切换键冲突 (v24.31 语义) / 序列×目标键 (v24.35) / 路线隔离
      S1-S4 (v24.15) / 白名单双版本 (v24.29) / ACT1 特供校验和 (v24.16) / stuck_key /
      job_import / config 往返 —— 789/789, 0 失败。
    - **风险扫描零新增**: dbg!/todo!/unimplemented! 零; glob 再导出重名零 (model/capture/
      helpers/svg); INIT_DONE 恰好 1 处; 交付别名 (DfoVibration V3版本\ 下 3 个 exe) 未触碰。
    - 结论: 未发现重构引入的冲突/顺序/语义漂移 bug。剩余风险 = 真机手感 (待用户实测) 与
      逐页交互走查。
91. **★R1.1 长期保障层 (2026-09-27, 用户目标"长期使用", 零运行时语义变化)**:
    - **反向依赖修复**: XInputDeviceInfo / HidDeviceInfo 从 gui/device_manager_dialog 归位到
      生产者侧 (xinput.rs / rawinput.rs) —— 消除驱动层→GUI 层的两条反向边。
    - **架构守卫测试** (`tests/architecture_tests.rs`, +5): GUI 外禁 crate::gui / gui 模块
      依赖允许清单 / config 叶子化 / serde 契约快照 (VibrationConfig 79 键 + AppConfig 29 键,
      TOML 字段冻结契约首次机器看守; 新增字段更新 EXPECTED 常量, 改名删除先过 ADR)。
    - **基础设施**: rust-toolchain.toml 钉扎 1.96.0-x86_64-pc-windows-gnu (E:\Sorahk-build
      暂不钉, 装 1.96.0-gnu 后再钉) · .github/workflows/ci.yml (PR 自动构建+测试, runner
      MSVC 尽力校验) · git tag v24.36 / R1-架构重构。
    - **docs/cookbook.md**: 六张扩展配方 (加震动参数/加 GUI 页面/加客户端形态/加设置项/
      发版/重构安全网), 每张标注会拦住你的守卫测试。
    - 决策: ADR-0005 (三层长期保障: 契约护栏/演进食谱/工程基础设施)。
    - 验证: 守卫 5/5 + 全量 794 全绿。上传仍等口令。
92. **★R1.2 用户文档 + 发行包 (2026-09-27, 已上交 PR #7 → 合并 `ac120bf`, 分支已删)**:
    - **README 重写为用户向**: 一眼看懂用途 → 六大功能(截图) → 快速上手 5 步 → 客户端 DLL
      对照表 → FAQ(应急热键 Ctrl+Alt+Shift+A / 杀毒误报 / 分享配置) → 维护者入口。
      截图 6 张在 docs/images/, 由 work/_shot_readme.ps1 自动化生成
      (空 scratch 配置 → 依次关三个首启向导: 是→S1推荐→开始使用 → 逐页抓帧+暗色+设置弹窗;
      ⚠ 脚本必须 UTF-8 **单 BOM** 保存, PowerShell 5.1 才能正确解析中文)。
    - **旧说明转维护者向**: docs/使用说明.txt + 更新说明.txt (v1.6 时代) 删除, 内容并入
      docs/交付与部署说明.md (交付物构成/部署规则/日志排障/应急保险) 与 CHANGELOG。
    - **发行包**: `（适配ACT手柄震动+连发映射）DfoVibration-Sorahk_R1.1正式版.zip` (7.6MB,
      老包 43MB → 剔除全部 DLL 源码树/编译缓存): 新 exe (d5621913…) + 7 客户端 DLL 产物 +
      使用说明.txt + Vibration*.toml 模板 + 手柄映射键位参考.png。
      GitHub Release: tag **R1.1**, 资产 `DfoVibration-Sorahk_R1.1.zip`
      (⚠ GitHub 资产名不允许中文, 自动替换; 本地 zip 保留中文名)。
    - **工具**: work/_gh_pr.py 重建并首次入库 (09-26 版本丢失; 凭据管理器读 token +
      curl --config stdin 注入不落盘; release 资产上传走 uploads.github.com, 中文文件名
      必须 urllib.parse.quote)。
    - 流程教训: **修复必须先归位 E 主线再 _sync_to_d.py** —— 否则同步会把 D 分支上的修复
      覆盖回旧版 (本次 CI 修复曾因此被回滚一次)。
    - CI: PR #6/#7 均绿 (runner MSVC + RUSTUP_TOOLCHAIN 覆盖 + 环境敏感测试跳过)。
    - 未上交: 本条与后续 E 盘提交 (下次随内容同步)。
93. **★v24.37 小键盘/右摇杆修复 + 手柄组合键 (2026-09-27, 本地已提交未上交)**:
    - **BUG1 小键盘 2/4/6/8 映射无效 (用户实测)**: 根因 = `is_extended_scancode` 位图把
      0x47-0x53 一律加 KEYEVENTF_EXTENDEDKEY, 而 NUMPAD0-9 与方向/编辑键**共用 scancode**
      (0x50=NUMPAD2 也=DOWN) → 注入"小键盘2"被系统翻译成方向键; NUMPAD5(0x4C) 不在位图
      所以正常 —— 与"只有 2/4/6/8 无效"精确吻合。**修复**: OutputAction scancode 引入
      bit8 标记 `SCANCODE_NUMPAD_FLAG` (key_names 解析 VK 0x60..=0x6F 时打标; scancode
      本身表达不了"小键盘 vs 方向键"), 注入层 10 处 flags 计算统一收口
      `AppState::keyboard_press_flags` (小键盘禁 E0 / 其余按位图 / **DIVIDE 反向强制 E0**
      —— 顺手修复 DIVIDE 被注入成主键盘 `/` 的同类老 bug)。KeyCombo 成员同样打标。
      回归: state/tests 6 条 (NUMPAD0-9+DECIMAL 全表 / 组合成员 / 方向键保持 E0 / DIVIDE)。
    - **BUG2 右摇杆无法模拟鼠标 (用户实测)**: 根因 = 鼠标移动 worker 对非连发映射只在
      Pressed 移动一个步长 (5px); 键盘触发靠 OS 自动重复, 而手柄/原始HID/鼠标键**没有
      OS 重复** → 推住只动 5px。**修复**: `WorkerPool::mouse_move_effective_turbo` —
      无 OS 重复的触发设备映射到 MouseMove 时按 interval 持续移动 (键盘类行为不变;
      滚轮保持一推一格)。回归: keyboard/tests 1 条 (三类设备 × 键盘对照 × 显式连发)。
    - **✨ 手柄组合键 (用户需求: RB+X=Space, "无冲突且兼顾易用")**:
      * **运行时 (xinput.rs)**: 多键位图匹配+大组合独占仲裁 v22 已有 (按 RB+X 只触发
        组合, 松开恢复单键) —— 缺的是"先按下的成员键已触发单独功能"。新增**成员键延迟
        抑制**: `chord_solo_bits` (组合成员∩单键映射, 随 combo_masks 重建/失效) 命中的
        单键按下先挂起 `pending_solos` (`CHORD_SOLO_GRACE_MS`=150ms, 每帧结算, 非仅
        变化帧): 组合补全→取消挂起 (**RB+X 不带出 X**); 宽限内松开→立即补发完整点击
        (点按无感); 到期仍按住→正常派发并登记 active_combos。簿记细节: 挂起中的键**不进
        active_combos** (防无源 Released), 挂起去重, 重载/断连同步失效, 采集/暂停态不结算。
      * **GUI (gui/gamepad_mapping/chord.rs 新模块 + GpFlow 三状态)**: AwaitChordPad
        (同时按住≥2键, `pick_chord_device` 要求 XInput 通道多键候选) → AwaitChordKb
        (键盘目标, 复用 AwaitKb 捕获通道) → ConfirmChord (确认/再加一个键/取消);
        面板 = 列表 (改目标/删除) + 添加按钮。**建键冲突校验** `validate_chord_trigger`:
        完全重复 / 组合间部分重叠 (共享≥1键且互不包含 → 拒绝; 包含关系允许=大组合独占) /
        与连发切换键·预设切换键共享任一键 (拒绝)。成员键已有单独映射 → 保存后提示
        "单独按住约0.15秒触发, 组合不受影响"。
      * **数据层零新概念**: 组合键 = 普通映射 (触发键 `GAMEPAD_045E_RB+X`,
        `normalize_key_combo` 的 carry/compact 逻辑天然兼容), Config.toml 契约不变。
      * 回归: xinput 6 条 (成员集/到期补发/点按成对/宽限等待/组合取消) + chord.rs 5 条
        (规范名roundtrip/多键过滤/重复与重叠/切换键冲突/成员提示) + types 2 条 (状态机
        happy path + 护栏)。
    - **验证**: 829 全绿 (基线 794 → +35) · 手柄页截图验收
      (work/_shot_chord.ps1, SORAHK_NO_AUTO_INJECT=1: 空态/添加/捕获态/取消四帧;
      揪出 egui 不解析 markdown 的 `**` 直显问题并修复)。
    - **交付**: release 构建 (fat LTO) exe md5 `7fdecbb039bd1ffab2e47b159e80ac4f`
      (9.6MB, 字节验证含组合键功能串); 已部署 项目根 4 别名
      (DfoVibration-Sorahk / SorahkDFO / SorahkDFO-新UI版 / sorahk) + 版本别名
      `DfoVibration-Sorahk_v24.37_小键盘右摇杆修复+手柄组合键.exe` +
      release_backup 入库。
    - **教训**: ① egui RichText 无 markdown —— 用户可见文案禁 `**`;
      ② 测试夹具与常量名要对齐真实 id 表 (LB=0x09/RB=0x0A/X=0x0D/Y=0x0E, 曾把肩键当 XY);
      ③ AppConfig::default() 自带 Q→Q 映射 —— 涉及 mappings 下标的测试按触发键名定位。
94. **★v24.38 序列宏修复 + 录制保真 (2026-09-27, 本地已提交未上交)**:
    - **BUG (用户实测): 录制并应用序列宏后, 触发仍直接按目标键 A**。根因 = 序列编辑器
      7 个变更入口只有「＋按键步」即时落盘 (其注释"手柄页/连发页都要立即生效"),
      录制填入/＋等待步/清空/引用宏/删步改时长/高级文本全部只改 GUI 内存; 手柄页槽位
      序列宏区**没有保存按钮** → 引擎里 sequence 恒为空 → 永远走旧目标键。修复 =
      `apply_sequence_text` 唯一出口 (写 Config.toml + reload_config), 7 处收口;
      连发页「取消」补"快照写回+热重载" (即时生效后取消要连引擎回滚)。
      契约测试红→绿: sequence_apply_tests ×2 (引擎立即接管 / 坏序列整条停用不回退)。
    - **✨ 录制保真**: 旧录制器把重叠按键合并成一步 `DOWN+Z⏱总时长` (按住方向连打
      技能键被压扁); 新版逐事件重放: `键↓`/`键↑` 模式步 + `NONE⏱gap` 等待步
      (≥10ms, 采样粒度), 尾部未抬起键补 `↑`。SeqStepMode {Tap,PressHold,Release}
      (state/types.rs) + parse/`steps_to_text` 往返 + `run_sequence` 按模式执行 +
      结束安全网释放 (↓ 无 ↑ 不卡键)。老序列零迁移; ASCII 备选 `_`/`^`。
      单测 +7: 模式解析/文本往返/按住方向连打/交叠与同瞬间合并/未知vk跳过不产幽灵等待。
    - **验证**: 841 全绿 (+12); 种子序列可视化验收 (映射行「🔒已由序列宏接管」)。
    - **教训**: ① GUI "多入口改同一字段" 必须收口单一出口 (v24.32 埋下 6 处漏网);
      ② 本会话 UI 自动化滚轮/End/滚动条拖拽均不稳定 (偶发), e2e 只做到"接管可视化";
      契约测试 (调真实入口函数) 是可靠替代 —— 布局型 e2e 需要窗口尺寸稳定的会话;
      ③ AppConfig::default() 自带 Q→Q —— 测试按触发键定位下标 (再次踩到, 已成惯例)。
95. **★v24.39 组合键挂宏 + LB+LT 捕获修复 + 优先级明示 (2026-09-27, 本地已提交未上交)**:
    - **用户场景**: 想把 LB+LT 组合键挂序列宏; 在槽位捕获里同时按两键被拒
      ("只按一个键"), 以为和 LB/LT 已有映射冲突, 问优先级。
    - **真根因 (LB+LT 捕不到)**: XInput 捕获帧选择 DiagonalPriority 的优先级表对
      纯按键组合 (无方向) 恒为 1, 各帧并列取先 → 组合帧被先按下的 [LB] 帧顶掉,
      组合捕获只收到 1 键。修复 = `capture_prefers_max_inputs` (AppState 原子标志):
      AwaitChordPad 期间强制 MostSustained (输入数优先) 帧选择; 成功/取消/离开页面
      复位 (flow.rs Ok 路径 + gp_capture_cleanup)。校准策略配置不受影响。
    - **组合键挂宏**: 组合键面板行内「☰ 序列宏 (连招)」折叠区嵌入共享步骤编辑器
      (render_sequence_steps_editor → apply_sequence_text 即时生效); 已挂宏行显示
      ⚡宏 徽章, 目标列显示 "(序列宏)"。槽位捕获多键报错改为引导组合键面板+优先级说明。
    - **优先级语义 (用户问"有没有优先级的设定")**: 组合 > 单键, 内建于运行时
      (v24.37 大组合独占 + 成员键 150ms 延迟抑制), 无需用户设置; 已写进组合键
      确认卡/README。
    - **验证**: 845 全绿 (+4: LB+LT 捕获契约 / 槽位多键引导 / 既有回归);
      组合键面板可视化 (LB+LT → ⚡宏 SPACE)。
    - **交付**: release 构建 exe md5 `95d54d4f9eb1ecb632f3fc7991be49fd` (9.6MB,
      字节验证含组合键/序列宏串); 已部署 项目根 4 别名 + 版本别名
      `DfoVibration-Sorahk_v24.39_组合键挂宏+LB+LT捕获修复.exe` + release_backup 入库。
    - **⚠ 环境事故 (2026-09-27)**: E 盘 `E:\Sorahk-build	arget
elease` 目录树出现
      文件系统损坏口袋 (所有文件报 "No such device" / os error 433, rm 也删不掉;
      盘符本体与源码仓库读写正常)。解法 = `CARGO_TARGET_DIR=/e/Sorahk-build/target2`
      全新目标目录构建 (4m31s)。**target/release 已用 Windows `rd /s /q` 整目录删除**
      (含 rm 删不掉的损坏条目, 一次成功) —— 下次 --release 构建会在新目录冷构建
      (约 4-5 分钟)。iter/debug/target2 缓存健康保留。⚠ E 盘空间 96% 已用 (剩 49GB),
      注意清理; 若再现 "No such device"/os error 433, 考虑 `chkdsk E: /f`。
96. **★v24.40 鼠标方向 + 友好名 + 序列宏编辑增强 + 白名单简易模式 (2026-09-27, 本地)**:
    - **鼠标映射弹窗**: 补【方向】8向网格 (摇杆当鼠标核心用法, 之前只能靠悬停外无入口);
      **移除无效「左滚/右滚」** —— mouse_scroll_name_to_direction 只认 UP/DOWN,
      旧选项会让 create_input_mappings 报 Invalid target → 整条映射不加载 (潜在 bug);
      排版重做 (徽章标题/分区/统一按钮网格)。
    - **友好名**: gui/utils.rs::friendly_input_name —— key_combo_parts 拆段 → 单段翻译:
      XInput 语义剥前缀 (RS_Click/LB+LT); 原始 HID 位置段解码 H<usage>→standard_button_name
      (A/B/…/RT), A<usage><L/R/U/D>→HidAxisKind (X/Y=左摇杆·向, Rx/Ry=右摇杆·向,
      Z/Rz/Slider=扳机, Hat=十字键·向), B<byte>.<bit>→键位2.0。段数判别: ≥5 段=原始
      (pos=第5段, HID_=第6段), 否则语义剥前2段。应用: 连发行键帽/编辑卡键帽/槽位徽章
      /校准进度 (悬停保留原名)。⚠ 按钮名含下划线 (RS_Click=4段) — 不能只按段数判语义。
    - **序列宏编辑器**: KeyCaptureMode::SequenceStepKey 加第三字段 SeqStepMode →
      ＋按下步/＋抬起步 图形化建模式步 (捕获后按模式建步, ↓/↑ 不带时长);
      ⏱全部20ms (Tap/等待步统一 20ms, 模式步免疫, 空序列禁用); 按钮顺序 = 录制→
      五种步→全部20ms→清空。
    - **白名单简易模式**: config.whitelist_simple_mode (serde default false=精细,
      契约快照扩展 whitelist_simple_mode); state 原子镜像 + whitelist_entry_matches_in
      (simple=true 时所有条目退化文件名尾段比对); 白名单页「匹配·简易/精细」pill
      点击即生效。旧签名 whitelist_entry_matches 委托 _in(false,…) 兼容既有测试。
    - **验证**: 847 全绿 (+2); 可视化: RT 键帽 / [LB][LT]→SPACE ⚡宏 行 / 序列宏新按钮组 /
      白名单匹配 pill。
    - **★v24.40b 鼠标映射弹窗视觉重制 (ui-ux-pro-max)**: 方向改为 3×3 **方位罗盘**
      (46px 方格 + phosphor 箭头图标, hover=accent_soft 底+accent 描边, 中心装饰鼠标图标);
      滚动/点击合并为图标+文字宽格一行 (MOUSE_SCROLL/MOUSE_*_CLICK); ✕ 右上角
      (Icon::X 新变体 + widgets::icon_x); 页脚 hint 左 + 关闭右。触控目标 46px、
      间距 5-8px、hover 反馈齐全 (技能规则: 触控尺寸/间距/hover 反馈)。
      助手 = page.rs 模块级 mouse_key_cell / mouse_key_cell_wide (色板全走 Theme 令牌)。
    - **交付**: v24.40 = md5 `1e6b1a98…`; v24.40b (弹窗视觉重制) = `d5ed26ea…`;
      v24.40c 初版 = `a6a9d8d7…` (未分发, 被下面覆盖);
      ★v24.40d (罗盘真居中: egui 居中布局对 horizontal 子区域不生效 →
      量宽计算前置间距的确定性居中) = `3d1a28ef204bc197be6ea9fc1e3761d5`,
      已部署 项目根 4 别名 + release_backup (`SorahkDFO_v24.40d_罗盘居中_20260927.exe`)。
    - **教训**: ① heredoc 里写含 `\` 的 Rust 片段 = 转义地狱 (铁律三本就该用脚本文件);
      ② 大块括号手术必炸 —— 回滚到已编译提交后用 Edit 小步重做是正解;
      ③ cp tests 目录 ≠ cp src/state/tests.rs (B3 目录化后 state 测试在 src/ 下)。
97. **★R2.0 发行包发布 + 交接整理 (2026-09-28, 用户指示"删旧包发新版")**:
    - **删旧**: GitHub Release **R1.1** 整体删除 (release+资产+git tag, `delete-release R1.1` → 204×2);
      本地两份 R1.1 时代 zip (R1.1正式版 + 更早的无下划线命名版) 同删。
    - **发新**: tag `R2.0` (target=main@b3ed653) + 资产 `DfoVibration-Sorahk_R2.0.zip`
      (13 项 = 新 exe `3d1a28ef` + 使用说明 + Vibration 双模板 + 键位参考图 + 7 客户端 DLL;
      7.6MB)。URL: https://github.com/118coder/DfoVibration/releases/tag/R2.0
    - **打包配方 (沉淀为 `work/_package_r2.py`)**: 解压上一版 zip 到工作目录 → 覆盖
      `DfoVibration-Sorahk.exe` (新 release 构建) + `使用说明.txt` (源稿
      `work/_package_使用说明.txt`, 本轮加「R2.0 新增功能速览」5 条) → 重新 zip
      (arc 分隔符统一 `/`, 跳过 .zip)。DLL 未变动直接沿用 —— DLL 变更时才需更新 DLL/ 目录。
    - **资产名纪律**: GitHub 资产名用 ASCII (`DfoVibration-Sorahk_R2.0.zip`), 中文名会被
      替换成 `.+` (R1.1 踩过)。
    - **_gh_pr.py 扩容**: `delete-release <tag>` (release+tag 双删) /
      `create-release <tag> <name> <body>` (tag 建在 main 头) /
      `upload-asset <tag> <name> <file>` (uploads.github.com, 文件走 data-binary @file)。
      ⚠ 写脚本时 `
` 在 heredoc 里会被吃成真换行 —— 用脚本文件 + Edit 修 (再次验证铁律三)。
    - **验证**: 包内 exe md5 == 交付 md5 (3d1a28ef) ✓; 使用说明含 R2.0 段 ✓; 资产 URL 可访问 ✓。
    - **下一轮起点**: 无待办。有新需求按 vib-mod 标准循环走; 发新版 = 改
      `_package_使用说明.txt` → `_package_r2.py` 改输出名 → build → 三个新子命令发出去。

98. **★v24.49 组合键大扩展: 独占成员键 + 切换键共存 (2026-10-29, 本地未上库)**:
    - **用户需求 (原话)**: "目前组合键功能有两个限制: ①组合键不能与单键部分共用同一个
      按键; ②组合键不能与切换键共用按键。希望可以扩展组合键功能。例如: 在 XYAB 已经
      映射了其他键盘按键的情况下, 可以牺牲 LB 的单键功能, 让 LB+X、LB+Y、LB+A、LB+B
      分别对应键盘上的 Q、W、E、R。按这个思路, 如果常规手柄的 4 个侧键都牺牲单键功能,
      再配合 XYAB, 就能映射 4 + 4×4 = 20 个键盘按键; 如果再加上 4 个方向键,
      则可达到 8 + 4×8 = 40 个键盘按键。"
    - **先查真相再动手 (关键)**: 限制①**在数据层/校验层本来就不存在** ——
      `validate_chord_trigger` 只拦"组合之间部分重叠", 从没拦过"组合与单键共用"。
      真正的阻塞是运行时:
      * **`XInputDeviceState::chord_solo_bits` 从未被赋值**。v24.37 写了
        `chord_solo_bits_from_combos()` 纯函数 + 单测, 但**运行时没有调用点**
        (grep 全仓: 只有定义、单测、和三处置 0)。⇒ 成员键延迟抑制形同虚设,
        按 LB+X 时 LB 的单键映射照常派发 → 用户看到"组合和单键打架"。
        **修复**: 在 `combo_masks` 重建处真正计算赋值。
        ⚠ **教训 (进纪律)**: "纯函数有单测" 不等于 "功能生效" —— 新机制必须确认
        调用点存在; 或者让单测走端到端路径 (本次新增 4 条端到端测试就是为了锁死这点)。
    - **独占成员键 (新配置 `AppConfig::chord_exclusive_keys`)**:
      * 语义: 列出的按钮**放弃自己的单键功能**, 只作组合成员 —— 单独按住 1 秒也不触发
        自己的映射 (与"延迟抑制"的区别: 抑制是宽限 150ms 后补发, 独占是永不补发)。
      * 存**按钮短名** (`LB`/`X`/`DPad_Up`), 不带设备前缀 —— 有线/蓝牙各一份配置时
        不用重复勾选。构建时按"配置里出现过的设备 vid"补前缀解析
        (`build_chord_exclusive` → `[(设备哈希, 位图)]`)。
      * **安全交集** `exclusive_bits_from_combos` = 勾选 ∩ 组合成员:
        勾了但没被任何组合用到 → 单键功能不白丢; 切换预设后新预设没有该组合 → 独占
        自动失效、单键恢复 (独占存在 AppConfig 顶层, 而组合在 mappings 里随预设走,
        交集语义让两者自动对齐, 无需额外迁移逻辑)。
      * **防御**: `process_pending_solos` 里对独占键的挂起项直接 `continue` 丢弃 ——
        配置热重载可能让某键"在挂起中变成独占", 不能让它从补发路径复活。
      * `active_combos` 过滤独占单键 —— 它自始至终没有 Pressed, 登记会在松开时派发
        无源 Released (注入键悬空 / 游戏侧空放技能)。
    - **切换键共存 (限制②)**: `validate_chord_trigger` 删掉"与连发切换键 / 预设切换键
      共用按键 → 拒绝"两条硬拦截 (改为 `chord_switch_overlap_notes` 返回提示文案)。
      运行时仲裁 (xinput.rs):
      * 切换键命中边沿时, 若 `inputs_complete_any_chord()` 为真 (当前输入已补全某个
        多键组合) → 挂起 `pending_switch` (150ms), 不立即切;
      * 组合在宽限内成立 → 取消 (只触发组合);
      * 切换键**松开** → 立即切 (不等满宽限, 保证"点一下切换"的手感);
      * 到期仍单独按住且未构成组合 → 切。
      * `chord_masks_cache` = 切换键仲裁专用掩码副本 (切换键检测发生在 `combo_masks`
        重建**之前**); 配置重载时**立即重建**而非等下帧, 否则改完配置第一帧会误判。
    - **GUI (`gui/gamepad_mapping/chord.rs`)**:
      * 新增「独占」勾选区 (`render_chord_exclusive_section`): 只列出
        `chord_solo_member_names_by_vid()` 的结果 = "既在多键组合里、又有自己单键映射"
        的按键 —— 只有这种键才谈得上牺牲; 纯组合成员/纯单键都不列出。
      * 建键 toast: 说明"单独按住约 0.15 秒会触发其单独功能、点按也照常", 并引导
        "想让位给组合请勾选「独占」"; 与切换键共用时给仲裁说明而不是报错。
      * 面板底部规则文案同步去掉"不能与切换键共用按键"。
    - **测试 891 passed / 0 failed** (lib 400 + bin 427 + 集成 64; 基线 867 → +24):
      * `exclusive_bits_from_combos` (交集语义, 4 断言) / `inputs_complete_any_chord` (4 断言)
      * 切换键挂起 4 条 (组合取消 / 松开立即切 / 到期切 / 宽限内继续等)
      * GUI 2 条 (可独占键候选筛选 / 无交集时不出现独占区)
      * **端到端 4 条** (真实 `AppState` + 真实配置 + 完整 `handle_normal_mode_xinput`):
        独占键单按不派发 / 独占组合触发且不带出单键 / 不勾独占时旧行为不变 /
        **方向键当独占成员** (= 用户 40 键方案的核心形态, 证明方向键与按钮同一路径)
      * `toml_contract_app_config` 快照加 `chord_exclusive_keys`
      * 老测试 `test_validate_chord_rejects_switch_key_overlap` →
        `test_validate_chord_allows_switch_key_overlap` (锁新语义)
    - **无头截图验收**: `sorahk.exe --headless-shots --headless-size=1400x2400`
      确认独占勾选区正常渲染 (深色主题): 说明文字 + 「LB 单独按下时让位给组合」已勾选。
    - **复核轮 (同日, 用户要求"再检查一轮") 又抓到 3 个真缺陷 + 1 个跨机型缺陷**:
      ① **切换键共用时序错**: 原判据是"按下那一刻组合是否已凑齐", 但真机时序是
         「先按 LB → 再按 X」, 第一帧就切换了 (按组合反而暂停连发)。改为判据
         「切换键**是**某组合成员」(`AppState::switch_key_may_form_chord`, 查配置缓存,
         不依赖设备侧尚未建立的 `chord_masks_cache`)。
      ② **暂停态切换键卡死**: 挂起结算条件含 `!is_paused()`, 而切换键职责正是暂停/恢复
         ⇒ 暂停后再也切不回来, 连发彻底失效。改为结算不再挡暂停, 由
         `process_pending_solos(paused)` 只挡单键补发。**这条只有实机连续按两次
         切换键才会暴露, 单测不覆盖就发出去是灾难。**
      ③ **独占配置残留无法取消**: 勾了 LB 后删掉全部 LB 组合, LB 就不再显示, 用户无法
         取消残留项。GUI 现在列出"已勾选但已不是候选"的项并标注原因。
      ④ `build_chord_exclusive` 硬编码 `GAMEPAD_` 前缀 → `Joystick` 类型设备哈希对不上、
         独占静默失效。改按设备类型选前缀。
      * 三条回归: `switch_key_member_does_not_toggle_before_chord_completes` /
        `switch_key_recovers_even_when_paused` / `test_chord_exclusive_stale_entries_are_listed`。
      * 测试 899 passed / 0 failed (404 lib + 432 bin + 集成 63)。
    - ⚠ **已知环境敏感假失败 (本轮已用对照实验确证)**: `sequence::tests::poller_captures_
      synthesized_keys_end_to_end` 偶发。`git stash` 回到 HEAD 基线后单独跑 10 次 →
      **4 次失败**; 带改动跑同样偶发。确认是既有问题 (v24.41/42 那条早有记录),
      与本轮改动无关 (本轮不碰 sequence 模块)。排查/交付时以"其余全绿 + 该条已知偶发"
      为通过标准, 不要为此反复重跑或误改 sequence 代码。
    - **待实机验证**: ①独占键按住 1 秒以上确实不触发单键 ②LB+X/Y/A/B 四组合各自命中
      且互不串 ③与切换键共用时单按切换、按组合不切换 ④方向键作独占成员的手感
      ⑤20 键 / 40 键规模的配置是否仍流畅 (组合匹配走 AVX2 批量路径, >16 条掩码时启用)。

## 2026-12-05：ACT 预设数据调优 + 试听减半修复（分支 feat/act-preset-data-tuning）

- **分支**: `feat/act-preset-data-tuning`（基于 `origin/main` `232e719`；本机不编译，验证全部走云端 CI）。
- **触发**: 用户实机反馈「ACT1 特供」点「试听 1 秒」只有一半，并要求重新调 ACT 预设数据；
  负责人仿真分析另发现 ACT 路线五档力度几乎一样响、特殊只比命中响约 1.3 倍、
  状态/DOT 跟命中一样响、最重的「高振幅-ACT」反而比默认-ACT 轻。
- **修复**:
  - 「ACT1 特供」预设与 `act1_base_params()` 的试听强度槽 `p[59]` 50→100
    （`src/vibration/mod.rs:535` 试听输出 = 65535 × p[59]%，50 就是只有一半）。
  - `act_tier_from_max` 补 58/63/68/75 反查：此前 ACT 变体上限全部落 `_ => Max`，
    39 个职业清一色用最重档 L/R 权重，分档马达语言从未生效。
- **数据**: `act_ladder` 五档重定（命中 32/40/48/56/64、特殊 80/86/92/96/100、受击 60 全档、
  DOT 10/12/14/16/18、状态 14/16/18/22/26）；`act_decay` 四类衰减重定；
  `act_motor_item_lr` 按档位重写；`act_rank_lr` 15 事件全给 L/R；
  新增 `act_out_smooth` 62/60/58/56/54；新增 `act_general_tune` 覆盖 7 个通用 -ACT
  的曲线/平滑（高振幅-ACT 曲线 180→100）。
- **不变**: S4 原表（57 职业 + 7 通用预设）一个数没改；「ACT1 特供」除 p[59] 外全部保持
  用户 2026-09-13 手调定稿；职业基底仍是 `act1_base_params()` 冻结快照。
- **验证**: 云端 CI。第一次探针提交（run `47443938532`）只有临时探针按预期失败，
  46 项输出基线全部落在设计目标 ±2.5 内（节奏律动/实战竞技右马达 +8% 允许内）；
  收尾提交删除探针后 CI 全绿（run `47448389034`）。探针逻辑已固化为永久守卫
  `act_mode0_output_peaks_lock`（46 项，容差 ±1.5，位于 `src/vibration/s1.rs`）；
  固化守卫后的新 CI run 见本分支 Actions 页
  `https://github.com/118coder/DfoVibration/actions?query=branch%3Afeat%2Fact-preset-data-tuning`。
- **回滚**: `git checkout -- src/config.rs src/job_presets/mod.rs tests/` 可整包回退
  （若已合并则 revert 本分支提交）。
- **未做**: 未合并 main、未开 PR、未发版、未打 tag；改动只在 `feat/act-preset-data-tuning`。

## 2026-12-05 收尾：ACT 舒适版震动参数 (Xbox 360 基准)

- **分支/提交**: `feat/act-preset-data-tuning`（基于 `origin/main` `232e719`），参数提交 `b62f996`，
  本轮收尾提交（守卫锁定值 + 本文档组）为该分支当前 HEAD —— 在本仓库 `git log -1 --oneline` 可查。
- **触发**: 用户要求以 Xbox 360 手柄为基准重定 ACT 震动参数，长时间游玩更舒适（只调参数）。
- **改动**:
  - `src/vibration/s1.rs` 守卫 `act_mode0_output_peaks_lock` 的 46 项锁定值更新为舒适版真实引擎实测
    （CI run `47495410435` 日志第 2053–2100 行），容差仍 ±1.5、项数仍 46、measure 逻辑不动。
  - `CHANGELOG.md` / `docs/ACT全职业特调表_v19.md` / `docs/震动系统开发规范_v20.md` 补舒适版一节，
    39 职业主表按新数据重生成，第一轮主表保留为历史节。
- **CI**: 推分支自动触发 `build-windows`（无需开 PR）。run 列表：
  `https://github.com/118coder/DfoVibration/actions?query=branch%3Afeat%2Fact-preset-data-tuning`。
  门禁 = 测试门禁 success（0 failed）+ 出测试包 success。
- **测试包**: 成功 run 的 artifact 下载到 `E:\网页小工具\DfoVibration V3版本\CI测试包_ACT舒适版_20261205\`，
  两个 exe（完整版 / Lite）的 sha256 与 `SHA256SUMS.txt` 一致，`build-info.txt` 的 commit = 分支 HEAD。
  具体 sha256 与 run id 见仓库外交接 `E:\网页小工具\DfoVibration V3版本\交接_ACT舒适版震动参数_进行中_20261205.md`。
- **回滚**: 见 `研究文档\ACT舒适版震动参数_设计与实施路线_20261205.md` §10 —— 回到第一轮手感要
  `git revert b62f996 <收尾提交>` 一起 revert（避免锁定值与参数不配套）；只恢复底噪把
  `act_rebuild_advanced` 的 `p[43] = 0` 改回 30/40 并恢复 `src_burst_min` 绑定。
  任何回滚后都要走「守卫红 → 取表 → 更新锁定值 → 绿」。
- **未做**: 未合并 main、未发版、未打 tag、未开 PR；本地 `main` 全程未动（停在 `32f08df`，与远端 `232e719` 分叉）。
