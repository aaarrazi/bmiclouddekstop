/*
 * SPDX-FileCopyrightText: 2026 Nextcloud GmbH and Nextcloud contributors
 * SPDX-License-Identifier: GPL-2.0-or-later
 */

pragma Singleton

import QtQuick

QtObject {
    readonly property bool darkMode: true
    readonly property color wizardHeaderBackgroundColor: "#2E2925"
    readonly property color wizardHeaderTitleColor: "#FFFFFF"
    readonly property string stateOfflineImageSource: ""
    readonly property string stateOnlineImageSource: ""
}
