//! Display-only controller identification. ID references: SDL usb_ids.h / Linux xpad.c.
//! Product IDs shared by several models intentionally stop at the family name.
use super::{BETOP, BETOP_LEGACY, NINTENDO, SONY, VALVE};

pub fn model(vid: u16, pid: u16) -> Option<&'static str> {
    Some(match (vid, pid) {
        (0x04b4, 0x2412) => "飞智 Flydigi",
        (0x37d7, 0x2401) => "飞智 黑武士 Vader 系列",
        (0x37d7, 0x2501) => "飞智 八爪鱼 Apex 系列",
        (0x37d7, 0x2502) => "飞智 八爪鱼 Apex 6",
        (0x3537, 0x1004) => "盖世小鸡 GameSir T4 Kaleid",
        (0x3537, 0x100f) => "盖世小鸡 GameSir Nova 2 Lite",
        (0x3537, 0x1010) => "盖世小鸡 GameSir G7 SE",
        (0x3537, 0x1040) => "盖世小鸡 GameSir Nova Lite",
        (0x3537, 0x109c) => "盖世小鸡 GameSir G7 Pro",
        (0x3537, 0x10b8) => "盖世小鸡 GameSir G7 Pro 8K",
        (0x2dc8, 0x310a | 0x301b..=0x301d) => "八位堂 8BitDo Ultimate 2C",
        (0x2dc8, 0x310b | 0x6011 | 0x6012) => "八位堂 8BitDo Ultimate 2",
        (0x2dc8, 0x6003 | 0x6006) => "八位堂 8BitDo Pro 2",
        (0x2345, 0xe00b) => "机械师 Machenike G5 Pro",
        _ => return None,
    })
}

fn named(text: &str) -> Option<&'static str> {
    let key: String = text
        .chars()
        .filter(|c| c.is_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if key.contains("easysmx") {
        return Some("EasySMX");
    }
    for (aliases, brand) in [
        (["flydigi", "飞智"], "飞智 Flydigi"),
        (["gamesir", "盖世小鸡"], "盖世小鸡 GameSir"),
        (["8bitdo", "八位堂"], "八位堂 8BitDo"),
        (["thunderobot", "雷神"], "雷神 Thunderobot"),
        (["thunderrobot", "雷神手柄"], "雷神 Thunderobot"),
        (["machenike", "机械师"], "机械师 Machenike"),
        (["betop", "北通"], "北通 BETOP"),
        (["beitong", "北通手柄"], "北通 BETOP"),
        (["gulikit", "谷粒"], "谷粒 GuliKit"),
        (["steelseries", "赛睿"], "赛睿 SteelSeries"),
        (["logitech", "罗技"], "罗技 Logitech"),
        (["razer", "雷蛇"], "雷蛇 Razer"),
    ] {
        if aliases.iter().any(|alias| key.contains(*alias)) {
            return Some(brand);
        }
    }
    None
}

/// Only admit joystick/gamepad HID collections, except for known controller-specific
/// auxiliary interfaces. A vendor's keyboard or mouse must not appear as a pad.
pub fn identify(
    vid: u16,
    pid: u16,
    page: u16,
    usage: u16,
    maker: &str,
    product: &str,
) -> Option<&'static str> {
    let exact = model(vid, pid);
    if !(page == 1 && matches!(usage, 4 | 5)) {
        if page >= 0xff00 {
            if exact.is_some() {
                return exact;
            }
            if super::is_betop(vid)
                && super::betop_trigger_capability(vid, pid) != super::BetopTriggerCapability::None
            {
                return Some("北通 BETOP");
            }
            if super::is_steam(vid, pid) {
                return Some("Valve Steam");
            }
        }
        return None;
    }
    if let Some(label) = exact {
        return Some(label);
    }
    // Product and manufacturer strings can survive Xbox/Switch compatibility mode.
    if let Some(label) = named(product).or_else(|| named(maker)) {
        return Some(label);
    }
    Some(match vid {
        0x37d7 => "飞智 Flydigi",
        0x3537 | 0x2f24 => "盖世小鸡 GameSir",
        0x2dc8 => "八位堂 8BitDo",
        BETOP | BETOP_LEGACY => "北通 BETOP",
        SONY => "索尼 PlayStation 兼容",
        NINTENDO => "任天堂 Switch 兼容",
        VALVE => "Valve Steam",
        0x046d => "罗技 Logitech",
        0x1532 => "雷蛇 Razer",
        0x1038 => "赛睿 SteelSeries",
        0x0f0d => "HORI",
        0x20d6 | 0x24c6 => "PowerA",
        0x045e => "Xbox 兼容（品牌未确认）",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn brands_from_gamepad_interfaces() {
        for (v, p, name, expected) in [
            (0x37d7, 0x2401, "", "飞智"),
            (0x3537, 0x1010, "", "盖世小鸡"),
            (0x2dc8, 0x310a, "", "八位堂"),
            (0x045e, 0x028e, "ThundeRobot G50", "雷神"),
            (0x2345, 0xe00b, "", "机械师"),
            (BETOP, 0x5159, "", "北通"),
            (SONY, 0x0ce6, "", "索尼"),
            (NINTENDO, 0x2009, "", "任天堂"),
            (VALVE, 0x1205, "", "Valve"),
            (0x046d, 0xc216, "", "罗技"),
            (0x1532, 0x9999, "", "雷蛇"),
            (0x1038, 1, "", "赛睿"),
            (0x0f0d, 1, "", "HORI"),
            (0x20d6, 1, "", "PowerA"),
            (0x045e, 0x028e, "GuliKit KingKong", "谷粒"),
            (1, 1, "EasySMX Controller", "EasySMX"),
        ] {
            assert!(
                identify(v, p, 1, 5, "", name)
                    .unwrap()
                    .starts_with(expected),
                "{v:x}:{p:x}"
            );
        }
        assert_eq!(
            identify(0x045e, 0x028e, 1, 4, "THUNDER ROBOT", "Controller"),
            Some("雷神 Thunderobot")
        );
        assert_eq!(
            identify(0x04b4, 0x2412, 0xffa0, 1, "", ""),
            Some("飞智 Flydigi")
        );
    }
    #[test]
    fn no_brand_guess_for_shared_ids_or_non_gamepads() {
        for v in [0x04b4, 0x2345, 0x2563, 0x0e8f, 0xffff] {
            assert_eq!(identify(v, 1, 1, 5, "", "Controller"), None);
        }
        for usage in [2, 6] {
            assert_eq!(identify(0x046d, 1, 1, usage, "Logitech", "Mouse"), None);
        }
        assert_eq!(
            identify(0x045e, 0x028e, 1, 5, "Microsoft", "Xbox 360 Controller"),
            Some("Xbox 兼容（品牌未确认）")
        );
    }
}
