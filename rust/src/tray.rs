//! The tray icon: the blue G from the exe at the small icon size; a left or right click shows or hides the window.

use std::sync::atomic::{AtomicIsize, Ordering};

use windows::Win32::Foundation::HWND;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
use windows::Win32::UI::Shell::{Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW};
use windows::Win32::UI::WindowsAndMessaging::{LoadImageW, HICON, IMAGE_ICON, LR_DEFAULTCOLOR, SM_CXSMICON, WM_APP};

pub const WM_TRAY: u32 = WM_APP + 1;

fn data(host: HWND) -> NOTIFYICONDATAW {
    let mut nid = NOTIFYICONDATAW { cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32, hWnd: host, uID: 1, ..Default::default() };
    nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    nid.uCallbackMessage = WM_TRAY;
    nid.hIcon = small_icon();
    let tip: Vec<u16> = "G-Helper Acer".encode_utf16().collect();
    nid.szTip[..tip.len()].copy_from_slice(&tip);
    nid
}

static ICON: AtomicIsize = AtomicIsize::new(0);

/// The small icon frame, for the tray and the window title bar; loaded once and kept for the app's lifetime.
pub fn small_icon() -> HICON {
    let cached = ICON.load(Ordering::Relaxed);
    if cached != 0 {
        return HICON(cached as *mut _);
    }
    let icon = unsafe {
        let size = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem());
        let module = GetModuleHandleW(None).unwrap_or_default();
        // Resource id 1 in app.rc
        LoadImageW(Some(module.into()), windows::core::PCWSTR(1 as _), IMAGE_ICON, size, size, LR_DEFAULTCOLOR)
            .map(|h| HICON(h.0))
            .unwrap_or_default()
    };
    ICON.store(icon.0 as isize, Ordering::Relaxed);
    icon
}

pub fn add(host: HWND) -> bool {
    unsafe { Shell_NotifyIconW(NIM_ADD, &data(host)).as_bool() }
}

pub fn remove(host: HWND) {
    let nid = NOTIFYICONDATAW { cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32, hWnd: host, uID: 1, ..Default::default() };
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

/// Adds the icon again, after Explorer restarts or when the shell was not ready at logon.
pub fn readd(host: HWND) {
    remove(host);
    add(host);
}
