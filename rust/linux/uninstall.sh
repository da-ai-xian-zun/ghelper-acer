#!/bin/bash
# Removes what install.sh installed. The settings in /var/lib/ghelper-acer are kept unless you pass --purge.
set -uo pipefail

sudo systemctl disable --now ghelper-acer.service 2>/dev/null
sudo rm -f /etc/systemd/system/ghelper-acer.service /etc/polkit-1/rules.d/50-ghelper-acer.rules /usr/local/bin/ghelper-acerd /usr/local/bin/ghacer
sudo rm -f /usr/local/share/icons/hicolor/*/apps/ghelper-acer.png
sudo systemctl daemon-reload
sudo modprobe -r ghelper_acer 2>/dev/null
for dir in /usr/src/ghelper-acer-*; do
    [ -d "$dir" ] || continue
    sudo dkms remove "ghelper-acer/${dir##*-}" --all >/dev/null 2>&1
    sudo rm -rf "$dir"
done
kpackagetool6 -t Plasma/Applet -r local.ghelperacer 2>/dev/null
rm -f "${HOME:?}/.local/share/kglobalaccel/ghelper-acer.desktop"
if [ "${1:-}" = --purge ]; then
    sudo rm -rf /var/lib/ghelper-acer
    sudo groupdel ghelper-acer 2>/dev/null
fi
echo "Removed. power-profiles-daemon, if you masked it, stays masked: sudo systemctl unmask power-profiles-daemon"
