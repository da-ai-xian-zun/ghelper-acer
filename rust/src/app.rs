//! Application state and behavior on the UI thread: performance modes, the power-source rules, keyboard lighting,
//! screen refresh rate, hotkeys, and the hidden host window that receives system and hardware-thread messages.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicIsize, Ordering};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{RegisterPowerSettingNotification, UnregisterPowerSettingNotification, HPOWERNOTIFY, POWERBROADCAST_SETTING};
use windows::Win32::System::RemoteDesktop::{WTSRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION};
use windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetLastInputInfo, RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, LASTINPUTINFO, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN,
};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::hw::{self, Cmd};
use crate::power::{self, Source};
use crate::ui;
use crate::{config, curve, modes, screen, tray};

pub const WM_EXIT_REQUEST: u32 = WM_APP + 3;
const WM_SAVE_REQUEST: u32 = WM_APP + 4;

const T_SAVE: usize = 1;
const T_POWER: usize = 2;
const T_MODE: usize = 3;
const T_KB_IDLE: usize = 4;
const T_TRAY: usize = 5;
const T_RESUME: usize = 6;

const PBT_APMSUSPEND: usize = 0x4;
const PBT_APMRESUMESUSPEND: usize = 0x7;
const PBT_APMPOWERSTATUSCHANGE: usize = 0xA;
const PBT_APMRESUMEAUTOMATIC: usize = 0x12;
const PBT_POWERSETTINGCHANGE: usize = 0x8013;
const WTS_SESSION_LOGON: usize = 5;
const WTS_SESSION_UNLOCK: usize = 8;

/// State of the screen section, read when the main window is shown and after changes.
#[derive(Clone, Copy, Default)]
pub struct ScreenState {
    pub enabled: bool,
    pub auto: bool,
    pub frequency: i32,
    pub max: i32,
}

pub struct State {
    pub host: Cell<HWND>,
    pub main: Cell<Option<HWND>>,
    pub fans: Cell<Option<HWND>>,

    last_auto: Cell<u64>,
    last_online: Cell<bool>,
    // Set by plug and unplug events (and initially, for startup) until the source is evaluated
    source_pending: Cell<bool>,
    resumed: Cell<bool>,
    // Source the performance mode was last chosen for
    source: Cell<Source>,

    pub custom_fans: Cell<bool>,
    pub fans_result: RefCell<String>,
    pub hw_connected: Cell<bool>,
    backlight_active: Cell<bool>,
    pub screen: Cell<ScreenState>,
    pub startup: Cell<bool>,
    pub last_lost_focus: Cell<u64>,

    power_notify: Cell<Option<HPOWERNOTIFY>>,
    taskbar_created: Cell<u32>,
    hotkeys: RefCell<Hotkeys>,
    hw_thread: RefCell<Option<std::thread::JoinHandle<()>>>,
    cleaned: Cell<bool>,
}

thread_local! {
    static STATE: &'static State = Box::leak(Box::new(State {
        host: Cell::new(HWND::default()),
        main: Cell::new(None),
        fans: Cell::new(None),
        last_auto: Cell::new(0),
        last_online: Cell::new(power::online()),
        source_pending: Cell::new(true),
        resumed: Cell::new(false),
        source: Cell::new(Source::Battery),
        custom_fans: Cell::new(false),
        fans_result: RefCell::new(String::new()),
        hw_connected: Cell::new(true),
        backlight_active: Cell::new(true),
        screen: Cell::new(ScreenState::default()),
        startup: Cell::new(false),
        last_lost_focus: Cell::new(0),
        power_notify: Cell::new(None),
        taskbar_created: Cell::new(0),
        hotkeys: RefCell::new(Hotkeys::default()),
        hw_thread: RefCell::new(None),
        cleaned: Cell::new(false),
    }));
}

/// UI-thread state.
pub fn state() -> &'static State {
    STATE.with(|s| *s)
}

static HOST: AtomicIsize = AtomicIsize::new(0);

/// Called by config on any change; the host window writes the file 2 seconds after the last one.
pub fn schedule_save() {
    let host = HOST.load(Ordering::Relaxed);
    if host != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(host as *mut _)), WM_SAVE_REQUEST, WPARAM(0), LPARAM(0));
        }
    }
}

fn set_timer(id: usize, ms: u32) {
    unsafe {
        SetTimer(Some(state().host.get()), id, ms, None);
    }
}

fn kill_timer(id: usize) {
    unsafe {
        let _ = KillTimer(Some(state().host.get()), id);
    }
}

// ---------------------------------------------------------------------------
// Startup

pub fn start() -> bool {
    let s = state();
    let host = create_host();
    if host.0.is_null() {
        return false;
    }
    s.host.set(host);
    HOST.store(host.0 as isize, Ordering::Relaxed);
    ui::update_theme();

    crate::instance::listen(host);
    *s.hw_thread.borrow_mut() = Some(hw::start(host));
    #[cfg(feature = "cli")]
    crate::cli::start(host);

    s.taskbar_created.set(unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });
    unsafe {
        // The app runs elevated, so messages from Explorer (a lower integrity level) must be allowed explicitly
        for msg in [s.taskbar_created.get(), tray::WM_TRAY] {
            let _ = ChangeWindowMessageFilterEx(host, msg, MSGFLT_ALLOW, None);
        }
    }
    tray::add(host);
    // The shell may not be ready right after logon
    set_timer(T_TRAY, 5000);

    register_hotkeys();
    unsafe {
        s.power_notify.set(RegisterPowerSettingNotification(HANDLE(host.0), &GUID_CONSOLE_DISPLAY_STATE, DEVICE_NOTIFY_WINDOW_HANDLE).ok());
        let _ = WTSRegisterSessionNotification(host, NOTIFY_FOR_THIS_SESSION);
    }

    set_auto_modes(false, false);
    hw::send(Cmd::StartupCheck);

    // Started by hand rather than by the logon task (which starts in System32)
    let exe_dir = crate::util::exe_path().parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
    let cwd = std::env::current_dir().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
    if exe_dir.trim_end_matches('\\').eq_ignore_ascii_case(cwd.trim_end_matches('\\')) {
        ui::main_window::toggle(false, false);
    }
    true
}

fn create_host() -> HWND {
    unsafe {
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let class = w!("GHelperAcerHost");
        let wc = WNDCLASSEXW { cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(host_proc), hInstance: instance.into(), lpszClassName: class, ..Default::default() };
        RegisterClassExW(&wc);
        // A hidden top-level window, not message-only, so it gets broadcasts (power, display, theme, session end)
        CreateWindowExW(WS_EX_TOOLWINDOW, class, w!("G-Helper Acer"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance.into()), None).unwrap_or_default()
    }
}

// ---------------------------------------------------------------------------
// Power source and automatic modes

/// Applies the mode, keyboard lighting and refresh rate. The mode follows the power source only at startup and
/// on plug or unplug; otherwise the current mode, which may be a manual choice, is applied again.
pub fn set_auto_modes(power_changed: bool, wakeup: bool) {
    let s = state();
    let skip = if wakeup { 10_000 } else { 3000 };
    let now = crate::util::now_ms();
    // Plug and unplug are already debounced by the settle timer, so they are never skipped
    if !power_changed && s.last_auto.get() != 0 && now.saturating_sub(s.last_auto.get()) < skip {
        return;
    }
    s.last_auto.set(now);

    let online = power::online();
    let evaluate = power_changed || s.source_pending.get() || online != s.last_online.get();
    s.last_online.set(online);
    s.source_pending.set(false);
    if evaluate {
        s.source.set(power::read_source());
    }

    init_backlight_timer();

    if evaluate {
        // 性能 on an adequate charger, 节能 on a slow charger or battery
        let mode = if s.source.get() == Source::Adequate { 3 } else { 4 };
        set_performance_mode(mode, power_changed);
    } else {
        set_performance_mode(-1, false);
    }

    auto_keyboard();
    auto_screen(false);
}

fn schedule_power_check() {
    if config::is("disable_power_event") {
        return;
    }
    set_timer(T_POWER, config::get("charger_delay", -1).max(2000) as u32);
}

fn on_power_settled() {
    kill_timer(T_POWER);
    let s = state();
    let plugged = s.source_pending.get() || power::online() != s.last_online.get();
    let woke = s.resumed.replace(false);
    // Swapping chargers during sleep leaves the line status unchanged, so compare the source after a resume
    if !plugged && !(woke && power::read_source() != s.source.get()) {
        return;
    }
    set_auto_modes(true, false);
}

fn on_power_status(resume: bool) {
    let s = state();
    if resume {
        s.resumed.set(true);
    }
    let online = power::online();
    if online != s.last_online.get() {
        s.last_online.set(online);
        s.source_pending.set(true);
    }
    schedule_power_check();

    // The main window hides 平衡, 性能 and 极速 on battery
    if resume {
        set_timer(T_RESUME, 1000);
    } else {
        ui::main_window::update_layout();
    }
}

// ---------------------------------------------------------------------------
// Performance modes and fans

pub fn set_performance_mode(mode: i32, notify: bool) {
    let mut mode = if mode < 0 { modes::current() } else { mode };
    if !modes::exists(mode) {
        mode = 0;
    }
    modes::set_current(mode);
    state().custom_fans.set(false);

    hw::send(Cmd::Mode(mode));
    auto_fans();

    if notify {
        ui::toast::show(modes::name(mode));
    }
    power::set_power_mode(mode);

    ui::main_window::refresh();
    ui::fans::refresh();
}

/// Starts the fan curve controller with the current mode's curves when they are applied, and stops it otherwise.
pub fn auto_fans() {
    let s = state();
    s.custom_fans.set(false);
    let mut result = String::new();
    if config::is_mode("auto_apply") {
        if s.hw_connected.get() {
            let (cpu, gpu) = (config::fan_curve(false), config::fan_curve(true));
            if cpu.len() >= 16 && gpu.len() >= 16 {
                let mut c = [0u8; 16];
                let mut g = [0u8; 16];
                c.copy_from_slice(&cpu[..16]);
                g.copy_from_slice(&gpu[..16]);
                hw::send(Cmd::FansStart(c, g));
                s.custom_fans.set(true);
            } else {
                result = "未设置自定义风扇曲线".to_string();
            }
        } else {
            result = "此机型不支持自定义风扇曲线".to_string();
        }
    } else {
        hw::send(Cmd::FansStop);
    }
    *s.fans_result.borrow_mut() = result;
    ui::main_window::refresh();
    ui::fans::refresh_status();
}

/// Re-applies the current mode's thermal profile and Windows power mode (Fans window reset).
pub fn reset_performance_mode() {
    hw::send(Cmd::Mode(modes::current()));
    power::set_power_mode(modes::current());
}

/// Mode hotkey: shows the next mode at once and applies it when the key has not been pressed again for `mode_delay`.
fn cycle_performance_mode(back: bool) {
    set_timer(T_MODE, config::get("mode_delay", 1000).max(1) as u32);
    modes::set_current(modes::next(back));
    ui::toast::show(modes::name(modes::current()));
}

pub fn mode_label() -> String {
    format!("性能模式: {}{}", modes::name(modes::current()), if state().custom_fans.get() { "+" } else { "" })
}

// ---------------------------------------------------------------------------
// Keyboard lighting

pub const KB_MAX: i32 = 3;

pub fn keyboard_color() -> (u8, u8, u8) {
    // ARGB as the C# build stored it; unset (-1) is white
    let c = config::get("aura_color", -1) as u32;
    ((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

pub fn set_keyboard_color(rgb: (u8, u8, u8)) {
    let argb = 0xFF00_0000u32 | (rgb.0 as u32) << 16 | (rgb.1 as u32) << 8 | rgb.2 as u32;
    config::set("aura_color", argb as i32);
    apply_backlight(backlight(), false);
    ui::main_window::refresh();
}

/// Level 0-3 for the current power source. The keys are swapped by history: keyboard_brightness_ac is the battery level.
pub fn backlight() -> i32 {
    let key = if power::online() { "keyboard_brightness" } else { "keyboard_brightness_ac" };
    config::get(key, 1).clamp(0, KB_MAX)
}

fn store_backlight(level: i32) {
    let key = if power::online() { "keyboard_brightness" } else { "keyboard_brightness_ac" };
    config::set(key, level);
}

pub fn backlight_name(level: i32) -> &'static str {
    ["背光关闭", "低亮度", "中亮度", "高亮度"][level.clamp(0, KB_MAX) as usize]
}

/// Writes the saved color scaled to `level`; brightness is the color's intensity, 0 is off.
fn apply_backlight(level: i32, zones: bool) {
    let (r, g, b) = keyboard_color();
    let level = level.clamp(0, KB_MAX);
    let scale = |v: u8| (v as f64 * level as f64 / KB_MAX as f64).round() as u8;
    hw::send(Cmd::Keyboard { zones, rgb: (scale(r), scale(g), scale(b)) });
}

fn auto_keyboard() {
    if !config::is("skip_aura") {
        apply_backlight(backlight(), true);
        hw::send(Cmd::KeyboardTimeout(keyboard_idle_off()));
        state().backlight_active.set(true);
    }
}

fn idle_off_key() -> &'static str {
    if power::online() {
        "keyboard_ac_idle_off"
    } else {
        "keyboard_idle_off"
    }
}

/// Whether the firmware turns the backlight off after 30 seconds without a key press, for the current power
/// source: on battery by default, not on a charger.
pub fn keyboard_idle_off() -> bool {
    config::get(idle_off_key(), !power::online() as i32) == 1
}

/// Checkbox in the main window.
pub fn set_keyboard_idle_off(on: bool) {
    config::set(idle_off_key(), on as i32);
    hw::send(Cmd::KeyboardTimeout(on));
    ui::main_window::refresh();
}

/// Slider in the main window.
pub fn set_backlight_level(level: i32) {
    let level = level.clamp(0, KB_MAX);
    store_backlight(level);
    apply_backlight(level, false);
    ui::main_window::refresh();
}

/// Brightness hotkey.
fn step_backlight(delta: i32) {
    let level = (backlight() + delta).clamp(0, KB_MAX);
    set_backlight_level(level);
    ui::toast::show(&if level == 0 { backlight_name(0).to_string() } else { format!("背光 {}", backlight_name(level)) });
}

fn init_backlight_timer() {
    let online = power::online();
    let enabled = (config::get("keyboard_timeout", -1) > 0 && !online) || (config::get("keyboard_ac_timeout", -1) > 0 && online);
    if enabled {
        set_timer(T_KB_IDLE, config::get("keyboard_timeout_refresh", 1000).max(100) as u32);
    } else {
        kill_timer(T_KB_IDLE);
    }
}

/// Turns the backlight off after the configured idle time and back on at the next input.
fn on_backlight_idle() {
    if backlight() == 0 {
        return;
    }
    let mut info = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe {
        let _ = GetLastInputInfo(&mut info);
    }
    let idle = (crate::util::now_ms() as u32).wrapping_sub(info.dwTime) as u64 / 1000;
    let timeout = if power::online() { config::get("keyboard_ac_timeout", 0) } else { config::get("keyboard_timeout", 60) };
    if timeout <= 0 {
        return;
    }
    let s = state();
    if s.backlight_active.get() && idle > timeout as u64 {
        s.backlight_active.set(false);
        apply_backlight(0, false);
    }
    if !s.backlight_active.get() && idle < timeout as u64 {
        s.backlight_active.set(true);
        apply_backlight(backlight(), false);
    }
}

// ---------------------------------------------------------------------------
// Screen refresh rate

/// With `screen_auto` (or `force`): the highest rate when plugged in, `min_rate` on battery.
pub fn auto_screen(force: bool) {
    if force || config::is("screen_auto") {
        set_screen(if power::online() { screen::MAX_REFRESH } else { screen::min_rate() });
    }
}

pub fn set_screen(frequency: i32) {
    let laptop = screen::find_laptop_screen();
    let current = screen::refresh_rate(laptop.as_deref());
    if current < 0 {
        return;
    }
    let target = if frequency >= screen::MAX_REFRESH { screen::max_rate(laptop.as_deref()) } else { frequency };
    if target > 0 && target != current {
        screen::set_refresh_rate(laptop.as_deref(), target);
    }
    init_screen();
}

fn toggle_screen_rate() {
    config::set("screen_auto", 0);
    let laptop = screen::find_laptop_screen();
    let current = screen::refresh_rate(laptop.as_deref());
    if current < 0 {
        return;
    }
    let target = if current > screen::min_rate() { screen::min_rate() } else { screen::max_rate(laptop.as_deref()) };
    screen::set_refresh_rate(laptop.as_deref(), target);
    init_screen();
}

/// Reads the refresh rates for the main window.
pub fn init_screen() {
    let laptop = screen::find_laptop_screen();
    let frequency = screen::refresh_rate(laptop.as_deref());
    let mut max = screen::max_rate(laptop.as_deref());
    if max > 0 {
        config::set("max_frequency", max);
    } else {
        max = config::get("max_frequency", -1);
    }
    state().screen.set(ScreenState { enabled: frequency >= 0, auto: config::is("screen_auto"), frequency, max });
    ui::main_window::update_layout();
}

pub fn screen_button(button: i32) {
    match button {
        0 => {
            config::set("screen_auto", 1);
            auto_screen(false);
            init_screen();
        }
        1 => {
            config::set("screen_auto", 0);
            set_screen(screen::min_rate());
        }
        _ => {
            config::set("screen_auto", 0);
            set_screen(screen::MAX_REFRESH);
        }
    }
}

// ---------------------------------------------------------------------------
// Hotkeys

#[derive(Default)]
struct Hotkeys {
    modifier: u32,
    modifier_alt: u32,
    profile: u32,
    app: u32,
    profiles: [u32; 5],
    count: i32,
}

const VK_F13: u32 = 0x7C;
const VK_VOLUME_DOWN: u32 = 0xAE;
const VK_VOLUME_UP: u32 = 0xAF;

fn modifiers(key: &str, default: HOT_KEY_MODIFIERS) -> u32 {
    let Some(value) = config::get_string(key).filter(|v| !v.trim().is_empty()) else { return default.0 };
    let parts: Vec<String> = value.split('-').map(|p| p.trim().to_lowercase()).collect();
    let has = |n: &str| parts.iter().any(|p| p == n);
    let mut m = 0;
    if has("win") {
        m |= MOD_WIN.0;
    }
    if has("shift") {
        m |= MOD_SHIFT.0;
    }
    if has("control") {
        m |= MOD_CONTROL.0;
    }
    if has("alt") {
        m |= MOD_ALT.0;
    }
    m
}

/// Ctrl+Shift+F5 cycles modes (with Alt: backwards), Ctrl+Shift+F12 shows the window, Ctrl+Shift+Alt+F13 toggles
/// the refresh rate and F16-F20 pick a mode; Ctrl/Shift+Volume change screen and keyboard brightness.
/// Keys and modifiers can be changed in the config as in the C# build.
fn register_hotkeys() {
    let s = state();
    let host = s.host.get();
    let mut hk = s.hotkeys.borrow_mut();
    for id in 1..=hk.count {
        unsafe {
            let _ = UnregisterHotKey(Some(host), id);
        }
    }
    hk.count = 0;
    hk.modifier = modifiers("modifier_keybind", MOD_SHIFT | MOD_CONTROL);
    hk.modifier_alt = modifiers("modifier_keybind_alt", MOD_SHIFT | MOD_CONTROL | MOD_ALT);
    hk.profile = config::get("keybind_profile", 0x74) as u32;
    hk.app = config::get("keybind_app", 0x7B) as u32;
    let defaults = [0x80, 0x81, 0x7F, 0x82, 0x83];
    for (i, d) in defaults.iter().enumerate() {
        hk.profiles[i] = config::get(&format!("keybind_profile_{i}"), *d) as u32;
    }

    let mut keys: Vec<(u32, u32)> = Vec::new();
    if hk.profile != 0 {
        keys.push((hk.modifier, hk.profile));
        keys.push((hk.modifier_alt, hk.profile));
    }
    if hk.app != 0 {
        keys.push((hk.modifier, hk.app));
    }
    if !config::is("skip_hotkeys") {
        keys.push((hk.modifier_alt, VK_F13));
        for p in hk.profiles {
            keys.push((hk.modifier_alt, p));
        }
        for vk in [VK_VOLUME_DOWN, VK_VOLUME_UP] {
            keys.push((MOD_CONTROL.0, vk));
            keys.push((MOD_SHIFT.0, vk));
        }
    }
    for (m, vk) in keys {
        hk.count += 1;
        // A combination another app already registered is skipped
        unsafe {
            let _ = RegisterHotKey(Some(host), hk.count, HOT_KEY_MODIFIERS(m), vk);
        }
    }
}

fn on_hotkey(lparam: LPARAM) {
    let m = (lparam.0 & 0xFFFF) as u32;
    let key = ((lparam.0 >> 16) & 0xFFFF) as u32;
    let (modifier, modifier_alt, profile, app, profiles) = {
        let hk = state().hotkeys.borrow();
        (hk.modifier, hk.modifier_alt, hk.profile, hk.app, hk.profiles)
    };
    if m == modifier {
        if key == profile {
            cycle_performance_mode(false);
        }
        if key == app {
            ui::main_window::toggle(true, false);
        }
    }
    if m == modifier_alt {
        if key == profile {
            cycle_performance_mode(true);
        }
        for (mode, p) in profiles.iter().enumerate() {
            if key == *p {
                set_performance_mode(mode as i32, true);
            }
        }
        if key == VK_F13 {
            toggle_screen_rate();
        }
    }
    if m == MOD_CONTROL.0 && (key == VK_VOLUME_DOWN || key == VK_VOLUME_UP) {
        let step = config::get("brightness_step", 10);
        hw::send(Cmd::ScreenBrightness(if key == VK_VOLUME_UP { step } else { -step }));
    }
    if m == MOD_SHIFT.0 && (key == VK_VOLUME_DOWN || key == VK_VOLUME_UP) {
        step_backlight(if key == VK_VOLUME_UP { 1 } else { -1 });
    }
}

// ---------------------------------------------------------------------------
// Exit

/// Runs once on any orderly exit: hands the fans back to the EC, writes the config and removes the tray icon.
pub fn cleanup() {
    let s = state();
    if s.cleaned.replace(true) {
        return;
    }
    hw::send(Cmd::Quit);
    if let Some(thread) = s.hw_thread.borrow_mut().take() {
        let start = std::time::Instant::now();
        while !thread.is_finished() && start.elapsed() < std::time::Duration::from_secs(5) {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
    config::flush();
    tray::remove(s.host.get());
    if let Some(n) = s.power_notify.take() {
        unsafe {
            let _ = UnregisterPowerSettingNotification(n);
        }
    }
}

pub fn quit() {
    ui::main_window::hide();
    cleanup();
    unsafe {
        PostQuitMessage(0);
    }
}

// ---------------------------------------------------------------------------
// Host window

unsafe extern "system" fn host_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let s = state();
    match msg {
        tray::WM_TRAY => {
            let event = (lparam.0 & 0xFFFF) as u32;
            if event == WM_LBUTTONUP || event == WM_RBUTTONUP {
                ui::main_window::toggle(true, true);
            }
            LRESULT(0)
        }
        hw::WM_HW => {
            match wparam.0 {
                hw::HW_CONNECTED => {
                    let connected = lparam.0 != 0;
                    if s.hw_connected.replace(connected) != connected {
                        auto_fans();
                    }
                }
                hw::HW_BRIGHTNESS => ui::toast::show(&format!("屏幕亮度 {}%", lparam.0)),
                hw::HW_STARTUP => {
                    s.startup.set(lparam.0 != 0);
                    ui::main_window::refresh();
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_SAVE_REQUEST => {
            set_timer(T_SAVE, 2000);
            LRESULT(0)
        }
        WM_TIMER => {
            match wparam.0 {
                T_SAVE => {
                    kill_timer(T_SAVE);
                    config::flush();
                }
                T_POWER => on_power_settled(),
                T_MODE => {
                    kill_timer(T_MODE);
                    set_performance_mode(-1, false);
                }
                T_KB_IDLE => on_backlight_idle(),
                T_TRAY => {
                    kill_timer(T_TRAY);
                    tray::readd(hwnd);
                }
                T_RESUME => {
                    kill_timer(T_RESUME);
                    ui::main_window::update_layout();
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            on_hotkey(lparam);
            LRESULT(0)
        }
        WM_POWERBROADCAST => {
            match wparam.0 {
                PBT_APMSUSPEND => {}
                PBT_APMRESUMESUSPEND | PBT_APMRESUMEAUTOMATIC => on_power_status(true),
                PBT_APMPOWERSTATUSCHANGE => on_power_status(false),
                PBT_POWERSETTINGCHANGE => {
                    let setting = unsafe { &*(lparam.0 as *const POWERBROADCAST_SETTING) };
                    if setting.PowerSetting == GUID_CONSOLE_DISPLAY_STATE && setting.DataLength >= 1 {
                        // 0 off, 1 on, 2 dimmed
                        match setting.Data[0] {
                            0 => apply_backlight(0, false),
                            1 => set_auto_modes(false, true),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
            LRESULT(1)
        }
        WM_WTSSESSION_CHANGE => {
            if wparam.0 == WTS_SESSION_LOGON || wparam.0 == WTS_SESSION_UNLOCK {
                auto_screen(false);
            }
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            if config::is("screen_force") {
                auto_screen(true);
            } else if s.main.get().is_some() {
                init_screen();
            }
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            let area = if lparam.0 != 0 { unsafe { PCWSTR(lparam.0 as *const u16).to_string().unwrap_or_default() } } else { String::new() };
            if area == "ImmersiveColorSet" && ui::update_theme() {
                ui::main_window::theme_changed();
                ui::fans::theme_changed();
            }
            LRESULT(0)
        }
        WM_QUERYENDSESSION => LRESULT(1),
        WM_ENDSESSION => {
            if wparam.0 != 0 {
                cleanup();
            }
            LRESULT(0)
        }
        WM_EXIT_REQUEST => {
            quit();
            LRESULT(0)
        }
        #[cfg(feature = "cli")]
        crate::cli::WM_CLI => {
            crate::cli::execute();
            LRESULT(0)
        }
        _ if msg != 0 && msg == s.taskbar_created.get() => {
            tray::add(hwnd);
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Current curve of the Fans window: the saved one, or the built-in one for the mode.
pub fn fan_curve_for_ui(gpu: bool, reset: bool) -> curve::Curve {
    curve::load(&config::fan_curve(gpu), modes::current(), gpu, reset)
}
