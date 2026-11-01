//! Shared window plumbing: theme colors, DPI scaling, fonts and a double-buffered canvas
//! (GDI+ for antialiased shapes, GDI for ClearType text).

pub mod fans;
pub mod main_window;
pub mod toast;

use std::cell::Cell;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HWND, RECT};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::GdiPlus::*;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

use crate::util::wide;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Color(pub u8, pub u8, pub u8);

impl Color {
    pub fn argb(self, alpha: u8) -> u32 {
        (alpha as u32) << 24 | (self.0 as u32) << 16 | (self.1 as u32) << 8 | self.2 as u32
    }

    pub fn colorref(self) -> COLORREF {
        COLORREF(self.0 as u32 | (self.1 as u32) << 8 | (self.2 as u32) << 16)
    }

    /// `amount` (0-1) of the way towards `other`.
    pub fn mix(self, other: Color, amount: f32) -> Color {
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * amount).round() as u8;
        Color(m(self.0, other.0), m(self.1, other.1), m(self.2, other.2))
    }
}

pub const ECO: Color = Color(6, 180, 138);
pub const STANDARD: Color = Color(58, 174, 239);
pub const TURBO: Color = Color(255, 32, 32);
pub const GRAY: Color = Color(168, 168, 168);

/// Colors of the light or dark theme, as in the C# build.
#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub back: Color,
    pub button: Color,
    pub fore: Color,
    pub border: Color,
    pub chart: Color,
    pub grid: Color,
}

pub fn theme(dark: bool) -> Theme {
    if dark {
        Theme {
            dark,
            back: Color(28, 28, 28),
            button: Color(46, 46, 46),
            fore: Color(240, 240, 240),
            border: Color(55, 55, 55),
            chart: Color(35, 35, 35),
            grid: Color(70, 70, 70),
        }
    } else {
        Theme {
            dark,
            back: Color(240, 240, 240),
            button: Color(255, 255, 255),
            fore: Color(0, 0, 0),
            border: Color(220, 220, 220),
            chart: Color(255, 255, 255),
            grid: Color(211, 211, 211),
        }
    }
}

thread_local! {
    static DARK: Cell<bool> = const { Cell::new(false) };
}

/// Follows the Windows app theme; `ui_mode` "dark" or "light" in the config overrides it.
pub fn read_dark() -> bool {
    match crate::config::get_string("ui_mode").map(|s| s.to_lowercase()).as_deref() {
        Some("dark") => true,
        Some("light") => false,
        _ => crate::util::reg_dword(HKEY_CURRENT_USER, "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize", "AppsUseLightTheme")
            .map(|v| v == 0)
            .unwrap_or(false),
    }
}

/// Re-reads the theme; true when it changed.
pub fn update_theme() -> bool {
    let dark = read_dark();
    DARK.with(|d| d.replace(dark) != dark)
}

pub fn current_theme() -> Theme {
    theme(DARK.with(|d| d.get()))
}

pub fn apply_title_bar(hwnd: HWND) {
    let dark: i32 = current_theme().dark as i32;
    unsafe {
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const i32 as *const _, 4);
    }
}

pub fn dpi_of(hwnd: HWND) -> u32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 {
        96
    } else {
        dpi
    }
}

/// Scales a 96-DPI length.
pub fn px(v: i32, dpi: u32) -> i32 {
    (v as i64 * dpi as i64 / 96) as i32
}

pub fn rect(l: i32, t: i32, r: i32, b: i32) -> RECT {
    RECT { left: l, top: t, right: r, bottom: b }
}

pub fn contains(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

const FONT_FACE: &str = "Microsoft YaHei UI";

/// Fonts of one window at its DPI.
pub struct Fonts {
    pub normal: HFONT,
    pub bold: HFONT,
    pub small: HFONT,
}

impl Fonts {
    pub fn new(dpi: u32) -> Fonts {
        Fonts { normal: font(9.0, false, dpi), bold: font(9.0, true, dpi), small: font(8.0, false, dpi) }
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.normal.into());
            let _ = DeleteObject(self.bold.into());
            let _ = DeleteObject(self.small.into());
        }
    }
}

pub fn font(points: f32, bold: bool, dpi: u32) -> HFONT {
    let face = wide(FONT_FACE);
    let height = -((points * dpi as f32 / 72.0).round() as i32);
    unsafe {
        CreateFontW(
            height,
            0,
            0,
            0,
            if bold { FW_BOLD.0 as i32 } else { FW_NORMAL.0 as i32 },
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            PCWSTR(face.as_ptr()),
        )
    }
}

pub fn gdiplus_start() {
    let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
    let mut token = 0usize;
    unsafe {
        GdiplusStartup(&mut token, &input, std::ptr::null_mut());
    }
}

pub enum Align {
    Left,
    Center,
    Right,
}

/// Paints into a memory bitmap the size of the client area and copies it to the window at the end.
pub struct Canvas {
    pub hdc: HDC,
    target: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    pub width: i32,
    pub height: i32,
    pub dpi: u32,
    ps: PAINTSTRUCT,
    hwnd: HWND,
}

impl Canvas {
    pub fn begin(hwnd: HWND) -> Canvas {
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let target = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let (width, height) = (rc.right.max(1), rc.bottom.max(1));
            let hdc = CreateCompatibleDC(Some(target));
            let bitmap = CreateCompatibleBitmap(target, width, height);
            let old = SelectObject(hdc, bitmap.into());
            SetBkMode(hdc, TRANSPARENT);
            Canvas { hdc, target, bitmap, old, width, height, dpi: dpi_of(hwnd), ps, hwnd }
        }
    }

    pub fn px(&self, v: i32) -> i32 {
        px(v, self.dpi)
    }

    pub fn fill(&self, r: RECT, color: Color) {
        unsafe {
            let brush = CreateSolidBrush(color.colorref());
            FillRect(self.hdc, &r, brush);
            let _ = DeleteObject(brush.into());
        }
    }

    fn graphics(&self) -> *mut GpGraphics {
        let mut g = std::ptr::null_mut();
        unsafe {
            GdipCreateFromHDC(self.hdc, &mut g);
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        }
        g
    }

    /// A rounded rectangle, filled and/or outlined (`border` width in pixels).
    pub fn round_rect(&self, r: RECT, radius: i32, fill: Option<u32>, border: Option<(u32, f32)>) {
        unsafe {
            let g = self.graphics();
            let inset = border.map(|(_, w)| w / 2.0).unwrap_or(0.0);
            let path = round_path(r, radius as f32, inset);
            if let Some(color) = fill {
                let mut brush = std::ptr::null_mut();
                GdipCreateSolidFill(color, &mut brush);
                GdipFillPath(g, brush as *mut GpBrush, path);
                GdipDeleteBrush(brush as *mut GpBrush);
            }
            if let Some((color, width)) = border {
                let mut pen = std::ptr::null_mut();
                GdipCreatePen1(color, width, UnitPixel, &mut pen);
                GdipDrawPath(g, pen, path);
                GdipDeletePen(pen);
            }
            GdipDeletePath(path);
            GdipDeleteGraphics(g);
        }
    }

    pub fn lines(&self, points: &[(f32, f32)], color: u32, width: f32) {
        let pts: Vec<PointF> = points.iter().map(|&(x, y)| PointF { X: x, Y: y }).collect();
        unsafe {
            let g = self.graphics();
            let mut pen = std::ptr::null_mut();
            GdipCreatePen1(color, width, UnitPixel, &mut pen);
            GdipSetPenLineJoin(pen, LineJoinRound);
            GdipDrawLines(g, pen, pts.as_ptr(), pts.len() as i32);
            GdipDeletePen(pen);
            GdipDeleteGraphics(g);
        }
    }

    pub fn circle(&self, x: f32, y: f32, r: f32, fill: u32, border: Option<(u32, f32)>) {
        unsafe {
            let g = self.graphics();
            let mut brush = std::ptr::null_mut();
            GdipCreateSolidFill(fill, &mut brush);
            GdipFillEllipse(g, brush as *mut GpBrush, x - r, y - r, r * 2.0, r * 2.0);
            GdipDeleteBrush(brush as *mut GpBrush);
            if let Some((color, width)) = border {
                let mut pen = std::ptr::null_mut();
                GdipCreatePen1(color, width, UnitPixel, &mut pen);
                GdipDrawEllipse(g, pen, x - r, y - r, r * 2.0, r * 2.0);
                GdipDeletePen(pen);
            }
            GdipDeleteGraphics(g);
        }
    }

    pub fn text(&self, r: RECT, text: &str, font: HFONT, color: Color, align: Align) {
        // An empty slice would hand DrawTextW a dangling pointer
        if text.is_empty() {
            return;
        }
        let mut w: Vec<u16> = text.encode_utf16().collect();
        let mut rc = r;
        let h = match align {
            Align::Left => DT_LEFT,
            Align::Center => DT_CENTER,
            Align::Right => DT_RIGHT,
        };
        unsafe {
            let old = SelectObject(self.hdc, font.into());
            SetTextColor(self.hdc, color.colorref());
            DrawTextW(self.hdc, &mut w, &mut rc, h | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
            SelectObject(self.hdc, old);
        }
    }

    pub fn text_width(&self, text: &str, font: HFONT) -> i32 {
        if text.is_empty() {
            return 0;
        }
        let w: Vec<u16> = text.encode_utf16().collect();
        let mut size = windows::Win32::Foundation::SIZE::default();
        unsafe {
            let old = SelectObject(self.hdc, font.into());
            let _ = GetTextExtentPoint32W(self.hdc, &w, &mut size);
            SelectObject(self.hdc, old);
        }
        size.cx
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            let _ = BitBlt(self.target, 0, 0, self.width, self.height, Some(self.hdc), 0, 0, SRCCOPY);
            SelectObject(self.hdc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.hdc);
            let _ = EndPaint(self.hwnd, &self.ps);
        }
    }
}

/// A closed rounded-rectangle path, `inset` pixels inside `r` so a border of twice that width stays inside.
unsafe fn round_path(r: RECT, radius: f32, inset: f32) -> *mut GpPath {
    let mut path = std::ptr::null_mut();
    let (x, y) = (r.left as f32 + inset, r.top as f32 + inset);
    let (w, h) = ((r.right - r.left) as f32 - inset * 2.0, (r.bottom - r.top) as f32 - inset * 2.0);
    let d = (radius * 2.0).min(w).min(h).max(0.1);
    unsafe {
        GdipCreatePath(FillModeAlternate, &mut path);
        GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
        GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
        GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
        GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
        GdipClosePathFigure(path);
    }
    path
}

/// A flat button: `accent` draws the active border; `hover` and `disabled` change the fill and text.
pub struct ButtonStyle {
    pub active: bool,
    pub accent: Color,
    pub hover: bool,
    pub pressed: bool,
    pub disabled: bool,
}

pub fn draw_button(c: &Canvas, t: &Theme, r: RECT, text: &str, font: HFONT, s: &ButtonStyle) {
    let mut fill = t.button;
    if s.active {
        fill = fill.mix(s.accent, if t.dark { 0.18 } else { 0.10 });
    }
    if s.pressed {
        fill = fill.mix(t.fore, 0.12);
    } else if s.hover && !s.disabled {
        fill = fill.mix(t.fore, 0.06);
    }
    let radius = c.px(5);
    if s.active {
        c.round_rect(r, radius, Some(fill.argb(255)), Some((s.accent.argb(255), c.px(2) as f32)));
    } else {
        c.round_rect(r, radius, Some(fill.argb(255)), Some((t.border.argb(255), 1.0)));
    }
    let fore = if s.disabled { t.fore.mix(t.button, 0.6) } else { t.fore };
    c.text(r, text, font, fore, Align::Center);
}
