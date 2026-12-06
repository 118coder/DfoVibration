//! Xbox 音频震动原版算法（HapticsRouter v2.5）逐句直译。
//!
//! 来源：`sub_140074240`（0x140074240–0x140074D32），
//! 调用点 `sub_140057DE0+0x315F` / `+0x318B`（0x14005AF3F / 0x14005AF6B）。
//! 本文只复刻该纯计算函数；RMS 采集、后处理统计、XInput 输出不在本文件内。
//!
//! 原版约定：
//! - `rms` 为该声道 48kHz 浮点样本在 `48 * period_ms` 个样本上的均方根（线性幅度）。
//! - `rate` 为 `1000.0 / period_ms`（控制环频率，Hz）。
//! - 返回值是 0..=255 的 8 位输出；原版随后 `out/255.0 * motor_gain * vib_multiplier * 65535.0`
//!   写入 XInput 左右马达。
//! - 结构体偏移严格对应原版：`XboxChannel` 40 字节，`XboxParams` 72 字节。
//!
//! 纪律：运算顺序按原伪代码逐步展开；不使用 `mul_add`/FMA，不改写 clamp/舍入方式。

/// 原版 `sub_140074240` 的配置结构（栈上 `v486`，72 字节）。
///
/// 偏移来自 `0x14005AEA1–0x14005AF3F` 的赋值序列：
/// +0x00 gain / +0x04 deadzone / +0x08 output_gate / +0x0C gamma /
/// +0x10 attack_ms / +0x14 release_ms / +0x18 kick / +0x1C kick_ms /
/// +0x20 adaptive_floor / +0x24 transient_focus / +0x28 fatigue_protect /
/// +0x2C background_protect / +0x30..+0x43 固定 0（Xbox 不配置）/ +0x44 max_output。
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct XboxParams {
    /// +0x00 `xbox.gain`
    pub gain: f32,
    /// +0x04 `xbox.deadzone`
    pub deadzone: f32,
    /// +0x08 `xbox.output_gate`（0..=255 整数门限）
    pub output_gate: i32,
    /// +0x0C `xbox.gamma`（原版下限 0.05）
    pub gamma: f32,
    /// +0x10 `xbox.attack_ms`
    pub attack_ms: f32,
    /// +0x14 `xbox.release_ms`
    pub release_ms: f32,
    /// +0x18 `xbox.kick`（0..=255）
    pub kick: i32,
    /// +0x1C `xbox.kick_ms`
    pub kick_ms: f32,
    /// +0x20 `xbox.adaptive_floor`
    pub adaptive_floor: f32,
    /// +0x24 `xbox.transient_focus`
    pub transient_focus: f32,
    /// +0x28 `xbox.fatigue_protect`
    pub fatigue_protect: f32,
    /// +0x2C `xbox.background_protect`
    pub background_protect: f32,

    /// +0x30：Xbox 路径恒为 0。原函数用作 kick 触发阈值（0..=1）。
    pub reserved_48: f32,
    /// +0x34：Xbox 路径恒为 0。原函数用作 kick 触发强度（0..=255）。
    pub reserved_52: i32,
    /// +0x38：Xbox 路径恒为 0。原函数用作 kick 触发保持时长（ms）。
    pub reserved_56: f32,
    /// +0x3C：Xbox 路径恒为 0。原函数用作尾部包络触发强度（0..=255）。
    pub reserved_60: i32,
    /// +0x40：Xbox 路径恒为 0。原函数用作尾部包络时长（ms）。
    pub reserved_64: f32,

    /// +0x44 `xbox.max_output`（0..=255，且不小于 output_gate）
    pub max_output: i32,
}

impl Default for XboxParams {
    /// 取自 HapticsRouter v2.5 出厂 `default.conf` 的 `xbox.*` 段。
    fn default() -> Self {
        Self {
            gain: 1.5,
            deadzone: 0.095,
            output_gate: 54,
            gamma: 1.28,
            attack_ms: 3.0,
            release_ms: 20.0,
            kick: 180,
            kick_ms: 12.0,
            adaptive_floor: 0.24,
            transient_focus: 0.36,
            fatigue_protect: 0.24,
            background_protect: 0.16,
            reserved_48: 0.0,
            reserved_52: 0,
            reserved_56: 0.0,
            reserved_60: 0,
            reserved_64: 0.0,
            max_output: 235,
        }
    }
}

/// 原版每声道状态（40 字节，对应 `a1+0x4CC` / `a1+0x4F4`）。
///
/// 偏移：+0x00 adaptive_env / +0x04 fast_env / +0x08 slow_env / +0x0C smoothed /
/// +0x10 gate_on(u8) / +0x14 peak_hold(i32) / +0x18 fatigue_env / +0x1C kick_env /
/// +0x20 kick_hold(i32) / +0x24 background_env。
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct XboxChannel {
    /// +0x00：adaptive_floor 的慢包络。
    pub adaptive_env: f32,
    /// +0x04：瞬态快包络。
    pub fast_env: f32,
    /// +0x08：瞬态慢包络。
    pub slow_env: f32,
    /// +0x0C：最终平滑输出（0..=1）。
    pub smoothed: f32,
    /// +0x10：上一帧是否过活动门限（原版按字节使用）。
    pub gate_on: u8,
    /// +0x11..+0x13：显式 padding，保证 40 字节全部初始化（原版为编译器隐式 padding）。
    pub reserved_padding: [u8; 3],
    /// +0x14：峰值保持剩余帧数。
    pub peak_hold: i32,
    /// +0x18：疲劳保护包络。
    pub fatigue_env: f32,
    /// +0x1C：kick 包络。
    pub kick_env: f32,
    /// +0x20：kick 保持剩余帧数。
    pub kick_hold: i32,
    /// +0x24：背景保护包络。
    pub background_env: f32,
}

// 编译期钉死原版布局。
const _: () = assert!(core::mem::size_of::<XboxChannel>() == 40);
const _: () = assert!(core::mem::size_of::<XboxParams>() == 72);

impl XboxChannel {
    /// 原版 `sub_140074D40`：声道状态清零。
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// 按原版偏移顺序导出 7 个 float 状态，便于 oracle 逐项对照。
    ///
    /// 顺序：adaptive_env, fast_env, slow_env, smoothed,
    /// fatigue_env, kick_env, background_env。
    pub fn state_floats(&self) -> [f32; 7] {
        [
            self.adaptive_env,
            self.fast_env,
            self.slow_env,
            self.smoothed,
            self.fatigue_env,
            self.kick_env,
            self.background_env,
        ]
    }

    /// 原版 40 字节状态快照（含 +0x10 后 3 字节 padding），便于 oracle 做字节级对照。
    pub fn state_bytes(&self) -> &[u8; 40] {
        // repr(C) 且已用编译期断言确认 40 字节；仅做只读视图，不复制。
        unsafe { &*(self as *const Self as *const [u8; 40]) }
    }

    /// 原版 `sub_140074240` 的逐句直译。
    ///
    /// `rms`：本声道线性 RMS（0..=1 量纲，原版未再除 32768）。
    /// `rate`：`1000.0 / period_ms`（控制环频率 Hz）。
    pub fn step(&mut self, rms: f32, rate: f32, p: &XboxParams) -> u8 {
        // ── 参数预处理（对应 0x140074240 开头到 0x140074424）──
        let v4 = clamp_gate_255(p.output_gate);
        let v6 = p.deadzone;
        let v108 = v6;
        let mut v9 = p.kick;
        let v110 = p.attack_ms;
        let v111 = p.release_ms;
        let v105 = (v4 as f32) / 255.0;
        let y = fmaxf(0.05, p.gamma);
        let v112 = p.kick_ms;

        let v11 = clamp01(p.adaptive_floor);
        let v13 = clamp01(p.transient_focus);
        let v103 = clamp01(p.fatigue_protect);
        let v114 = v13;
        let v101 = clamp01(p.background_protect);
        let v104 = clamp01(p.reserved_48);
        let v17 = clamp_255(p.reserved_52);
        let v18 = clamp_255(p.reserved_60);
        let v109 = p.reserved_56;
        let mut v19 = if p.max_output >= v4 {
            if p.max_output > 255 {
                255
            } else {
                p.max_output
            }
        } else {
            v4
        };
        let v106 = fmaxf(0.0, p.reserved_64);

        let v20 = p.gain * rms;
        let v21 = clamp01(v20);

        // ── adaptive_floor 慢包络（0x140074424–0x1400744A0）──
        let v26;
        if v11 <= 0.0 {
            v26 = 0.0;
        } else {
            let v22 = self.adaptive_env;
            let v24 = if v21 <= v22 {
                if rate > 0.0 {
                    expf(-1.0 / (rate * 1.4))
                } else {
                    0.0
                }
            } else if rate > 0.0 {
                expf(-1.0 / (rate * 0.9))
            } else {
                0.0
            };
            let v25 = ((1.0 - v24) * v21) + (v22 * v24);
            v26 = clamp01(v25);
        }
        self.adaptive_env = v26;

        // ── 瞬态快/慢包络（0x1400744A0–0x140074566）──
        let v32;
        if v13 <= 0.0 {
            self.fast_env = v21;
            v32 = v21;
        } else {
            let v27 = if rate <= 0.0 {
                0.0
            } else {
                expf(-1.0 / (rate * 0.018))
            };
            let v28 = if rate <= 0.0 {
                0.0
            } else {
                expf(-1.0 / (rate * 0.52))
            };
            let v29 = (v27 * self.fast_env) + ((1.0 - v27) * v21);
            let v30 = clamp01(v29);
            self.fast_env = v30;
            let v31 = (v28 * self.slow_env) + ((1.0 - v28) * v21);
            v32 = clamp01(v31);
        }
        self.slow_env = v32;

        // ── 动态噪声底 + 归一化（0x140074566–0x1400745C1）──
        let v33 = (v11 * self.adaptive_env) + v6;
        let v34 = if v6 <= v33 {
            fminf(0.42, v33)
        } else {
            v6
        };
        let v35 = (v21 - v34) / fmaxf(1.0 - v34, 0.0001);
        let mut v36 = clamp01(v35);

        // ── 两路瞬态指标（0x1400745C1–0x14007465B）──
        let v113;
        if v13 <= 0.0 {
            v113 = 0.0;
        } else {
            let v37 = (self.fast_env - (v32 * 0.88))
                / fmaxf(0.55 - (v32 * 0.25), 0.055);
            v113 = clamp01(v37);
        }
        let v115;
        if v13 <= 0.0 {
            v115 = 0.0;
        } else {
            let v39 = (self.fast_env - v32) / fmaxf((v32 * 0.8) + 0.04, 0.035);
            v115 = fmaxf(v113, clamp01(v39));
        }
        let _ = v115;

        // ── transient_focus 提升（0x14007465B–0x1400746E7）──
        if v13 > 0.0 {
            let v43 = fmaxf(
                (1.0 - (v13 * 0.34)) * v36,
                (powf(v113, 0.82) * v13) + ((1.0 - (v13 * 0.65)) * v36),
            );
            v36 = clamp01(v43);
        }

        // ── background_protect（0x1400746E7–0x1400747EA）──
        let mut v45 = 0.72f32;
        let v102;
        if v101 <= 0.0 {
            v102 = 0.0;
        } else {
            let v46 = (v32 - (v34 * 0.72)) / fmaxf(0.48 - (v34 * 0.45), 0.08);
            let v47 = clamp01(v46);
            v102 = v47;
            let v48 = clamp01(v115 * 1.35);
            let v49 = 1.0 - ((v47 * v101) * (1.0 - v48) * 0.78);
            let v50 = if v49 >= 0.22 { fminf(1.0, v49) } else { 0.22 };
            let v51 = v50 * v36;
            v36 = clamp01(v51);
        }

        // ── gamma（0x1400747EA）──
        let v52 = powf(v36, y);
        let mut v53 = clamp01(v52);

        // ── fatigue_protect（0x1400747EA–0x140074910）──
        let v61 = v113;
        if v103 <= 0.0 {
            self.fatigue_env = 0.0;
        } else {
            let v54 = self.fatigue_env;
            let v56 = if v53 <= v54 {
                if rate > 0.0 {
                    expf(-1.0 / (rate * 0.52))
                } else {
                    0.0
                }
            } else if rate > 0.0 {
                expf(-1.0 / (rate * 0.95))
            } else {
                0.0
            };
            let v57 = ((1.0 - v56) * v53) + (v54 * v56);
            let v58 = clamp01(v57);
            self.fatigue_env = v58;
            let v60 = clamp01((v58 - 0.22) / 0.62);
            let v63 = 1.0 - (((1.0 - (v114 * v113)) * (v60 * v103)) * 0.68);
            let v62 = if v63 >= 0.38 { fminf(1.0, v63) } else { 0.38 };
            let v64 = v62 * v53;
            v53 = clamp01(v64);
        }

        // ── kick / peak-hold（0x140074910–0x140074A2B）──
        let mut v65 = self.kick_hold;
        if v65 > 0 {
            v65 -= 1;
            self.kick_hold = v65;
        }
        let mut v66 = 1;
        let v67 = v21 < fmaxf(0.035, v108 * 0.72);
        if v17 > 0 && v104 > 0.0 && v65 <= 0 && !v67 && v115 >= v104 {
            let v68 = fmaxf(0.0, v109);
            let v69 = (v115 * 0.42) + 0.72;
            let v70 = clamp01(v69);
            let v71 = ((v17 as f32) / 255.0) * v70;
            if v71 > self.kick_env {
                self.kick_env = v71;
            }
            let v72 = lroundf((v68 / 1000.0) * rate);
            let v73 = if v72 > 1 { v72 } else { 1 };
            self.kick_hold = v73;
            if v18 > 0 && v106 > 0.0 {
                let v74 = (v115 * 0.35) + 0.82;
                let v41 = if v74 >= 0.82 { fminf(1.0, v74) } else { 0.82 };
                let v75 = ((v18 as f32) / 255.0) * v41;
                if v75 > self.background_env {
                    self.background_env = v75;
                }
            }
        }

        // ── 最终 attack/release 平滑与门控（0x140074A2B–0x140074B34）──
        let v76 = fmaxf(v53, self.kick_env);
        let v77 = clamp01(v76);
        let v78 = self.smoothed;
        let v79 = if v77 <= v78 { v111 } else { v110 };
        let v80 = if v79 <= 0.0 || rate <= 0.0 {
            0.0
        } else {
            expf(-1.0 / ((v79 / 1000.0) * rate))
        };
        let v81 = ((1.0 - v80) * v77) + (v78 * v80);
        let mut v82 = clamp01(v81);
        let v83 = self.background_env;
        self.smoothed = v82;
        let v84 = fmaxf(v77, fmaxf(v83, v114 * v61));
        let v85 = if v114 <= 0.0 {
            fmaxf(0.06, v105)
        } else {
            fmaxf(0.06, v105 * 0.58)
        };
        let v86 = v84 >= v85;
        if v84 >= v85 && self.gate_on == 0 {
            let v87 = lroundf((v112 / 1000.0) * rate);
            v82 = self.smoothed;
            if v87 > 1 {
                v66 = v87;
            }
            self.peak_hold = v66;
        }
        self.gate_on = if v86 { 1 } else { 0 };
        if v84 < 0.03 {
            self.peak_hold = 0;
        }
        let v88 = clamp01(v82);
        let v89 = clamp_255(lroundf(v88 * 255.0));
        let v90 = self.peak_hold;
        if v90 <= 0 {
            v9 = v89;
        } else {
            self.peak_hold = v90 - 1;
            if v9 <= v89 {
                v9 = v89;
            }
        }

        // ── kick 包络量化（0x140074B34–0x140074C7B）──
        let v91 = self.kick_env;
        let mut v93;
        if v91 <= 0.01 {
            v93 = v9;
        } else {
            let v92 = clamp01(v91);
            v93 = clamp_255(lroundf(v92 * 255.0));
            if v93 <= v9 {
                v93 = v9;
            }
        }

        // ── kick 包络衰减（0x140074C7B–0x140074CCA）──
        let v94 = if rate <= 0.0 {
            0.0
        } else {
            expf(-1.0 / (rate * 0.046))
        };
        let v95 = self.background_env;
        self.kick_env = v91 * v94;
        let mut v97;
        if v95 <= 0.01 {
            v97 = v93;
        } else {
            let v96 = clamp01(v95);
            v97 = clamp_255(lroundf(v96 * 255.0));
            if v97 <= v93 {
                v97 = v93;
            }
        }

        // ── background_env 衰减与最终门限（0x140074CCA–0x140074D32）──
        if v102 <= 0.55 || v115 >= 0.08 {
            v45 = 1.0;
        }
        let v98 = v45 * v106;
        let mut v8 = 0.0;
        if v98 > 0.0 && rate > 0.0 {
            v8 = expf(-1.0 / ((v98 / 1000.0) * rate));
        }
        let v99 = v8 * self.background_env;
        if v97 <= v19 {
            v19 = v97;
        }
        let result = if v19 >= v4 { v19 as u8 } else { 0 };
        self.background_env = v99;
        result
    }
}

#[inline]
fn fmaxf(a: f32, b: f32) -> f32 {
    if a > b { a } else { b }
}

#[inline]
fn fminf(a: f32, b: f32) -> f32 {
    if a < b { a } else { b }
}

#[inline]
fn clamp01(x: f32) -> f32 {
    if x >= 0.0 { fminf(1.0, x) } else { 0.0 }
}

#[inline]
fn clamp_255(v: i32) -> i32 {
    if v >= 0 {
        if v > 255 { 255 } else { v }
    } else {
        0
    }
}

#[inline]
fn clamp_gate_255(v: i32) -> i32 {
    clamp_255(v)
}

/// C `lroundf`：四舍五入，半值远离 0，返回 i32。
#[inline]
fn lroundf(x: f32) -> i32 {
    x.round() as i32
}

#[inline]
fn expf(x: f32) -> f32 {
    x.exp()
}

#[inline]
fn powf(x: f32, y: f32) -> f32 {
    x.powf(y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_machine_code_step_keeps_two_frame_kick() {
        // 原版机器码 oracle：step_long_steady 第 50..55 帧。
        // 防止把 +0x14 peak_hold 错接到 +0x20 kick_hold。
        let mut channel = XboxChannel::default();
        let params = XboxParams::default();
        for _ in 0..50 {
            assert_eq!(channel.step(0.0, 125.0, &params), 0);
        }
        for expected in [180, 180, 87, 92, 95, 96] {
            assert_eq!(channel.step(0.25, 125.0, &params), expected);
        }
        assert_eq!(channel.kick_hold, 0);
    }
}
