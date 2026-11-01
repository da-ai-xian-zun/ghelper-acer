//! %APPDATA%\GHelperAcer\crash.log, the only log the app keeps: a line per crash, reset past 1 MB.
//! After logging, the fans are handed back to the EC, since the controller that drove them is gone.

use std::io::Write;

use windows::Win32::System::Diagnostics::Debug::{SetUnhandledExceptionFilter, EXCEPTION_CONTINUE_SEARCH, EXCEPTION_POINTERS};
use windows::Win32::System::SystemInformation::GetLocalTime;

pub fn write(message: &str) {
    let dir = crate::util::app_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("crash.log");
    if std::fs::metadata(&path).map(|m| m.len() > 1024 * 1024).unwrap_or(false) {
        let _ = std::fs::remove_file(&path);
    }
    let t = unsafe { GetLocalTime() };
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(
            f,
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}: {}",
            t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, message
        );
    }
}

unsafe extern "system" fn on_exception(info: *const EXCEPTION_POINTERS) -> i32 {
    unsafe {
        let record = (*info).ExceptionRecord;
        if !record.is_null() {
            write(&format!("CRASH: exception 0x{:08X} at {:?}", (*record).ExceptionCode.0, (*record).ExceptionAddress));
        }
    }
    crate::hw::emergency_auto_fans();
    EXCEPTION_CONTINUE_SEARCH
}

pub fn install() {
    std::panic::set_hook(Box::new(|info| {
        write(&format!("CRASH: {info}"));
        crate::hw::emergency_auto_fans();
    }));
    unsafe {
        SetUnhandledExceptionFilter(Some(on_exception));
    }
}
