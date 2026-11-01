//! ghacer: command line control of the ghelper-acer service, also used by the Plasma widget and the keyboard
//! shortcuts. Sends one command through the service's socket and prints the reply; the service does the work.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::process::ExitCode;
use std::time::Duration;

const SOCKET: &str = "/run/ghelper-acer/socket";
// Exit codes the widget tells apart: the service is not running, or this login may not use it (the user is not in
// the ghelper-acer group, or was added after logging in)
const NOT_RUNNING: u8 = 2;
const DENIED: u8 = 3;

const HELP: &str = "\
Controls the ghelper-acer service. Your user must be in the ghelper-acer group (the install script adds it).

  ghacer status                 mode, fans, power source, keyboard, screen, startup and temperatures
  ghacer mode [MODE]            show or set the performance mode: 0 balanced, 1 turbo, 2 quiet,
                                3 performance, 4 eco, or next / prev in the hotkey order
  ghacer fans [on|off]          show the current mode's fan curves, or apply them (on) or not (off)
  ghacer fans set CPU GPU       save and apply both curves, such as 1E-32-3C-40-48-50-5A-64-00-08-11-16-22-29-30-45
  ghacer fans reset             the Fans page's factory defaults
  ghacer kb [0-3]               show or set the keyboard backlight level (0 is off)
  ghacer kb color RRGGBB        set the keyboard color, such as ff0000
  ghacer kb timeout [on|off]    show or set whether the backlight goes off after 30 s idle (per power source)
  ghacer screen [auto|min|max]  show or set the refresh rate (the Plasma widget applies it)
  ghacer startup [on|off]       show or set whether the service starts at boot
  ghacer window show|hide       show or hide the widget's popup
  ghacer key ACTION             what the Windows hotkeys do, with a notice: mode-next, mode-prev, mode N,
                                kb-up, kb-down, screen-toggle, window
  ghacer quit                   stop the service; the fans go back to automatic
  ghacer json | wait SEQ        the state as JSON, at once or when it changes (for the widget)
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || matches!(args[0].as_str(), "help" | "-h" | "--help") {
        print!("{HELP}");
        return ExitCode::SUCCESS;
    }
    match send(&args.join(" ")) {
        Ok(reply) if reply.starts_with("error: ") => {
            eprint!("{reply}");
            ExitCode::FAILURE
        }
        Ok(reply) => {
            print!("{reply}");
            ExitCode::SUCCESS
        }
        Err((code, e)) => {
            eprintln!("error: {e}");
            ExitCode::from(code)
        }
    }
}

/// Sends one command line; the reply ends with a NUL. An error comes with the exit code.
fn send(line: &str) -> Result<String, (u8, String)> {
    let path = format!("{}{SOCKET}", std::env::var("GHELPER_ROOT").unwrap_or_default());
    let mut stream = UnixStream::connect(&path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused => {
            (NOT_RUNNING, "the ghelper-acer service is not running (systemctl start ghelper-acer)".to_string())
        }
        std::io::ErrorKind::PermissionDenied => {
            (DENIED, "permission denied; add your user to the ghelper-acer group and log in again".to_string())
        }
        _ => (1, e.to_string()),
    })?;
    let fail = |e: std::io::Error| (1, e.to_string());
    stream.write_all(format!("{line}\n").as_bytes()).map_err(fail)?;
    // `wait` may take 50 seconds; anything else is answered at once
    let _ = stream.set_read_timeout(Some(Duration::from_secs(75)));
    let mut reply = Vec::new();
    let mut buf = [0u8; 4096];
    while !reply.contains(&0) {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => reply.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut => {
                return Err((1, "the ghelper-acer service did not answer".to_string()))
            }
            Err(e) => return Err(fail(e)),
        }
    }
    let end = reply.iter().position(|&b| b == 0).ok_or((1, "the reply was cut off; the service may have stopped".to_string()))?;
    Ok(String::from_utf8_lossy(&reply[..end]).into_owned())
}
