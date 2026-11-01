// The Fans page, the Windows Fans window: the CPU and GPU curves of the current performance mode, the apply
// checkbox and factory defaults. A dragged or moved point is saved (and applied when the checkbox is on) at once.
// Keyboard: Tab / Shift+Tab pick a point, Home / End the first or last, the arrow keys move it (Shift: by 5), Esc goes back.

import QtQuick
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents3
import org.kde.kirigami as Kirigami
import "curve.js" as Curve

ColumnLayout {
    id: page

    readonly property var info: root.info || ({})
    // Both curves being edited; reloaded from the service unless a point is being dragged
    property var points: [Curve.fromCurve(info.cpu_curve || []), Curve.fromCurve(info.gpu_curve || [])]
    property bool busy: false
    property bool hint: false
    // Keyboard selection over both charts, 0-15, or -1
    property int selected: -1

    spacing: Kirigami.Units.smallSpacing
    focus: visible

    onVisibleChanged: {
        if (visible) {
            selected = -1;
            forceActiveFocus();
        }
    }

    Connections {
        target: root
        function onInfoChanged() {
            if (!page.busy && root.info)
                page.points = [Curve.fromCurve(root.info.cpu_curve), Curve.fromCurve(root.info.gpu_curve)];
        }
    }

    function save() {
        root.ghacer("fans set " + Curve.toText(points[0]) + " " + Curve.toText(points[1]));
    }

    function redraw() {
        cpuChart.rev += 1;
        gpuChart.rev += 1;
    }

    Keys.onPressed: event => {
        const step = (event.modifiers & Qt.ShiftModifier) ? 5 : 1;
        const sel = selected < 0 ? 0 : selected;
        let dx = 0;
        let dy = 0;
        switch (event.key) {
        case Qt.Key_Tab:
            selected = selected < 0 ? 0 : (selected + 1) % 16;
            break;
        case Qt.Key_Backtab:
            selected = selected < 0 ? 15 : (selected + 15) % 16;
            break;
        case Qt.Key_Home:
            selected = Math.floor(sel / 8) * 8;
            break;
        case Qt.Key_End:
            selected = Math.floor(sel / 8) * 8 + 7;
            break;
        case Qt.Key_Left:
            dx = -step;
            break;
        case Qt.Key_Right:
            dx = step;
            break;
        case Qt.Key_Up:
            dy = step;
            break;
        case Qt.Key_Down:
            dy = -step;
            break;
        case Qt.Key_Escape:
            root.fansOpen = false;
            break;
        default:
            return;
        }
        event.accepted = true;
        if (dx !== 0 || dy !== 0) {
            selected = sel;
            Curve.nudge(points[Math.floor(sel / 8)], sel % 8, dx, dy);
            redraw();
            save();
        }
    }

    RowLayout {
        Layout.fillWidth: true

        PlasmaComponents3.ToolButton {
            icon.name: "go-previous"
            onClicked: root.fansOpen = false
            PlasmaComponents3.ToolTip {
                text: "返回"
            }
        }
        PlasmaComponents3.Label {
            Layout.fillWidth: true
            text: "风扇曲线 - " + (root.modeNames[page.info.mode] || "")
            font.bold: true
        }
    }

    FanChart {
        id: cpuChart
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.minimumHeight: Kirigami.Units.gridUnit * 7
        Layout.preferredHeight: Kirigami.Units.gridUnit * 12
        title: "CPU 风扇（%/°C）"
        accent: Qt.rgba(58 / 255, 174 / 255, 239 / 255, 1)
        applied: page.info.auto_apply === true
        points: page.points[0]
        selected: page.selected >= 0 && page.selected < 8 ? page.selected : -1
        onEdited: {
            page.busy = false;
            page.save();
        }
        onInteracting: active => {
            page.hint = active;
            if (dragIndex >= 0)
                page.busy = true;
        }
    }

    FanChart {
        id: gpuChart
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.minimumHeight: Kirigami.Units.gridUnit * 7
        Layout.preferredHeight: Kirigami.Units.gridUnit * 12
        title: "GPU 风扇（%/°C）"
        accent: Qt.rgba(1, 32 / 255, 32 / 255, 1)
        applied: page.info.auto_apply === true
        points: page.points[1]
        selected: page.selected >= 8 ? page.selected - 8 : -1
        onEdited: {
            page.busy = false;
            page.save();
        }
        onInteracting: active => {
            page.hint = active;
            if (dragIndex >= 0)
                page.busy = true;
        }
    }

    PlasmaComponents3.Label {
        Layout.fillWidth: true
        font: Kirigami.Theme.smallFont
        text: page.hint ? "按住 SHIFT 可同时拖动所有点"
            : page.info.fans_result === "not_set" ? "未设置自定义风扇曲线"
            : page.info.fans_result === "unsupported" ? "此机型不支持自定义风扇曲线" : " "
        color: page.hint ? Qt.rgba(168 / 255, 168 / 255, 168 / 255, 1) : Qt.rgba(1, 32 / 255, 32 / 255, 1)
    }

    RowLayout {
        Layout.fillWidth: true

        PlasmaComponents3.CheckBox {
            text: "应用自定义风扇曲线"
            checked: page.info.auto_apply === true
            onToggled: root.ghacer("fans " + (checked ? "on" : "off"))
        }
        Item {
            Layout.fillWidth: true
        }
        PlasmaComponents3.Button {
            text: "恢复默认设置"
            onClicked: root.ghacer("fans reset")
        }
    }
}
