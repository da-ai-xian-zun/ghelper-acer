//! G-Helper Acer: performance modes, fan curves, keyboard lighting and refresh rate for the Acer Nitro AN16-41.
//! A Rust rewrite of the C# build (itself adapted from G-Helper, GPL-3.0), sharing its config.json.

#![windows_subsystem = "windows"]

mod acer;
mod app;
#[cfg(feature = "cli")]
mod cli;
mod config;
mod crash;
mod curve;
mod hw;
mod instance;
mod json;
mod modes;
mod power;
mod screen;
mod startup;
mod tray;
mod ui;
mod util;
mod wmi;

use windows::Win32::System::Com::{CoInitializeEx, CoInitializeSecurity, COINIT_APARTMENTTHREADED, EOAC_NONE, RPC_C_AUTHN_LEVEL_DEFAULT, RPC_C_IMP_LEVEL_IMPERSONATE};
use windows::Win32::System::Threading::{GetCurrentProcess, SetPriorityClass, NORMAL_PRIORITY_CLASS};
use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, GetMessageW, TranslateMessage, MSG};

fn main() {
    crash::install();

    // Launch argument of the boot task earlier builds registered; the task is deleted at startup
    if std::env::args().nth(1).as_deref() == Some("charge") {
        return;
    }

    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        // WMI calls need impersonation; set once for the process before any COM call is made
        let _ = CoInitializeSecurity(None, -1, None, None, RPC_C_AUTHN_LEVEL_DEFAULT, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE, None);
    }

    // Close any previous instance before this one starts writing fan and profile settings
    if !instance::check() {
        return;
    }

    unsafe {
        // The logon task starts the app below normal priority
        let _ = SetPriorityClass(GetCurrentProcess(), NORMAL_PRIORITY_CLASS);
    }

    ui::gdiplus_start();
    if !app::start() {
        return;
    }

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    app::cleanup();
}
