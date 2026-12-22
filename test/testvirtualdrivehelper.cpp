/*
 * SPDX-FileCopyrightText: 2026 Nextcloud GmbH and Nextcloud contributors
 * SPDX-License-Identifier: GPL-2.0-or-later
 */

#include <QTest>

#include "gui/virtualdrivehelper.h"

#include <QSet>

class TestVirtualDriveHelper : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void testNormalizeDriveLetter()
    {
        QCOMPARE(OCC::VirtualDriveHelper::normalizeDriveLetter(QChar(u'b')), QChar(u'B'));
        QCOMPARE(OCC::VirtualDriveHelper::normalizeDriveLetter(QChar(u'Z')), QChar(u'Z'));
        QVERIFY(OCC::VirtualDriveHelper::normalizeDriveLetter(QChar(u'1')).isNull());
        QVERIFY(OCC::VirtualDriveHelper::normalizeDriveLetter(QChar()).isNull());
    }

    void testSelectsPreferredWhenAvailable()
    {
        const auto used = QSet<QChar>{QChar(u'C'), QChar(u'D')};
        QCOMPARE(OCC::VirtualDriveHelper::selectAvailableDriveLetter(QChar(u'B'), used), QChar(u'B'));
        QCOMPARE(OCC::VirtualDriveHelper::selectAvailableDriveLetter(QChar(u'b'), used), QChar(u'B'));
    }

    void testFallsBackWhenPreferredInUse()
    {
        const auto used = QSet<QChar>{QChar(u'b'), QChar(u'C')};
        QCOMPARE(OCC::VirtualDriveHelper::selectAvailableDriveLetter(QChar(u'B'), used), QChar(u'D'));
    }

    void testFallsBackWhenPreferredInvalid()
    {
        const auto used = QSet<QChar>{QChar(u'C')};
        QCOMPARE(OCC::VirtualDriveHelper::selectAvailableDriveLetter(QChar(u'9'), used), QChar(u'B'));
    }

    void testReturnsNullWhenAllFallbackLettersExhausted()
    {
        auto used = QSet<QChar>{};
        for (auto ch = u'B'; ch <= u'Z'; ++ch) {
            used.insert(QChar(ch));
        }
        QVERIFY(OCC::VirtualDriveHelper::selectAvailableDriveLetter(QChar(u'B'), used).isNull());
    }
};

QTEST_GUILESS_MAIN(TestVirtualDriveHelper)
#include "testvirtualdrivehelper.moc"
