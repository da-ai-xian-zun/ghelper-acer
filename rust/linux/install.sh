#!/bin/bash
# Installs G-Helper Acer for Linux (Debian 13 with KDE Plasma 6): builds it, installs the kernel module (through
# DKMS, which builds it again for each new kernel), the service, ghacer, the Plasma widget, the icons and the
# keyboard shortcuts. Run it as your user from rust/linux; it asks for sudo where needed. Run it again to update.
set -euo pipefail
cd "$(dirname "$0")"

say() { printf '\n== %s\n' "$1"; }
user=$(id -un)
[ "$user" = root ] && { echo "Run this as your desktop user, not as root; it uses sudo where needed."; exit 1; }
if ! command -v cargo >/dev/null || [ ! -x /usr/sbin/dkms ] || [ ! -d "/lib/modules/$(uname -r)/build" ]; then
    echo "Needs cargo, dkms and the kernel headers: sudo apt install cargo dkms linux-headers-amd64"
    exit 1
fi

say "Building"
cargo build --release

say "Kernel module ghelper_acer (sudo)"
# A running service is stopped first; it hands the fans back to the EC
sudo systemctl stop ghelper-acer.service 2>/dev/null || true
sudo modprobe -r ghelper_acer 2>/dev/null || true
# The installed copy is replaced, whatever its version
for dir in /usr/src/ghelper-acer-*; do
    [ -d "$dir" ] || continue
    sudo dkms remove "ghelper-acer/${dir##*-}" --all >/dev/null 2>&1 || true
    sudo rm -rf "$dir"
done
version=$(sed -n 's/^PACKAGE_VERSION="\(.*\)"/\1/p' kmod/dkms.conf)
sudo install -D -m 644 -t "/usr/src/ghelper-acer-$version" kmod/ghelper_acer.c kmod/Kbuild kmod/dkms.conf
# Build for every installed kernel that has headers. `dkms install` without -k builds only for the
# kernel that is running, so after the removal above the others would be left without the module:
# doing that on 6.12.107 left 6.12.111 without ghelper_acer on 2026-09-30.
running=$(uname -r)
for kdir in /lib/modules/*/build; do
    [ -d "$kdir" ] || continue
    kernel=$(basename "$(dirname "$kdir")")
    if ! sudo dkms install "ghelper-acer/$version" -k "$kernel"; then
        if [ "$kernel" = "$running" ]; then
            exit 1
        fi
        echo "Warning: could not build ghelper_acer for $kernel" >&2
    fi
done
sudo modprobe ghelper_acer

say "Installing the service and ghacer (sudo)"
sudo install -m 755 target/release/ghelper-acerd target/release/ghacer /usr/local/bin/
sudo install -m 644 dist/ghelper-acer.service /etc/systemd/system/ghelper-acer.service
# Lets the ghelper-acer group start it from the widget without a password
sudo install -m 644 dist/ghelper-acer.rules /etc/polkit-1/rules.d/50-ghelper-acer.rules
for size in 16 24 32 48 64 128 256; do
    sudo install -D -m 644 "dist/icons/ghelper-acer-$size.png" "/usr/local/share/icons/hicolor/${size}x${size}/apps/ghelper-acer.png"
done
sudo systemctl daemon-reload

say "Group ghelper-acer: members may control the service"
sudo groupadd -f ghelper-acer
if ! id -nG "$user" | tr ' ' '\n' | grep -qx ghelper-acer; then
    sudo usermod -aG ghelper-acer "$user"
    relogin=1
fi

say "Plasma widget and keyboard shortcuts"
if kpackagetool6 -t Plasma/Applet -s local.ghelperacer >/dev/null 2>&1; then
    kpackagetool6 -t Plasma/Applet -u plasmoid
else
    kpackagetool6 -t Plasma/Applet -i plasmoid
fi
install -D -m 644 dist/ghelper-acer-shortcuts.desktop "$HOME/.local/share/kglobalaccel/ghelper-acer.desktop"

say "Starting the service, and at every boot (untick 开机自启 in the widget to stop that)"
sudo systemctl enable --now ghelper-acer.service

# 6.12 names the device by its GUID alone, 7.2 appends the instance number (-11 on the AN16-41)
if ! ls /sys/bus/wmi/devices/7A4DDFE7-5B5D-40B4-8595-4408E0CC7F56*/fan_speed >/dev/null 2>&1; then
    say "Warning: the ghelper_acer module did not start"
    echo "It only starts on the Acer Nitro AN16-41 (see sudo dmesg). The service keeps running without it."
fi

if systemctl is-active --quiet power-profiles-daemon.service; then
    say "power-profiles-daemon is running"
    echo "It also sets the platform profile and the CPU energy preference (KDE's power profile switch), which the"
    echo "service sets with each mode, and the screen's panel power savings, which the service sets on battery, so"
    echo "the two would overwrite each other."
    read -r -p "Stop and mask it now? [Y/n] " answer
    if [ "${answer:-y}" != n ] && [ "${answer:-y}" != N ]; then
        sudo systemctl mask --now power-profiles-daemon.service
    fi
fi

say "Done"
if [ "${relogin:-0}" = 1 ]; then
    echo "Log out and back in: you were added to the ghelper-acer group, and the widget and shortcuts load at login."
else
    echo "The widget and shortcuts load at the next login; after an update, restart Plasma: systemctl --user restart plasma-plasmashell"
fi
echo "The widget shows in the system tray (if not: Configure System Tray > Entries > G-Helper Acer > Always shown)."
