// G-Helper Acer for KDE Plasma 6: the tray icon and its popup, the Linux counterpart of the Windows app's
// tray icon and windows. The ghelper-acer service does the work; this talks to it through `ghacer`, shows its
// notices and sets the built-in screen's refresh rate, which only the user's session can change.

import QtQuick
import QtQuick.Layouts
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.plasma5support as P5Support
import org.kde.kirigami as Kirigami

PlasmoidItem {
    id: root

    // Last state from `ghacer json` / `ghacer wait`, or null while the service is not running
    property var info: null
    property bool running: info !== null
    // ghacer could not connect for lack of permission: this login predates joining the ghelper-acer group
    property bool denied: false
    property bool fansOpen: false
    // The popup, a window of its own that takes the height of the page it shows, as the Windows window does. The
    // system tray's own popup is at least 24 grid units tall for any item, which left space below the main page.
    property bool popupOpen: false
    // The keyboard color dialog is open; the popup stays up behind it
    property bool picking: false
    // The built-in screen, from kscreen-doctor: {output, current, max, modes}
    property var panel: null

    // Signals already acted on; -1 until the first state arrives, so old ones are not replayed
    property int noticeSeq: -1
    property int screenSeq: -1
    property int windowSeq: -1
    property int nonce: 0

    Plasmoid.icon: "ghelper-acer"
    Plasmoid.status: PlasmaCore.Types.ActiveStatus
    toolTipMainText: "G-Helper Acer"
    toolTipSubText: ""

    // Just the icon, shown in place like Show Desktop's; the popup is a window of its own
    preferredRepresentation: fullRepresentation
    activationTogglesExpanded: false
    Plasmoid.onActivated: popupOpen = !popupOpen
    Layout.minimumWidth: Kirigami.Units.iconSizes.small
    Layout.minimumHeight: Kirigami.Units.iconSizes.small

    Kirigami.Icon {
        anchors.fill: parent
        source: Plasmoid.icon
        active: mouseArea.containsMouse
    }

    // The system tray forwards its clicks to this MouseArea (and calls its onPressed)
    MouseArea {
        id: mouseArea
        anchors.fill: parent
        hoverEnabled: true
        onPressed: mouse => {}
        onClicked: Plasmoid.activated()
    }

    PlasmaCore.Dialog {
        id: popup
        visible: root.popupOpen
        type: PlasmaCore.Dialog.AppletPopup
        flags: Qt.WindowStaysOnTopHint
        location: Plasmoid.location
        visualParent: root
        hideOnWindowDeactivate: !root.picking
        mainItem: FullView {}
        onVisibleChanged: {
            if (visible)
                requestActivate();
            else
                // Closed by a click elsewhere, maybe on the icon, whose click comes next: following a moment later
                // keeps that click from opening it again
                popupSync.restart();
        }
    }

    Timer {
        id: popupSync
        interval: 100
        onTriggered: root.popupOpen = popup.visible
    }

    onPopupOpenChanged: {
        if (popupOpen) {
            fansOpen = false;
            readPanel(null);
        }
    }

    onPickingChanged: {
        if (!picking && popup.visible)
            popup.requestActivate();
    }

    // The keyboard color, in KDE's color dialog as the Windows app uses the Windows one
    function pickColor() {
        picking = true;
        exec("kdialog --title " + quote("键盘颜色") + " --getcolor --default " + quote(info ? info.kb_color : "#ffffff"), (out, code) => {
            picking = false;
            const color = out.trim();
            if (code === 0 && /^#[0-9a-fA-F]{6}$/.test(color))
                ghacer("kb color " + color.slice(1));
        });
    }

    readonly property var modeNames: ["平衡", "极速", "安静", "性能", "节能"]
    readonly property var backlightNames: ["背光关闭", "低亮度", "中亮度", "高亮度"]

    // Runs a shell command; `done(stdout, exitCode)` is called when it ends
    property var pending: ({})
    function exec(command, done) {
        // A shell comment makes each run a new source, so the same command can run again
        nonce += 1;
        const source = command + " #" + nonce;
        pending[source] = done || null;
        runner.connectSource(source);
    }

    // A command for the service, such as "mode 3"
    function ghacer(args) {
        exec("ghacer " + args, null);
    }

    function quote(text) {
        return "'" + String(text).replace(/'/g, "'\\''") + "'";
    }

    P5Support.DataSource {
        id: runner
        engine: "executable"
        connectedSources: []
        onNewData: (source, data) => {
            disconnectSource(source);
            const done = root.pending[source];
            delete root.pending[source];
            if (done)
                done(data["stdout"] || "", data["exit code"]);
        }
    }

    // Follows the service: `ghacer wait` answers as soon as its state changes. One request at a time.
    property bool listening: false
    function listen() {
        if (listening)
            return;
        listening = true;
        const seq = info ? info.seq : 0;
        exec("ghacer " + (seq ? "wait " + seq : "json"), (out, code) => {
            listening = false;
            denied = code === 3;
            let next = null;
            try {
                next = code === 0 ? JSON.parse(out) : null;
            } catch (e) {
                next = null;
            }
            if (!next) {
                info = null;
                retry.start();
                return;
            }
            update(next);
            listen();
        });
    }

    Timer {
        id: retry
        interval: 3000
        onTriggered: root.listen()
    }

    Component.onCompleted: listen()

    function update(next) {
        // A restarted service counts from the start again
        const fresh = noticeSeq < 0 || !info || next.seq < info.seq;
        info = next;
        if (fresh) {
            noticeSeq = next.notice.seq;
            windowSeq = next.window.seq;
            screenSeq = next.screen.seq;
            // As the Windows app does at startup
            if (next.screen_auto)
                setScreen("auto");
            return;
        }
        if (next.notice.seq > noticeSeq) {
            noticeSeq = next.notice.seq;
            showNotice(next.notice);
        }
        if (next.screen.seq > screenSeq) {
            screenSeq = next.screen.seq;
            // "auto" comes on plug, unplug and wake; it only applies with screen_auto on
            if (next.screen.kind !== "auto" || next.screen_auto)
                setScreen(next.screen.kind);
        }
        if (next.window.seq > windowSeq) {
            windowSeq = next.window.seq;
            popupOpen = next.window.kind === "show" ? true : next.window.kind === "hide" ? false : !popupOpen;
        }
    }

    // The mode and backlight hotkeys' notice, shown by Plasma's on-screen display
    function showNotice(notice) {
        if (!info.osd)
            return;
        let text;
        let icon;
        if (notice.kind === "mode") {
            text = modeNames[notice.value] || "";
            icon = "speedometer";
        } else if (notice.kind === "keyboard") {
            text = notice.value === 0 ? backlightNames[0] : "背光 " + backlightNames[notice.value];
            icon = "input-keyboard";
        } else {
            return;
        }
        exec("busctl --user call org.kde.plasmashell /org/kde/osdService org.kde.osdService showText ss "
            + quote(icon) + " " + quote(text), null);
    }

    // Reads the built-in screen (eDP, LVDS or DSI) and its modes at the current resolution
    function readPanel(then) {
        exec("kscreen-doctor -j", (out, code) => {
            let found = null;
            try {
                const outputs = JSON.parse(out).outputs || [];
                for (const o of outputs) {
                    // Type 7 is a built-in panel
                    if (!o.enabled || !(o.type === 7 || /^(eDP|LVDS|DSI)/.test(o.name)))
                        continue;
                    const current = o.modes.find(m => String(m.id) === String(o.currentModeId));
                    if (!current)
                        continue;
                    const same = o.modes.filter(m => m.size.width === current.size.width && m.size.height === current.size.height);
                    found = {
                        output: o.name,
                        current: Math.round(current.refreshRate),
                        max: Math.max(...same.map(m => Math.round(m.refreshRate))),
                        modes: same
                    };
                    break;
                }
            } catch (e) {
                found = null;
            }
            panel = found;
            if (then)
                then();
        });
    }

    // Sets the refresh rate as the Windows app's screen buttons and hotkey do: auto (highest on a charger,
    // min_rate on battery), min, max, or toggle between the two
    function setScreen(kind) {
        readPanel(() => {
            if (!panel || !info)
                return;
            const min = info.min_rate;
            let target;
            if (kind === "auto")
                target = info.online ? panel.max : min;
            else if (kind === "min")
                target = min;
            else if (kind === "max")
                target = panel.max;
            else
                target = panel.current > min ? min : panel.max;
            // The mode nearest to the target at the current resolution
            let best = null;
            for (const m of panel.modes) {
                if (!best || Math.abs(m.refreshRate - target) < Math.abs(best.refreshRate - target))
                    best = m;
            }
            if (!best || Math.round(best.refreshRate) === panel.current)
                return;
            exec("kscreen-doctor " + quote("output." + panel.output + ".mode." + best.id), () => readPanel(null));
        });
    }
}
