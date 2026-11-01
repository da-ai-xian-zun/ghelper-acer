// One fan curve chart of the Fans page: a 20-110 °C by 0-100% grid, drawn like the Windows Fans window.
// Drag a point (with Shift: all points' speeds); the page handles the keyboard.

import QtQuick
import org.kde.plasma.components as PlasmaComponents3
import org.kde.kirigami as Kirigami
import "curve.js" as Curve

Item {
    id: chart

    property string title
    property color accent
    property bool applied
    // {x, y} being edited, owned by the page; `rev` is bumped after each change so the drawing follows
    property var points
    property int rev: 0
    property int hover: -1
    property int dragIndex: -1
    // Point selected with the keyboard, or -1
    property int selected: -1
    readonly property int focusIndex: dragIndex >= 0 ? dragIndex : hover >= 0 ? hover : selected

    signal edited
    signal interacting(bool active)

    readonly property color gray: Qt.rgba(168 / 255, 168 / 255, 168 / 255, 1)
    readonly property color lineColor: applied ? accent : gray
    readonly property color gridColor: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.12)
    readonly property color labelColor: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.65)

    implicitHeight: Kirigami.Units.gridUnit * 12

    function speedLabel(speed) {
        return speed === 0 ? "自动" : speed + "%";
    }

    function sx(t) {
        return plot.x + (t - Curve.TEMP_MIN) / (Curve.TEMP_MAX - Curve.TEMP_MIN) * plot.width;
    }
    function sy(s) {
        return plot.y + plot.height - s / Curve.SPEED_MAX * plot.height;
    }

    // Nearest point within reach of (mx, my), or -1
    function hit(mx, my) {
        const reach = Kirigami.Units.gridUnit * 0.6;
        let best = -1;
        let bestDistance = reach;
        for (let i = 0; i < 8; i++) {
            const d = Math.hypot(sx(points.x[i]) - mx, sy(points.y[i]) - my);
            if (d <= bestDistance) {
                best = i;
                bestDistance = d;
            }
        }
        return best;
    }

    PlasmaComponents3.Label {
        id: heading
        text: chart.title
        font.bold: true
    }

    Rectangle {
        id: plot
        x: Kirigami.Units.gridUnit * 2.2
        y: heading.height + Kirigami.Units.smallSpacing
        width: chart.width - x - Kirigami.Units.smallSpacing
        height: chart.height - y - Kirigami.Units.gridUnit * 1.1
        color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.04)
    }

    // Grid: every 10 °C and 10%
    Repeater {
        model: 10
        Item {
            readonly property int temp: 20 + index * 10
            Rectangle {
                x: Math.round(chart.sx(temp))
                y: plot.y
                width: 1
                height: plot.height
                color: chart.gridColor
            }
            PlasmaComponents3.Label {
                x: chart.sx(temp) - width / 2
                y: plot.y + plot.height + 2
                text: temp
                font: Kirigami.Theme.smallFont
                color: chart.labelColor
            }
        }
    }
    Repeater {
        model: 11
        Item {
            readonly property int speed: index * 10
            Rectangle {
                x: plot.x
                y: Math.round(chart.sy(speed))
                width: plot.width
                height: 1
                color: chart.gridColor
            }
            PlasmaComponents3.Label {
                // Every 20% when the chart is short
                visible: speed % 20 === 0 || plot.height > height * 16
                x: plot.x - width - 4
                y: chart.sy(speed) - height / 2
                text: chart.speedLabel(speed)
                font: Kirigami.Theme.smallFont
                color: chart.labelColor
            }
        }
    }

    // The curve: a segment between each pair of points
    Repeater {
        model: 7
        Rectangle {
            readonly property real x0: {
                chart.rev;
                return chart.sx(chart.points.x[index]);
            }
            readonly property real y0: {
                chart.rev;
                return chart.sy(chart.points.y[index]);
            }
            readonly property real x1: {
                chart.rev;
                return chart.sx(chart.points.x[index + 1]);
            }
            readonly property real y1: {
                chart.rev;
                return chart.sy(chart.points.y[index + 1]);
            }
            x: x0
            y: y0 - height / 2
            width: Math.hypot(x1 - x0, y1 - y0)
            height: 2
            color: chart.lineColor
            antialiasing: true
            transformOrigin: Item.Left
            rotation: Math.atan2(y1 - y0, x1 - x0) * 180 / Math.PI
        }
    }

    Repeater {
        model: 8
        Rectangle {
            readonly property bool focused: chart.focusIndex === index
            readonly property real size: Kirigami.Units.gridUnit * (focused ? 0.8 : 0.6)
            x: {
                chart.rev;
                return chart.sx(chart.points.x[index]) - size / 2;
            }
            y: {
                chart.rev;
                return chart.sy(chart.points.y[index]) - size / 2;
            }
            width: size
            height: size
            radius: size / 2
            color: chart.lineColor
            border.color: focused ? Kirigami.Theme.textColor : "transparent"
            border.width: 1.5
        }
    }

    // Value of the point under the mouse, being dragged or moved with the keyboard
    Rectangle {
        id: tip
        visible: chart.focusIndex >= 0
        readonly property real px: {
            chart.rev;
            return visible ? chart.sx(chart.points.x[chart.focusIndex]) : 0;
        }
        readonly property real py: {
            chart.rev;
            return visible ? chart.sy(chart.points.y[chart.focusIndex]) : 0;
        }
        width: tipText.implicitWidth + Kirigami.Units.largeSpacing
        height: tipText.implicitHeight + Kirigami.Units.smallSpacing
        x: Math.max(plot.x, Math.min(plot.x + plot.width - width, px - width / 2))
        y: py - Kirigami.Units.gridUnit * 0.8 - height > plot.y ? py - Kirigami.Units.gridUnit * 0.8 - height : py + Kirigami.Units.gridUnit * 0.8
        radius: 4
        color: Kirigami.Theme.backgroundColor
        border.color: chart.gridColor
        PlasmaComponents3.Label {
            id: tipText
            anchors.centerIn: parent
            font: Kirigami.Theme.smallFont
            text: {
                chart.rev;
                if (chart.focusIndex < 0)
                    return "";
                return Math.round(chart.points.x[chart.focusIndex]) + "°C, " + chart.speedLabel(Math.trunc(chart.points.y[chart.focusIndex]));
            }
        }
    }

    MouseArea {
        anchors.fill: plot
        hoverEnabled: true
        acceptedButtons: Qt.LeftButton
        preventStealing: true

        function position(mouse) {
            return mapToItem(chart, mouse.x, mouse.y);
        }

        onPressed: mouse => {
            const p = position(mouse);
            chart.dragIndex = chart.hit(p.x, p.y);
            if (chart.dragIndex >= 0)
                chart.interacting(true);
        }
        onPositionChanged: mouse => {
            const p = position(mouse);
            if (chart.dragIndex < 0) {
                chart.hover = chart.hit(p.x, p.y);
                chart.interacting(chart.hover >= 0);
                return;
            }
            const t = Curve.TEMP_MIN + (p.x - plot.x) / plot.width * (Curve.TEMP_MAX - Curve.TEMP_MIN);
            const s = (plot.y + plot.height - p.y) / plot.height * Curve.SPEED_MAX;
            Curve.drag(chart.points, chart.dragIndex, t, s, (mouse.modifiers & Qt.ShiftModifier) !== 0);
            chart.rev += 1;
        }
        onReleased: {
            if (chart.dragIndex >= 0) {
                chart.dragIndex = -1;
                chart.edited();
            }
        }
        onExited: {
            chart.hover = -1;
            if (chart.dragIndex < 0)
                chart.interacting(false);
        }
    }
}
