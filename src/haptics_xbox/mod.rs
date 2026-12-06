//! 独立 Xbox 音频震动：事件驱动采集、原版参数与逐块输出。
//! 不启动宿主 AppState、连发、注入或游戏事件震动线程。

pub mod config;
pub mod pipeline;
pub mod replay;
pub mod runtime;
