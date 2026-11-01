//! Power source and the Windows power mode (overlay scheme) that goes with each performance mode.

use windows::core::GUID;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;

/// Adequate is a full-power charger (the DC barrel); Slow is one Windows reports as inadequate,
/// such as a 100 W USB-C PD adapter.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Battery,
    Slow,
    Adequate,
}

fn status() -> Option<SYSTEM_POWER_STATUS> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s).ok()? };
    Some(s)
}

/// Plugged in, as WinForms' PowerLineStatus.Online; an unknown state counts as battery.
pub fn online() -> bool {
    status().map(|s| s.ACLineStatus == 1).unwrap_or(false)
}

/// PowerManager.PowerSupplyStatus: 0 not present, 1 inadequate, 2 adequate; None when it can't be read.
fn supply_status() -> Option<i32> {
    windows::System::Power::PowerManager::PowerSupplyStatus().ok().map(|s| s.0)
}

pub fn read_source() -> Source {
    match supply_status() {
        Some(2) => Source::Adequate,
        Some(1) => Source::Slow,
        Some(0) => Source::Battery,
        // Status unavailable: any charger counts as adequate
        _ => {
            if online() {
                Source::Adequate
            } else {
                Source::Battery
            }
        }
    }
}

// Undocumented powrprof exports that the Windows power mode slider uses
#[link(name = "powrprof.dll", kind = "raw-dylib", modifiers = "+verbatim")]
extern "system" {
    fn PowerGetEffectiveOverlayScheme(effective: *mut GUID) -> u32;
    fn PowerSetActiveOverlayScheme(scheme: GUID) -> u32;
}

const POWER_SILENT: GUID = GUID::from_u128(0x961cc777_2547_4f9d_8174_7d86181b8a7a);
const POWER_BALANCED: GUID = GUID::zeroed();
const POWER_TURBO: GUID = GUID::from_u128(0xded574b5_45a0_4f42_8737_46345c09c238);

fn battery_saver() -> bool {
    match crate::util::reg_dword(HKEY_LOCAL_MACHINE, "System\\CurrentControlSet\\Control\\Power", "EnergySaverState") {
        Some(state) => state == 1,
        None => status().map(|s| s.SystemStatusFlag > 0).unwrap_or(false),
    }
}

/// 极速 uses Best performance, 安静 Best power efficiency, the others Balanced; left alone while Battery saver is on.
pub fn set_power_mode(mode: i32) {
    let target = match mode {
        1 => POWER_TURBO,
        2 => POWER_SILENT,
        _ => POWER_BALANCED,
    };
    if battery_saver() || cfg!(feature = "wine") {
        return;
    }
    unsafe {
        let mut active = GUID::zeroed();
        if PowerGetEffectiveOverlayScheme(&mut active) != 0 || active != target {
            PowerSetActiveOverlayScheme(target);
        }
    }
}
