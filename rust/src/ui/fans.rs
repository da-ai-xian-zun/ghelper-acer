//! The Fans window: CPU and GPU curves of the current performance mode (named in the title), "Apply Custom Fan
//! Curve" and factory defaults. Each point stays within its own 10 °C column; 0% hands the fan back to the EC.
//! Drag a point (with Shift: all points' speeds), or use Tab and the arrow keys (Shift: steps of 5).

use std::cell::RefCell;

use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_RIGHT,
    VK_SHIFT, VK_TAB, VK_UP,
};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::{contains, draw_button, px, rect, Align, ButtonStyle, Canvas, Fonts};
use crate::app::{self, state};
use crate::curve::{Points, SPEED_MAX, TEMP_MAX, TEMP_MIN};
use crate::{config, modes};

const WIDTH: i32 = 400;
const MIN_HEIGHT: i32 = 520;
const MARGIN: i32 = 12;

struct Win {
    fonts: Fonts,
    // CPU, GPU
    points: [Points; 2],
    hover: Option<(usize, usize)>,
    selected: Option<(usize, usize)>,
    drag: Option<(usize, usize)>,
    hover_button: Option<Part>,
    pressed: Option<Part>,
    tracking: bool,
    // The selected point was last moved with the keyboard, so its value stays on screen
    keyboard: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Apply,
    Reset,
}

struct Layout {
    charts: [RECT; 2],
    plots: [RECT; 2],
    hint: RECT,
    apply: RECT,
    reset: RECT,
}

thread_local! {
    static WIN: RefCell<Option<Win>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Win) -> R) -> Option<R> {
    WIN.with(|w| w.borrow_mut().as_mut().map(f))
}

fn layout(width: i32, height: i32, dpi: u32) -> Layout {
    let p = |v| px(v, dpi);
    let m = p(MARGIN);
    let bottom = height - m;
    let row = rect(m, bottom - p(36), width - m, bottom);
    let hint = rect(m, row.top - p(28), width - m, row.top - p(6));
    let chart_h = (hint.top - m - p(8)) / 2;
    let charts = [rect(m, m, width - m, m + chart_h), rect(m, m + chart_h + p(8), width - m, m + 2 * chart_h + p(8))];
    // Title above, axis labels on the left and below
    let plot = |c: RECT| rect(c.left + p(40), c.top + p(24), c.right - p(10), c.bottom - p(20));
    Layout {
        charts,
        plots: [plot(charts[0]), plot(charts[1])],
        hint,
        apply: rect(m, row.top, row.right - p(140), row.bottom),
        reset: rect(row.right - p(130), row.top, row.right, row.bottom),
    }
}

fn client_layout(hwnd: HWND) -> Layout {
    let mut r = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut r);
    }
    layout(r.right, r.bottom, super::dpi_of(hwnd))
}

fn to_screen(plot: &RECT, x: f64, y: f64) -> (f32, f32) {
    let sx = plot.left as f64 + (x - TEMP_MIN) / (TEMP_MAX - TEMP_MIN) * (plot.right - plot.left) as f64;
    let sy = plot.bottom as f64 - y / SPEED_MAX * (plot.bottom - plot.top) as f64;
    (sx as f32, sy as f32)
}

fn to_values(plot: &RECT, sx: i32, sy: i32) -> (f64, f64) {
    let x = TEMP_MIN + (sx - plot.left) as f64 / (plot.right - plot.left).max(1) as f64 * (TEMP_MAX - TEMP_MIN);
    let y = (plot.bottom - sy) as f64 / (plot.bottom - plot.top).max(1) as f64 * SPEED_MAX;
    (x, y)
}

fn load_points() -> [Points; 2] {
    [Points::from_curve(&app::fan_curve_for_ui(false, false)), Points::from_curve(&app::fan_curve_for_ui(true, false))]
}

/// Saves both curves and restarts the controller with them when they are applied.
fn save(points: &[Points; 2]) {
    config::set_fan_curve(false, &points[0].to_curve());
    config::set_fan_curve(true, &points[1].to_curve());
    app::auto_fans();
}

fn title() -> String {
    format!("风扇曲线 - {}", modes::name(modes::current()))
}

pub fn toggle() {
    if state().fans.get().is_some() {
        close();
    } else {
        open();
    }
}

fn style() -> WINDOW_STYLE {
    WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU
}

fn open() {
    let Some(owner) = state().main.get() else { return };
    unsafe {
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let class = w!("GHelperAcerFans");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(proc),
            hInstance: instance.into(),
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let t = crate::util::wide(&title());
        let Ok(hwnd) = CreateWindowExW(WS_EX_TOOLWINDOW, class, windows::core::PCWSTR(t.as_ptr()), style(), 0, 0, 100, 100, Some(owner), None, Some(instance.into()), None) else {
            return;
        };
        let dpi = super::dpi_of(hwnd);
        // Saves the built-in curves for a mode that has none yet, as the C# build did when the window opened
        let points = load_points();
        config::set_fan_curve(false, &points[0].to_curve());
        config::set_fan_curve(true, &points[1].to_curve());
        WIN.with(|w| {
            *w.borrow_mut() = Some(Win {
                fonts: Fonts::new(dpi),
                points,
                hover: None,
                selected: None,
                drag: None,
                hover_button: None,
                pressed: None,
                tracking: false,
                keyboard: false,
            })
        });
        state().fans.set(Some(hwnd));
        super::apply_title_bar(hwnd);

        // Left of the main window, as tall as it (or bottom-aligned with it when taller)
        let mut main = RECT::default();
        let _ = GetWindowRect(owner, &mut main);
        let mut r = rect(0, 0, px(WIDTH, dpi), px(MIN_HEIGHT, dpi));
        let _ = AdjustWindowRectExForDpi(&mut r, style(), false, WS_EX_TOOLWINDOW, dpi);
        let (w, mut h) = (r.right - r.left, r.bottom - r.top);
        let main_h = main.bottom - main.top;
        let top = if h > main_h {
            (main.bottom - h).max(0)
        } else {
            h = main_h;
            main.top
        };
        let _ = SetWindowPos(hwnd, None, main.left - w - px(5, dpi), top, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        let _ = ShowWindow(hwnd, SW_SHOW);
    }
}

pub fn close() {
    if let Some(hwnd) = state().fans.take() {
        WIN.with(|w| w.borrow_mut().take());
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}

/// The mode changed: new title and curves.
pub fn refresh() {
    let Some(hwnd) = state().fans.get() else { return };
    let t = crate::util::wide(&title());
    unsafe {
        let _ = SetWindowTextW(hwnd, windows::core::PCWSTR(t.as_ptr()));
    }
    // Like opening the window, saves the built-in curves of a mode that has none yet
    let points = load_points();
    config::set_fan_curve(false, &points[0].to_curve());
    config::set_fan_curve(true, &points[1].to_curve());
    with(|w| {
        w.points = points;
        w.drag = None;
    });
    refresh_status();
}

pub fn refresh_status() {
    if let Some(hwnd) = state().fans.get() {
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }
}

pub fn theme_changed() {
    if let Some(hwnd) = state().fans.get() {
        super::apply_title_bar(hwnd);
        refresh_status();
    }
}

fn hit_point(l: &Layout, points: &[Points; 2], x: i32, y: i32, dpi: u32) -> Option<(usize, usize)> {
    let reach = px(10, dpi) as f32;
    let mut best: Option<((usize, usize), f32)> = None;
    for chart in 0..2 {
        if !contains(&l.charts[chart], x, y) {
            continue;
        }
        for i in 0..8 {
            let (sx, sy) = to_screen(&l.plots[chart], points[chart].x[i], points[chart].y[i]);
            let d = ((sx - x as f32).powi(2) + (sy - y as f32).powi(2)).sqrt();
            if d <= reach && best.map(|(_, bd)| d < bd).unwrap_or(true) {
                best = Some(((chart, i), d));
            }
        }
    }
    best.map(|(p, _)| p)
}

fn hit_button(l: &Layout, x: i32, y: i32) -> Option<Part> {
    if contains(&l.apply, x, y) {
        Some(Part::Apply)
    } else if contains(&l.reset, x, y) {
        Some(Part::Reset)
    } else {
        None
    }
}

fn click(part: Part) {
    match part {
        Part::Apply => {
            config::set_mode("auto_apply", if config::is_mode("auto_apply") { 0 } else { 1 });
            app::set_performance_mode(-1, false);
        }
        Part::Reset => {
            let points = [
                Points::from_curve(&app::fan_curve_for_ui(false, true)),
                Points::from_curve(&app::fan_curve_for_ui(true, true)),
            ];
            with(|w| w.points = points);
            config::set_fan_curve(false, &points[0].to_curve());
            config::set_fan_curve(true, &points[1].to_curve());
            config::set_mode("auto_apply", 0);
            app::reset_performance_mode();
            // Curves are no longer applied, so the fans go back to firmware control
            app::auto_fans();
        }
    }
}

fn speed_label(speed: i32) -> String {
    if speed == 0 {
        "自动".to_string()
    } else {
        format!("{speed}%")
    }
}

fn paint(hwnd: HWND) {
    let c = Canvas::begin(hwnd);
    let t = super::current_theme();
    let l = layout(c.width, c.height, c.dpi);
    let Some((points, hover, selected, drag, hover_button, pressed, normal, bold, small, keyboard)) =
        with(|w| (w.points, w.hover, w.selected, w.drag, w.hover_button, w.pressed, w.fonts.normal, w.fonts.bold, w.fonts.small, w.keyboard))
    else {
        return;
    };
    let applied = config::is_mode("auto_apply");

    c.fill(rect(0, 0, c.width, c.height), t.back);
    let titles = ["CPU 风扇（%/°C）", "GPU 风扇（%/°C）"];
    let colors = [super::STANDARD, super::TURBO];
    for chart in 0..2 {
        let (area, plot) = (l.charts[chart], l.plots[chart]);
        c.text(rect(area.left, area.top, area.right, plot.top - c.px(4)), titles[chart], bold, t.fore, Align::Left);
        c.fill(plot, t.chart);

        // Grid: every 10 °C and 10%
        let label_color = t.fore.mix(t.back, 0.35);
        let mut temp = TEMP_MIN as i32;
        while temp <= TEMP_MAX as i32 {
            let (sx, _) = to_screen(&plot, temp as f64, 0.0);
            c.fill(rect(sx as i32, plot.top, sx as i32 + 1, plot.bottom), t.grid);
            c.text(rect(sx as i32 - c.px(20), plot.bottom + c.px(2), sx as i32 + c.px(20), area.bottom), &temp.to_string(), small, label_color, Align::Center);
            temp += 10;
        }
        let mut speed = 0;
        while speed <= 100 {
            let (_, sy) = to_screen(&plot, TEMP_MIN, speed as f64);
            c.fill(rect(plot.left, sy as i32, plot.right, sy as i32 + 1), t.grid);
            c.text(rect(area.left, sy as i32 - c.px(8), plot.left - c.px(4), sy as i32 + c.px(8)), &speed_label(speed), small, label_color, Align::Right);
            speed += 10;
        }

        let color = if applied { colors[chart] } else { super::GRAY };
        let p = &points[chart];
        let line: Vec<(f32, f32)> = (0..8).map(|i| to_screen(&plot, p.x[i], p.y[i])).collect();
        c.lines(&line, color.argb(255), c.px(2) as f32);
        for (i, &(sx, sy)) in line.iter().enumerate() {
            let focus = hover == Some((chart, i)) || drag == Some((chart, i)) || (keyboard && selected == Some((chart, i)));
            let r = c.px(if focus { 7 } else { 5 }) as f32;
            c.circle(sx, sy, r, color.argb(255), focus.then(|| (t.fore.argb(255), 1.5)));
        }
    }

    // Value of the point under the mouse, being dragged or moved with the keyboard
    if let Some((chart, i)) = drag.or(hover).or(selected.filter(|_| keyboard)) {
        let p = &points[chart];
        let (sx, sy) = to_screen(&l.plots[chart], p.x[i], p.y[i]);
        let text = format!("{}°C, {}", p.x[i].round() as i32, speed_label(p.y[i] as i32));
        let w = c.text_width(&text, small) + c.px(12);
        let h = c.px(20);
        let plot = l.plots[chart];
        let left = (sx as i32 - w / 2).clamp(plot.left, plot.right - w);
        let top = if sy as i32 - c.px(14) - h > plot.top { sy as i32 - c.px(14) - h } else { sy as i32 + c.px(14) };
        let box_r = rect(left, top, left + w, top + h);
        c.round_rect(box_r, c.px(4), Some(t.button.argb(240)), Some((t.border.argb(255), 1.0)));
        c.text(box_r, &text, small, t.fore, Align::Center);
    }

    let result = state().fans_result.borrow().clone();
    if hover.is_some() || drag.is_some() {
        c.text(l.hint, "按住 SHIFT 可同时拖动所有点", small, super::GRAY, Align::Left);
    } else if !result.is_empty() {
        c.text(l.hint, &result, small, super::TURBO, Align::Left);
    }

    // Apply checkbox and reset button
    let r = l.apply;
    let box_size = c.px(18);
    let cy = (r.top + r.bottom) / 2;
    let b = rect(r.left + c.px(2), cy - box_size / 2, r.left + c.px(2) + box_size, cy + box_size / 2);
    if applied {
        c.round_rect(b, c.px(3), Some(super::STANDARD.argb(255)), None);
        let (l0, t0, sz) = (b.left as f32, b.top as f32, box_size as f32);
        c.lines(&[(l0 + sz * 0.22, t0 + sz * 0.52), (l0 + sz * 0.42, t0 + sz * 0.72), (l0 + sz * 0.78, t0 + sz * 0.30)], 0xFFFF_FFFF, c.px(2) as f32);
    } else {
        let border = if hover_button == Some(Part::Apply) { t.fore } else { t.fore.mix(t.back, 0.4) };
        c.round_rect(b, c.px(3), Some(t.button.argb(255)), Some((border.argb(255), c.px(1) as f32 * 1.5)));
    }
    c.text(rect(b.right + c.px(8), r.top, r.right, r.bottom), "应用自定义风扇曲线", normal, t.fore, Align::Left);
    let style = ButtonStyle { active: false, accent: super::GRAY, hover: hover_button == Some(Part::Reset), pressed: pressed == Some(Part::Reset), disabled: false };
    draw_button(&c, &t, l.reset, "恢复默认设置", normal, &style);
}

fn shift_down() -> bool {
    unsafe { GetKeyState(VK_SHIFT.0 as i32) < 0 }
}

fn on_key(hwnd: HWND, vk: u16) -> bool {
    let step = if shift_down() { 5.0 } else { 1.0 };
    let changed = with(|w| {
        w.keyboard = true;
        let sel = w.selected.unwrap_or((0, 0));
        let index = sel.0 * 8 + sel.1;
        let (dx, dy) = match vk {
            v if v == VK_TAB.0 => {
                // The first Tab selects the first point (Shift+Tab the last)
                let next = match (w.selected, shift_down()) {
                    (None, false) => 0,
                    (None, true) => 15,
                    (Some(_), false) => (index + 1) % 16,
                    (Some(_), true) => (index + 15) % 16,
                };
                w.selected = Some((next / 8, next % 8));
                return Some(false);
            }
            v if v == VK_HOME.0 => {
                w.selected = Some((sel.0, 0));
                return Some(false);
            }
            v if v == VK_END.0 => {
                w.selected = Some((sel.0, 7));
                return Some(false);
            }
            v if v == VK_LEFT.0 => (-step, 0.0),
            v if v == VK_RIGHT.0 => (step, 0.0),
            v if v == VK_UP.0 => (0.0, step),
            v if v == VK_DOWN.0 => (0.0, -step),
            _ => return None,
        };
        w.selected = Some(sel);
        w.points[sel.0].nudge(sel.1, dx, dy);
        Some(true)
    })
    .flatten();
    match changed {
        Some(true) => {
            if let Some(points) = with(|w| w.points) {
                save(&points);
            }
            refresh_status();
            true
        }
        Some(false) => {
            refresh_status();
            true
        }
        None => {
            if vk == VK_ESCAPE.0 {
                let _ = hwnd;
                close();
                return true;
            }
            false
        }
    }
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
            let l = client_layout(hwnd);
            let dpi = super::dpi_of(hwnd);
            with(|w| {
                if !w.tracking {
                    let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    unsafe {
                        let _ = TrackMouseEvent(&mut tme);
                    }
                    w.tracking = true;
                }
                w.keyboard = false;
                if let Some((chart, i)) = w.drag {
                    let (vx, vy) = to_values(&l.plots[chart], x, y);
                    w.points[chart].drag(i, vx, vy, shift_down());
                } else {
                    w.hover = hit_point(&l, &w.points, x, y, dpi);
                    w.hover_button = hit_button(&l, x, y);
                }
            });
            refresh_status();
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            with(|w| {
                w.tracking = false;
                if w.drag.is_none() {
                    w.hover = None;
                }
                w.hover_button = None;
            });
            refresh_status();
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let l = client_layout(hwnd);
            let dpi = super::dpi_of(hwnd);
            let grabbed = with(|w| {
                let hit = hit_point(&l, &w.points, x, y, dpi);
                w.drag = hit;
                if hit.is_some() {
                    w.selected = hit;
                }
                w.pressed = hit_button(&l, x, y);
                hit.is_some()
            })
            .unwrap_or(false);
            if grabbed {
                unsafe {
                    SetCapture(hwnd);
                }
            }
            refresh_status();
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let l = client_layout(hwnd);
            let (drag, pressed) = with(|w| (w.drag.take(), w.pressed.take())).unwrap_or((None, None));
            if drag.is_some() {
                unsafe {
                    let _ = ReleaseCapture();
                }
                if let Some(points) = with(|w| w.points) {
                    save(&points);
                }
            } else if let (Some(p), Some(h)) = (pressed, hit_button(&l, x, y)) {
                if p == h {
                    click(p);
                }
            }
            refresh_status();
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            // Capture lost mid-drag (another window took it): keep what was dragged so far
            if let Some(points) = with(|w| w.drag.take().map(|_| w.points)).flatten() {
                save(&points);
            }
            LRESULT(0)
        }
        WM_GETDLGCODE => LRESULT(DLGC_WANTALLKEYS as isize),
        WM_KEYDOWN => {
            if on_key(hwnd, wparam.0 as u16) {
                LRESULT(0)
            } else {
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
        }
        WM_DPICHANGED => {
            let dpi = (wparam.0 & 0xFFFF) as u32;
            with(|w| w.fonts = Fonts::new(dpi));
            let r = unsafe { &*(lparam.0 as *const RECT) };
            unsafe {
                let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            refresh_status();
            LRESULT(0)
        }
        WM_CLOSE => {
            close();
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
