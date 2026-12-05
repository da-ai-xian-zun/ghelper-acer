//! The hardware, through ghelper_acer (../kmod), our kernel module for the Acer WMI interfaces. Its files make
//! the same Acer WMI calls as the Windows build's acer.rs: `profile` (gaming_profile), `fan_speed` (set_fans:
//! "cpu,gpu" in percent, 0 is EC automatic control), `kb_zones` (enable_keyboard_zones), `kb_color`
//! (keyboard_color) and `kb_timeout` (keyboard_timeout); its "ghelper_acer" hwmon device has the CPU and GPU
//! temperatures. Only the service's main thread calls these.

use std::path::{Path, PathBuf};

use crate::util::{self, sys};

const GAMING_GUID: &str = "7A4DDFE7-5B5D-40B4-8595-4408E0CC7F56";
const WMI_DEVICES: &str = "/sys/bus/wmi/devices";
// amd_pmf's: the AMD power slider, which the Windows power mode moves
const PLATFORM_PROFILE: &str = "/sys/firmware/acpi/platform_profile";
const HWMON: &str = "/sys/class/hwmon";
const CPUS: &str = "/sys/devices/system/cpu";
const DRM: &str = "/sys/class/drm";

/// Performance mode (0 平衡, 1 极速, 2 安静, 3 性能, 4 节能) to the module's profile, the same thermal profile as
/// acer.rs's mode_profile.
pub fn mode_profile(mode: i32) -> &'static str {
    match mode {
        1 => "turbo",
        2 => "quiet",
        3 => "performance",
        4 => "eco",
        _ => "balanced",
    }
}

/// With the `trace` feature (off in normal builds, where this compiles to nothing), appends a line per
/// hardware write to trace.log.
macro_rules! trace {
    ($($arg:tt)*) => {
        if cfg!(feature = "trace") {
            trace_line(&format!($($arg)*));
        }
    };
}

/// The gaming WMI device's directory, found by GUID. 6.12 names a single-instance device by its GUID
/// alone; 7.2 appends the instance number ("-11" on the AN16-41), so a fixed name breaks there. Without
/// the module the plain GUID path is returned and the writes fail as before.
fn device() -> PathBuf {
    let dir = sys(WMI_DEVICES);
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name.to_string_lossy().strip_prefix(GAMING_GUID).is_some_and(|rest| rest.is_empty() || rest.starts_with('-')) {
                return entry.path();
            }
        }
    }
    dir.join(GAMING_GUID)
}

fn trace_line(line: &str) {
    use std::io::Write;
    let path = util::app_dir().join("trace.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{} {}", util::now_ms(), line);
    }
}

fn write(path: &Path, value: &str) -> bool {
    let result = std::fs::write(path, format!("{value}\n"));
    trace!("{} <- {value}: {}", path.display(), match &result {
        Ok(()) => "ok".to_string(),
        Err(e) => e.to_string(),
    });
    result.is_ok()
}

pub struct Hw {
    // The module's hwmon directory, looked up again after a failed read (the module may have been reloaded)
    hwmon: Option<PathBuf>,
}

impl Hw {
    pub fn new() -> Hw {
        Hw { hwmon: None }
    }

    /// The module is loaded: the mode, fans and keyboard can be set.
    pub fn loaded(&self) -> bool {
        device().join("fan_speed").exists()
    }

    pub fn platform_profile(&self) -> Option<String> {
        util::read(&sys(PLATFORM_PROFILE))
    }

    /// Applies a performance mode; 极速 and 节能 fall back to 性能 and 平衡 where the firmware refuses them (on
    /// battery), as acer.rs does.
    pub fn set_mode(&mut self, mode: i32) {
        let path = device().join("profile");
        if !write(&path, mode_profile(mode)) {
            let fallback = match mode {
                1 => 3,
                4 => 0,
                m => m,
            };
            if fallback != mode {
                write(&path, mode_profile(fallback));
            }
        }
    }

    /// Both fans in percent; 0 hands that fan back to EC automatic control, it does not stop it.
    pub fn set_fans(&mut self, cpu: i32, gpu: i32) {
        write(&device().join("fan_speed"), &format!("{},{}", cpu.clamp(0, 100), gpu.clamp(0, 100)));
    }

    pub fn auto_fans(&mut self) {
        self.set_fans(0, 0);
    }

    fn find_hwmon() -> Option<PathBuf> {
        std::fs::read_dir(sys(HWMON)).ok()?.flatten().map(|e| e.path()).find(|p| util::read(&p.join("name")).as_deref() == Some("ghelper_acer"))
    }

    fn hwmon_dir(&mut self) -> Option<PathBuf> {
        if self.hwmon.as_ref().map(|p| !p.exists()).unwrap_or(true) {
            self.hwmon = Self::find_hwmon();
        }
        self.hwmon.clone()
    }

    /// Temperature in °C from the same Acer sensors as on Windows (CPU 0x01, GPU 0x0A), or None when there is no
    /// plausible reading.
    pub fn temperature(&mut self, gpu: bool) -> Option<f64> {
        let file = if gpu { "temp2_input" } else { "temp1_input" };
        let dir = self.hwmon_dir()?;
        let value = match util::read(&dir.join(file)) {
            Some(v) => v,
            None => {
                self.hwmon = None;
                return None;
            }
        };
        let degrees = value.parse::<f64>().ok()? / 1000.0;
        (degrees > 0.0 && degrees < 125.0).then_some(degrees.trunc())
    }

    /// One static color on all four zones, which `zones` enables first (as acer.rs does at startup, plug and
    /// unplug, resume and screen on). As on Windows, the level scales the color.
    pub fn keyboard(&mut self, zones: bool, (r, g, b): (u8, u8, u8)) {
        let device = device();
        if zones {
            write(&device.join("kb_zones"), "1");
        }
        write(&device.join("kb_color"), &format!("{r:02x}{g:02x}{b:02x}"));
    }

    /// The firmware's keyboard backlight timeout: off after 30 seconds without a key press, on again at the next one.
    pub fn keyboard_timeout(&mut self, on: bool) {
        write(&device().join("kb_timeout"), if on { "1" } else { "0" });
    }

    /// The counterpart of the Windows power mode (best performance for 极速, best power efficiency for 安静,
    /// balanced otherwise): amd_pmf's platform profile, and the CPU's energy performance preference with the
    /// values power-profiles-daemon uses. 节能, the battery mode, gets low-power with the preference
    /// power-profiles-daemon uses for balanced on battery: Windows' balanced has more frugal settings of its own
    /// on battery. Either is skipped where it is missing.
    pub fn set_power_mode(&mut self, mode: i32) {
        let (profile, epp) = match mode {
            1 => ("performance", "performance"),
            2 => ("low-power", "power"),
            4 => ("low-power", "balance_power"),
            _ => ("balanced", "balance_performance"),
        };
        let path = sys(PLATFORM_PROFILE);
        if util::read(&path).is_some_and(|v| v != profile) {
            write(&path, profile);
        }
        let Ok(entries) = std::fs::read_dir(sys(CPUS)) else { return };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !(name.starts_with("cpu") && name[3..].chars().all(|c| c.is_ascii_digit()) && name.len() > 3) {
                continue;
            }
            let path = entry.path().join("cpufreq/energy_performance_preference");
            if util::read(&path).is_some_and(|v| v != epp) {
                write(&path, epp);
            }
        }
    }

    /// AMD's panel power savings (ABM) on the built-in screen, on while on battery as the Windows AMD driver
    /// turns on Vari-Bright: the backlight is dimmed and the image brightened to match. Level 3 of 4, the highest
    /// power-profiles-daemon uses; it saved about 1.2 W at 60% brightness on the AN16-41.
    pub fn set_panel_power_savings(&mut self, battery: bool) {
        let level = if battery { "3" } else { "0" };
        let Ok(entries) = std::fs::read_dir(sys(DRM)) else { return };
        for entry in entries.flatten() {
            if !entry.file_name().to_string_lossy().contains("-eDP-") {
                continue;
            }
            let path = entry.path().join("amdgpu/panel_power_savings");
            if util::read(&path).is_some_and(|v| v != level) {
                write(&path, level);
            }
        }
    }
}
