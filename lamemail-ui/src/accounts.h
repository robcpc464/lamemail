#pragma once

#include "commandmodel.h"
#include "entry.h"

#include <QHash>
#include <QList>
#include <QString>
#include <QStringList>
#include <QUrl>
#include <QVariantMap>
#include <QtQml/qqmlregistration.h>
#include <functional>

QVariantList folderTree(QVariantList folders);

class Accounts : public CommandModel {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QStringList ids READ ids NOTIFY idsChanged)
    Q_PROPERTY(QVariantMap colors READ colors NOTIFY changed)
    Q_PROPERTY(QVariantMap senders READ senders NOTIFY changed)
    Q_PROPERTY(QVariantMap signatures READ signatures NOTIFY changed)
    Q_PROPERTY(QVariantMap trees READ trees NOTIFY changed)

public:
    enum Role {
        IdRole = Qt::UserRole + 1,
        HostRole,
        PortRole,
        UsernameRole,
        SmtpHostRole,
        SmtpPortRole,
        CopyToSentRole,
        ColorRole,
        SignatureRole,
        ContextFolderRole,
        ArchiveByYearRole,
        PasswordRole,
        BusyRole,
        StatusRole,
        StatusOkRole,
        KindsRole,
        FoldersRole,
    };

    using CommandModel::CommandModel;

    int rowCount(const QModelIndex& parent = QModelIndex()) const override;
    QVariant data(const QModelIndex& index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    QStringList ids() const;
    QVariantMap colors() const { return byId(&Account::color); }
    QVariantMap senders() const { return byId(&Account::from); }
    QVariantMap signatures() const { return byId(&Account::signature); }
    QVariantMap trees() const;

    Q_INVOKABLE void reload();
    Q_INVOKABLE void add(const QString& id, const QString& host, const QString& port,
        const QString& username, const QString& password, const QString& smtpHost,
        const QString& smtpPort);
    Q_INVOKABLE void test(const QString& id);
    Q_INVOKABLE void setLogin(const QString& id, const QString& host, const QString& port,
        const QString& username, const QString& password);
    Q_INVOKABLE void setSmtp(const QString& id, const QString& host, const QString& port);
    Q_INVOKABLE void setCopy(const QString& id, bool copyToSent);
    Q_INVOKABLE void setColor(const QString& id, const QString& color);
    Q_INVOKABLE void setSignature(const QString& id, const QString& signature);
    Q_INVOKABLE void setContextFolder(const QString& id, const QUrl& folder);
    Q_INVOKABLE void setArchiveByYear(const QString& id, bool byYear);
    Q_INVOKABLE void assignFolder(const QString& id, const QString& folder, const QString& kind,
        const QVariant& sync, bool makeDefault);
    Q_INVOKABLE void remove(const QString& id, bool purge);

signals:
    void idsChanged();
    void changed();
    void addFinished(bool ok, const QString& id, const QString& message);
    void removed(const QString& id, const QString& message);
    void loginSaved(const QString& id);
    void smtpSaved();
    void folderAssigned(const QString& id);

private:
    struct Status {
        bool busy = false;
        bool ok = false;
        QString text;
    };

    template <typename T> QVariantMap byId(T Account::* field) const
    {
        QVariantMap values;
        for (const Account& row : m_rows)
            values.insert(row.id, row.*field);
        return values;
    }

    void act(const QString& id, const QStringList& command, const QByteArray& input,
        bool reloadAfter, std::function<void(bool ok, const QString& line)> done = { });
    void setStatus(const QString& id, const Status& status);
    void replace(QList<Account> rows);

    QList<Account> m_rows;
    QHash<QString, Status> m_status;
};
