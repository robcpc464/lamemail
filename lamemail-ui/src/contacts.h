#pragma once

#include "commandmodel.h"
#include "entry.h"

#include <QHash>
#include <QList>
#include <QString>
#include <QStringList>
#include <QtQml/qqmlregistration.h>

class Contacts : public CommandModel {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QString query READ query WRITE setQuery NOTIFY queryChanged)
    Q_PROPERTY(QStringList chosen READ chosen WRITE setChosen NOTIFY chosenChanged)

public:
    enum Role {
        NameRole = Qt::UserRole + 1,
        AddressRole,
        AccountRole,
        AccountColorRole,
        TimeRole,
        WrittenRole,
    };

    using CommandModel::CommandModel;

    int rowCount(const QModelIndex& parent = QModelIndex()) const override;
    QVariant data(const QModelIndex& index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    QString query() const { return m_query; }
    void setQuery(const QString& query);
    QStringList chosen() const { return m_chosen; }
    void setChosen(const QStringList& chosen);

    Q_INVOKABLE void reload();
    Q_INVOKABLE void arrange();
    Q_INVOKABLE QString accountOf(const QString& address) const;

signals:
    void queryChanged();
    void chosenChanged();

private:
    QList<Contact> m_all;
    QList<Contact> m_rows;
    QString m_query;
    QStringList m_chosen;
};
