// The main page, laid out like the Windows main window: performance mode, screen refresh rate, keyboard
// lighting, and Run on Startup with Quit at the bottom.

import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.plasma.components as PlasmaComponents3
import org.kde.kirigami as Kirigami

ColumnLayout {
    id: page

    readonly property var info: root.info || ({})
    readonly property color eco: Qt.rgba(6 / 255, 180 / 255, 138 / 255, 1)
    readonly property color standard: Qt.rgba(58 / 255, 174 / 255, 239 / 255, 1)
    readonly property color turbo: Qt.rgba(1, 32 / 255, 32 / 255, 1)

    spacing: Kirigami.Units.smallSpacing

    component SectionTitle: PlasmaComponents3.Label {
        font.bold: true
        Layout.topMargin: Kirigami.Units.largeSpacing
    }

    // A button that marks the current choice with an underline in its mode's color, like the Windows buttons' border
    component ChoiceButton: PlasmaComponents3.Button {
        property bool current: false
        property color accent: page.standard
        Layout.fillWidth: true
        Layout.preferredWidth: 1
        checkable: false
        highlighted: current
        Rectangle {
            visible: parent.current
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            anchors.margins: Kirigami.Units.smallSpacing
            height: 2
            radius: 1
            color: parent.accent
        }
    }

    SectionTitle {
        Layout.topMargin: 0
        text: "性能模式: " + (root.modeNames[page.info.mode] || "") + (page.info.custom_fans ? "+" : "")
    }

    // 安静 节能 风扇 / 平衡 性能 极速; the second row is hidden on battery
    GridLayout {
        Layout.fillWidth: true
        columns: 3
        columnSpacing: Kirigami.Units.smallSpacing
        rowSpacing: Kirigami.Units.smallSpacing

        ChoiceButton {
            text: "安静"
            current: page.info.mode === 2
            accent: page.eco
            onClicked: root.ghacer("mode 2")
        }
        ChoiceButton {
            text: "节能"
            current: page.info.mode === 4
            accent: page.eco
            onClicked: root.ghacer("mode 4")
        }
        ChoiceButton {
            text: "风扇"
            onClicked: root.fansOpen = true
        }
        ChoiceButton {
            visible: page.info.online === true
            text: "平衡"
            current: page.info.mode === 0
            onClicked: root.ghacer("mode 0")
        }
        ChoiceButton {
            visible: page.info.online === true
            text: "性能"
            current: page.info.mode === 3
            accent: page.turbo
            onClicked: root.ghacer("mode 3")
        }
        ChoiceButton {
            visible: page.info.online === true
            text: "极速"
            current: page.info.mode === 1
            accent: page.turbo
            onClicked: root.ghacer("mode 1")
        }
    }

    // Refresh rate, hidden when the built-in screen is off or has a single rate
    SectionTitle {
        visible: screenRow.visible
        text: "笔记本屏幕: " + (root.panel ? root.panel.current + "Hz" : "")
    }

    RowLayout {
        id: screenRow
        readonly property int min: page.info.min_rate || 60
        visible: root.panel !== null && root.panel.max > min
        Layout.fillWidth: true
        spacing: Kirigami.Units.smallSpacing

        ChoiceButton {
            text: "自动"
            current: page.info.screen_auto === true
            onClicked: root.ghacer("screen auto")
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.text: "使用电池时设置为" + screenRow.min + "Hz，插上电源时恢复"
        }
        ChoiceButton {
            text: screenRow.min + "Hz"
            current: page.info.screen_auto !== true && root.panel !== null && root.panel.current === screenRow.min
            onClicked: root.ghacer("screen min")
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.text: "调整刷新率为" + screenRow.min + "Hz以节省电量"
        }
        ChoiceButton {
            text: "最高"
            current: page.info.screen_auto !== true && root.panel !== null && root.panel.current === root.panel.max
            onClicked: root.ghacer("screen max")
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.text: "更高的刷新率和更低的延迟"
        }
    }

    // Keyboard lighting: static color, a 0-3 brightness slider (0 is off) and the firmware's backlight timeout
    RowLayout {
        Layout.fillWidth: true
        Layout.topMargin: Kirigami.Units.largeSpacing

        PlasmaComponents3.Label {
            text: "笔记本键盘"
            font.bold: true
        }
        Item {
            Layout.fillWidth: true
        }
        PlasmaComponents3.Label {
            text: "背光: " + (root.backlightNames[slider.value] || "")
            color: page.standard
        }
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: Kirigami.Units.largeSpacing

        PlasmaComponents3.Button {
            id: colorButton
            text: "颜色"
            onClicked: root.pickColor()
            Layout.preferredWidth: Kirigami.Units.gridUnit * 6
            contentItem: RowLayout {
                PlasmaComponents3.Label {
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    text: colorButton.text
                }
                Rectangle {
                    implicitWidth: Kirigami.Units.gridUnit * 1.2
                    implicitHeight: Kirigami.Units.gridUnit * 0.8
                    radius: 2
                    color: page.info.kb_color || "white"
                    border.color: Kirigami.Theme.textColor
                    border.width: 1
                }
            }
        }

        PlasmaComponents3.Slider {
            id: slider
            Layout.fillWidth: true
            from: 0
            to: 3
            stepSize: 1
            snapMode: QQC2.Slider.SnapAlways
            value: page.info.kb_level || 0
            onMoved: root.ghacer("kb " + value)
        }
    }

    PlasmaComponents3.CheckBox {
        text: "闲置 30 秒后熄灭"
        checked: page.info.kb_timeout === true
        onToggled: root.ghacer("kb timeout " + (checked ? "on" : "off"))
    }

    Kirigami.Separator {
        Layout.fillWidth: true
        Layout.topMargin: Kirigami.Units.largeSpacing
    }

    RowLayout {
        Layout.fillWidth: true

        PlasmaComponents3.CheckBox {
            text: "开机自启"
            checked: page.info.startup === true
            onToggled: root.ghacer("startup " + (checked ? "on" : "off"))
        }
        Item {
            Layout.fillWidth: true
        }
        PlasmaComponents3.Button {
            text: "退出"
            onClicked: root.ghacer("quit")
        }
    }

    PlasmaComponents3.Label {
        visible: page.info.power_profiles_daemon === true
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        font: Kirigami.Theme.smallFont
        color: Kirigami.Theme.neutralTextColor
        text: "power-profiles-daemon 正在运行，它也会切换性能模式。"
    }
}
