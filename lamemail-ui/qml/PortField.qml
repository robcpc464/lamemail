import QtQuick
import Lamemail

Field {
    readonly property bool valid: Number(text) <= 65535

    function differs(port) {
        return text.length > 0 && text !== String(port)
    }

    implicitWidth: 92
    horizontalAlignment: TextInput.AlignHCenter
    placeholderText: Strings.defaultPort
    inputMethodHints: Qt.ImhDigitsOnly
    validator: RegularExpressionValidator {
        regularExpression: /([1-9]\d{0,4})?/
    }
}
