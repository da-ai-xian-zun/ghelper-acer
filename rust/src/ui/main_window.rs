//! The main window: performance modes (安静 节能 风扇 / 平衡 性能 极速, the second row only when plugged in),
//! the screen refresh rate, keyboard color, brightness and backlight timeout, Run on Startup and Quit.
//! It exists only while shown; its state lives in `app`.

use std::cell::RefCell;

use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{InvalidateRect, MonitorFromWindow, GetMonitorInfoW, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use windows::Win32::UI::Controls::Dialogs::{ChooseColorW, CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW};
use windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::{contains, draw_button, px, rect, Align, ButtonStyle, Canvas, Fonts};
use crate::app::{self, state};
use crate::{config, hw, modes, power, screen};

const WIDTH: i32 = 380;
const MARGIN: i32 = 14;
const GAP: i32 = 8;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Id {
    Mode(i32),
    Fans,
    ScreenAuto,
    ScreenMin,
    ScreenMax,
    Color,
    Slider,
    KbTimeout,
    Startup,
    Quit,
}

struct Item {
    id: Id,
    r: RECT,
}

struct Layout {
    items: Vec<Item>,
    perf_title: RECT,
    screen: Option<(RECT, RECT)>,
    kb_title: RECT,
    separator: i32,
    height: i32,
}

struct Win {
    fonts: Fonts,
    hover: Option<Id>,
    pressed: Option<Id>,
    dragging: bool,
    tip: String,
    tracking: bool,
}

thread_local! {
    static WIN: RefCell<Option<Win>> = const { RefCell::new(None) };
    static CUSTOM_COLORS: RefCell<[COLORREF; 16]> = const { RefCell::new([COLORREF(0xFFFFFF); 16]) };
}

fn with<R>(f: impl FnOnce(&mut Win) -> R) -> Option<R> {
    WIN.with(|w| w.borrow_mut().as_mut().map(f))
}

fn screen_visible(s: &app::ScreenState) -> bool {
    // Hidden when the screen has a single refresh rate
    !(s.max > 0 && s.max <= screen::min_rate())
}

fn layout(dpi: u32) -> Layout {
    let p = |v| px(v, dpi);
    let online = power::online();
    let (m, gap, width) = (p(MARGIN), p(GAP), p(WIDTH));
    let col = (width - 2 * m - 2 * gap) / 3;
    let x = |i: i32| m + i * (col + gap);
    let mut items = Vec::new();
    let mut y = p(10);

    let perf_title = rect(m, y, width - m, y + p(24));
    y += p(28);
    let rows: &[&[Id]] = if online {
        &[&[Id::Mode(2), Id::Mode(4), Id::Fans], &[Id::Mode(0), Id::Mode(3), Id::Mode(1)]]
    } else {
        &[&[Id::Mode(2), Id::Mode(4), Id::Fans]]
    };
    for row in rows {
        for (i, id) in row.iter().enumerate() {
            items.push(Item { id: *id, r: rect(x(i as i32), y, x(i as i32) + col, y + p(48)) });
        }
        y += p(48) + gap;
    }
    y += p(6);

    let screen_state = state().screen.get();
    let screen = if screen_visible(&screen_state) {
        let title = rect(m, y, width - m, y + p(24));
        y += p(28);
        for (i, id) in [Id::ScreenAuto, Id::ScreenMin, Id::ScreenMax].iter().enumerate() {
            items.push(Item { id: *id, r: rect(x(i as i32), y, x(i as i32) + col, y + p(36)) });
        }
        y += p(38);
        let tip = rect(m, y, width - m, y + p(20));
        y += p(26);
        Some((title, tip))
    } else {
        None
    };

    let kb_title = rect(m, y, width - m, y + p(24));
    y += p(28);
    items.push(Item { id: Id::Color, r: rect(x(0), y, x(0) + col, y + p(36)) });
    items.push(Item { id: Id::Slider, r: rect(x(1), y, width - m, y + p(36)) });
    y += p(36) + p(4);
    items.push(Item { id: Id::KbTimeout, r: rect(m, y, width - m, y + p(32)) });
    y += p(32) + p(10);

    let separator = y;
    y += p(12);
    items.push(Item { id: Id::Startup, r: rect(m, y, x(2) - gap, y + p(36)) });
    items.push(Item { id: Id::Quit, r: rect(x(2), y, x(2) + col, y + p(36)) });
    y += p(36) + p(12);

    Layout { items, perf_title, screen, kb_title, separator, height: y }
}

fn model() -> String {
    let model = crate::util::reg_string(HKEY_LOCAL_MACHINE, "HARDWARE\\DESCRIPTION\\System\\BIOS", "SystemProductName").unwrap_or_default();
    match model.rfind('_') {
        Some(i) if i > 0 => model[..i].to_string(),
        _ => model,
    }
}

fn window_size(dpi: u32) -> (i32, i32) {
    let l = layout(dpi);
    let mut r = rect(0, 0, px(WIDTH, dpi), l.height);
    unsafe {
        let _ = AdjustWindowRectExForDpi(&mut r, style(), false, ex_style(), dpi);
    }
    (r.right - r.left, r.bottom - r.top)
}

fn style() -> WINDOW_STYLE {
    WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU
}

fn ex_style() -> WINDOW_EX_STYLE {
    if config::is("topmost") {
        WS_EX_TOPMOST
    } else {
        WINDOW_EX_STYLE(0)
    }
}

fn work_area(hwnd: HWND) -> RECT {
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        info.rcWork
    }
}

fn show() {
    unsafe {
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let class = w!("GHelperAcerMain");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(proc),
            hInstance: instance.into(),
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hIcon: LoadIconW(Some(instance.into()), windows::core::PCWSTR(1 as _)).unwrap_or_default(),
            hIconSm: crate::tray::small_icon(),
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let title = crate::util::wide(&format!("G-Helper — {}", model()));
        let Ok(hwnd) = CreateWindowExW(ex_style(), class, windows::core::PCWSTR(title.as_ptr()), style(), 0, 0, 100, 100, None, None, Some(instance.into()), None) else {
            return;
        };
        let dpi = super::dpi_of(hwnd);
        WIN.with(|w| {
            *w.borrow_mut() = Some(Win { fonts: Fonts::new(dpi), hover: None, pressed: None, dragging: false, tip: String::new(), tracking: false })
        });
        state().main.set(Some(hwnd));
        super::apply_title_bar(hwnd);
        app::init_screen();

        // Bottom-right corner of the primary screen's work area
        let (w, h) = window_size(dpi);
        let area = work_area(hwnd);
        let gap = px(10, dpi);
        let top = (area.bottom - gap - h).max(area.top + px(5, dpi));
        let _ = SetWindowPos(hwnd, None, area.right - gap - w, top, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

pub fn hide() {
    super::fans::close();
    if let Some(hwnd) = state().main.take() {
        WIN.with(|w| w.borrow_mut().take());
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}

/// Tray click or hotkey: shows the window, brings it to the front when it is open but not focused, or hides it.
pub fn toggle(check_focus: bool, tray_click: bool) {
    let s = state();
    let Some(hwnd) = s.main.get() else {
        show();
        return;
    };
    let focused = unsafe {
        let fg = GetForegroundWindow();
        fg == hwnd || Some(fg) == s.fans.get()
    };
    let lost_just_now = tray_click && crate::util::now_ms().saturating_sub(s.last_lost_focus.get()) < 300;
    if check_focus && !focused && !lost_just_now && !config::is("topmost") {
        unsafe {
            let _ = SetForegroundWindow(hwnd);
        }
    } else {
        hide();
    }
}

pub fn refresh() {
    if let Some(hwnd) = state().main.get() {
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }
}

/// Resizes the window after rows appear or disappear, keeping its bottom edge in place.
pub fn update_layout() {
    let Some(hwnd) = state().main.get() else { return };
    let dpi = super::dpi_of(hwnd);
    let (w, h) = window_size(dpi);
    unsafe {
        let mut r = RECT::default();
        let _ = GetWindowRect(hwnd, &mut r);
        if r.bottom - r.top != h || r.right - r.left != w {
            let area = work_area(hwnd);
            let top = (r.bottom - h).max(area.top + px(5, dpi));
            let _ = SetWindowPos(hwnd, None, r.right - w, top, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
    refresh();
}

pub fn theme_changed() {
    if let Some(hwnd) = state().main.get() {
        super::apply_title_bar(hwnd);
        refresh();
    }
}

fn hit(x: i32, y: i32) -> Option<Id> {
    let hwnd = state().main.get()?;
    layout(super::dpi_of(hwnd)).items.into_iter().find(|i| contains(&i.r, x, y)).map(|i| i.id)
}

fn slider_track(r: &RECT, dpi: u32) -> (i32, i32) {
    (r.left + px(12, dpi), r.right - px(12, dpi))
}

fn slider_level(x: i32) -> Option<i32> {
    let hwnd = state().main.get()?;
    let dpi = super::dpi_of(hwnd);
    let item = layout(dpi).items.into_iter().find(|i| i.id == Id::Slider)?;
    let (x0, x1) = slider_track(&item.r, dpi);
    let t = (x - x0) as f64 / (x1 - x0).max(1) as f64;
    Some((t * app::KB_MAX as f64).round().clamp(0.0, app::KB_MAX as f64) as i32)
}

fn tip_for(id: Option<Id>) -> String {
    let min = screen::min_rate();
    match id {
        Some(Id::ScreenAuto) => format!("使用电池时设置为{min}Hz，插上电源时恢复"),
        Some(Id::ScreenMin) => format!("调整刷新率为{min}Hz以节省电量"),
        Some(Id::ScreenMax) => "更高的刷新率和更低的延迟".to_string(),
        _ => String::new(),
    }
}

fn click(hwnd: HWND, id: Id) {
    match id {
        Id::Mode(m) => app::set_performance_mode(m, false),
        Id::Fans => super::fans::toggle(),
        Id::ScreenAuto => app::screen_button(0),
        Id::ScreenMin => app::screen_button(1),
        Id::ScreenMax => app::screen_button(2),
        Id::Color => choose_color(hwnd),
        Id::Slider => {}
        Id::KbTimeout => app::set_keyboard_idle_off(!app::keyboard_idle_off()),
        Id::Startup => {
            let s = state();
            let on = !s.startup.get();
            s.startup.set(on);
            hw::send(hw::Cmd::Startup(on));
            refresh();
        }
        Id::Quit => app::quit(),
    }
}

fn choose_color(hwnd: HWND) {
    let (r, g, b) = app::keyboard_color();
    let mut custom = CUSTOM_COLORS.with(|c| *c.borrow());
    let mut cc = CHOOSECOLORW {
        lStructSize: std::mem::size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: hwnd,
        rgbResult: COLORREF(r as u32 | (g as u32) << 8 | (b as u32) << 16),
        lpCustColors: custom.as_mut_ptr(),
        Flags: CC_RGBINIT | CC_FULLOPEN,
        ..Default::default()
    };
    let ok = unsafe { ChooseColorW(&mut cc).as_bool() };
    CUSTOM_COLORS.with(|c| *c.borrow_mut() = custom);
    if ok {
        let v = cc.rgbResult.0;
        app::set_keyboard_color((v as u8, (v >> 8) as u8, (v >> 16) as u8));
    }
}

struct FontSet {
    normal: windows::Win32::Graphics::Gdi::HFONT,
    bold: windows::Win32::Graphics::Gdi::HFONT,
    small: windows::Win32::Graphics::Gdi::HFONT,
}

fn paint(hwnd: HWND) {
    let c = Canvas::begin(hwnd);
    let t = super::current_theme();
    let l = layout(c.dpi);
    let s = state();
    let Some((hover, pressed, tip, fonts)) = with(|w| (w.hover, w.pressed, w.tip.clone(), (w.fonts.normal, w.fonts.bold, w.fonts.small))) else {
        return;
    };
    let fonts = FontSet { normal: fonts.0, bold: fonts.1, small: fonts.2 };

    c.fill(rect(0, 0, c.width, c.height), t.back);
    c.text(l.perf_title, &app::mode_label(), fonts.bold, t.fore, Align::Left);

    let current = modes::current();
    let scr = s.screen.get();
    let min = screen::min_rate();
    if let Some((title, tip_rect)) = l.screen {
        let text = if scr.enabled { format!("笔记本屏幕: {}Hz", scr.frequency) } else { "笔记本屏幕: 已关闭".to_string() };
        c.text(title, &text, fonts.bold, t.fore, Align::Left);
        c.text(tip_rect, &tip, fonts.small, super::GRAY, Align::Left);
    }
    c.text(l.kb_title, "笔记本键盘", fonts.bold, t.fore, Align::Left);
    let level = app::backlight();
    c.text(l.kb_title, &format!("背光: {}", app::backlight_name(level)), fonts.normal, super::STANDARD, Align::Right);

    for item in &l.items {
        let mut style = ButtonStyle { active: false, accent: super::GRAY, hover: hover == Some(item.id), pressed: pressed == Some(item.id), disabled: false };
        match item.id {
            Id::Mode(m) => {
                style.active = m == current;
                style.accent = match m {
                    2 | 4 => super::ECO,
                    0 => super::STANDARD,
                    _ => super::TURBO,
                };
                draw_button(&c, &t, item.r, modes::name(m), fonts.normal, &style);
            }
            Id::Fans => draw_button(&c, &t, item.r, "风扇", fonts.normal, &style),
            Id::ScreenAuto | Id::ScreenMin | Id::ScreenMax => {
                style.disabled = !scr.enabled;
                style.active = match item.id {
                    Id::ScreenAuto => scr.auto,
                    Id::ScreenMin => !scr.auto && scr.frequency == min,
                    _ => !scr.auto && scr.frequency > min,
                };
                let text = match item.id {
                    Id::ScreenAuto => "自动".to_string(),
                    Id::ScreenMin => format!("{min}Hz"),
                    _ => {
                        if scr.max > 0 {
                            format!("{}Hz", scr.max)
                        } else {
                            "最高".to_string()
                        }
                    }
                };
                draw_button(&c, &t, item.r, &text, fonts.normal, &style);
            }
            Id::Color => {
                let r = item.r;
                let swatch_w = c.px(22);
                let text_r = rect(r.left, r.top, r.right - swatch_w - c.px(8), r.bottom);
                draw_button(&c, &t, r, "", fonts.normal, &style);
                c.text(text_r, "颜色", fonts.normal, t.fore, Align::Center);
                let (cr, cg, cb) = app::keyboard_color();
                let sw = rect(r.right - swatch_w - c.px(12), r.top + c.px(11), r.right - c.px(12), r.bottom - c.px(11));
                c.round_rect(sw, c.px(3), Some(super::Color(cr, cg, cb).argb(255)), Some((t.border.mix(t.fore, 0.3).argb(255), 1.0)));
            }
            Id::Slider => {
                let (x0, x1) = slider_track(&item.r, c.dpi);
                let cy = (item.r.top + item.r.bottom) as f32 / 2.0;
                let pos = x0 as f32 + (x1 - x0) as f32 * level as f32 / app::KB_MAX as f32;
                let track = c.px(4) as f32;
                c.lines(&[(x0 as f32, cy), (x1 as f32, cy)], t.border.mix(t.fore, 0.25).argb(255), track);
                if level > 0 {
                    c.lines(&[(x0 as f32, cy), (pos, cy)], super::STANDARD.argb(255), track);
                }
                for i in 0..=app::KB_MAX {
                    let sx = x0 as f32 + (x1 - x0) as f32 * i as f32 / app::KB_MAX as f32;
                    let color = if i <= level { super::STANDARD } else { t.border.mix(t.fore, 0.25) };
                    c.circle(sx, cy, c.px(3) as f32, color.argb(255), None);
                }
                let r = c.px(if hover == Some(Id::Slider) { 9 } else { 8 }) as f32;
                c.circle(pos, cy, r, super::STANDARD.argb(255), Some((t.back.argb(255), c.px(2) as f32)));
            }
            Id::KbTimeout => draw_checkbox(&c, &t, item.r, "闲置 30 秒后熄灭", fonts.normal, app::keyboard_idle_off(), style.hover),
            Id::Startup => draw_checkbox(&c, &t, item.r, "开机自启", fonts.normal, s.startup.get(), style.hover),
            Id::Quit => draw_button(&c, &t, item.r, "退出", fonts.normal, &style),
        }
    }
    c.fill(rect(c.px(MARGIN), l.separator, c.width - c.px(MARGIN), l.separator + 1), t.border);
}

fn draw_checkbox(c: &Canvas, t: &super::Theme, r: RECT, text: &str, font: windows::Win32::Graphics::Gdi::HFONT, checked: bool, hover: bool) {
    let box_size = c.px(18);
    let cy = (r.top + r.bottom) / 2;
    let b = rect(r.left + c.px(2), cy - box_size / 2, r.left + c.px(2) + box_size, cy + box_size / 2);
    if checked {
        c.round_rect(b, c.px(3), Some(super::STANDARD.argb(255)), None);
        let (l0, t0, sz) = (b.left as f32, b.top as f32, box_size as f32);
        c.lines(&[(l0 + sz * 0.22, t0 + sz * 0.52), (l0 + sz * 0.42, t0 + sz * 0.72), (l0 + sz * 0.78, t0 + sz * 0.30)], 0xFFFF_FFFF, c.px(2) as f32);
    } else {
        let border = if hover { t.fore } else { t.fore.mix(t.back, 0.4) };
        c.round_rect(b, c.px(3), Some(t.button.argb(255)), Some((border.argb(255), c.px(1) as f32 * 1.5)));
    }
    c.text(rect(b.right + c.px(8), r.top, r.right, r.bottom), text, font, t.fore, Align::Left);
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let x = (lparam.0 & 0xFFFF) as i16 as i32;
    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
    match msg {
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEMOVE => {
            if with(|w| w.dragging).unwrap_or(false) {
                if let Some(level) = slider_level(x) {
                    if level != app::backlight() {
                        app::set_backlight_level(level);
                    }
                }
                return LRESULT(0);
            }
            let id = hit(x, y);
            let changed = with(|w| {
                if !w.tracking {
                    let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    unsafe {
                        let _ = TrackMouseEvent(&mut tme);
                    }
                    w.tracking = true;
                }
                let changed = w.hover != id;
                w.hover = id;
                w.tip = tip_for(id);
                changed
            })
            .unwrap_or(false);
            if changed {
                refresh();
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            with(|w| {
                w.tracking = false;
                w.hover = None;
                w.tip.clear();
            });
            refresh();
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let id = hit(x, y);
            with(|w| w.pressed = id);
            if id == Some(Id::Slider) {
                with(|w| w.dragging = true);
                unsafe {
                    SetCapture(hwnd);
                }
                if let Some(level) = slider_level(x) {
                    if level != app::backlight() {
                        app::set_backlight_level(level);
                    }
                }
            }
            refresh();
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (dragging, pressed) = with(|w| (std::mem::replace(&mut w.dragging, false), w.pressed.take())).unwrap_or((false, None));
            if dragging {
                unsafe {
                    let _ = ReleaseCapture();
                }
            } else if let (Some(p), Some(h)) = (pressed, hit(x, y)) {
                if p == h {
                    click(hwnd, p);
                }
            }
            refresh();
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            with(|w| w.dragging = false);
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 == VK_ESCAPE.0 as usize {
                hide();
            }
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE {
                state().last_lost_focus.set(crate::util::now_ms());
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_DPICHANGED => {
            let dpi = (wparam.0 & 0xFFFF) as u32;
            with(|w| w.fonts = Fonts::new(dpi));
            let suggested = unsafe { &*(lparam.0 as *const RECT) };
            let (w, h) = window_size(dpi);
            unsafe {
                let _ = SetWindowPos(hwnd, None, suggested.left, suggested.top, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            refresh();
            LRESULT(0)
        }
        WM_CLOSE => {
            hide();
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
