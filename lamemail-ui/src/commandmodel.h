#pragma once

#include <QAbstractListModel>
#include <QByteArray>
#include <QString>
#include <QStringList>
#include <QtQml/qqmlregistration.h>
#include <functional>

class CommandModel : public QAbstractListModel {
    Q_OBJECT
    QML_ANONYMOUS
    Q_PROPERTY(bool loading READ loading NOTIFY loadingChanged)
    Q_PROPERTY(QString error READ error NOTIFY errorChanged)

public:
    using QAbstractListModel::QAbstractListModel;

    bool loading() const { return m_loading; }
    QString error() const { return m_error; }

signals:
    void loadingChanged();
    void errorChanged();

protected:
    void load(const QStringList& command, const std::function<void(const QByteArray& out)>& apply);
    void setLoading(bool loading);
    void setError(const QString& error);

private:
    bool m_loading = false;
    bool m_again = false;
    QString m_error;
};
