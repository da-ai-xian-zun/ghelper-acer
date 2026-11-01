//! %APPDATA%\GHelperAcer\config.json, shared with the C# build: the same keys and value formats.
//! Changes are written 2 seconds after the last one (and on exit); unchanged values are not rewritten.

use std::path::PathBuf;
use std::sync::Mutex;

use crate::json::{self, Value};

struct Config {
    path: PathBuf,
    entries: Vec<(String, Value)>,
    dirty: bool,
    // False when the file exists but could not be read, so it is never overwritten
    writable: bool,
}

static CONFIG: Mutex<Option<Config>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Config) -> R) -> R {
    let mut guard = CONFIG.lock().unwrap_or_else(|e| e.into_inner());
    let config = guard.get_or_insert_with(load);
    f(config)
}

fn load() -> Config {
    let dir = crate::util::app_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("config.json");

    let loaded = match std::fs::read(&path) {
        Ok(bytes) => json::parse(&String::from_utf8_lossy(&bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        // Present but unreadable right now: run on defaults without overwriting it
        Err(_) => return Config { path, entries: Vec::new(), dirty: false, writable: false },
    };
    match loaded {
        Some(entries) => Config { path, entries, dirty: false, writable: true },
        None => {
            // A missing file, or one that is not a JSON object, starts from defaults, as in the C# build
            let config = Config { path, entries: vec![("performance_mode".to_string(), Value::int(0))], dirty: false, writable: true };
            let _ = write_atomic(&config.path, &json::write(&config.entries));
            config
        }
    }
}

fn write_atomic(path: &PathBuf, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = path.with_extension("json.tmp");
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
    }
    // Replaces the old file in one step
    std::fs::rename(&tmp, path)
}

pub fn get(name: &str, empty: i32) -> i32 {
    with(|c| c.entries.iter().find(|(k, _)| k == name).and_then(|(_, v)| json::parse_int(&v.text)).unwrap_or(empty))
}

/// Values that are not set count as -1, so only an explicit 1 is true.
pub fn is(name: &str) -> bool {
    get(name, -1) == 1
}

pub fn get_string(name: &str) -> Option<String> {
    with(|c| c.entries.iter().find(|(k, _)| k == name).map(|(_, v)| v.text.clone()))
}

fn set_value(name: &str, value: Value) {
    let changed = with(|c| {
        match c.entries.iter_mut().find(|(k, _)| k == name) {
            Some((_, old)) if old.text == value.text => return false,
            Some((_, old)) => *old = value,
            None => c.entries.push((name.to_string(), value)),
        }
        c.dirty = true;
        true
    });
    if changed {
        crate::app::schedule_save();
    }
}

pub fn set(name: &str, value: i32) {
    set_value(name, Value::int(value));
}

pub fn set_string(name: &str, value: &str) {
    set_value(name, Value::string(value));
}

/// Writes pending changes now.
pub fn flush() {
    let pending = with(|c| {
        if !c.dirty || !c.writable {
            return None;
        }
        c.dirty = false;
        Some((c.path.clone(), json::write(&c.entries)))
    });
    if let Some((path, text)) = pending {
        let _ = write_atomic(&path, &text);
    }
}

// Settings stored per performance mode, with the mode number as a suffix

pub fn mode_key(name: &str) -> String {
    format!("{}_{}", name, crate::modes::current())
}

pub fn is_mode(name: &str) -> bool {
    is(&mode_key(name))
}

pub fn set_mode(name: &str, value: i32) {
    set(&mode_key(name), value);
}

pub fn fan_key(gpu: bool) -> String {
    mode_key(if gpu { "fan_profile_gpu" } else { "fan_profile_cpu" })
}

pub fn fan_curve(gpu: bool) -> Vec<u8> {
    get_string(&fan_key(gpu)).map(|s| crate::curve::from_string(&s)).unwrap_or_default()
}

pub fn set_fan_curve(gpu: bool, curve: &crate::curve::Curve) {
    set_string(&fan_key(gpu), &crate::curve::to_string(curve));
}
