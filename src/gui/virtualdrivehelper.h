/*
 * SPDX-FileCopyrightText: 2026 Nextcloud GmbH and Nextcloud contributors
 * SPDX-License-Identifier: GPL-2.0-or-later
 */

#pragma once

#include <QChar>
#include <QObject>
#include <QSet>
#include <QString>
#include <QTimer>

namespace OCC {

class FolderMan;

class VirtualDriveHelper : public QObject
{
    Q_OBJECT

public:
    static constexpr auto defaultPreferredDriveLetter = QChar(u'B');

    explicit VirtualDriveHelper(FolderMan *folderMan);
    ~VirtualDriveHelper() override;

    [[nodiscard]] bool enabled() const { return _enabled; }
    void setEnabled(bool enabled);

    [[nodiscard]] QChar preferredDriveLetter() const { return _preferredDriveLetter; }
    void setPreferredDriveLetter(QChar letter);

    [[nodiscard]] QChar activeDriveLetter() const { return _activeDriveLetter; }
    [[nodiscard]] QString mappedTargetPath() const { return _mappedTargetPath; }

    void scheduleUpdateDriveMapping();
    void unmountDrive();

    [[nodiscard]] static QChar normalizeDriveLetter(QChar letter);
    [[nodiscard]] static QChar selectAvailableDriveLetter(QChar preferredLetter, const QSet<QChar> &usedLetters);

private:
    void updateDriveMapping();
    [[nodiscard]] QString resolvePrimarySyncFolderPath() const;

    FolderMan *_folderMan = nullptr;
    bool _enabled = true;
    QChar _preferredDriveLetter = defaultPreferredDriveLetter;
    QChar _activeDriveLetter;
    QString _mappedTargetPath;
    QTimer _updateMappingTimer;
};

} // namespace OCC
