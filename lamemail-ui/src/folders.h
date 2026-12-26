#pragma once

#include "commandmodel.h"
#include "entry.h"

#include <QList>
#include <QString>
#include <QStringList>
#include <QtQml/qqmlregistration.h>

class Folders : public CommandModel {
    Q_OBJECT
    QML_ELEMENT

public:
    enum Role {
        KindRole = Qt::UserRole + 1,
        IconRole,
        DenseRole,
        DimRole,
        StrikeRole,
        ItalicRole,
        IndentRole,
        ColorRole,
        IconSetRole,
        DenseSetRole,
        DimSetRole,
        StrikeSetRole,
        ItalicSetRole,
        IndentSetRole,
        ColorSetRole,
        AnySetRole,
        MessagesRole,
        UnreadRole,
        ExistsRole,
    };

    using CommandModel::CommandModel;

    int rowCount(const QModelIndex& parent = QModelIndex()) const override;
    QVariant data(const QModelIndex& index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    Q_INVOKABLE void reload();
    Q_INVOKABLE void set(const QString& kind, const QString& property, const QString& value);
    Q_INVOKABLE void reset(const QString& kind);

private:
    void change(const QStringList& command);
    void runChange();
    void replace(QList<Folder> rows);

    QList<Folder> m_rows;
    QList<QStringList> m_changes;
};
