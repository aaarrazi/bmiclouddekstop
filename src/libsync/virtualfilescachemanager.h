/*
 * SPDX-FileCopyrightText: 2026 Nextcloud GmbH and Nextcloud contributors
 * SPDX-License-Identifier: GPL-2.0-or-later
 */

#pragma once

#include "common/vfs.h"
#include "owncloudlib.h"

#include <QString>

namespace OCC {

class OWNCLOUDSYNC_EXPORT VirtualFilesCacheManager
{
public:
    static constexpr qint64 defaultMaxCacheSizeMB = 10240;
    static constexpr qint64 bytesPerMegabyte = 1024LL * 1024LL;

    struct EvictionResult
    {
        qint64 scannedFiles = 0;
        qint64 evictedFiles = 0;
        qint64 failedFiles = 0;
        qint64 totalBytesBefore = 0;
        qint64 evictedBytes = 0;
    };

    [[nodiscard]] static EvictionResult evictToQuota(const QString &syncRootPath, Vfs &vfs, qint64 maxBytes);
};

} // namespace OCC
