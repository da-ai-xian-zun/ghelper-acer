//! ghacer: command line control of a running GHelperAcer.exe built with the `cli` feature.
//! Sends one command through the app's named pipe and prints the reply; the app does the work.

use std::io::{Read, Write};
use std::process::ExitCode;
use std::time::{Duration, Instant};

const PIPE: &str = r"\\.\pipe\GHelperAcer";
const ERROR_PIPE_BUSY: i32 = 231;

const HELP: &str = "\
Controls a running GHelperAcer.exe built with the cli feature. Run it from an administrator terminal.

  ghacer status                 mode, fans, power source, keyboard, screen, startup and temperatures
  ghacer mode [MODE]            show or set the performance mode: 0 balanced, 1 turbo, 2 quiet,
                                3 performance, 4 eco, or next / prev in the hotkey order
  ghacer fans [on|off]          show the current mode's fan curves, or apply them (on) or not (off)
  ghacer kb [0-3]               show or set the keyboard backlight level (0 is off)
  ghacer kb color RRGGBB        set the keyboard color, such as ff0000
  ghacer kb timeout [on|off]    show or set whether the backlight goes off after 30 s idle (per power source)
  ghacer screen [auto|min|max]  show or set the refresh rate
  ghacer startup [on|off]       show or set run at logon
  ghacer window show|hide       show or hide the main window
  ghacer quit                   exit the app; the fans go back to automatic
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || matches!(args[0].as_str(), "help" | "-h" | "--help" | "/?") {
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
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn open() -> Result<std::fs::File, String> {
    let start = Instant::now();
    loop {
        match std::fs::OpenOptions::new().read(true).write(true).open(PIPE) {
            Ok(pipe) => return Ok(pipe),
            // Another command is being answered
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) && start.elapsed() < Duration::from_secs(10) => {
                std::thread::sleep(Duration::from_millis(50))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err("GHelperAcer is not running, or was built without the cli feature".to_string())
            }
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                return Err("access denied; run this from an administrator terminal".to_string())
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// Sends one command line; the reply ends with a NUL.
fn send(line: &str) -> Result<String, String> {
    let mut pipe = open()?;
    pipe.write_all(format!("{line}\n").as_bytes()).map_err(|e| e.to_string())?;

    // Read on another thread, so an app that stopped answering can't keep this waiting
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut reply = Vec::new();
        let mut buf = [0u8; 1024];
        while !reply.contains(&0) {
            match pipe.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => reply.extend_from_slice(&buf[..n]),
            }
        }
        let _ = tx.send(reply);
    });
    let reply = rx.recv_timeout(Duration::from_secs(30)).map_err(|_| "GHelperAcer did not answer".to_string())?;
    let end = reply.iter().position(|&b| b == 0).ok_or("the reply was cut off; GHelperAcer may have exited")?;
    Ok(String::from_utf8_lossy(&reply[..end]).into_owned())
}
