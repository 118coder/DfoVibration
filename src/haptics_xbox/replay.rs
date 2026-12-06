//! 无设备回放：JSON 包事件输入 → 全部计算/归零事件 JSONL。
//! 不调用采集或 XInput；输入 source_rate、包边界与唤醒边界由调用者声明。

use super::config::Config;
use super::pipeline::{CapturePacket, FrameOutput, Pipeline};
use serde::Deserialize;
use std::io::Write;
use std::path::Path;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Replay {
    source_rate: u32,
    #[serde(default)]
    config: Config,
    wakes: Vec<Wake>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wake {
    at_us: u64,
    #[serde(default)]
    packets: Vec<Packet>,
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Packet {
    Audio { frames: Vec<[f32; 2]> },
    Silent { frames: usize },
}

pub fn run(input: &Path, output: &Path) -> Result<(), String> {
    let metadata = std::fs::metadata(input).map_err(|e| e.to_string())?;
    if metadata.len() > 64 * 1024 * 1024 {
        return Err("回放输入超过64MiB限制".into());
    }
    let replay: Replay = serde_json::from_slice(&std::fs::read(input).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    if replay.wakes.windows(2).any(|w| w[1].at_us < w[0].at_us) {
        return Err("回放事件时间必须单调递增".into());
    }
    let mut pipeline = Pipeline::new(replay.config, replay.source_rate).map_err(|e| e.to_string())?;
    let file = std::fs::OpenOptions::new().write(true).create_new(true).open(output)
        .map_err(|e| format!("创建新输出文件失败：{e}"))?;
    let mut writer = std::io::BufWriter::new(file);
    let mut failure = None;
    let mut last_time = 0;
    for wake in replay.wakes {
        last_time = wake.at_us;
        for packet in &wake.packets {
            let p = match packet {
                Packet::Audio { frames } => CapturePacket::Audio(frames),
                Packet::Silent { frames } => CapturePacket::Silent { frames: *frames },
            };
            pipeline.enqueue_packet(p).map_err(|e| e.to_string())?;
        }
        pipeline.finish_wake(|frame| {
            if failure.is_none() {
                failure = write_frame(&mut writer, wake.at_us, frame).err();
            }
        });
        if let Some(e) = failure.take() { return Err(e); }
    }
    pipeline.stop(|frame| { failure = write_frame(&mut writer, last_time, frame).err(); });
    if let Some(e) = failure { return Err(e); }
    writer.flush().map_err(|e| e.to_string())
}

fn write_frame(writer: &mut impl Write, at_us: u64, frame: FrameOutput) -> Result<(), String> {
    let value = serde_json::json!({
        "logical_at_us": at_us, "sequence": frame.sequence,
        "kind": format!("{:?}", frame.kind), "rms": frame.rms,
        "u8": frame.u8, "u16": frame.u16, "pad_mask": frame.pad_mask,
        "device_output": false,
    });
    serde_json::to_writer(&mut *writer, &value).map_err(|e| e.to_string())?;
    writer.write_all(b"\n").map_err(|e| e.to_string())
}
