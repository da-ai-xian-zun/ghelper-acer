//! The fan curve controller, with the same rules as the Windows build's hw.rs (keep the two in step): every
//! 2 seconds each fan is set to its curve's speed at the current temperature; a change of less than 3 points on
//! both fans is not written, and a sensor that gives no reading for 3 ticks hands its fan back to the EC.

use std::time::{Duration, Instant};

use crate::curve::{self, Curve};
use crate::sysfs::Hw;

pub const TICK: Duration = Duration::from_millis(2000);
const SENSOR_LOSS_TICKS: u32 = 3;
const DEBOUNCE: i32 = 3;

pub struct Controller {
    pub running: bool,
    cpu: Curve,
    gpu: Curve,
    pub last_cpu: i32,
    pub last_gpu: i32,
    cpu_invalid: u32,
    gpu_invalid: u32,
    pub next_tick: Instant,
}

impl Controller {
    pub fn new() -> Controller {
        Controller { running: false, cpu: [0; 16], gpu: [0; 16], last_cpu: -1, last_gpu: -1, cpu_invalid: 0, gpu_invalid: 0, next_tick: Instant::now() }
    }

    fn reset(&mut self) {
        self.last_cpu = -1;
        self.last_gpu = -1;
        self.cpu_invalid = 0;
        self.gpu_invalid = 0;
    }

    /// Starts (or updates) the controller; the first write is one tick later.
    pub fn start(&mut self, cpu: Curve, gpu: Curve) {
        self.cpu = cpu;
        self.gpu = gpu;
        self.reset();
        if !self.running {
            self.running = true;
            self.next_tick = Instant::now() + TICK;
        }
    }

    /// Stops the controller and hands the fans back to the EC.
    pub fn stop(&mut self, hw: &mut Hw) {
        self.running = false;
        self.reset();
        hw.auto_fans();
    }

    pub fn tick(&mut self, hw: &mut Hw) {
        let cpu_temp = hw.temperature(false);
        let gpu_temp = hw.temperature(true);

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
        hw.set_fans(cpu, gpu);
        self.last_cpu = cpu;
        self.last_gpu = gpu;
    }
}
