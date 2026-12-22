/*
 * SPDX-FileCopyrightText: 2026 Nextcloud GmbH and Nextcloud contributors
 * SPDX-License-Identifier: GPL-2.0-or-later
 */

#include <QTest>

#include "configfile.h"
#include "virtualfilescachemanager.h"

#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QHash>
#include <QScopeGuard>
#include <QSet>
#include <QStringList>
#include <QTemporaryDir>

using namespace Qt::StringLiterals;

namespace {

class StubVfs : public OCC::VfsOff
{
    Q_OBJECT

public:
    QSet<QString> dehydratedPaths;
    QSet<QString> unsyncedPaths;
    QHash<QString, OCC::PinState> pinStates;
    QSet<QString> failPinStatePaths;
    QStringList evictedRelativePaths;

    [[nodiscard]] bool isDehydratedPlaceholder(const QString &filePath) override
    {
        return dehydratedPaths.contains(QDir::cleanPath(filePath));
    }

    [[nodiscard]] bool isPlaceHolderInSync(const QString &filePath) const override
    {
        return !unsyncedPaths.contains(QDir::cleanPath(filePath));
    }

    [[nodiscard]] OCC::Optional<OCC::PinState> pinState(const QString &relPath) override
    {
        const auto it = pinStates.constFind(relPath);
        if (it != pinStates.constEnd()) {
            return it.value();
        }
        return OCC::PinState::Unspecified;
    }

    bool setPinState(const QString &relPath, const OCC::PinState state) override
    {
        if (failPinStatePaths.contains(relPath)) {
            return false;
        }
        pinStates.insert(relPath, state);
        if (state == OCC::PinState::OnlineOnly) {
            evictedRelativePaths.append(relPath);
        }
        return true;
    }
};

QString createTestFile(const QDir &root, const QString &relativePath, const qint64 sizeBytes, const QDateTime &timestamp)
{
    const auto fullPath = root.filePath(relativePath);
    QDir().mkpath(QFileInfo(fullPath).absolutePath());
    auto file = QFile(fullPath);
    if (!file.open(QIODevice::WriteOnly)) {
        return {};
    }
    file.write(QByteArray(sizeBytes, 'x'));
    file.flush();
    file.setFileTime(timestamp, QFileDevice::FileModificationTime);
    file.setFileTime(timestamp, QFileDevice::FileAccessTime);
    file.close();
    return QDir::cleanPath(fullPath);
}

} // namespace

class TestVirtualFilesCacheManager : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void testNoEvictionWhenUnderQuota()
    {
        QTemporaryDir tempDir;
        QVERIFY(tempDir.isValid());

        const auto root = QDir(tempDir.path());
        const auto now = QDateTime::currentDateTimeUtc();
        QVERIFY(!createTestFile(root, u"a.bin"_s, 100, now.addSecs(-120)).isEmpty());
        QVERIFY(!createTestFile(root, u"b.bin"_s, 150, now.addSecs(-60)).isEmpty());

        StubVfs vfs;
        const auto result = OCC::VirtualFilesCacheManager::evictToQuota(tempDir.path(), vfs, 300);

        QCOMPARE(result.scannedFiles, 2);
        QCOMPARE(result.totalBytesBefore, 250);
        QCOMPARE(result.evictedFiles, 0);
        QCOMPARE(result.evictedBytes, 0);
        QCOMPARE(result.failedFiles, 0);
        QVERIFY(vfs.evictedRelativePaths.isEmpty());
    }

    void testEvictsOldestFilesFirst()
    {
        QTemporaryDir tempDir;
        QVERIFY(tempDir.isValid());

        const auto root = QDir(tempDir.path());
        const auto now = QDateTime::currentDateTimeUtc();
        QVERIFY(!createTestFile(root, u"oldest.bin"_s, 200, now.addSecs(-3600)).isEmpty());
        QVERIFY(!createTestFile(root, u"sub/middle.bin"_s, 200, now.addSecs(-1800)).isEmpty());
        QVERIFY(!createTestFile(root, u"newest.bin"_s, 200, now.addSecs(-60)).isEmpty());

        StubVfs vfs;
        const auto result = OCC::VirtualFilesCacheManager::evictToQuota(tempDir.path(), vfs, 250);

        QCOMPARE(result.scannedFiles, 3);
        QCOMPARE(result.totalBytesBefore, 600);
        QCOMPARE(result.evictedFiles, 2);
        QCOMPARE(result.evictedBytes, 400);
        QCOMPARE(result.failedFiles, 0);
        QCOMPARE(vfs.evictedRelativePaths, (QStringList{u"oldest.bin"_s, u"sub/middle.bin"_s}));
        QCOMPARE(vfs.pinStates.value(u"newest.bin"_s, OCC::PinState::Unspecified), OCC::PinState::Unspecified);
    }

    void testSkipsAlwaysLocalDehydratedUnsyncedAndInternalFiles()
    {
        QTemporaryDir tempDir;
        QVERIFY(tempDir.isValid());

        const auto root = QDir(tempDir.path());
        const auto now = QDateTime::currentDateTimeUtc();
        QVERIFY(!createTestFile(root, u".sync_abc123.db"_s, 500, now.addSecs(-7200)).isEmpty());
        const auto dehydratedPath = createTestFile(root, u"already_online.bin"_s, 500, now.addSecs(-6000));
        const auto unsyncedPath = createTestFile(root, u"dirty.bin"_s, 500, now.addSecs(-5000));
        QVERIFY(!createTestFile(root, u"pinned.bin"_s, 500, now.addSecs(-4000)).isEmpty());
        QVERIFY(!createTestFile(root, u"evictable.bin"_s, 300, now.addSecs(-1000)).isEmpty());

        StubVfs vfs;
        vfs.dehydratedPaths.insert(dehydratedPath);
        vfs.unsyncedPaths.insert(unsyncedPath);
        vfs.pinStates.insert(u"pinned.bin"_s, OCC::PinState::AlwaysLocal);

        const auto result = OCC::VirtualFilesCacheManager::evictToQuota(tempDir.path(), vfs, 100);

        QCOMPARE(result.scannedFiles, 4);
        QCOMPARE(result.totalBytesBefore, 300);
        QCOMPARE(result.evictedFiles, 1);
        QCOMPARE(result.evictedBytes, 300);
        QCOMPARE(vfs.evictedRelativePaths, (QStringList{u"evictable.bin"_s}));
    }

    void testHandlesSetPinStateFailure()
    {
        QTemporaryDir tempDir;
        QVERIFY(tempDir.isValid());

        const auto root = QDir(tempDir.path());
        const auto now = QDateTime::currentDateTimeUtc();
        QVERIFY(!createTestFile(root, u"locked.bin"_s, 200, now.addSecs(-3600)).isEmpty());
        QVERIFY(!createTestFile(root, u"evictable.bin"_s, 200, now.addSecs(-1800)).isEmpty());

        StubVfs vfs;
        vfs.failPinStatePaths.insert(u"locked.bin"_s);

        const auto result = OCC::VirtualFilesCacheManager::evictToQuota(tempDir.path(), vfs, 200);

        QCOMPARE(result.evictedFiles, 1);
        QCOMPARE(result.failedFiles, 1);
        QCOMPARE(result.evictedBytes, 200);
        QCOMPARE(vfs.evictedRelativePaths, (QStringList{u"evictable.bin"_s}));
    }

    void testBoundaryConditions()
    {
        QTemporaryDir tempDir;
        QVERIFY(tempDir.isValid());
        QVERIFY(!createTestFile(QDir(tempDir.path()), u"file.bin"_s, 100, QDateTime::currentDateTimeUtc()).isEmpty());

        StubVfs vfs;
        QCOMPARE(OCC::VirtualFilesCacheManager::evictToQuota(tempDir.path(), vfs, 0).evictedFiles, 0);
        QCOMPARE(OCC::VirtualFilesCacheManager::evictToQuota(tempDir.path(), vfs, -10).evictedFiles, 0);
        QCOMPARE(OCC::VirtualFilesCacheManager::evictToQuota(QString(), vfs, 50).evictedFiles, 0);
        QCOMPARE(OCC::VirtualFilesCacheManager::evictToQuota(tempDir.filePath(u"missing"_s), vfs, 50).evictedFiles, 0);
    }

    void testConfigFileDefaultsAndPersistence()
    {
        QTemporaryDir configDir;
        QVERIFY(configDir.isValid());

        const auto previousConfDir = OCC::ConfigFile().configPath();
        OCC::ConfigFile::setConfDir(configDir.path());
        const auto restoreConfDir = qScopeGuard([previousConfDir] {
            OCC::ConfigFile::setConfDir(previousConfDir);
        });

        OCC::ConfigFile cfg;
        QCOMPARE(cfg.virtualFilesCacheMaxSizeMB(), OCC::VirtualFilesCacheManager::defaultMaxCacheSizeMB);
        QCOMPARE(cfg.virtualDriveEnabled(), true);
        QCOMPARE(cfg.virtualDriveLetter(), u"B"_s);

        cfg.setVirtualFilesCacheMaxSizeMB(5120);
        QCOMPARE(cfg.virtualFilesCacheMaxSizeMB(), 5120);

        cfg.setVirtualFilesCacheMaxSizeMB(-50);
        QCOMPARE(cfg.virtualFilesCacheMaxSizeMB(), 0);

        cfg.setVirtualDriveEnabled(false);
        QCOMPARE(cfg.virtualDriveEnabled(), false);

        cfg.setVirtualDriveLetter(u" G "_s);
        QCOMPARE(cfg.virtualDriveLetter(), u"G"_s);
    }
};

QTEST_GUILESS_MAIN(TestVirtualFilesCacheManager)
#include "testvirtualfilescachemanager.moc"
