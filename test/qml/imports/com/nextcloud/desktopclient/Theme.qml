/*
 * SPDX-FileCopyrightText: 2026 Nextcloud GmbH and Nextcloud contributors
 * SPDX-License-Identifier: GPL-2.0-or-later
 */

pragma Singleton

import QtQuick

QtObject {
    property bool wizardHideSelfHostButton: false
    property bool wizardHideSignupButton: false
    readonly property bool darkMode: true
    readonly property color wizardHeaderBackgroundColor: "#2E2925"
    readonly property color wizardHeaderTitleColor: "#FFFFFF"
    readonly property url stateOnlineImageSource: ""
    readonly property url stateOfflineImageSource: ""
}
