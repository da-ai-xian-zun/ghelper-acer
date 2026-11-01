//! Refresh rate of the built-in screen.

use windows::core::PCWSTR;
use windows::Win32::Devices::Display::{
    DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
    DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME,
    QDC_ONLY_ACTIVE_PATHS,
};
use windows::Win32::Graphics::Gdi::{
    ChangeDisplaySettingsExW, EnumDisplaySettingsExW, CDS_UPDATEREGISTRY, DEVMODEW, ENUM_CURRENT_SETTINGS, ENUM_DISPLAY_SETTINGS_FLAGS,
    ENUM_DISPLAY_SETTINGS_MODE,
};

use crate::config;
use crate::util::{from_wide, pcwstr, wide};

/// Stands for "the highest rate the screen supports".
pub const MAX_REFRESH: i32 = 1000;

pub fn min_rate() -> i32 {
    config::get("min_rate", 60)
}

/// GDI name of the built-in screen, such as \\.\DISPLAY1; None when it is off or absent.
pub fn find_laptop_screen() -> Option<String> {
    unsafe {
        let (mut path_count, mut mode_count) = (0u32, 0u32);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count).0 != 0 {
            return None;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut path_count, paths.as_mut_ptr(), &mut mode_count, modes.as_mut_ptr(), None).0 != 0 {
            return None;
        }
        paths.truncate(path_count as usize);

        let internal_name = config::get_string("internal_display");
        for path in &paths {
            let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
            target.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
            target.header.size = std::mem::size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
            target.header.adapterId = path.targetInfo.adapterId;
            target.header.id = path.targetInfo.id;
            if DisplayConfigGetDeviceInfo(&mut target.header) != 0 {
                continue;
            }
            let friendly = from_wide(&target.monitorFriendlyDeviceName);
            let tech = target.outputTechnology;
            let internal = tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL
                || tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED
                || internal_name.as_deref() == Some(friendly.as_str());
            if !internal {
                continue;
            }
            config::set_string("internal_display", &friendly);

            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            source.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            source.header.size = std::mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
            source.header.adapterId = path.sourceInfo.adapterId;
            source.header.id = path.sourceInfo.id;
            if DisplayConfigGetDeviceInfo(&mut source.header) != 0 {
                return None;
            }
            // \\.\DISPLAY1 without anything after it
            let name = from_wide(&source.viewGdiDeviceName);
            return Some(match name.get(4..).and_then(|rest| rest.find('\\')) {
                Some(i) => name[..i + 4].to_string(),
                None => name,
            });
        }
        None
    }
}

fn devmode() -> DEVMODEW {
    DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() }
}

fn enum_settings(screen: &[u16], mode: ENUM_DISPLAY_SETTINGS_MODE, dm: &mut DEVMODEW) -> bool {
    unsafe { EnumDisplaySettingsExW(pcwstr(screen), mode, dm, ENUM_DISPLAY_SETTINGS_FLAGS(0)).as_bool() }
}

/// Current refresh rate, or -1 when the screen is off.
pub fn refresh_rate(screen: Option<&str>) -> i32 {
    let Some(screen) = screen else { return -1 };
    let w = wide(screen);
    let mut dm = devmode();
    if enum_settings(&w, ENUM_CURRENT_SETTINGS, &mut dm) {
        dm.dmDisplayFrequency as i32
    } else {
        -1
    }
}

/// Highest refresh rate among the screen's modes (or `max_rate` from the config); remembered as `screen_max`.
pub fn max_rate(screen: Option<&str>) -> i32 {
    let configured = config::get("max_rate", -1);
    if configured > 0 {
        return configured;
    }
    let Some(screen) = screen else { return -1 };
    let w = wide(screen);
    let mut best = -1;
    let mut dm = devmode();
    let mut i = 0;
    while enum_settings(&w, ENUM_DISPLAY_SETTINGS_MODE(i), &mut dm) {
        best = best.max(dm.dmDisplayFrequency as i32);
        i += 1;
    }
    if best > 0 {
        config::set("screen_max", best);
        best
    } else {
        config::get("screen_max", -1)
    }
}

pub fn set_refresh_rate(screen: Option<&str>, frequency: i32) {
    let Some(screen) = screen else { return };
    let w = wide(screen);
    let mut dm = devmode();
    if !enum_settings(&w, ENUM_CURRENT_SETTINGS, &mut dm) {
        return;
    }
    dm.dmDisplayFrequency = frequency as u32;
    unsafe {
        ChangeDisplaySettingsExW(PCWSTR(w.as_ptr()), Some(&dm), None, CDS_UPDATEREGISTRY, None);
    }
}
