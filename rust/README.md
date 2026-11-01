# G-Helper Acer (Rust)

A rewrite of the C# app in the repository root, with the same features and the same `%APPDATA%\GHelperAcer\config.json`. It builds to a single `GHelperAcer.exe` of about 0.6 MB that needs no runtime and unpacks nothing.

## Build

On Windows, install Rust with [rustup](https://rustup.rs) (the default MSVC toolchain; rustup offers to install the Visual Studio Build Tools it needs), then:

```powershell
cd rust
cargo build --release
```

The exe is `rust\target\release\GHelperAcer.exe`. The C runtime is linked statically (`.cargo/config.toml`), so it runs on any Windows 10 or 11 x64 without redistributables. It requests administrator rights, like the C# build.

From Linux, cross-compile with MinGW:

```bash
rustup target add x86_64-pc-windows-gnu
sudo apt install mingw-w64
cargo build --release --target x86_64-pc-windows-gnu
```

Optional features, never for a build that is handed out:

- `trace`: records every Acer WMI call (method, input, result) in `%APPDATA%\GHelperAcer\trace.log`, for checking a build on the device.
- `wine`: skips the Windows power mode calls that Wine lacks, to try the UI under Wine.
- `cli`: lets a command line control the running app (below).

## Command line (`cli` feature)

`cargo build --release --features cli` builds the app with a named pipe for commands (`\\.\pipe\GHelperAcer`) and a second exe, `ghacer.exe`, that sends them. Normal builds contain neither. The pipe only accepts elevated administrators, as the app itself runs elevated, so run `ghacer` from an administrator terminal.

```text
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
```

Each command does what the matching control in the window does, and saves the same settings. It returns once the hardware thread has made the calls the command queued (check their results with the `trace` feature); the exit code is 1 after an error. `status` also reads both temperatures and, while a fan curve is applied, the speeds the controller last set. Replies are in English ASCII, so PowerShell and other shells show them correctly whatever their code page.

## Tests

`json.rs` (config file) and `curve.rs` (fan curves) are plain Rust with unit tests, built on their own so they run on Windows or Linux:

```bash
rustc --edition 2021 --test src/json.rs --out-dir target/tests && target/tests/json
rustc --edition 2021 --test src/curve.rs --out-dir target/tests && target/tests/curve
```

Hardware behavior is verified on the Acer Nitro AN16-41 by observation.

## Layout

| File | Contents |
|---|---|
| `main.rs` | Startup: COM, single instance, message loop |
| `app.rs` | Modes, power-source rules, keyboard lighting, refresh rate, hotkeys, the hidden host window |
| `hw.rs` | Hardware thread: all Acer WMI and Task Scheduler calls, one at a time, and the fan curve controller |
| `acer.rs` | AcerGamingFunction methods and values |
| `wmi.rs` | Minimal WMI client over COM |
| `config.rs`, `json.rs` | config.json |
| `curve.rs` | Fan curve defaults, interpolation and editing rules |
| `power.rs`, `screen.rs`, `startup.rs`, `instance.rs`, `tray.rs`, `crash.rs` | Power source and Windows power mode, refresh rate, logon task, single instance, tray icon, crash log |
| `ui/` | Main window, Fans window and on-screen notice, drawn with GDI and GDI+ |
| `cli.rs`, `bin/ghacer.rs` | Command pipe and its client (`cli` feature only) |
| `linux/` | The Linux build (Debian 13, KDE Plasma 6), which shares `config.rs`, `curve.rs`, `json.rs` and `modes.rs`; see `linux/README.md` |

The only dependency is Microsoft's `windows` crate (and `embed-resource` at build time, for the icon, manifest and version information).

## License

GPL-3.0, like the C# build it was ported from, which is adapted from [G-Helper](https://github.com/seerge/g-helper).
