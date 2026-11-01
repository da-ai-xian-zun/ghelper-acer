//! The on-screen notice for mode, backlight and brightness changes: white text on a translucent rounded box,
//! centered near the bottom of the primary screen for 2 seconds. `disable_osd` in the config turns it off.

use std::cell::Cell;

use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::GdiPlus::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::px;
use crate::util::wide;

thread_local! {
    static HWND_TOAST: Cell<Option<HWND>> = const { Cell::new(None) };
}

const T_HIDE: usize = 1;
const PIXEL_FORMAT_32BPP_PARGB: i32 = 0x000E_200B;

fn window() -> Option<HWND> {
    if let Some(h) = HWND_TOAST.with(|c| c.get()) {
        return Some(h);
    }
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        let class = w!("GHelperAcerToast");
        let wc = WNDCLASSEXW { cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(proc), hInstance: instance.into(), lpszClassName: class, ..Default::default() };
        RegisterClassExW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            class,
            w!(""),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .ok()?;
        HWND_TOAST.with(|c| c.set(Some(hwnd)));
        Some(hwnd)
    }
}

pub fn show(text: &str) {
    if text.is_empty() || crate::config::is("disable_osd") {
        return;
    }
    let Some(hwnd) = window() else { return };
    unsafe {
        let screen = GetDC(None);
        let dpi = GetDeviceCaps(Some(screen), LOGPIXELSX) as u32;
        let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));

        let text_w = measure(text, dpi);
        let width = px(300, dpi).max(text_w + px(100, dpi));
        let height = px(100, dpi);
        let pos = POINT { x: (sw - width) / 2, y: sh - px(300, dpi) - height };

        // Premultiplied 32-bit pixels drawn by GDI+, so the box is translucent and the text opaque
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mem = CreateCompatibleDC(Some(screen));
        let mut bits = std::ptr::null_mut();
        let std::result::Result::Ok(dib) = CreateDIBSection(Some(mem), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(mem);
            ReleaseDC(None, screen);
            return;
        };
        let old = SelectObject(mem, dib.into());

        let mut bitmap = std::ptr::null_mut();
        GdipCreateBitmapFromScan0(width, height, width * 4, PIXEL_FORMAT_32BPP_PARGB, Some(bits as *const u8), &mut bitmap);
        let mut g = std::ptr::null_mut();
        GdipGetImageGraphicsContext(bitmap as *mut GpImage, &mut g);
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipSetTextRenderingHint(g, TextRenderingHintAntiAliasGridFit);
        GdipGraphicsClear(g, 0);

        let r = super::rect(0, 0, width, height);
        let path = super::round_path(r, px(10, dpi) as f32, 0.0);
        let mut brush = std::ptr::null_mut();
        GdipCreateSolidFill(0x9600_0000, &mut brush);
        GdipFillPath(g, brush as *mut GpBrush, path);
        GdipDeleteBrush(brush as *mut GpBrush);
        GdipDeletePath(path);

        let (family, font) = gdip_font(dpi);
        let mut format = std::ptr::null_mut();
        GdipCreateStringFormat(0, 0, &mut format);
        GdipSetStringFormatAlign(format, StringAlignmentCenter);
        GdipSetStringFormatLineAlign(format, StringAlignmentCenter);
        let mut white = std::ptr::null_mut();
        GdipCreateSolidFill(0xFFFF_FFFF, &mut white);
        let wtext: Vec<u16> = text.encode_utf16().collect();
        let layout = RectF { X: 0.0, Y: 0.0, Width: width as f32, Height: height as f32 };
        GdipDrawString(g, windows::core::PCWSTR(wtext.as_ptr()), wtext.len() as i32, font, &layout, format, white as *const GpBrush);
        GdipDeleteBrush(white as *mut GpBrush);
        GdipDeleteStringFormat(format);
        GdipDeleteFont(font);
        GdipDeleteFontFamily(family);
        GdipDeleteGraphics(g);
        GdipDisposeImage(bitmap as *mut GpImage);

        let size = SIZE { cx: width, cy: height };
        let src = POINT::default();
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let _ = UpdateLayeredWindow(hwnd, Some(screen), Some(&pos), Some(&size), Some(mem), Some(&src), windows::Win32::Foundation::COLORREF(0), Some(&blend), ULW_ALPHA);

        SelectObject(mem, old);
        let _ = DeleteObject(dib.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);

        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetTimer(Some(hwnd), T_HIDE, 2000, None);
    }
}

/// 36 px bold, as in the C# build.
unsafe fn gdip_font(dpi: u32) -> (*mut GpFontFamily, *mut GpFont) {
    let name = wide("Microsoft YaHei UI");
    let mut family = std::ptr::null_mut();
    let mut font = std::ptr::null_mut();
    unsafe {
        GdipCreateFontFamilyFromName(windows::core::PCWSTR(name.as_ptr()), std::ptr::null_mut(), &mut family);
        GdipCreateFont(family, px(36, dpi) as f32, FontStyleBold.0, UnitPixel, &mut font);
    }
    (family, font)
}

fn measure(text: &str, dpi: u32) -> i32 {
    unsafe {
        let dc = CreateCompatibleDC(None);
        let mut g = std::ptr::null_mut();
        GdipCreateFromHDC(dc, &mut g);
        let (family, font) = gdip_font(dpi);
        let wtext: Vec<u16> = text.encode_utf16().collect();
        let layout = RectF { X: 0.0, Y: 0.0, Width: 10000.0, Height: 1000.0 };
        let mut bounds = RectF::default();
        GdipMeasureString(g, windows::core::PCWSTR(wtext.as_ptr()), wtext.len() as i32, font, &layout, std::ptr::null(), &mut bounds, std::ptr::null_mut(), std::ptr::null_mut());
        GdipDeleteFont(font);
        GdipDeleteFontFamily(family);
        GdipDeleteGraphics(g);
        let _ = DeleteDC(dc);
        bounds.Width.ceil() as i32
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER if wparam.0 == T_HIDE => {
            unsafe {
                let _ = KillTimer(Some(hwnd), T_HIDE);
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
