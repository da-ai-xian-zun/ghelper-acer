//! Commands from ghacer (and through it the Plasma widget and keyboard shortcuts), the Linux counterpart of
//! ../src/cli.rs with the same words and replies. A command does what the matching control does and saves the
//! same settings. Replies are ASCII; `json` and `wait` give the widget its state as one JSON object.

use crate::app::{self, App, Request, Signal, KB_MAX};
use crate::power::{self, Source};
use crate::{config, curve, json, modes};

// Mode names on the command line and in replies; the Chinese ones are accepted too
const MODE_NAMES: [&str; 5] = ["balanced", "turbo", "quiet", "performance", "eco"];

pub fn handle(app: &mut App, req: Request) {
    let line = req.line.to_lowercase();
    let args: Vec<&str> = line.split_whitespace().collect();
    match args.as_slice() {
        // Answered when the state moves past `seq`, or after 50 seconds
        ["wait", seq] if seq.parse::<u64>().ok() == Some(app.seq) => app.add_waiter(req.reply),
        ["wait", _] | ["json"] => {
            let body = state_json(app, matches!(args.as_slice(), ["json"]));
            let _ = req.reply.send(with_seq(app.seq, &body));
        }
        _ => {
            let reply = run(app, &args).unwrap_or_else(|e| format!("error: {e}\n"));
            let _ = req.reply.send(reply);
        }
    }
}

fn run(app: &mut App, args: &[&str]) -> Result<String, String> {
    match args {
        ["status"] => Ok(status(app)),
        ["mode"] => Ok(mode_line()),
        ["mode", arg] => {
            let mode = parse_mode(arg)?;
            app.set_performance_mode(mode, false);
            Ok(mode_line() + &fans_line(app))
        }
        ["fans"] => Ok(fans_line(app) + &curve_lines()),
        ["fans", arg @ ("on" | "off")] => {
            let on = *arg == "on";
            if on {
                // As opening the Fans page does: saves the built-in curves of a mode that has none yet
                for gpu in [false, true] {
                    config::set_fan_curve(gpu, &app::fan_curve_for_ui(gpu, false));
                }
            }
            // The Fans page's apply checkbox
            config::set_mode("auto_apply", on as i32);
            app.set_performance_mode(-1, false);
            Ok(fans_line(app) + &curve_lines())
        }
        ["fans", "set", cpu, gpu] => {
            // A point dragged on the Fans page: both curves are saved and applied when the checkbox is on
            let parse = |s: &str| {
                let c = curve::from_string(s);
                (c.len() == 16).then(|| {
                    let mut curve = [0u8; 16];
                    curve.copy_from_slice(&c);
                    curve
                })
            };
            let (Some(cpu), Some(gpu)) = (parse(cpu), parse(gpu)) else {
                return Err("bad curve; use 16 hex bytes like 1E-32-3C-40-48-50-5A-64-00-08-11-16-22-29-30-45".to_string());
            };
            config::set_fan_curve(false, &cpu);
            config::set_fan_curve(true, &gpu);
            app.auto_fans();
            Ok(fans_line(app) + &curve_lines())
        }
        ["fans", "reset"] => {
            // The Fans page's factory defaults button
            for gpu in [false, true] {
                config::set_fan_curve(gpu, &app::fan_curve_for_ui(gpu, true));
            }
            config::set_mode("auto_apply", 0);
            app.reset_performance_mode();
            // Curves are no longer applied, so the fans go back to firmware control
            app.auto_fans();
            Ok(fans_line(app) + &curve_lines())
        }
        ["kb"] => Ok(keyboard_line(app)),
        ["kb", "color"] => Err("missing color; use kb color RRGGBB".to_string()),
        ["kb", "color", hex] => {
            let rgb = parse_color(hex).ok_or_else(|| format!("bad color '{hex}'; use RRGGBB, such as ff0000"))?;
            app.set_keyboard_color(rgb);
            Ok(keyboard_line(app))
        }
        ["kb", "timeout"] => Ok(keyboard_line(app)),
        ["kb", "timeout", arg @ ("on" | "off")] => {
            // The backlight timeout checkbox, for the current power source
            app.set_keyboard_idle_off(*arg == "on");
            Ok(keyboard_line(app))
        }
        ["kb", level] => {
            let level = level.parse::<i32>().ok().filter(|l| (0..=KB_MAX).contains(l)).ok_or_else(|| format!("bad level '{level}'; use 0-{KB_MAX}"))?;
            app.set_backlight_level(level);
            Ok(keyboard_line(app))
        }
        ["screen"] => Ok(screen_line()),
        ["screen", arg @ ("auto" | "min" | "max" | "toggle")] => {
            // The widget changes the refresh rate; auto follows the power source
            config::set("screen_auto", (*arg == "auto") as i32);
            let kind = match *arg {
                "auto" => "auto",
                "min" => "min",
                "max" => "max",
                _ => "toggle",
            };
            app.signal(|a| &mut a.screen, kind, 0);
            Ok(screen_line())
        }
        ["startup"] => Ok(startup_line(app)),
        ["startup", arg @ ("on" | "off")] => {
            app.set_startup(*arg == "on");
            Ok(startup_line(app))
        }
        ["window", arg @ ("show" | "hide" | "toggle")] => {
            let kind = match *arg {
                "show" => "show",
                "hide" => "hide",
                _ => "toggle",
            };
            app.signal(|a| &mut a.window, kind, 0);
            Ok(String::new())
        }
        ["key", rest @ ..] => hotkey(app, rest),
        ["quit"] => {
            app.quit = true;
            Ok("exiting; the fans go back to automatic\n".to_string())
        }
        _ => Err("unknown command; run 'ghacer help'".to_string()),
    }
}

/// The Windows build's hotkeys, bound to `ghacer key ...` in the KDE shortcut settings. Like there, they show a notice.
fn hotkey(app: &mut App, args: &[&str]) -> Result<String, String> {
    match args {
        ["mode-next"] => app.cycle_performance_mode(false),
        ["mode-prev"] => app.cycle_performance_mode(true),
        ["mode", arg] => {
            let mode = parse_mode(arg)?;
            app.set_performance_mode(mode, true);
        }
        ["kb-up"] => app.step_backlight(1),
        ["kb-down"] => app.step_backlight(-1),
        ["screen-toggle"] => {
            config::set("screen_auto", 0);
            app.signal(|a| &mut a.screen, "toggle", 0);
        }
        ["window"] => app.signal(|a| &mut a.window, "toggle", 0),
        _ => return Err("unknown key; use mode-next, mode-prev, mode N, kb-up, kb-down, screen-toggle or window".to_string()),
    }
    Ok(String::new())
}

fn parse_mode(arg: &str) -> Result<i32, String> {
    match arg {
        "next" => Some(modes::next(false)),
        "prev" => Some(modes::next(true)),
        _ => (0..5).find(|&m| arg == m.to_string() || arg == MODE_NAMES[m as usize] || arg == modes::name(m)),
    }
    .ok_or_else(|| format!("unknown mode '{arg}'; use 0-4, {}, next or prev", MODE_NAMES.join(", ")))
}

fn parse_color(hex: &str) -> Option<(u8, u8, u8)> {
    let hex = hex.trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(hex, 16).ok()?;
    Some(((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

fn on_off(on: bool) -> &'static str {
    if on {
        "on"
    } else {
        "off"
    }
}

fn mode_line() -> String {
    let mode = modes::current();
    format!("mode: {mode} {}\n", MODE_NAMES[mode as usize])
}

fn fans_line(app: &App) -> String {
    let state = if app.custom_fans {
        "fan curve applied"
    } else if !config::is_mode("auto_apply") {
        "automatic"
    } else if app.fans_result == "unsupported" {
        "automatic (fan curve on, but the ghelper_acer module is not loaded)"
    } else {
        "automatic (fan curve on, but not set)"
    };
    format!("fans: {state}\n")
}

/// The current mode's curves as the Fans page shows them.
fn curve_lines() -> String {
    let text = |gpu: bool| {
        let c = app::fan_curve_for_ui(gpu, false);
        // Eight temperatures, then the eight speeds
        (0..8).map(|i| format!("{}C {}%", c[i], c[i + 8])).collect::<Vec<_>>().join(", ")
    };
    format!("cpu curve: {}\ngpu curve: {}\n", text(false), text(true))
}

fn source_name() -> &'static str {
    match power::read_source() {
        Source::Adequate => "charger",
        Source::Slow => "slow charger",
        Source::Battery => "battery",
    }
}

fn keyboard_line(app: &App) -> String {
    let (r, g, b) = app.keyboard_color();
    format!("keyboard: level {} of {KB_MAX}, color {r:02X}{g:02X}{b:02X}, off after 30 s idle: {}\n", app.backlight(), on_off(app.keyboard_idle_off()))
}

fn screen_line() -> String {
    format!("screen: auto {}, min {} Hz (the Plasma widget sets the refresh rate)\n", on_off(config::is("screen_auto")), config::get("min_rate", 60))
}

fn startup_line(app: &App) -> String {
    format!("startup: {}\n", on_off(app.startup))
}

/// power-profiles-daemon (KDE's power profile switch) also writes the platform profile and the CPU energy
/// preference. systemd keeps this file for each running unit, so no process is started to ask.
fn power_profiles_daemon() -> bool {
    crate::util::sys("/run/systemd/units/invocation:power-profiles-daemon.service").exists()
}

fn status(app: &mut App) -> String {
    let mut text = mode_line() + &fans_line(app) + &format!("power: {}\n", source_name()) + &keyboard_line(app) + &screen_line() + &startup_line(app);
    text += &format!("kernel module: ghelper_acer {}\n", if app.hw.loaded() { "loaded" } else { "not loaded" });
    text += &format!("platform profile (amd_pmf): {}\n", app.hw.platform_profile().unwrap_or_else(|| "n/a".to_string()));
    let temp = |t: Option<f64>| t.map(|t| format!("{t} C")).unwrap_or_else(|| "n/a".to_string());
    text += &format!("temperature: cpu {}, gpu {}\n", temp(app.hw.temperature(false)), temp(app.hw.temperature(true)));
    if app.fans.running {
        let speed = |p: i32| if p == 0 { "auto".to_string() } else { format!("{p}%") };
        text += &if app.fans.last_cpu < 0 {
            "fan speed: starting\n".to_string()
        } else {
            format!("fan speed: cpu {}, gpu {}\n", speed(app.fans.last_cpu), speed(app.fans.last_gpu))
        };
    }
    if power_profiles_daemon() {
        text += "power-profiles-daemon: running; it also sets the platform profile and CPU energy preference (sudo systemctl mask --now power-profiles-daemon)\n";
    }
    text
}

// ---------------------------------------------------------------------------
// JSON for the widget

struct Obj(Vec<String>);

impl Obj {
    fn raw(&mut self, key: &str, value: impl std::fmt::Display) {
        self.0.push(format!("{}:{value}", json::escape(key)));
    }

    fn str(&mut self, key: &str, value: &str) {
        self.raw(key, json::escape(value));
    }

    fn signal(&mut self, key: &str, s: &Signal) {
        self.raw(key, format!("{{\"seq\":{},\"kind\":{},\"value\":{}}}", s.seq, json::escape(s.kind), s.value));
    }
}

fn curve_json(c: &curve::Curve) -> String {
    format!("[{}]", c.iter().map(|b| b.to_string()).collect::<Vec<_>>().join(","))
}

/// The widget's view, without braces or `seq`; `readings` adds the temperatures, which change on their own and
/// so are left out of the change check.
pub fn state_json(app: &mut App, readings: bool) -> String {
    let mut o = Obj(Vec::new());
    o.raw("mode", modes::current());
    o.raw("online", app.online());
    o.raw("custom_fans", app.custom_fans);
    o.raw("auto_apply", config::is_mode("auto_apply"));
    o.str("fans_result", app.fans_result);
    o.raw("cpu_curve", curve_json(&app::fan_curve_for_ui(false, false)));
    o.raw("gpu_curve", curve_json(&app::fan_curve_for_ui(true, false)));
    o.raw("kb_level", app.backlight());
    let (r, g, b) = app.keyboard_color();
    o.str("kb_color", &format!("#{r:02x}{g:02x}{b:02x}"));
    o.raw("kb_timeout", app.keyboard_idle_off());
    o.raw("hardware", app.hw.loaded());
    o.raw("screen_auto", config::is("screen_auto"));
    o.raw("min_rate", config::get("min_rate", 60));
    o.raw("startup", app.startup);
    o.raw("osd", !config::is("disable_osd"));
    o.raw("power_profiles_daemon", power_profiles_daemon());
    let (notice, screen, window) = (app.notice, app.screen, app.window);
    o.signal("notice", &notice);
    o.signal("screen", &screen);
    o.signal("window", &window);
    if readings {
        let temp = |t: Option<f64>| t.map(|t| t.to_string()).unwrap_or_else(|| "null".to_string());
        o.raw("cpu_temp", temp(app.hw.temperature(false)));
        o.raw("gpu_temp", temp(app.hw.temperature(true)));
    }
    o.0.join(",")
}

pub fn with_seq(seq: u64, body: &str) -> String {
    format!("{{\"seq\":{seq},{body}}}\n")
}
