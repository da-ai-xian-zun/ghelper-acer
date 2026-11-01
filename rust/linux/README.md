# G-Helper Acer for Linux

The Linux build of the Rust rewrite, for Debian 13 with KDE Plasma 6 (Wayland) on the Acer Nitro AN16-41. It has the Windows app's features and rules (performance modes that follow the power source, fan curves per mode, static keyboard color with three levels, refresh rate, hotkeys) and the same config.json format.

- `ghelper_acer`: a small kernel module (`kmod/`) that makes the Acer WMI calls the Windows app makes.
- `ghelper-acerd`: the service, run by systemd as root. It does the work the Windows app does in the background.
- `ghacer`: command line control of the service (the same commands as the Windows `ghacer`, plus a few the widget uses).
- A Plasma widget (`plasmoid/`): the tray icon and its popup, laid out like the Windows main window, with the Fans page inside. It also sets the refresh rate and shows the hotkeys' on-screen notices, which only the user's session can do.

The service and `ghacer` use only the Rust standard library. The widget is QML and talks to the service through `ghacer`.

## How it reaches the hardware

On Linux only the kernel can call WMI methods, so `kmod/ghelper_acer.c` does, with exactly the calls, values and order of the Windows build's `acer.rs`. It has one file per function there, in `/sys/bus/wmi/devices/7A4DDFE7-5B5D-40B4-8595-4408E0CC7F56/`:

| File | acer.rs | Acer WMI calls |
|---|---|---|
| `profile` | `gaming_profile` | `quiet`, `balanced`, `performance`, `turbo` or `eco`: SetGamingMiscSetting, else SetGamingProfile |
| `fan_speed` | `set_fans` | `cpu,gpu` in percent, 0 is automatic: SetGamingFanBehavior, SetGamingFanSpeed |
| `kb_zones` | `enable_keyboard_zones` | `1`: GetGamingSysInfo, SetGamingLED |
| `kb_color` | `keyboard_color` | `RRGGBB`: SetGamingRgbKb on each of the four zones |
| `kb_timeout` | `keyboard_timeout` | `1` or `0`: APGeAction SetFunction turns the firmware's 30-second backlight timeout on or off |
| hwmon `ghelper_acer` | `temperature` | `temp1_input` CPU, `temp2_input` GPU: GetGamingSysInfo |

The files are write-only (root), and a write the firmware refuses fails. The module binds to the Acer gaming WMI interface beside the kernel's own acer_wmi, which keeps the hotkeys and the wireless switch; `kb_timeout` calls another Acer interface, APGeAction, by its GUID, as acer_wmi does. It starts only on the AN16-41, registers no platform profile and logs nothing. It builds for Debian's 6.12 kernel as it is, and DKMS builds it again for each new kernel.

The Windows power mode's counterpart is amd_pmf's platform profile (`/sys/firmware/acpi/platform_profile`, the AMD power slider that the Windows power mode moves) together with the CPU's energy performance preference: performance for 极速, low-power and power for 安静, low-power and balance_power for 节能, balanced and balance_performance otherwise. On battery the service also turns on AMD's panel power savings on the built-in screen (level 3 of `panel_power_savings`), as the Windows AMD driver turns on Vari-Bright.

## Install

1. The tools and kernel headers (the `linux-headers-amd64` package brings the headers of each new kernel, which DKMS needs), and `kdialog`, whose color dialog the widget uses:

   ```bash
   sudo apt install cargo dkms linux-headers-amd64 kdialog
   ```

2. As your user:

   ```bash
   cd rust/linux
   ./install.sh
   ```

   It builds both programs and installs the kernel module (through DKMS), the systemd service (started now and at boot), the icons, the widget and the keyboard shortcuts, and adds you to the `ghelper-acer` group, which may use the service and start it from the widget without a password (a polkit rule). If power-profiles-daemon is running (KDE's power profile switch), it offers to mask it: both set the platform profile, the CPU energy preference and the panel power savings. Keep other tools that set these (a script run on plug and unplug, TLP) off as well. Log out and back in; the widget shows in the system tray. Run `./install.sh` again to update (then restart Plasma: `systemctl --user restart plasma-plasmashell`), `./uninstall.sh` to remove it (`--purge` also deletes the settings).

With Secure Boot on, DKMS signs the module with its key, `/var/lib/dkms/mok.key`, which has to be enrolled: the NVIDIA driver's DKMS install usually did that already, otherwise run `sudo mokutil --import /var/lib/dkms/mok.pub` and confirm at the next boot.

## Use

The tray icon opens the widget's popup, a window as tall as the page it shows, with the Windows main window's controls: the six mode buttons (the second row only on a charger), the built-in screen's refresh rate (shown while that screen is on), keyboard color and brightness, 闲置 30 秒后熄灭 (the firmware turns the keyboard backlight off after 30 seconds without a key press, and on at the next one; saved per power source, on by default on battery and off on a charger), 开机自启 (whether the service starts at boot) and 退出 (stops the service and hands the fans back; the popup then offers to start it again). 风扇 opens the fan curves of the current mode. Esc or a click elsewhere closes it.

The Windows hotkeys are set up as KDE global shortcuts (System Settings > Keyboard > Shortcuts > G-Helper Acer): Ctrl+Shift+F5 next mode (with Alt: previous), Ctrl+Shift+F12 the popup, Ctrl+Shift+Alt+F13 refresh rate, Ctrl+Shift+Alt+F16–F20 a mode, Shift+Volume keyboard brightness. The mode and brightness hotkeys show Plasma's on-screen notice.

`ghacer help` lists the commands; `ghacer status` shows the mode, fans, power source, temperatures and whether the module is loaded. Settings are in `/var/lib/ghelper-acer/config.json`; the only other file is `crash.log` there. The service's own messages are in `journalctl -u ghelper-acer`.

## Build and test

```bash
cargo build --release              # ghelper-acerd and ghacer in target/release
cargo build --release --features trace   # also logs each hardware write to /var/lib/ghelper-acer/trace.log
make -C /lib/modules/$(uname -r)/build M=$PWD/kmod   # the module alone, kmod/ghelper_acer.ko
```

Without the laptop, run the service against a fake `/sys`: `GHELPER_ROOT=/some/dir` prefixes every system path (sysfs, `/run`, `/var/lib`) for both programs. Create the module's five files under it (plain files work), a hwmon folder under `sys/class/hwmon/` whose `name` is `ghelper_acer` with `temp1_input` and `temp2_input`, and `sys/class/power_supply/<name>/{type,online}`, then start `ghelper-acerd` and use `ghacer`. Keep the prefix short: the socket path must fit in 108 bytes.

## Files

| File | Contents |
|---|---|
| `kmod/` | The kernel module and its DKMS configuration |
| `src/main.rs` | Startup, signals, crash handler |
| `src/app.rs` | Modes, power-source rule, keyboard, the widget's requests (the counterpart of `../src/app.rs`) |
| `src/commands.rs` | Commands and the widget's JSON (the counterpart of `../src/cli.rs`) |
| `src/fans.rs` | Fan curve controller (the same rules as `../src/hw.rs`) |
| `src/sysfs.rs`, `src/power.rs` | Hardware files; power source, sleep and screen state |
| `src/server.rs`, `src/bin/ghacer.rs` | Command socket and its client |
| `../src/config.rs`, `curve.rs`, `json.rs`, `modes.rs` | Shared with the Windows build |
| `plasmoid/` | The Plasma widget; `contents/ui/curve.js` is `curve.rs`'s editing rules in JavaScript |
| `dist/` | systemd unit, polkit rule, shortcut definitions, icons |

The service, `ghacer` and the widget are GPL-3.0, like the rest of the project; the kernel module is GPL-2.0-or-later, as the kernel requires.
