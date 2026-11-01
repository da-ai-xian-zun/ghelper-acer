//! The command socket, /run/ghelper-acer/socket: root and members of the `ghelper-acer` group may connect
//! (the install script adds the desktop user). Each connection carries one command line and gets one reply
//! ended by a NUL, as on Windows; a thread per connection waits while the main thread answers.

use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::mpsc::{channel, Sender};
use std::time::Duration;

use crate::app::Request;
use crate::util::sys;

pub const SOCKET: &str = "/run/ghelper-acer/socket";
const GROUP: &str = "ghelper-acer";

/// Group id of `name`, from /etc/group.
fn group_id(name: &str) -> Option<u32> {
    let text = std::fs::read_to_string("/etc/group").ok()?;
    text.lines().find_map(|line| {
        let mut fields = line.split(':');
        (fields.next()? == name).then(|| fields.nth(1)?.parse().ok())?
    })
}

pub fn start(tx: Sender<Request>) -> Result<(), String> {
    let path = sys(SOCKET);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // A socket that still answers belongs to a running service
    if UnixStream::connect(&path).is_ok() {
        return Err("another ghelper-acerd is running".to_string());
    }
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o660));
    if let Some(gid) = group_id(GROUP) {
        let _ = std::os::unix::fs::chown(&path, None, Some(gid));
    }

    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let tx = tx.clone();
            std::thread::spawn(move || serve(stream, tx));
        }
    });
    Ok(())
}

fn serve(mut stream: UnixStream, tx: Sender<Request>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut data = Vec::new();
    let mut buf = [0u8; 256];
    while !data.contains(&b'\n') && data.len() < 1024 {
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => data.extend_from_slice(&buf[..n]),
        }
    }
    let line = String::from_utf8_lossy(&data).lines().next().unwrap_or("").trim().to_string();
    if line.is_empty() {
        return;
    }
    let (reply_tx, reply_rx) = channel();
    if tx.send(Request { line, reply: reply_tx }).is_err() {
        return;
    }
    // `wait` is answered within 50 seconds
    let reply = reply_rx.recv_timeout(Duration::from_secs(70)).unwrap_or_else(|_| "error: the service did not answer\n".to_string());
    let _ = stream.write_all(reply.as_bytes());
    let _ = stream.write_all(b"\0");
}
