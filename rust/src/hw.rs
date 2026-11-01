//! The hardware thread: every Acer WMI and Task Scheduler call runs here, one at a time, so fan writes,
//! mode switches and lighting never interleave. It also runs the fan curve controller.

use std::collections::VecDeque;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::acer::{Acer, SENSOR_CPU, SENSOR_GPU};
use crate::curve::{self, Curve};

pub enum Cmd {
    /// Thermal profile of a performance mode
    Mode(i32),
    /// Starts (or updates) the fan curve controller
    FansStart(Curve, Curve),
    /// Stops the controller and hands the fans back to the EC
    FansStop,
    /// Static keyboard color; `zones` enables the four zones first
    Keyboard { zones: bool, rgb: (u8, u8, u8) },
    /// The firmware's 30-second keyboard backlight timeout
    KeyboardTimeout(bool),
    ScreenBrightness(i32),
    StartupCheck,
    Startup(bool),
    /// Hands the fans back to the EC and ends the thread
    Quit,
    /// Replies once the commands queued before it have run; `full` also reads the sensors and the logon task
    #[cfg(feature = "cli")]
    Readout { full: bool, reply: Sender<Readout> },
}

/// Hardware state for the command line (`cli` feature).
#[cfg(feature = "cli")]
#[derive(Default)]
pub struct Readout {
    pub connected: bool,
    pub cpu: Option<f64>,
    pub gpu: Option<f64>,
    /// Speeds the fan curve controller last wrote, in percent (-1 before its first tick); None when it is not running
    pub fans: Option<(i32, i32)>,
    pub startup: bool,
}

/// Results posted to the host window as WM_HW with one of these in wParam.
pub const HW_CONNECTED: usize = 1;
pub const HW_BRIGHTNESS: usize = 2;
pub const HW_STARTUP: usize = 3;

pub const WM_HW: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 2;

static SENDER: OnceLock<Mutex<Sender<Cmd>>> = OnceLock::new();

pub fn send(cmd: Cmd) {
    if let Some(tx) = SENDER.get() {
        let _ = tx.lock().unwrap_or_else(|e| e.into_inner()).send(cmd);
    }
}

pub fn start(host: HWND) -> std::thread::JoinHandle<()> {
    let (tx, rx) = channel();
    let _ = SENDER.set(Mutex::new(tx));
    let host = host.0 as isize;
    std::thread::spawn(move || run(rx, HWND(host as *mut _)))
}

fn post(host: HWND, kind: usize, value: isize) {
    unsafe {
        let _ = PostMessageW(Some(host), WM_HW, WPARAM(kind), LPARAM(value));
    }
}

// Timer interval of the controller, and consecutive failed sensor reads before a fan goes back to EC control
const TICK: Duration = Duration::from_millis(2000);
const SENSOR_LOSS_TICKS: u32 = 3;
// A change smaller than this (percentage points) on both fans is not written
const DEBOUNCE: i32 = 3;

struct Fans {
    running: bool,
    cpu: Curve,
    gpu: Curve,
    last_cpu: i32,
    last_gpu: i32,
    cpu_invalid: u32,
    gpu_invalid: u32,
    next_tick: Instant,
}

impl Fans {
    fn reset(&mut self) {
        self.last_cpu = -1;
        self.last_gpu = -1;
        self.cpu_invalid = 0;
        self.gpu_invalid = 0;
    }

    fn tick(&mut self, acer: &mut Acer) {
        let cpu_temp = acer.temperature(SENSOR_CPU);
        let gpu_temp = acer.temperature(SENSOR_GPU);

        // Holds the last value through a short sensor dropout, then uses 0, which hands that fan back to the EC
        self.cpu_invalid = if cpu_temp.is_some() { 0 } else { self.cpu_invalid + 1 };
        self.gpu_invalid = if gpu_temp.is_some() { 0 } else { self.gpu_invalid + 1 };
        let target = |temp: Option<f64>, curve: &Curve, last: i32, invalid: u32| match temp {
            Some(t) => curve::interpolate(curve, t),
            None if last >= 0 && invalid < SENSOR_LOSS_TICKS => last,
            None => 0,
        };
        let cpu = target(cpu_temp, &self.cpu, self.last_cpu, self.cpu_invalid).clamp(0, 100);
        let gpu = target(gpu_temp, &self.gpu, self.last_gpu, self.gpu_invalid).clamp(0, 100);

        if self.last_cpu >= 0 && self.last_gpu >= 0 && (cpu - self.last_cpu).abs() < DEBOUNCE && (gpu - self.last_gpu).abs() < DEBOUNCE {
            return;
        }
        acer.set_fans(cpu, gpu);
        self.last_cpu = cpu;
        self.last_gpu = gpu;
    }
}

fn run(rx: Receiver<Cmd>, host: HWND) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let mut acer = Acer::new();
    post(host, HW_CONNECTED, acer.connect() as isize);

    let mut fans = Fans { running: false, cpu: [0; 16], gpu: [0; 16], last_cpu: -1, last_gpu: -1, cpu_invalid: 0, gpu_invalid: 0, next_tick: Instant::now() };
    let mut pending: VecDeque<Cmd> = VecDeque::new();

    loop {
        let cmd = match pending.pop_front() {
            Some(cmd) => cmd,
            None => {
                let received = if fans.running {
                    rx.recv_timeout(fans.next_tick.saturating_duration_since(Instant::now()))
                } else {
                    rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
                };
                match received {
                    Ok(cmd) => cmd,
                    Err(RecvTimeoutError::Timeout) => {
                        fans.tick(&mut acer);
                        fans.next_tick = Instant::now() + TICK;
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
        };

        match cmd {
            Cmd::Mode(mode) => {
                acer.set_mode(mode);
                // Lets the firmware settle before the fans are set for the new mode
                std::thread::sleep(Duration::from_millis(100));
            }
            Cmd::FansStart(cpu, gpu) => {
                fans.cpu = cpu;
                fans.gpu = gpu;
                fans.reset();
                if !fans.running {
                    fans.running = true;
                    fans.next_tick = Instant::now() + TICK;
                }
            }
            Cmd::FansStop => {
                fans.running = false;
                fans.reset();
                acer.auto_fans();
            }
            Cmd::Keyboard { zones, rgb } => {
                // Only the most recent color is written; a newer request inherits the zone initialization
                pending.extend(rx.try_iter());
                if let Some(Cmd::Keyboard { zones: later, .. }) = pending.iter_mut().rev().find(|c| matches!(c, Cmd::Keyboard { .. })) {
                    *later |= zones;
                    continue;
                }
                if zones {
                    acer.enable_keyboard_zones();
                }
                acer.keyboard_color(rgb.0, rgb.1, rgb.2);
            }
            Cmd::KeyboardTimeout(on) => acer.keyboard_timeout(on),
            Cmd::ScreenBrightness(delta) => {
                if let Some(level) = acer.screen_brightness(delta) {
                    post(host, HW_BRIGHTNESS, level as isize);
                }
            }
            Cmd::StartupCheck => {
                crate::startup::check();
                post(host, HW_STARTUP, crate::startup::is_scheduled() as isize);
            }
            Cmd::Startup(on) => {
                if on {
                    crate::startup::schedule();
                } else {
                    crate::startup::unschedule();
                }
                post(host, HW_STARTUP, crate::startup::is_scheduled() as isize);
            }
            Cmd::Quit => {
                acer.auto_fans();
                break;
            }
            #[cfg(feature = "cli")]
            Cmd::Readout { full, reply } => {
                let mut readout = Readout::default();
                if full {
                    readout.connected = acer.connect();
                    readout.cpu = acer.temperature(SENSOR_CPU);
                    readout.gpu = acer.temperature(SENSOR_GPU);
                    readout.fans = fans.running.then_some((fans.last_cpu, fans.last_gpu));
                    readout.startup = crate::startup::is_scheduled();
                }
                let _ = reply.send(readout);
            }
        }
    }
}

/// Last resort after a crash: a fresh connection that hands the fans back to the EC.
pub fn emergency_auto_fans() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    Acer::new().auto_fans();
}
