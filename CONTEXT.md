# CONTEXT.md — 领域词汇表与模块地图

> 本文件是项目的**唯一领域词汇来源**。AI 与新人接手先读 AGENTS.md → docs/HANDOFF.md 快速接手卡 → 本文件。
> 术语第一次出现时请用这里的名字；发现新概念 → **先补进本文件再写代码**。
> **加功能先看 `docs/cookbook.md` 扩展食谱**；架构契约由 `tests/architecture_tests.rs` 机器看守。

## 一、产品与角色

| 术语 | 含义 |
|------|------|
| **宿主** | 本仓库编译出的 `SorahkDFO.exe`（DfoVibration-V3）：DNF 游戏的连发 + 手柄震动工具，单文件 exe |
| **注入侧 DLL** | 独立仓库的 `DfoVibration_OLD.dll` / `DfoVibration.dll`，被注入游戏进程采集战斗事件（另见 `docs/ACT全职业特调表_v19.md`） |
| **客户端形态表** | `auto_inject.rs` 的 `CLIENTS`：老一代 (ACT1/4/5/40JP/60US → OLD.dll) 与新一代 (90CN → DfoVibration.dll) |
| **路线 S1/S4** | 震动参数的两套隔离世界：S1 = 老版客户端 (ACT 系, `vib_legacy_client=true`)，S4 = 新版。`find_class_for_route` 保证职业预设不跨路线生效 |
| **测试守卫** | `SORAHK_NO_AUTO_INJECT=1` —— 视觉验收/截图脚本**必须带**，否则会真注入游戏客户端 |

## 二、连发域（turbo）

| 术语 | 含义 |
|------|------|
| **连发** | 触发键按住 → 目标键重复敲击；`KeyMapping`（触发键/目标键 SmallVec/间隔/时长/连发开关/备注） |
| **序列宏** | 目标键替换为序列脚本（`sequence.rs` 引擎，`KeySequenceToggle/Pause/Continue` 控制键）；v24.31 起"序列接管输出"（与目标键互斥） |
| **通用宏** | 序列文本里 `宏(名字)` 引用的公共片段（v24.32，连发页管理） |
| **友好名显示** | `gui/utils.rs::friendly_input_name`: 原始 HID 命名 (`GAMEPAD_20BC_5159_DEV…_H8`) 在 UI 翻译为标准语义名 (RT/LB/左摇杆·上/扳机/键位2.0), **仅显示层** —— Config/运行时仍用完整原名 (悬停可看) |
| **白名单匹配模式** | `whitelist_simple_mode` (Config): 简易 = 所有条目按文件名尾段比对 (旧版行为, 换目录不失效); 精细 = 路径条目完整路径精确匹配 (v24.29 同名双版本语义)。匹配核心 = `state/whitelist.rs::whitelist_entry_matches_in` |
| **序列步模式** | `SeqStepMode`: Tap=按下→保持→抬起（`键⏱毫秒`）；PressHold=只按下（`键↓`）；Release=只抬起（`键↑`）。录制器 v24.38 起逐事件产出 ↓/↑ 步忠实重放时序；`run_sequence` 结束时安全网释放所有仍按住的键。序列文本变更唯一出口 = `apply_sequence_text`（即时落盘+热重载） |
| **预设切换键** | 一键切换连发预设的热键；`preset_switch_conflict` 家族测试锁定冲突语义 |
| **组合键 (chord)** | 手柄**多键组合**触发 (如 RB+X=Space)：一条普通映射 (触发键 `GAMEPAD_<vid>_RB+X`)。运行时 = 大组合独占仲裁 + **成员键延迟抑制** (既在组合里又有单独映射的按钮，单独按下挂起 `CHORD_SOLO_GRACE_MS`=150ms：组合补全则取消、点按/到期则补发 —— `xinput.rs`)；建键冲突校验 (重复/部分重叠/与切换键共享) 在 `gui/gamepad_mapping/chord.rs` |
| **小键盘标记位** | `OutputAction` scancode bit8 (`SCANCODE_NUMPAD_FLAG`)：小键盘键与方向键**共用 scancode**，注入靠它决定 E0 标志 —— 唯一出口 `state/inject.rs::keyboard_press_flags` (小键盘禁 E0；DIVIDE 例外强制 E0)。解析打标在 `state/key_names.rs` (VK 0x60..=0x6F) |
| **注入安全保险** | `state/mod.rs` 顶部滑动窗口（≤900 注入单元/秒，超限冷却 1 秒），防连发失控锁死键鼠 |

## 三、震动域（vibration）

| 术语 | 含义 |
|------|------|
| **60 槽参数** | 引擎参数向量：0-18 基础具名（attack/damage/.../rhythm），19-59 高级（= config.advanced[槽-19] 位置对应）。**下标常量 P_* 与 config↔槽位映射的唯一写法在 `src/vibration/params.rs`** |
| **L/R 马达** | 低频/高频马达；`item_lr[26]`（各基础项权重）与 `rank_lr[30]`（评分族权重）成对调控 |
| **D 原版 Xbox** | 独立复刻参考机器码基准 v2.5 的 XBOX 音频路线：左右音频 RMS 分别映射到左右马达，默认 8ms；不使用 B/C、共享 mb 多频带或正弦载波。原版均衡与其他预设变体分开；设备增益及与游戏事件的合流属于宿主行为，不属于原版核心。 |
| **逐块输出仲裁** | 主程序音频与游戏事件共享的发送边界：保存各自贡献，锁内检查有效代次与开关、左右分别取最大值并发送。D 每个完整窗口单独发布，包括重复值；最新电平仅用于显示。关闭、切源或切模式使旧批次失效，退出后拒绝重新起振。 |
| **E 影音** | 仅处理震动。用原始左右声道估计方向，压低共同对白与有声语音，保留低音。有效多声道布局排除前中置、纳入环绕与低频效果声道。保持白名单，暂时旁路游戏混合门控。 |
| **模式记忆** | `AudioModeSnapshots` 为ABCDE分别保存完整音频参数和预设身份，当前活动投影优先。后端切换一次捕获/恢复，公共开关、音源、白名单和预设库不回滚；GUI不得渲染时套默认。 |
| **D调校版本** | `d_profile_id`稳定标识均衡/强劲/轻松/轻柔/绵长/厚重/清晰；revision=0保留旧参数，1为2026-12-07校准内置。显示名不决定算法，旧指纹仅兼容迁移，自定义保存身份和版本。 |
| **事件通道** | DLL 上报的战斗事件：命中 0x01 / 伤害飘字 / 评分 / 怪物死亡 / 移动 …（`VEV_*` 事件号，`push_event` 消费） |
| **ACT 梯度** | ACT 老客户端的逐职业特调体系（ActTier/ActSignature/act_ladder，config.rs 979-1364）；`act_build_params_from` 重建 60 槽 |
| **特供预设** | 「ACT1 特供」= 用户实机调优定稿的通用预设；`act1_base_params()` 是 v19.5 定稿快照（改它会连带 39 个职业变体） |
| **职业预设** | `JobVibration.toml`：全职业 preset（base_job/class_name/applied/params[60]），应用时落 `act1_preset_extras` 附加标量 |
| **共享内存** | `Local\DfoVibrationShm`：DLL 写事件 ring → 宿主震动线程读（布局契约 = `common/vib_protocol.h`，含 size 断言测试） |
| **绝对震动频率** | 召唤职业专属：开启后一切算法失效、按频率直震（abs_freq_*） |
| **群怪不打手** | S1 多怪命中治理算法（v14.1-v16.5），高级调校区小节 |
| **评分动态衰减** | 类鬼泣：越打越猛、停手跌分（v29） |

## 四、持久化文件（serde 字段名 = 冻结契约）

| 文件 | 内容 |
|------|------|
| `Config.toml` | 主配置（连发映射/语言/白名单/设备基线/device_api…） |
| `Vibration.toml` / `Vibration-ACT.toml` | S4 / S1 各自的 `VibrationConfig` + 预设列表（路线隔离） |
| `JobVibration.toml` | 职业预设（applied 时覆盖默认；切路线只重算内存不改写） |

写入一律 `write_atomic`（tmp+rename）；损坏震动文件 → `.bad` 隔离后按默认继续（v24.15）。

## 五、GUI 域（egui 0.33）

| 术语 | 含义 |
|------|------|
| **设计系统** | `src/gui/theme.rs` 是颜色/字号/间距**唯一来源**；`design.md` + `docs/DESIGN.md` 是规范文本。业务代码禁止散落色值字面量 |
| **双形态** | 完整界面（侧边栏 Rail + Topbar）与极简模式（`classic_mode.rs` / `minimal.rs`，都是 `impl SorahkGui` 皮肤变体） |
| **GpFlow** | 手柄页交互状态机（`gui/types.rs`，唯一真相）；输入边沿在 `flow.rs` 处理，渲染不碰识别开关 |
| **两步快速设置** | 手柄页：捕获手柄键做触发 → 捕获键盘/鼠标做目标；`PadCaptureReconciler` 按压窗口合并两通道重复上报 |
| **预设快照** | `temp_config`（设置弹窗）/ `vib_job_snapshot`（职业页滑块自动落盘）——弹窗语义 = 打开拷贝、保存生效、取消丢弃 |

## 六、模块地图（2026-09-27 架构重构 R1 后）

```
src/
├── main.rs              完整版装配: 线程启动顺序 / 托盘 / 信号 / auto_inject
├── lite_main.rs         简版 bin 入口 (只调 sorahk::lite::run)
├── lite.rs              简版装配: 两个引擎线程 / 更新 / LiteTray / 开窗；不装任何输入钩子
├── haptics_xbox_main.rs 独立 Xbox 原版测试 bin 入口（`--replay` 无设备回放）
├── haptics_xbox/        独立 Xbox 路线：config/原版conf导入、pipeline逐块处理、runtime事件驱动采集、replay
├── gui/haptics_xbox.rs  独立测试界面（默认停止，不装配宿主后端）
├── lite_tray.rs         ★R2.19b 简版专用托盘: 直接持 Arc<AppState>，不读全局态、无连发暂停项
├── config.rs            AppConfig·KeyMapping·VibrationConfig·ACT 梯度·持久化 (serde 字段=冻结契约；
│                        ★R2.19d 出厂默认 mappings/presets 均为空，不再预置 Q→Q 连发)
├── state/               AppState 运行态 (一把 Arc 被全部线程共享; OnceLock 全局单例)
│   ├── mod.rs           结构体(122字段)+new+reload+访问器+注入保险+全局单例
│   ├── types.rs         共享类型字典 (EventDispatcher/InputEvent/LiveHidState…) pub use 再导出
│   ├── events.rs        键盘/鼠标钩子事件入口 (handle_key_event/handle_mouse_event)
│   ├── turbo.rs         连发状态机 (组合键激活/修饰键释放/按键录制)
│   ├── inject.rs        SendInput 系统注入 (simulate_action/press/release)
│   ├── mappings.rs      create_input_mappings
│   ├── key_names.rs     名称解析 + SCANCODE_MAP
│   ├── whitelist.rs     前台进程识别 + 进程白名单 (v24.29 路径条目语义)
│   ├── vib_mirror.rs    震动参数应用 (apply_vibration_config, 映射委托 params.rs)
│   └── tests.rs         内嵌测试 (原 state.rs mod tests)
├── vibration/           震动引擎
│   ├── mod.rs           引擎线程循环 run() / push_event / tick / SHM 布局 / send_vibration
│   ├── output.rs        逐块输出仲裁纯状态、倍率与保护；core.rs 包装共享锁和 XInput sink
│   └── params.rs        ★P_* 槽位常量 + config↔槽位双向映射宏表 (单一事实源)
├── audio_haptics/       音频震动引擎 (完整版/Lite 两个 bin 编同一份源码，算法同源)
│   ├── mod.rs           WASAPI 环回采集/解码 + 引擎循环 + 占空比保护
│   ├── pipeline.rs      会话级算法路由、按块发布与遥测，所有模式共用安全检查
│   ├── cinema.rs        E 影音左右分离、对白抑制、低频和环绕方向
│   ├── dsp.rs           A/B/C 频谱与映射；D 独立入口不叠加 B/C 输出
│   ├── d_mode.rs        D 原版 Xbox：左右 PCM 分块 RMS、8ms 控制周期、预设变体
│   ├── xbox_original.rs 参考机器码基准 v2.5 的 0x140074240 纯计算复刻；每声道40字节状态
│   ├── mapping.rs       ★R2.19d 预设分表: PRESETS(B/C 三档) / CLASSIC_PRESETS(A 六档，
│   │                    首档「音效清晰」) / presets_for_mode / 模式感知标签迁移
│   ├── smart.rs         B 智能空间层
│   └── c_mode.rs        C 事件层 (含 BGM 筛选)
├── keyboard.rs          WH_KEYBOARD_LL 钩子 + WorkerPool (实现 EventDispatcher → SendInput)
├── mouse.rs             WH_MOUSE_LL 钩子
├── input_manager.rs     设备线程编排 (xinput_thread + rawinput_thread)
├── input_ownership.rs   XInput/RawInput 设备归属仲裁
├── rawinput.rs          WM_INPUT 循环 / HID 报文池 / 设备基线与激活
├── hid_layout.rs        HID 报告描述符解析
├── xinput.rs            XInput 动态加载 / 5ms 轮询 / 组合键 / 震动出口
├── sequence.rs          序列宏引擎 (run_sequence / 录制 poller)
├── auto_inject.rs       客户端形态表 + 注入 (等 DNF.exe 出现)
├── tray.rs              完整版托盘 (依赖键盘钩子注册的全局态; 简版禁止复用)
├── signal.rs / safety.rs            Ctrl 信号 / 急退热键
├── util.rs              监督线程 / 写锁工具 / likely-unlikely
├── i18n.rs              四语言文案表 (EN/简中/繁中/日; GUI 现以中文为主, 部分回退 — ADR-0005 前别投资)
└── gui/                 egui 前端 (~2.3 万行, 全部按页面目录化)
    ├── mod.rs           SorahkGui 结构体 + run() + keepalive/svg-prewarm 线程
    ├── main_window.rs   eframe::App / render_shell 双形态分发 / 自绘标题栏
    ├── theme.rs / widgets.rs / types.rs / fonts.rs / utils.rs   设计系统与共享小件
    ├── guide.rs         首次运行向导
    ├── classic_mode.rs / minimal.rs             双形态皮肤
    ├── settings_dialog.rs        设置弹窗 (主编排 + 6 个分区方法)
    ├── vibration_page/  通用震动+全职业预设页 (page/sections/hints/export/presets)
    ├── gamepad_mapping/ 手柄可视化映射页 (model/capture/helpers/svg/page/quick_connect/flow/panel/chord)
    ├── turbo_page/      连发映射页 (page/presets/edit/macros)
    ├── about/error/hid_activation/mouse_*/whitelist/device_*/keyboard_quick   其余弹窗与页
    └── lite/             简版三页签 UI (audio/whitelist/settings)，复用完整版卡片，不画第二套视觉
```

**依赖方向（无环，编译器在看管）**：`gui → state → config`；`keyboard/mouse → state`；`rawinput/xinput → state`；`vibration → state + xinput`；`main → 全部装配`。
**守卫升级 (R1.1)**：方向不再只靠自觉 —— `tests/architecture_tests.rs` 机器看守（GUI 外禁
crate::gui / gui 依赖允许清单 / config 叶子化 / serde 契约快照）。另: `tests/` 7+1 个集成
测试文件是行为守卫（config 往返/路线隔离/职业变体校验和…），全绿基线见 HANDOFF。

## 七、线程模型（全部共享 `Arc<AppState>`，以原子量为主）

主线程(GUI) · keyboard_hook · mouse_hook · worker×N(连发注入) · seq-runner(按需) · xinput_thread · rawinput_thread · vibration_thread · auto_inject · tray · key-record-poller · svg-prewarm · ui-keepalive。
简版(Lite)只起：主线程(GUI) · audio_haptics_thread · vibration_thread · lite-tray（**没有** keyboard_hook / mouse_hook / worker / auto_inject；这是「零全局按键拦截」契约的来源）。
GUI 参数与引擎的耦合面 = 60 槽原子参数 + 具名原子量；这正是 params.rs 单一事实源存在的理由。
音频与游戏事件的最终发送共用 `AudioHapState.output_arbiter`：短锁内更新贡献、检查代次、合流并写出；D 每个完整窗口强制提交（含重复值），最新电平原子量用于显示，不再承载窗口队列。
完整与 Lite 的原生手柄旁路共享 `native_haptics` 逻辑：独立 writer 按开关代次隔离旧帧，禁用时由 writer 停震并释放；不改变 XInput 主路径。

- 原生手柄震动：两版共用 `gui/audio_page.rs::native_output_row`，只显示总开关。`backend/devices.rs` 仅保存 `native_haptics.enabled`，保存成功才切换输出。蓝牙无需单独开启，旧 `native_haptics.bluetooth` 留作写出兼容，读取时统一按开启处理。每次扫描优先可用的 USB 设备，再尝试蓝牙；同一时刻只持有一个原生设备，已打开的设备不因新接线被抢占。
- 登录后台：`backend/startup.rs` 以 Windows 当前用户的启动项为准，不把 EXE 路径塞进可移植配置。`main.rs` / `lite.rs` 在真正创建托盘后持有 `TraySession`，`--start-in-tray` 只延后窗口创建，不推迟引擎。
- 下载任务：`update::Snapshot.download` 保存所选包、版本和阶段，`latest` 只代表最新清单；`gui/update_ui.rs` 的提示、面板、设置入口读取同一份快照。收起提示不删除文件，也不替用户安装。

- `pad_identity/input.rs`：DualSense 01 / 31、Switch Pro 3F / 30 / 31 的按键、扳机和方向翻译（仅数据）。激活、录键和正常处理共用；其他设备保留通用解析。`rawinput.rs` 按每条 HID 报告分别处理。
- `native_haptics/{report,steam,switch}.rs`：分别负责报文字节、Valve 接口及无线槽位、NS 握手和应答。`mod.rs` 只保留最新帧并按型号续震；`vibration/core.rs` 把异步接收也计入停震决策。`OutputSink::finish` 仅永久停止时在仲裁锁外调用。`backend.quit()` 在强制退出前请求收尾。
- 握把、独立扳机震动、扳机阻力是三件事。`vibration/trigger_rumble.rs` 只按本机型能力选择 Windows 四马达通道，不能凭另一台设备的品牌标记放行。没有引入 PS5 自适应扳机或打开力反馈功能。
