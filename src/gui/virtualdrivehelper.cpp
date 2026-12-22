/*
 * SPDX-FileCopyrightText: 2026 Nextcloud GmbH and Nextcloud contributors
 * SPDX-License-Identifier: GPL-2.0-or-later
 */

#include "virtualdrivehelper.h"

#include "configfile.h"
#include "folderman.h"

#include <QDir>
#include <QLoggingCategory>

#ifdef Q_OS_WIN
#include <windows.h>
#endif

namespace OCC {

using namespace Qt::StringLiterals;

Q_LOGGING_CATEGORY(lcVirtualDrive, "nextcloud.gui.folder.virtualdrive", QtInfoMsg)

namespace {

constexpr auto updateDebounceDelayMs = 500;
constexpr auto firstFallbackDriveLetter = u'B';
constexpr auto lastFallbackDriveLetter = u'Z';

#ifdef Q_OS_WIN
[[nodiscard]] QSet<QChar> currentSystemDriveLetters()
{
    auto used = QSet<QChar>{};
    const auto mask = GetLogicalDrives();
    for (auto i = 0; i < 26; ++i) {
        if ((mask & (1U << i)) != 0U) {
            used.insert(QChar(u'A' + i));
        }
    }
    return used;
}

[[nodiscard]] QString toDeviceName(QChar letter)
{
    return QString(letter) + u":"_s;
}
#endif

} // namespace

VirtualDriveHelper::VirtualDriveHelper(FolderMan *folderMan)
    : _folderMan(folderMan)
{
    const auto cfg = ConfigFile{};
    _enabled = cfg.virtualDriveEnabled();
    const auto configuredLetter = cfg.virtualDriveLetter();
    if (!configuredLetter.isEmpty()) {
        const auto normalized = normalizeDriveLetter(configuredLetter.at(0));
        if (!normalized.isNull()) {
            _preferredDriveLetter = normalized;
        }
    }

    _updateMappingTimer.setSingleShot(true);
    connect(&_updateMappingTimer, &QTimer::timeout, this, &VirtualDriveHelper::updateDriveMapping);
}

VirtualDriveHelper::~VirtualDriveHelper()
{
    unmountDrive();
}

void VirtualDriveHelper::setEnabled(const bool enabled)
{
    if (_enabled == enabled) {
        return;
    }

    _enabled = enabled;
    ConfigFile{}.setVirtualDriveEnabled(enabled);

    if (!_enabled) {
        _updateMappingTimer.stop();
        unmountDrive();
        return;
    }

    scheduleUpdateDriveMapping();
}

void VirtualDriveHelper::setPreferredDriveLetter(const QChar letter)
{
    const auto normalized = normalizeDriveLetter(letter);
    if (normalized.isNull() || _preferredDriveLetter == normalized) {
        return;
    }

    _preferredDriveLetter = normalized;
    ConfigFile{}.setVirtualDriveLetter(QString(normalized));
    if (_enabled) {
        scheduleUpdateDriveMapping();
    }
}

void VirtualDriveHelper::scheduleUpdateDriveMapping()
{
    if (!_updateMappingTimer.isActive()) {
        _updateMappingTimer.start(updateDebounceDelayMs);
    }
}

QChar VirtualDriveHelper::normalizeDriveLetter(const QChar letter)
{
    const auto upper = letter.toUpper();
    if (upper >= QChar(u'A') && upper <= QChar(u'Z')) {
        return upper;
    }
    return {};
}

QChar VirtualDriveHelper::selectAvailableDriveLetter(const QChar preferredLetter, const QSet<QChar> &usedLetters)
{
    auto normalizedUsed = QSet<QChar>{};
    for (const auto ch : usedLetters) {
        const auto upper = normalizeDriveLetter(ch);
        if (!upper.isNull()) {
            normalizedUsed.insert(upper);
        }
    }

    const auto normalizedPreferred = normalizeDriveLetter(preferredLetter);
    if (!normalizedPreferred.isNull() && !normalizedUsed.contains(normalizedPreferred)) {
        return normalizedPreferred;
    }

    for (auto ch = firstFallbackDriveLetter; ch <= lastFallbackDriveLetter; ++ch) {
        const auto candidate = QChar(ch);
        if (!normalizedUsed.contains(candidate)) {
            return candidate;
        }
    }

    return {};
}

QString VirtualDriveHelper::resolvePrimarySyncFolderPath() const
{
    if (!_folderMan) {
        return {};
    }

    const auto &folders = _folderMan->map();
    if (folders.isEmpty()) {
        return {};
    }

    for (const auto *folder : std::as_const(folders)) {
        if (folder && folder->virtualFilesEnabled()) {
            return QDir::toNativeSeparators(QDir::cleanPath(folder->path()));
        }
    }

    for (const auto *folder : std::as_const(folders)) {
        if (folder) {
            return QDir::toNativeSeparators(QDir::cleanPath(folder->path()));
        }
    }

    return {};
}

void VirtualDriveHelper::unmountDrive()
{
    if (_activeDriveLetter.isNull()) {
        return;
    }

#ifdef Q_OS_WIN
    const auto deviceName = toDeviceName(_activeDriveLetter);
    const auto removed = DefineDosDeviceW(
        DDD_REMOVE_DEFINITION | DDD_EXACT_MATCH_ON_REMOVE,
        reinterpret_cast<LPCWSTR>(deviceName.utf16()),
        reinterpret_cast<LPCWSTR>(_mappedTargetPath.utf16()));
    if (!removed) {
        qCWarning(lcVirtualDrive) << "Failed to remove virtual drive mapping" << deviceName
                                  << "for" << _mappedTargetPath << "error:" << GetLastError();
    } else {
        qCInfo(lcVirtualDrive) << "Unmounted virtual drive" << deviceName << "from" << _mappedTargetPath;
    }
#endif

    _activeDriveLetter = {};
    _mappedTargetPath.clear();
}

void VirtualDriveHelper::updateDriveMapping()
{
    if (!_enabled) {
        unmountDrive();
        return;
    }

    const auto targetPath = resolvePrimarySyncFolderPath();
    if (targetPath.isEmpty() || !QDir(targetPath).exists()) {
        unmountDrive();
        return;
    }

    if (!_activeDriveLetter.isNull()
        && _mappedTargetPath.compare(targetPath, Qt::CaseInsensitive) == 0
        && _activeDriveLetter == _preferredDriveLetter) {
        return;
    }

    unmountDrive();

#ifdef Q_OS_WIN
    const auto usedLetters = currentSystemDriveLetters();
    const auto selectedLetter = selectAvailableDriveLetter(_preferredDriveLetter, usedLetters);
    if (selectedLetter.isNull()) {
        qCWarning(lcVirtualDrive) << "No available drive letter found to mount" << targetPath;
        return;
    }

    const auto deviceName = toDeviceName(selectedLetter);
    const auto mounted = DefineDosDeviceW(
        0,
        reinterpret_cast<LPCWSTR>(deviceName.utf16()),
        reinterpret_cast<LPCWSTR>(targetPath.utf16()));
    if (!mounted) {
        qCWarning(lcVirtualDrive) << "Failed to mount virtual drive" << deviceName
                                  << "to" << targetPath << "error:" << GetLastError();
        return;
    }

    _activeDriveLetter = selectedLetter;
    _mappedTargetPath = targetPath;
    qCInfo(lcVirtualDrive) << "Mounted virtual drive" << deviceName << "to" << targetPath;
#endif
}

} // namespace OCC
