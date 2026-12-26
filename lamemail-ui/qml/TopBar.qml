pragma ComponentBehavior: Bound

import QtQuick
import Lamemail

Rectangle {
    id: bar
    height: 56
    color: Theme.backgroundDeep

    property bool searching: false
    property bool syncing: false
    property bool filtering: true
    property string kind
    property int clearable
    readonly property int emptyingRoom: 100
    signal searchRequested()
    signal syncRequested()
    signal settingsRequested()
    signal composeRequested()
    signal clearRequested()

    Item {
        anchors.centerIn: parent
        width: parent.width - 48
        height: parent.height

        Row {
            id: filters
            anchors.verticalCenter: parent.verticalCenter
            spacing: 14

            PlainText {
                anchors.verticalCenter: parent.verticalCenter
                visible: implicitWidth + filters.spacing + kinds.width + bar.emptyingRoom + tools.width <= filters.parent.width
                text: Strings.wordmark
                color: Theme.foregroundBright
                font.pixelSize: Theme.fontSize + 6
                font.bold: true
            }

            Row {
                id: kinds
                anchors.verticalCenter: parent.verticalCenter
                enabled: bar.filtering
                opacity: enabled ? 1 : 0.4
                Behavior on opacity { NumberAnimation { duration: 150 } }

                Repeater {
                    model: Styles.mailKinds

                    IconButton {
                        required property string modelData
                        readonly property bool chosen: bar.kind === modelData

                        name: Styles.kindIcon(modelData)
                        iconSize: 18
                        on: chosen
                        iconColor: chosen ? Theme.accent : Theme.muted
                        tip: Strings.kindOnly.replace("{}", Styles.kindLabel(modelData))
                        onClicked: bar.kind = chosen ? "" : modelData
                    }
                }
            }
        }

        Row {
            id: emptying
            anchors.left: filters.right
            anchors.leftMargin: 8
            anchors.verticalCenter: parent.verticalCenter
            visible: bar.clearable > 0 && room >= countSize.advanceWidth + 40
            spacing: 8

            readonly property string label: (bar.kind === "junk" ? Strings.junkToTrash : Strings.emptyTrash)
                                            .replace("{}", bar.clearable)
            readonly property real room: tools.x - emptying.x - divider.width - emptying.spacing
            readonly property bool roomy: room >= labelSize.advanceWidth + 36

            TextMetrics {
                id: labelSize
                font.family: Theme.fontFamily
                font.pixelSize: Theme.fontSize - 1
                text: emptying.label
            }

            TextMetrics {
                id: countSize
                font: labelSize.font
                text: String(bar.clearable)
            }

            Divider {
                id: divider
            }

            Pill {
                anchors.verticalCenter: parent.verticalCenter
                text: emptying.roomy ? emptying.label : countSize.text
                icon: emptying.roomy ? "" : "trash"
                tip: emptying.roomy ? "" : emptying.label
                danger: true
                onClicked: bar.clearRequested()
            }
        }

        Row {
            id: tools
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            spacing: 4

            IconButton {
                name: "search"
                tip: Strings.searchTip
                iconColor: bar.searching ? Theme.accent : Theme.muted
                onClicked: bar.searchRequested()
            }

            IconButton {
                name: "sync"
                tip: Strings.syncTip
                enabled: !bar.syncing
                spinning: bar.syncing
                onClicked: bar.syncRequested()
            }

            IconButton {
                name: "compose"
                tip: Strings.composeTip
                onClicked: bar.composeRequested()
            }

            IconButton {
                name: "settings"
                tip: Strings.settingsTip
                dot: Preferences.checkUpdates && Updates.newer
                onClicked: bar.settingsRequested()
            }
        }
    }

    Rule {
        opacity: 0.5
    }
}
