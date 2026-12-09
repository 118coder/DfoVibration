//! ★R2.21 只读诊断工具: 列出本机全部活跃输出设备 + 标出系统默认设备。
//! 与主程序共用 `audio_haptics::list_render_devices()` / `get_default_device`,
//! 用来验证"音响 ↔ 显示器扬声器"两台设备都能被枚举、能被 endpoint id 精确选中。
//! 不采集音频、不写配置、不触碰手柄输出。

fn main() {
    let _ = wasapi::initialize_mta();

    println!("=== 本机活跃输出设备 (渲染端点) ===");
    let devices = sorahk::audio_haptics::list_render_devices();
    if devices.is_empty() {
        println!("(没有枚举到任何活跃输出设备)");
    } else {
        for (i, (id, name)) in devices.iter().enumerate() {
            println!("[{}] {} \n    id={}", i + 1, name, id);
        }
    }

    let default_id = wasapi::DeviceEnumerator::new()
        .ok()
        .and_then(|e| e.get_default_device(wasapi::Direction::Render).ok())
        .and_then(|d| d.get_id().ok())
        .unwrap_or_default();
    println!("\n=== 系统当前默认输出设备 ===");
    if default_id.is_empty() {
        println!("(读取失败)");
    } else {
        let name = devices
            .iter()
            .find(|(id, _)| id == &default_id)
            .map(|(_, n)| n.as_str())
            .unwrap_or("(未出现在活跃列表)");
        println!("{}", name);
        println!("id={}", default_id);
    }

    println!("\n=== 按 endpoint id 精确匹配自检 ===");
    let enumerator = wasapi::DeviceEnumerator::new();
    for (id, name) in &devices {
        let ok = enumerator
            .as_ref()
            .ok()
            .and_then(|e| e.get_device(id).ok())
            .is_some();
        println!("{}: {}", name, if ok { "可精确选中 OK" } else { "无法选中 FAIL" });
    }
}
