//! 独立 Xbox 路线装配根。默认只打开停止状态的界面，不启动宿主线程。

fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).map(|s| s.to_string_lossy().into_owned()).collect();
    if args.first().is_some_and(|s| s == "--help" || s == "-h") {
        println!("DfoHaptics Xbox Test\n无参数：打开独立界面（默认停止）\n--replay INPUT.json OUTPUT.jsonl：无设备回放，输出文件必须不存在\n--help：显示帮助\n参数文件：程序旁 HapticsXbox.toml");
        return;
    }
    if args.first().is_some_and(|s| s == "--replay") {
        if args.len() != 3 {
            eprintln!("用法：--replay INPUT.json OUTPUT.jsonl");
            std::process::exit(2);
        }
        if let Err(e) = sorahk::haptics_xbox::replay::run(
            std::path::Path::new(args[1].as_str()), std::path::Path::new(args[2].as_str()),
        ) {
            eprintln!("回放失败：{e}");
            std::process::exit(1);
        }
        println!("回放完成；未调用手柄输出。");
        return;
    }
    if !args.is_empty() {
        eprintln!("未知参数，请使用 --help。");
        std::process::exit(2);
    }
    if let Err(e) = sorahk::gui::haptics_xbox::run() {
        eprintln!("启动界面失败：{e}");
        std::process::exit(1);
    }
}
