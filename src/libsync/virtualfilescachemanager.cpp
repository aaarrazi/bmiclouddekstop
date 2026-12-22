/*
 * SPDX-FileCopyrightText: 2026 Nextcloud GmbH and Nextcloud contributors
 * SPDX-License-Identifier: GPL-2.0-or-later
 */

#include "virtualfilescachemanager.h"

#include <QDateTime>
#include <QDir>
#include <QDirIterator>
#include <QFileInfo>
#include <QLoggingCategory>
#include <algorithm>
#include <vector>

namespace OCC {

using namespace Qt::StringLiterals;

Q_LOGGING_CATEGORY(lcVfsCacheManager, "nextcloud.sync.vfs.cachemanager", QtInfoMsg)

namespace {

struct HydratedCandidate
{
    QString relativePath;
    qint64 sizeBytes = 0;
    qint64 lastAccessEpochMs = 0;
};

[[nodiscard]] bool isInternalSyncFile(const QString &fileName)
{
    return fileName.startsWith(u".sync_"_s)
        || fileName.startsWith(u"._sync_"_s)
        || fileName.startsWith(u".csync_journal"_s)
        || fileName == u".owncloudsync.log"_s;
}

[[nodiscard]] qint64 effectiveLastAccessMs(const QFileInfo &info)
{
    const auto lastRead = info.lastRead();
    if (lastRead.isValid()) {
        return lastRead.toMSecsSinceEpoch();
    }
    const auto lastModified = info.lastModified();
    return lastModified.isValid() ? lastModified.toMSecsSinceEpoch() : 0;
}

} // namespace

VirtualFilesCacheManager::EvictionResult VirtualFilesCacheManager::evictToQuota(
    const QString &syncRootPath,
    Vfs &vfs,
    const qint64 maxBytes)
{
    auto result = EvictionResult{};
    if (maxBytes <= 0 || syncRootPath.isEmpty()) {
        return result;
    }

    const auto rootDir = QDir(syncRootPath);
    if (!rootDir.exists()) {
        return result;
    }

    auto candidates = std::vector<HydratedCandidate>{};
    auto it = QDirIterator(rootDir.absolutePath(), QDir::Files | QDir::Hidden | QDir::NoDotAndDotDot, QDirIterator::Subdirectories);

    while (it.hasNext()) {
        const auto absPath = it.next();
        const auto info = it.fileInfo();
        if (info.isSymLink() || isInternalSyncFile(info.fileName())) {
            continue;
        }

        ++result.scannedFiles;

        if (vfs.isDehydratedPlaceholder(absPath)) {
            continue;
        }

        if (!vfs.isPlaceHolderInSync(absPath)) {
            continue;
        }

        const auto relativePath = rootDir.relativeFilePath(absPath);
        const auto pin = vfs.pinState(relativePath);
        if (pin && (*pin == PinState::AlwaysLocal || *pin == PinState::OnlineOnly)) {
            continue;
        }

        const auto fileSize = info.size();
        if (fileSize <= 0) {
            continue;
        }

        result.totalBytesBefore += fileSize;
        candidates.push_back(HydratedCandidate{
            .relativePath = relativePath,
            .sizeBytes = fileSize,
            .lastAccessEpochMs = effectiveLastAccessMs(info),
        });
    }

    if (result.totalBytesBefore <= maxBytes) {
        return result;
    }

    std::ranges::sort(candidates, [](const HydratedCandidate &lhs, const HydratedCandidate &rhs) {
        if (lhs.lastAccessEpochMs != rhs.lastAccessEpochMs) {
            return lhs.lastAccessEpochMs < rhs.lastAccessEpochMs;
        }
        return lhs.relativePath < rhs.relativePath;
    });

    auto remainingBytes = result.totalBytesBefore;
    for (const auto &candidate : candidates) {
        if (remainingBytes <= maxBytes) {
            break;
        }

        if (vfs.setPinState(candidate.relativePath, PinState::OnlineOnly)) {
            ++result.evictedFiles;
            result.evictedBytes += candidate.sizeBytes;
            remainingBytes -= candidate.sizeBytes;
        } else {
            ++result.failedFiles;
            qCWarning(lcVfsCacheManager) << "Failed to mark hydrated file for dehydration:" << candidate.relativePath;
        }
    }

    if (result.evictedFiles > 0) {
        qCInfo(lcVfsCacheManager) << "Scheduled" << result.evictedFiles << "hydrated file(s) ("
                                  << result.evictedBytes << "bytes) for dehydration under quota" << maxBytes << "bytes";
    }

    return result;
}

} // namespace OCC
