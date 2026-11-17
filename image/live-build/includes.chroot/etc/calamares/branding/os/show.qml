/* Shown while files are being copied. One calm message, no advertising. */
import QtQuick 2.0
import calamares.slideshow 1.0

Presentation {
    id: presentation

    /* The background of the whole slideshow area. It sits outside the slide
       because a slide keeps a margin around its edges, and that margin would
       otherwise show the default white. */
    Rectangle {
        anchors.fill: parent
        z: -1
        color: "@C_SURFACE@"
    }

    Slide {
        Text {
            anchors.centerIn: parent
            width: parent.width * 0.9
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.WordWrap
            color: "@C_TEXT@"
            font.pixelSize: 22
            text: qsTr("Installing @DISTRO_NAME@.\nThis takes a few minutes. You can leave the computer alone.")
        }
    }

    function onActivate() { }
    function onLeave() { }
}
