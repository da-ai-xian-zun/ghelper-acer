// The popup: the main page (the Windows main window) or the Fans page (the Windows Fans window).

import QtQuick
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents3
import org.kde.kirigami as Kirigami

Item {
    id: view

    // The popup window takes this size, so it is as tall as the page it shows. The margin keeps the page off the
    // screen edge, where the popup has no border.
    width: Kirigami.Units.gridUnit * 22
    height: content.implicitHeight + content.anchors.margins * 2

    focus: true
    Keys.onEscapePressed: root.popupOpen = false

    ColumnLayout {
        id: content
        anchors.fill: parent
        anchors.margins: Kirigami.Units.largeSpacing
        spacing: 0

        // Shown while the service is not running (not started, stopped with 退出, or not installed), or while this
        // login may not use it yet
        ColumnLayout {
            visible: !root.running
            Layout.fillWidth: true
            spacing: Kirigami.Units.largeSpacing

            PlasmaComponents3.Label {
                Layout.fillWidth: true
                text: root.denied ? "还不能连接 G-Helper 后台服务：安装时把你加入了 ghelper-acer 用户组，注销并重新登录一次后生效。"
                                  : "G-Helper 后台服务没有运行。"
                wrapMode: Text.Wrap
            }
            // Members of the ghelper-acer group may start it without a password (dist/ghelper-acer.rules)
            PlasmaComponents3.Button {
                visible: !root.denied
                text: "启动"
                onClicked: root.exec("systemctl start ghelper-acer.service", () => root.listen())
            }
        }

        MainPage {
            visible: root.running && !root.fansOpen
            Layout.fillWidth: true
        }

        FansPage {
            visible: root.running && root.fansOpen
            Layout.fillWidth: true
            Layout.fillHeight: true
        }
    }
}
