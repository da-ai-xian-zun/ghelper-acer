//! With the `cli` feature (off in normal builds): commands from `ghacer.exe` through the named pipe
//! \\.\pipe\GHelperAcer. Only elevated administrators can open it, as the app itself runs elevated.
//! Each connection carries one command line and gets one reply, ended by a NUL. The command runs on the UI thread
//! like the matching click; the reply is sent once the hardware thread has worked through what the command queued.
//! Replies are ASCII so they read the same however the calling shell decodes them.

use std::sync::mpsc::channel;
use std::sync::Mutex;
use std::time::Duration;

use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, ERROR_PIPE_CONNECTED, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::{FlushFileBuffers, ReadFile, WriteFile, FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SendMessageW, WM_APP};

use crate::hw::{self, Cmd, Readout};
use crate::power::{self, Source};
use crate::{app, config, modes, screen, ui};

pub const WM_CLI: u32 = WM_APP + 5;

// Mode names on the command line and in replies; the Chinese ones are accepted too
const MODE_NAMES: [&str; 5] = ["balanced", "turbo", "quiet", "performance", "eco"];

/// What the pipe thread adds to the reply from the hardware thread.
#[derive(Clone, Copy, PartialEq)]
enum Extra {
    None,
    Status,
    Startup,
}

struct Request {
    line: String,
    reply: String,
    extra: Extra,
    exit: bool,
    done: bool,
}

// Handed to the UI thread with WM_CLI, so the message itself carries nothing to trust, and run once
static REQUEST: Mutex<Option<Request>> = Mutex::new(None);

fn request() -> std::sync::MutexGuard<'static, Option<Request>> {
    REQUEST.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn start(host: HWND) {
    let host = host.0 as isize;
    std::thread::spawn(move || serve(HWND(host as *mut _)));
}

fn serve(host: HWND) {
    let pipe = unsafe {
        // SYSTEM and Administrators only, which under UAC means elevated processes
        let sddl = crate::util::wide("D:P(A;;GA;;;SY)(A;;GA;;;BA)");
        let mut sd = PSECURITY_DESCRIPTOR::default();
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(crate::util::pcwstr(&sddl), SDDL_REVISION_1, &mut sd, None).is_err() {
            return;
        }
        let sa = SECURITY_ATTRIBUTES { nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd.0, bInheritHandle: false.into() };
        CreateNamedPipeW(
            w!("\\\\.\\pipe\\GHelperAcer"),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            4096,
            4096,
            0,
            Some(&sa),
        )
    };
    if pipe.is_invalid() {
        return;
    }
    loop {
        let connected = match unsafe { ConnectNamedPipe(pipe, None) } {
            Ok(()) => true,
            Err(e) => e.code() == ERROR_PIPE_CONNECTED.to_hresult(),
        };
        let exit = connected && answer(pipe, host);
        if !connected {
            // A client that left before it was accepted; never spin on an error that persists
            std::thread::sleep(Duration::from_millis(100));
        }
        unsafe {
            let _ = DisconnectNamedPipe(pipe);
        }
        if exit {
            unsafe {
                let _ = CloseHandle(pipe);
                let _ = PostMessageW(Some(host), app::WM_EXIT_REQUEST, WPARAM(0), LPARAM(0));
            }
            return;
        }
    }
}

/// Serves one connection; true when the app should exit after the reply.
fn answer(pipe: HANDLE, host: HWND) -> bool {
    let Some(line) = read_line(pipe) else { return false };
    *request() = Some(Request { line, reply: "error: the app is exiting\n".to_string(), extra: Extra::None, exit: false, done: false });
    unsafe {
        SendMessageW(host, WM_CLI, None, None);
    }
    let Some(req) = request().take() else { return false };

    let (tx, rx) = channel();
    hw::send(Cmd::Readout { full: req.extra != Extra::None, reply: tx });
    let readout = rx.recv_timeout(Duration::from_secs(10)).ok();

    let mut reply = req.reply;
    reply += &match (req.extra, readout) {
        (Extra::None, _) => String::new(),
        (_, None) => "error: no answer from the hardware thread\n".to_string(),
        (Extra::Startup, Some(r)) => format!("startup: {}\n", on_off(r.startup)),
        (Extra::Status, Some(r)) => hardware_lines(&r),
    };
    reply.push('\0');
    write_all(pipe, reply.as_bytes());
    // Returns once the client has read the reply, before the pipe is disconnected
    unsafe {
        let _ = FlushFileBuffers(pipe);
    }
    req.exit
}

fn read_line(pipe: HANDLE) -> Option<String> {
    let mut data = Vec::new();
    let mut buf = [0u8; 256];
    while !data.contains(&b'\n') && data.len() < 1024 {
        let mut n = 0u32;
        unsafe { ReadFile(pipe, Some(&mut buf), Some(&mut n), None) }.ok()?;
        if n == 0 {
            break;
        }
        data.extend_from_slice(&buf[..n as usize]);
    }
    Some(String::from_utf8_lossy(&data).lines().next().unwrap_or("").trim().to_string())
}

fn write_all(pipe: HANDLE, mut data: &[u8]) {
    while !data.is_empty() {
        let mut n = 0u32;
        if unsafe { WriteFile(pipe, Some(data), Some(&mut n), None) }.is_err() || n == 0 {
            return;
        }
        data = &data[n as usize..];
    }
}

// ---------------------------------------------------------------------------
// Commands, on the UI thread

/// WM_CLI: runs the pending command. The request is taken out while it runs, so a nested WM_CLI finds nothing.
pub fn execute() {
    let Some(mut req) = request().take() else { return };
    if !req.done {
        req.done = true;
        let line = req.line.to_lowercase();
        let args: Vec<&str> = line.split_whitespace().collect();
        req.reply = run(&args, &mut req).unwrap_or_else(|e| format!("error: {e}\n"));
    }
    *request() = Some(req);
}

fn run(args: &[&str], req: &mut Request) -> Result<String, String> {
    let s = app::state();
    match args {
        ["status"] => {
            req.extra = Extra::Status;
            Ok(mode_line() + &fans_line() + &power_line() + &keyboard_line() + &screen_line())
        }
        ["mode"] => Ok(mode_line()),
        ["mode", arg] => {
            let mode = parse_mode(arg).ok_or_else(|| format!("unknown mode '{arg}'; use 0-4, {}, next or prev", MODE_NAMES.join(", ")))?;
            app::set_performance_mode(mode, false);
            Ok(mode_line() + &fans_line())
        }
        ["fans"] => Ok(fans_line() + &curve_lines()),
        ["fans", arg @ ("on" | "off")] => {
            let on = *arg == "on";
            if on {
                // As opening the Fans window does: saves the built-in curves of a mode that has none yet
                for gpu in [false, true] {
                    config::set_fan_curve(gpu, &app::fan_curve_for_ui(gpu, false));
                }
            }
            // The Fans window's apply checkbox
            config::set_mode("auto_apply", on as i32);
            app::set_performance_mode(-1, false);
            Ok(fans_line() + &curve_lines())
        }
        ["kb"] => Ok(keyboard_line()),
        ["kb", "color"] => Err("missing color; use kb color RRGGBB".to_string()),
        ["kb", "color", hex] => {
            let rgb = parse_color(hex).ok_or_else(|| format!("bad color '{hex}'; use RRGGBB, such as ff0000"))?;
            app::set_keyboard_color(rgb);
            Ok(keyboard_line())
        }
        ["kb", "timeout"] => Ok(keyboard_line()),
        ["kb", "timeout", arg @ ("on" | "off")] => {
            // The backlight timeout checkbox, for the current power source
            app::set_keyboard_idle_off(*arg == "on");
            Ok(keyboard_line())
        }
        ["kb", level] => {
            let level = level.parse::<i32>().ok().filter(|l| (0..=app::KB_MAX).contains(l)).ok_or_else(|| format!("bad level '{level}'; use 0-{}", app::KB_MAX))?;
            app::set_backlight_level(level);
            Ok(keyboard_line())
        }
        ["screen"] => Ok(screen_line()),
        ["screen", arg] => {
            let button = ["auto", "min", "max"].iter().position(|b| b == arg).ok_or_else(|| format!("unknown option '{arg}'; use auto, min or max"))?;
            app::screen_button(button as i32);
            Ok(screen_line())
        }
        ["startup"] => {
            req.extra = Extra::Startup;
            Ok(String::new())
        }
        ["startup", arg @ ("on" | "off")] => {
            // The Run on Startup checkbox
            let on = *arg == "on";
            s.startup.set(on);
            hw::send(Cmd::Startup(on));
            ui::main_window::refresh();
            req.extra = Extra::Startup;
            Ok(String::new())
        }
        ["window", "show"] => {
            if s.main.get().is_none() {
                ui::main_window::toggle(false, false);
            }
            Ok(String::new())
        }
        ["window", "hide"] => {
            ui::main_window::hide();
            Ok(String::new())
        }
        ["quit"] => {
            req.exit = true;
            Ok("exiting; the fans go back to automatic\n".to_string())
        }
        _ => Err("unknown command; run 'ghacer help'".to_string()),
    }
}

fn parse_mode(arg: &str) -> Option<i32> {
    match arg {
        "next" => Some(modes::next(false)),
        "prev" => Some(modes::next(true)),
        _ => (0..5).find(|&m| arg == m.to_string() || arg == MODE_NAMES[m as usize] || arg == modes::name(m)),
    }
}

fn parse_color(hex: &str) -> Option<(u8, u8, u8)> {
    let hex = hex.trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(hex, 16).ok()?;
    Some(((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

fn on_off(on: bool) -> &'static str {
    if on {
        "on"
    } else {
        "off"
    }
}

fn mode_line() -> String {
    let mode = modes::current();
    format!("mode: {mode} {}\n", MODE_NAMES[mode as usize])
}

fn fans_line() -> String {
    let s = app::state();
    let state = if s.custom_fans.get() {
        "fan curve applied"
    } else if !config::is_mode("auto_apply") {
        "automatic"
    } else if !s.hw_connected.get() {
        "automatic (fan curve on, but Acer WMI is not available)"
    } else {
        "automatic (fan curve on, but not set)"
    };
    format!("fans: {state}\n")
}

/// The current mode's curves as the Fans window shows them.
fn curve_lines() -> String {
    let text = |gpu: bool| {
        let c = app::fan_curve_for_ui(gpu, false);
        // Eight temperatures, then the eight speeds
        (0..8).map(|i| format!("{}C {}%", c[i], c[i + 8])).collect::<Vec<_>>().join(", ")
    };
    format!("cpu curve: {}\ngpu curve: {}\n", text(false), text(true))
}

fn power_line() -> String {
    let source = match power::read_source() {
        Source::Adequate => "charger",
        Source::Slow => "slow charger",
        Source::Battery => "battery",
    };
    format!("power: {source}\n")
}

fn keyboard_line() -> String {
    let (r, g, b) = app::keyboard_color();
    format!("keyboard: level {} of {}, color {r:02X}{g:02X}{b:02X}, off after 30 s idle: {}\n", app::backlight(), app::KB_MAX, on_off(app::keyboard_idle_off()))
}

fn screen_line() -> String {
    app::init_screen();
    let sc = app::state().screen.get();
    if !sc.enabled {
        return "screen: built-in screen not found\n".to_string();
    }
    let max = if sc.max > 0 { format!("{} Hz", sc.max) } else { "unknown".to_string() };
    format!("screen: {} Hz, auto {}, min {} Hz, max {max}\n", sc.frequency, on_off(sc.auto), screen::min_rate())
}

/// The part of `status` read on the hardware thread.
fn hardware_lines(r: &Readout) -> String {
    let temp = |t: Option<f64>| t.map(|t| format!("{t} C")).unwrap_or_else(|| "n/a".to_string());
    let speed = |p: i32| if p == 0 { "auto".to_string() } else { format!("{p}%") };
    let mut text = format!(
        "startup: {}\nacer wmi: {}\ntemperature: cpu {}, gpu {}\n",
        on_off(r.startup),
        if r.connected { "connected" } else { "not available" },
        temp(r.cpu),
        temp(r.gpu)
    );
    match r.fans {
        Some((cpu, gpu)) if cpu >= 0 && gpu >= 0 => text += &format!("fan speed: cpu {}, gpu {}\n", speed(cpu), speed(gpu)),
        Some(_) => text += "fan speed: starting\n",
        None => {}
    }
    text
}
