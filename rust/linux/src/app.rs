//! The service's state and rules, the Linux counterpart of ../src/app.rs (keep the two in step): performance
//! modes and the power-source rule, the fan curve controller, keyboard lighting, and the requests the Plasma
//! widget carries out in the user's session (refresh rate, on-screen notices, its popup). Everything runs on
//! the main thread, one command at a time.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use crate::fans::{Controller, TICK};
use crate::power::{self, SleepClock, Source};
use crate::sysfs::Hw;
use crate::{commands, config, curve, modes};

pub const UNIT: &str = "ghelper-acer.service";

/// One command line from a client, answered through `reply`.
pub struct Request {
    pub line: String,
    pub reply: Sender<String>,
}

static SAVE: AtomicBool = AtomicBool::new(false);
/// Set by SIGTERM and SIGINT.
pub static TERM: AtomicBool = AtomicBool::new(false);

/// Called by config on any change; the file is written 2 seconds after the last one.
pub fn schedule_save() {
    SAVE.store(true, Ordering::Relaxed);
}

/// Something the widget acts on once per `seq`: an on-screen notice, a refresh rate change or its popup.
#[derive(Clone, Copy, Default)]
pub struct Signal {
    pub seq: u64,
    pub kind: &'static str,
    pub value: i32,
}

pub struct App {
    pub hw: Hw,
    pub fans: Controller,

    last_auto: Option<Instant>,
    last_online: bool,
    // Set by plug and unplug (and initially, for startup) until the source is evaluated
    source_pending: bool,
    resumed: bool,
    // Source the performance mode was last chosen for
    source: Source,

    pub custom_fans: bool,
    /// Why applied curves are not running: "" (they are, or are not applied), "not_set" or "unsupported"
    pub fans_result: &'static str,
    pub startup: bool,

    pub notice: Signal,
    pub screen: Signal,
    pub window: Signal,
    signals: u64,

    save_at: Option<Instant>,
    power_at: Option<Instant>,
    mode_at: Option<Instant>,
    next_poll: Instant,
    sleep: SleepClock,
    screen_on: Option<bool>,

    /// Bumped whenever what the widget shows changes; `wait` answers when it moves on
    pub seq: u64,
    snapshot: String,
    waiters: Vec<(Instant, Sender<String>)>,
    pub quit: bool,
}

const POLL: Duration = Duration::from_secs(1);
const WAIT: Duration = Duration::from_secs(50);

impl App {
    pub fn new() -> App {
        App {
            hw: Hw::new(),
            fans: Controller::new(),
            last_auto: None,
            last_online: power::online(),
            source_pending: true,
            resumed: false,
            source: Source::Battery,
            custom_fans: false,
            fans_result: "",
            startup: false,
            notice: Signal::default(),
            screen: Signal::default(),
            window: Signal::default(),
            signals: 0,
            save_at: None,
            power_at: None,
            mode_at: None,
            next_poll: Instant::now() + POLL,
            sleep: SleepClock::new(),
            screen_on: power::screen_on(),
            seq: 1,
            snapshot: String::new(),
            waiters: Vec::new(),
            quit: false,
        }
    }

    pub fn run(&mut self, rx: Receiver<Request>) {
        self.startup = startup_enabled();
        self.set_auto_modes(false, false);
        self.publish();

        while !self.quit && !TERM.load(Ordering::Relaxed) {
            let timeout = self.next_deadline().saturating_duration_since(Instant::now()).min(POLL);
            match rx.recv_timeout(timeout) {
                Ok(req) => commands::handle(self, req),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            self.run_timers();
            if SAVE.swap(false, Ordering::Relaxed) {
                self.save_at = Some(Instant::now() + Duration::from_secs(2));
            }
            self.publish();
        }
        self.cleanup();
    }

    /// Hands the fans back to the EC and writes the config; runs on every orderly exit.
    fn cleanup(&mut self) {
        self.fans.stop(&mut self.hw);
        config::flush();
        for (_, reply) in self.waiters.drain(..) {
            let _ = reply.send("error: the service is stopping\n".to_string());
        }
    }

    fn next_deadline(&self) -> Instant {
        let mut next = self.next_poll;
        let timers = [self.save_at, self.power_at, self.mode_at, self.fans.running.then_some(self.fans.next_tick)];
        for t in timers.into_iter().flatten().chain(self.waiters.iter().map(|w| w.0)) {
            next = next.min(t);
        }
        next
    }

    fn run_timers(&mut self) {
        let now = Instant::now();
        let due = |t: Option<Instant>| t.is_some_and(|t| now >= t);
        if now >= self.next_poll {
            self.next_poll = now + POLL;
            self.poll();
        }
        if self.fans.running && now >= self.fans.next_tick {
            self.fans.tick(&mut self.hw);
            self.fans.next_tick = Instant::now() + TICK;
        }
        if due(self.save_at) {
            self.save_at = None;
            config::flush();
        }
        if due(self.power_at) {
            self.power_at = None;
            self.on_power_settled();
        }
        if due(self.mode_at) {
            self.mode_at = None;
            self.set_performance_mode(-1, false);
        }
    }

    /// Bumps `seq` when the widget's view changed, and answers the `wait` commands that are due.
    fn publish(&mut self) {
        let snapshot = commands::state_json(self, false);
        let changed = snapshot != self.snapshot;
        if changed {
            self.snapshot = snapshot;
            self.seq += 1;
        }
        let now = Instant::now();
        if changed || self.waiters.iter().any(|w| now >= w.0) {
            let text = commands::with_seq(self.seq, &self.snapshot);
            self.waiters.retain(|(deadline, reply)| {
                if changed || now >= *deadline {
                    let _ = reply.send(text.clone());
                    false
                } else {
                    true
                }
            });
        }
    }

    pub fn add_waiter(&mut self, reply: Sender<String>) {
        self.waiters.push((Instant::now() + WAIT, reply));
    }

    pub fn signal(&mut self, which: fn(&mut App) -> &mut Signal, kind: &'static str, value: i32) {
        self.signals += 1;
        let seq = self.signals;
        *which(self) = Signal { seq, kind, value };
    }

    // -----------------------------------------------------------------------
    // Power source and automatic modes

    /// Once a second: plug and unplug, waking from sleep, and the built-in screen going off or on.
    fn poll(&mut self) {
        if self.sleep.resumed() {
            self.on_power_status(true);
            self.set_auto_modes(false, true);
        } else if power::online() != self.last_online {
            self.on_power_status(false);
        }
        let screen_on = power::screen_on();
        if screen_on != self.screen_on && self.screen_on.is_some() {
            match screen_on {
                Some(false) => self.apply_backlight(0, false),
                Some(true) => self.set_auto_modes(false, true),
                None => {}
            }
        }
        self.screen_on = screen_on;
    }

    /// Applies the mode, keyboard lighting and refresh rate. The mode follows the power source only at startup
    /// and on plug or unplug; otherwise the current mode, which may be a manual choice, is applied again.
    pub fn set_auto_modes(&mut self, power_changed: bool, wakeup: bool) {
        let skip = Duration::from_millis(if wakeup { 10_000 } else { 3000 });
        // Plug and unplug are already debounced by the settle timer, so they are never skipped
        if !power_changed && self.last_auto.is_some_and(|t| t.elapsed() < skip) {
            return;
        }
        self.last_auto = Some(Instant::now());

        let online = power::online();
        let evaluate = power_changed || self.source_pending || online != self.last_online;
        self.last_online = online;
        self.source_pending = false;
        if evaluate {
            self.source = power::read_source();
        }

        if evaluate {
            // 性能 on an adequate charger, 节能 on a slow charger or battery
            let mode = if self.source == Source::Adequate { 3 } else { 4 };
            self.set_performance_mode(mode, power_changed);
        } else {
            self.set_performance_mode(-1, false);
        }

        self.auto_keyboard();
        self.hw.set_panel_power_savings(!online);
        // The widget sets the refresh rate for the power source when screen_auto is on
        self.signal(|a| &mut a.screen, "auto", 0);
    }

    fn schedule_power_check(&mut self) {
        if config::is("disable_power_event") {
            return;
        }
        let delay = config::get("charger_delay", -1).max(2000) as u64;
        self.power_at = Some(Instant::now() + Duration::from_millis(delay));
    }

    fn on_power_settled(&mut self) {
        let plugged = self.source_pending || power::online() != self.last_online;
        let woke = std::mem::replace(&mut self.resumed, false);
        // Swapping chargers during sleep leaves the line status unchanged, so compare the source after a resume
        if !plugged && !(woke && power::read_source() != self.source) {
            return;
        }
        self.set_auto_modes(true, false);
    }

    fn on_power_status(&mut self, resume: bool) {
        if resume {
            self.resumed = true;
        }
        let online = power::online();
        if online != self.last_online {
            self.last_online = online;
            self.source_pending = true;
        }
        self.schedule_power_check();
    }

    pub fn online(&self) -> bool {
        self.last_online
    }

    // -----------------------------------------------------------------------
    // Performance modes and fans

    pub fn set_performance_mode(&mut self, mode: i32, notify: bool) {
        let mut mode = if mode < 0 { modes::current() } else { mode };
        if !modes::exists(mode) {
            mode = 0;
        }
        modes::set_current(mode);
        self.custom_fans = false;

        self.hw.set_mode(mode);
        // Lets the firmware settle before the fans are set for the new mode
        std::thread::sleep(Duration::from_millis(100));
        self.auto_fans();

        if notify {
            self.signal(|a| &mut a.notice, "mode", mode);
        }
        self.hw.set_power_mode(mode);
    }

    /// Starts the fan curve controller with the current mode's curves when they are applied, and stops it otherwise.
    pub fn auto_fans(&mut self) {
        self.custom_fans = false;
        let mut result = "";
        if config::is_mode("auto_apply") {
            if self.hw.loaded() {
                let (cpu, gpu) = (config::fan_curve(false), config::fan_curve(true));
                if cpu.len() >= 16 && gpu.len() >= 16 {
                    let mut c = [0u8; 16];
                    let mut g = [0u8; 16];
                    c.copy_from_slice(&cpu[..16]);
                    g.copy_from_slice(&gpu[..16]);
                    self.fans.start(c, g);
                    self.custom_fans = true;
                } else {
                    result = "not_set";
                }
            } else {
                result = "unsupported";
            }
        } else {
            self.fans.stop(&mut self.hw);
        }
        self.fans_result = result;
    }

    /// Re-applies the current mode's thermal profile and power mode (Fans reset).
    pub fn reset_performance_mode(&mut self) {
        self.hw.set_mode(modes::current());
        self.hw.set_power_mode(modes::current());
    }

    /// Mode hotkey: shows the next mode at once and applies it when the key has not been pressed again for `mode_delay`.
    pub fn cycle_performance_mode(&mut self, back: bool) {
        self.mode_at = Some(Instant::now() + Duration::from_millis(config::get("mode_delay", 1000).max(1) as u64));
        modes::set_current(modes::next(back));
        self.signal(|a| &mut a.notice, "mode", modes::current());
    }

    // -----------------------------------------------------------------------
    // Keyboard lighting

    pub fn keyboard_color(&self) -> (u8, u8, u8) {
        // ARGB as the C# build stored it; unset (-1) is white
        let c = config::get("aura_color", -1) as u32;
        ((c >> 16) as u8, (c >> 8) as u8, c as u8)
    }

    pub fn set_keyboard_color(&mut self, rgb: (u8, u8, u8)) {
        let argb = 0xFF00_0000u32 | (rgb.0 as u32) << 16 | (rgb.1 as u32) << 8 | rgb.2 as u32;
        config::set("aura_color", argb as i32);
        self.apply_backlight(self.backlight(), false);
    }

    /// Level 0-3 for the current power source. The keys are swapped by history: keyboard_brightness_ac is the battery level.
    pub fn backlight(&self) -> i32 {
        config::get(backlight_key(), 1).clamp(0, KB_MAX)
    }

    /// Writes the saved color scaled to `level`; brightness is the color's intensity, 0 is off. `zones` enables
    /// the four zones first.
    fn apply_backlight(&mut self, level: i32, zones: bool) {
        let (r, g, b) = self.keyboard_color();
        let level = level.clamp(0, KB_MAX);
        let scale = |v: u8| (v as f64 * level as f64 / KB_MAX as f64).round() as u8;
        self.hw.keyboard(zones, (scale(r), scale(g), scale(b)));
    }

    fn auto_keyboard(&mut self) {
        if !config::is("skip_aura") {
            self.apply_backlight(self.backlight(), true);
            self.hw.keyboard_timeout(self.keyboard_idle_off());
        }
    }

    /// Whether the firmware turns the backlight off after 30 seconds without a key press, for the current power
    /// source: on battery by default, not on a charger.
    pub fn keyboard_idle_off(&self) -> bool {
        config::get(idle_off_key(), !power::online() as i32) == 1
    }

    /// Checkbox in the widget.
    pub fn set_keyboard_idle_off(&mut self, on: bool) {
        config::set(idle_off_key(), on as i32);
        self.hw.keyboard_timeout(on);
    }

    /// Slider in the widget.
    pub fn set_backlight_level(&mut self, level: i32) {
        let level = level.clamp(0, KB_MAX);
        config::set(backlight_key(), level);
        self.apply_backlight(level, false);
    }

    /// Brightness hotkey.
    pub fn step_backlight(&mut self, delta: i32) {
        let level = (self.backlight() + delta).clamp(0, KB_MAX);
        self.set_backlight_level(level);
        self.signal(|a| &mut a.notice, "keyboard", level);
    }

    // -----------------------------------------------------------------------
    // Run at startup: whether the service is enabled

    pub fn set_startup(&mut self, on: bool) {
        let _ = std::process::Command::new("systemctl").args([if on { "enable" } else { "disable" }, "--quiet", UNIT]).status();
        self.startup = startup_enabled();
    }
}

pub const KB_MAX: i32 = 3;

fn backlight_key() -> &'static str {
    if power::online() {
        "keyboard_brightness"
    } else {
        "keyboard_brightness_ac"
    }
}

fn idle_off_key() -> &'static str {
    if power::online() {
        "keyboard_ac_idle_off"
    } else {
        "keyboard_idle_off"
    }
}

fn startup_enabled() -> bool {
    std::process::Command::new("systemctl")
        .args(["is-enabled", "--quiet", UNIT])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Current curve of the Fans page: the saved one, or the built-in one for the mode.
pub fn fan_curve_for_ui(gpu: bool, reset: bool) -> curve::Curve {
    curve::load(&config::fan_curve(gpu), modes::current(), gpu, reset)
}
