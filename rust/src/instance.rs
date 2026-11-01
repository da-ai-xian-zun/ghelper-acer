//! One instance at a time. A running copy of the same exe (this build or the C# one, both GHelperAcer.exe)
//! is asked to exit through the "Global\GHelperApp-Exit" event, so it hands its fans back first.
//! A copy that runs from another path, or does not exit, is left alone and this instance quits instead.

use std::time::{Duration, Instant};

use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WPARAM};
use windows::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
use windows::Win32::System::Threading::{
    CreateEventExW, GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, RegisterWaitForSingleObject, ResetEvent, SetEvent,
    WaitForSingleObject, CREATE_EVENT_MANUAL_RESET, INFINITE, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    WT_EXECUTEONLYONCE,
};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::util::{from_wide, pcwstr, wide};

const EXIT_EVENT: &str = "Global\\GHelperApp-Exit";
const EXIT_TIMEOUT: Duration = Duration::from_secs(10);
// SYNCHRONIZE | EVENT_MODIFY_STATE
const EVENT_ACCESS: u32 = 0x0010_0002;

static mut EXIT_EVENT_HANDLE: HANDLE = HANDLE(std::ptr::null_mut());

fn already_running() {
    crate::util::message_box(None, "G-Helper 已经在运行。请查看系统托盘中的图标。", "应用已经在运行");
}

fn process_path(pid: u32) -> Option<(HANDLE, String)> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        if QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_err() {
            let _ = CloseHandle(h);
            return None;
        }
        Some((h, String::from_utf16_lossy(&buf[..len as usize])))
    }
}

/// Process ids of other processes with the same exe file name.
fn same_name_processes(exe_name: &str) -> Vec<u32> {
    let mut pids = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return pids };
        let mut entry = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let me = GetCurrentProcessId();
        let mut ok = Process32FirstW(snap, &mut entry).is_ok();
        while ok {
            if entry.th32ProcessID != me && from_wide(&entry.szExeFile).eq_ignore_ascii_case(exe_name) {
                pids.push(entry.th32ProcessID);
            }
            ok = Process32NextW(snap, &mut entry).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    pids
}

/// Closes other instances; false when one could not be closed, and this instance must exit without touching the hardware.
pub fn check() -> bool {
    let exe = crate::util::exe_path();
    let exe_str = exe.to_string_lossy().to_string();
    let exe_name = exe.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();

    unsafe {
        // Authenticated users may wait on and set the event
        let sddl = wide("D:(A;;0x100002;;;AU)");
        let mut sd = PSECURITY_DESCRIPTOR::default();
        let _ = ConvertStringSecurityDescriptorToSecurityDescriptorW(pcwstr(&sddl), SDDL_REVISION_1, &mut sd, None);
        let sa = SECURITY_ATTRIBUTES { nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd.0, bInheritHandle: false.into() };
        let name = wide(EXIT_EVENT);
        let event = CreateEventExW(Some(&sa), pcwstr(&name), CREATE_EVENT_MANUAL_RESET, EVENT_ACCESS).ok();
        let created = event.is_some() && GetLastError() != ERROR_ALREADY_EXISTS;

        let mut others: Vec<HANDLE> = Vec::new();
        let close_all = |handles: &Vec<HANDLE>| {
            for h in handles {
                let _ = CloseHandle(*h);
            }
        };
        for pid in same_name_processes(&exe_name) {
            match process_path(pid) {
                Some((h, path)) if path.eq_ignore_ascii_case(&exe_str) => others.push(h),
                other => {
                    if let Some((h, _)) = other {
                        let _ = CloseHandle(h);
                    }
                    close_all(&others);
                    already_running();
                    return false;
                }
            }
        }

        if !others.is_empty() {
            let Some(event) = event.filter(|_| !created) else {
                close_all(&others);
                already_running();
                return false;
            };
            let _ = SetEvent(event);
            let start = Instant::now();
            for h in &others {
                let remaining = EXIT_TIMEOUT.saturating_sub(start.elapsed()).as_millis() as u32;
                if WaitForSingleObject(*h, remaining) != WAIT_OBJECT_0 {
                    let _ = ResetEvent(event);
                    close_all(&others);
                    already_running();
                    return false;
                }
            }
            close_all(&others);
        }
        if let Some(event) = event {
            let _ = ResetEvent(event);
            EXIT_EVENT_HANDLE = event;
        }
        true
    }
}

unsafe extern "system" fn on_exit_requested(context: *mut core::ffi::c_void, _timed_out: bool) {
    unsafe {
        let _ = PostMessageW(Some(HWND(context)), crate::app::WM_EXIT_REQUEST, WPARAM(0), LPARAM(0));
    }
}

/// Posts WM_EXIT_REQUEST to `host` when a newer instance sets the exit event.
pub fn listen(host: HWND) {
    unsafe {
        let event = EXIT_EVENT_HANDLE;
        if event.is_invalid() {
            return;
        }
        let mut wait = HANDLE::default();
        let _ = RegisterWaitForSingleObject(&mut wait, event, Some(on_exit_requested), Some(host.0), INFINITE, WT_EXECUTEONLYONCE);
    }
}
