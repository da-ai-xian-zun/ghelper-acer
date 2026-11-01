//! AcerGamingFunction methods in root\wmi, with the values the C# build (and the Linux acer-wmi driver) use,
//! and the keyboard backlight timeout of APGeAction. Only the hardware thread calls these, one at a time.

use crate::wmi::{Arg, Wmi};

const CLASS: &str = "AcerGamingFunction";
const APGE_CLASS: &str = "APGeAction";

// APGeAction SetFunction: the keyboard backlight timeout is device 0x0008 of hotkey 0x84; 30 (seconds) in bits
// 40-47 turns it on. The values of Linuwu-Sense.
const KB_TIMEOUT_ON: u64 = 0x1E00_0008_8402;
const KB_TIMEOUT_OFF: u64 = 0x8_8402;

// GetGamingSysInfo: gmInput = 0x0001 | (sensor << 8), reading in bits 8-23
const GET_SENSOR_READING: u32 = 0x0001;
pub const SENSOR_CPU: u32 = 0x01;
pub const SENSOR_GPU: u32 = 0x0A;
const SENSOR_READING_MASK: u64 = 0xFF_FF00;

// SetGamingMiscSetting values per thermal profile, and the EC values of the SetGamingProfile fallback
const PROFILE_QUIET: u64 = 0x000B;
const PROFILE_BALANCED: u64 = 0x010B;
const PROFILE_PERFORMANCE: u64 = 0x040B;
const PROFILE_TURBO: u64 = 0x050B;
const PROFILE_ECO: u64 = 0x060B;

// SetGamingFanBehavior and SetGamingFanSpeed
const FAN_MAX: u64 = 0x82_0009;
const FAN_AUTO: u64 = 0x41_0009;
const FAN_CUSTOM_MIXED: u64 = 0xC3_0009;
const FAN_CUSTOM_CPU: u64 = 0x40_0008;
const FAN_CUSTOM_CPU_STEP2: u64 = 0x3_0001;
const FAN_CUSTOM_GPU: u64 = 0x1_0001;
const FAN_CUSTOM_GPU_STEP2: u64 = 0xC0_0008;
const FAN_INDEX_CPU: u64 = 1;
const FAN_INDEX_GPU: u64 = 4;

/// Performance mode (0 平衡, 1 极速, 2 安静, 3 性能, 4 节能) to its SetGamingMiscSetting value.
pub fn mode_profile(mode: i32) -> u64 {
    match mode {
        1 => PROFILE_TURBO,
        2 => PROFILE_QUIET,
        3 => PROFILE_PERFORMANCE,
        4 => PROFILE_ECO,
        _ => PROFILE_BALANCED,
    }
}

fn profile_ec(profile: u64) -> u64 {
    match profile {
        PROFILE_QUIET => 1,
        PROFILE_PERFORMANCE => 2,
        PROFILE_TURBO => 3,
        PROFILE_ECO => 4,
        _ => 0,
    }
}

fn fan_speed(percent: i32, index: u64) -> u64 {
    ((percent as u64 * 25600 / 100) & 0xFF00) + index
}

/// With the `trace` feature (off in normal builds, where this compiles to nothing), appends a line per
/// Acer WMI call to trace.log.
macro_rules! trace {
    ($($arg:tt)*) => {
        if cfg!(feature = "trace") {
            trace_line(&format!($($arg)*));
        }
    };
}

fn trace_line(line: &str) {
    use std::io::Write;
    let path = crate::util::app_dir().join("trace.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{} {}", crate::util::now_ms(), line);
    }
}

fn pause() {
    std::thread::sleep(std::time::Duration::from_millis(50));
}

pub struct Acer {
    wmi: Option<Wmi>,
    path: Option<String>,
    // The APGeAction instance, found with the AcerGamingFunction one
    apge: Option<String>,
    // Tick count of the last failed connection; retried at most every 10 seconds
    failed_at: Option<u64>,
}

impl Acer {
    pub fn new() -> Acer {
        Acer { wmi: None, path: None, apge: None, failed_at: None }
    }

    /// Connects on first use and after a failed call (the WMI provider restarts after resume, for example).
    pub fn connect(&mut self) -> bool {
        if self.wmi.is_some() && self.path.is_some() {
            return true;
        }
        let now = crate::util::now_ms();
        if matches!(self.failed_at, Some(t) if now.saturating_sub(t) < 10_000) {
            return false;
        }
        let found = Wmi::connect("root\\wmi").and_then(|wmi| {
            let path = match wmi.instances(CLASS)?.first() {
                Some(obj) => Some(Wmi::path(obj)?),
                None => None,
            };
            Ok((wmi, path))
        });
        match &found {
            Ok((_, Some(path))) => trace!("connect {path}"),
            Ok((_, None)) => trace!("connect: no AcerGamingFunction instance"),
            Err(e) => trace!("connect failed: {e}"),
        }
        match found {
            Ok((wmi, Some(path))) => {
                self.apge = wmi.instances(APGE_CLASS).ok().and_then(|list| Wmi::path(list.first()?).ok());
                self.wmi = Some(wmi);
                self.path = Some(path);
                self.failed_at = None;
                true
            }
            _ => {
                self.wmi = None;
                self.path = None;
                self.failed_at = Some(now);
                false
            }
        }
    }

    /// Calls an AcerGamingFunction method with `gmInput` and returns `gmOutput`.
    fn call(&mut self, method: &str, input: Arg) -> Option<u64> {
        self.call_in(CLASS, method, ("gmInput", "gmOutput"), input)
    }

    /// Calls a method of `class` with its input parameter and returns its output one; a failed call is retried
    /// once on a fresh connection, so only idempotent methods may go through here.
    fn call_in(&mut self, class: &str, method: &str, (input_name, output_name): (&str, &str), input: Arg) -> Option<u64> {
        for _ in 0..2 {
            if !self.connect() {
                return None;
            }
            let path = if class == CLASS { self.path.clone() } else { self.apge.clone() };
            let (wmi, path) = (self.wmi.as_mut()?, path?);
            let result = wmi.exec(class, &path, method, &[(input_name, clone_arg(&input))]).and_then(|out| match out {
                Some(out) => Ok(Wmi::get(&out, output_name)?.to_u64()),
                None => Ok(None),
            });
            trace!("{method} {} -> {result:?}", arg_text(&input));
            match result {
                Ok(v) => return v,
                Err(_) => {
                    self.wmi = None;
                    self.path = None;
                }
            }
        }
        None
    }

    /// Set methods return 0 on success; 0xFF stands for a failed call.
    fn set(&mut self, method: &str, value: u64) -> u32 {
        self.call(method, Arg::Int(value)).map(|v| v as u32).unwrap_or(0xFF)
    }

    pub fn sys_info(&mut self, command: u32) -> u64 {
        self.call("GetGamingSysInfo", Arg::Int(command as u64)).unwrap_or(0)
    }

    /// Temperature in °C, or None when the sensor gives no plausible reading.
    pub fn temperature(&mut self, sensor: u32) -> Option<f64> {
        let raw = (self.sys_info(GET_SENSOR_READING | (sensor << 8)) & SENSOR_READING_MASK) >> 8;
        (raw > 0 && raw < 125).then_some(raw as f64)
    }

    /// SetGamingMiscSetting, falling back to SetGamingProfile with the EC value.
    fn gaming_profile(&mut self, profile: u64) -> u32 {
        if self.set("SetGamingMiscSetting", profile) == 0 {
            return 0;
        }
        self.set("SetGamingProfile", profile_ec(profile))
    }

    /// Applies a performance mode; 极速 and 节能 fall back to 性能 and 平衡 where the firmware refuses them (on battery).
    pub fn set_mode(&mut self, mode: i32) {
        let profile = mode_profile(mode);
        if self.gaming_profile(profile) != 0 {
            let fallback = match profile {
                PROFILE_TURBO => PROFILE_PERFORMANCE,
                PROFILE_ECO => PROFILE_BALANCED,
                p => p,
            };
            if fallback != profile {
                self.gaming_profile(fallback);
            }
        }
    }

    /// Sets both fans in percent; 0 hands that fan back to EC automatic control, it does not stop it.
    pub fn set_fans(&mut self, cpu: i32, gpu: i32) {
        let (cpu, gpu) = (cpu.clamp(0, 100), gpu.clamp(0, 100));
        if cpu == 100 && gpu == 100 {
            self.set("SetGamingFanBehavior", FAN_MAX);
        } else if cpu == 0 && gpu == 0 {
            self.set("SetGamingFanBehavior", FAN_AUTO);
        } else if cpu > 0 && gpu > 0 {
            self.set("SetGamingFanBehavior", FAN_CUSTOM_MIXED);
            pause();
            self.set("SetGamingFanSpeed", fan_speed(cpu, FAN_INDEX_CPU));
            pause();
            self.set("SetGamingFanSpeed", fan_speed(gpu, FAN_INDEX_GPU));
        } else if gpu == 0 {
            self.set("SetGamingFanBehavior", FAN_CUSTOM_CPU);
            pause();
            self.set("SetGamingFanBehavior", FAN_CUSTOM_CPU_STEP2);
            pause();
            self.set("SetGamingFanSpeed", fan_speed(cpu, FAN_INDEX_CPU));
        } else {
            self.set("SetGamingFanBehavior", FAN_CUSTOM_GPU);
            pause();
            self.set("SetGamingFanBehavior", FAN_CUSTOM_GPU_STEP2);
            pause();
            self.set("SetGamingFanSpeed", fan_speed(gpu, FAN_INDEX_GPU));
        }
    }

    pub fn auto_fans(&mut self) {
        self.set("SetGamingFanBehavior", FAN_AUTO);
    }

    /// Enables the four keyboard zones: GetGamingSysInfo(0) first (the firmware needs it), then SetGamingLED
    /// with a 12-byte UInt8[] holding the little-endian mask 8 | (15 << 40).
    pub fn enable_keyboard_zones(&mut self) {
        self.sys_info(0);
        let mask: u64 = 8 | (15 << 40);
        let mut data = [0u8; 12];
        data[..8].copy_from_slice(&mask.to_le_bytes());
        self.call("SetGamingLED", Arg::Bytes(&data));
    }

    /// One static color on all four zones (1, 2, 4, 8), packed as zone | R << 8 | G << 16 | B << 24.
    pub fn keyboard_color(&mut self, r: u8, g: u8, b: u8) {
        for zone in [1u64, 2, 4, 8] {
            self.set("SetGamingRgbKb", zone | (r as u64) << 8 | (g as u64) << 16 | (b as u64) << 24);
        }
    }

    /// The firmware's keyboard backlight timeout: off after 30 seconds without a key press, on again at the next one.
    pub fn keyboard_timeout(&mut self, on: bool) {
        self.call_in(APGE_CLASS, "SetFunction", ("uiInput", "uiOutput"), Arg::Int(if on { KB_TIMEOUT_ON } else { KB_TIMEOUT_OFF }));
    }

    /// Screen brightness (0-100) through WmiMonitorBrightness, in the same namespace; None when unavailable.
    pub fn screen_brightness(&mut self, delta: i32) -> Option<i32> {
        if !self.connect() {
            return None;
        }
        let wmi = self.wmi.as_mut()?;
        let current = wmi.instances("WmiMonitorBrightness").ok()?.first().and_then(|o| Wmi::get(o, "CurrentBrightness").ok()?.to_u64())?;
        let level = (current as i32 + delta).clamp(0, 100);
        for obj in wmi.instances("WmiMonitorBrightnessMethods").ok()? {
            if let Ok(path) = Wmi::path(&obj) {
                let _ = wmi.exec(
                    "WmiMonitorBrightnessMethods",
                    &path,
                    "WmiSetBrightness",
                    &[("Timeout", Arg::Int(1)), ("Brightness", Arg::Int(level as u64))],
                );
            }
        }
        Some(level)
    }
}

fn arg_text(arg: &Arg) -> String {
    match arg {
        Arg::Int(v) => format!("0x{v:X}"),
        Arg::Bytes(b) => format!("{b:02X?}"),
    }
}

fn clone_arg<'a>(arg: &Arg<'a>) -> Arg<'a> {
    match arg {
        Arg::Int(v) => Arg::Int(*v),
        Arg::Bytes(b) => Arg::Bytes(b),
    }
}
