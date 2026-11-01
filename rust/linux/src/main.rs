//! ghelper-acerd: the Linux build's service, run by systemd as root. It does what the Windows app does in the
//! background (performance modes, the power-source rule, fan curves, keyboard lighting) through our ghelper_acer
//! kernel module (../kmod), and takes commands from ghacer on a Unix socket. The Plasma widget is its window.
//! config.json, fan curves and mode names come from the Windows build's sources, so both behave the same.

mod app;
mod commands;
mod fans;
mod power;
mod server;
mod sysfs;
mod util;

// Shared with the Windows build
#[allow(dead_code)]
#[path = "../../src/config.rs"]
mod config;
#[allow(dead_code)]
#[path = "../../src/curve.rs"]
mod curve;
#[allow(dead_code)]
#[path = "../../src/json.rs"]
mod json;
#[allow(dead_code)]
#[path = "../../src/modes.rs"]
mod modes;

use std::io::Write;
use std::sync::atomic::Ordering;

extern "C" {
    fn signal(signum: i32, handler: extern "C" fn(i32)) -> usize;
}

extern "C" fn on_term(_: i32) {
    app::TERM.store(true, Ordering::Relaxed);
}

const SIGINT: i32 = 2;
const SIGTERM: i32 = 15;

/// Writes crash.log (reset past 1 MB) and hands the fans back to the EC before the process ends.
fn install_crash_handler() {
    std::panic::set_hook(Box::new(|info| {
        let path = util::app_dir().join("crash.log");
        if std::fs::metadata(&path).map(|m| m.len() > 1_000_000).unwrap_or(false) {
            let _ = std::fs::remove_file(&path);
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let _ = writeln!(f, "{secs} {info}");
        }
        sysfs::Hw::new().auto_fans();
    }));
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        None => {}
        // Run by systemd after the service stops for any reason
        Some("--auto-fans") => {
            sysfs::Hw::new().auto_fans();
            return;
        }
        Some(_) => {
            eprintln!("usage: ghelper-acerd [--auto-fans]\nRuns as the ghelper-acer systemd service; control it with ghacer.");
            std::process::exit(2);
        }
    }

    install_crash_handler();
    unsafe {
        signal(SIGTERM, on_term);
        signal(SIGINT, on_term);
    }

    let (tx, rx) = std::sync::mpsc::channel();
    if let Err(e) = server::start(tx) {
        eprintln!("ghelper-acerd: {e}");
        std::process::exit(1);
    }
    app::App::new().run(rx);
    let _ = std::fs::remove_file(util::sys(server::SOCKET));
}
