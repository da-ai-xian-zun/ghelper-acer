//! Power source, sleep and the built-in screen's state, polled once a second from /sys and /proc
//! (the Windows build gets these as window messages).

use crate::util::{self, sys};

const SUPPLIES: &str = "/sys/class/power_supply";
const DRM: &str = "/sys/class/drm";

/// Adequate is the full-power DC barrel charger; Slow is a USB-C PD charger (such as a 100 W adapter),
/// which Windows reports as inadequate.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Battery,
    Slow,
    Adequate,
}

/// (type, online) of each power supply that is not a battery.
fn supplies() -> Vec<(String, bool)> {
    let Ok(entries) = std::fs::read_dir(sys(SUPPLIES)) else { return Vec::new() };
    entries
        .flatten()
        .filter_map(|e| {
            let kind = util::read(&e.path().join("type"))?;
            let online = util::read(&e.path().join("online")).as_deref() == Some("1");
            (kind != "Battery").then_some((kind, online))
        })
        .collect()
}

/// Plugged in, to any charger.
pub fn online() -> bool {
    supplies().iter().any(|(_, online)| *online)
}

/// A USB-C port that powers the laptop (a UCSI supply of type USB) means a PD charger; the barrel charger only
/// shows as the ACPI adapter (Mains).
pub fn read_source() -> Source {
    let supplies = supplies();
    if supplies.iter().any(|(kind, online)| *online && kind.starts_with("USB")) {
        Source::Slow
    } else if supplies.iter().any(|(_, online)| *online) {
        Source::Adequate
    } else {
        Source::Battery
    }
}

/// Seconds spent asleep since boot: the gap between the boot clock (which counts sleep) and the monotonic clock.
pub struct SleepClock {
    start: std::time::Instant,
    offset: Option<f64>,
}

impl SleepClock {
    pub fn new() -> SleepClock {
        let mut clock = SleepClock { start: std::time::Instant::now(), offset: None };
        clock.offset = clock.read();
        clock
    }

    fn read(&self) -> Option<f64> {
        Some(util::uptime()? - self.start.elapsed().as_secs_f64())
    }

    /// True when the system has slept since the last call.
    pub fn resumed(&mut self) -> bool {
        let Some(now) = self.read() else { return false };
        let slept = self.offset.map(|old| now - old > 2.0).unwrap_or(false);
        self.offset = Some(now);
        slept
    }
}

/// The built-in screen (eDP) is on, from its DRM connector's DPMS state; None when there is none to read.
pub fn screen_on() -> Option<bool> {
    let entries = std::fs::read_dir(sys(DRM)).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.contains("-eDP-") {
            continue;
        }
        if util::read(&entry.path().join("status")).as_deref() != Some("connected") {
            continue;
        }
        return util::read(&entry.path().join("dpms")).map(|s| s == "On");
    }
    None
}
