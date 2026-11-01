# G-Helper Acer

Personal Acer-focused adaptation of [G-Helper](https://github.com/seerge/g-helper), which is licensed under GPL-3.0. This repository is an independent project and is not affiliated with Acer or the upstream G-Helper maintainer.

## Scope

- Windows desktop application targeting .NET 8 and x64.
- Hardware support and testing are focused on the Acer Nitro AN16-41. Other Acer models are not verified.
- Keyboard lighting is limited to static color, off, and three brightness levels, set with the brightness slider in the main window (0 is off) or the brightness hotkey.
- The main window has no Extra settings or Updates buttons. The tray icon has no menu: a left or right click shows or hides the window, and the app is quit with the Quit button in the window. The tray icon uses the original blue-background, white-G application icon and does not switch with the Windows light or dark mode.
- The app covers performance modes, fan curves, screen refresh rate and keyboard lighting. G-Helper features that only work on ASUS hardware (GPU mode switching, ASUS mice, XG Mobile, GameVisual, the hardware overlay, FN-Lock, the mic mute hotkey) are not included.
- The performance mode follows the power source when the app starts and whenever a charger is plugged in or removed: Performance on a full-power charger (the DC barrel adapter), Eco on a charger Windows reports as slow (such as a 100 W USB-C PD adapter) or on battery. A mode picked by hand stays until the next plug or unplug.
- The main window is kept minimal: performance mode, screen refresh rate and keyboard lighting, with the Run on Startup option and the Quit button at the bottom. The app shows no sensor readings anywhere; hovering over the tray icon only shows the app name.
- The battery charge limit is not offered: this model's Windows WMI interface does not expose it.
- The UI is in Simplified Chinese, with English as the fallback for other system languages.
- The Fans window only edits the fan curves of the current performance mode, shown in its title; there are no custom modes. Each curve point stays within its own 10 °C grid column, and fan speeds are percentages. CPU power limits, CPU boost, Windows power mode and GPU settings are not offered; CPU and GPU power follow the selected performance mode (GPU Dynamic Boost and TGP cannot be set through Acer WMI).
- Upstream G-Helper update checks are disabled in this Acer adaptation.
- Custom fan curves are applied by the running app. A 0% curve point hands that fan back to firmware automatic control rather than stopping it. Quitting the app, or losing temperature readings, restores automatic fan control.
- Settings are stored only in `%APPDATA%\GHelperAcer\config.json`. The app does not import old portable files, backup files, or removed feature settings.

## Build

Install the .NET 8 SDK, then run:

```powershell
dotnet restore GHelperAcer.sln
dotnet build GHelperAcer.sln --configuration Release
```

The application requests administrator privileges because Acer hardware controls use WMI.

To produce the portable executable:

```powershell
dotnet publish GHelper.csproj --configuration Release
```

This writes a single self-contained, compressed `GHelperAcer.exe` (about 45 MB) to `bin\Release\net8.0-windows\win-x64\publish\`; no .NET runtime needs to be installed. The WPF part of the Windows desktop runtime is left out, as the app only uses Windows Forms. On its first launch each build unpacks itself to `%TEMP%\.net\GHelperAcer\` (about 100 MB), and the app deletes the folders left there by older builds.

The app keeps no log. If it hits an unexpected error, the details are written to `%APPDATA%\GHelperAcer\crash.log`. Earlier builds wrote `%APPDATA%\GHelper\log.txt`, which is no longer used and can be deleted (upstream G-Helper uses the same folder).

## Rust Build

`rust/` holds a Rust rewrite with the same features and config file, which builds to a single `GHelperAcer.exe` of about 0.6 MB that needs no runtime; see `rust/README.md` for building it.

`rust/linux/` is the Linux build of it for Debian 13 with KDE Plasma 6: a systemd service, the `ghacer` command line and a Plasma widget, with a small kernel module of its own for the Acer WMI calls. See `rust/linux/README.md`.

## Hardware Diagnostics

Scripts under `tests/` are manual diagnostics, not automated test-suite entries. Some invoke Acer WMI methods that change fan, battery, or keyboard settings. Read `tests/README.md` and run them only when you understand their effects.

Build outputs, local logs, diagnostic output, and the legacy `publish_v31` executable are intentionally excluded from Git. No user-specific application configuration is required in the repository.
