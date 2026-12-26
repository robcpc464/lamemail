#include "commandmodel.h"

#include "lamemail.h"

#include <utility>

void CommandModel::load(
    const QStringList& command, const std::function<void(const QByteArray& out)>& apply)
{
    if (m_loading) {
        m_again = true;
        return;
    }
    setLoading(true);
    lamemail::run(this, command, [this, command, apply](const lamemail::Outcome& outcome) {
        if (outcome.ok)
            apply(outcome.out);
        setError(outcome.ok ? QString() : outcome.error);
        setLoading(false);
        if (std::exchange(m_again, false))
            load(command, apply);
    });
}

void CommandModel::setLoading(bool loading)
{
    if (m_loading == loading)
        return;
    m_loading = loading;
    emit loadingChanged();
}

void CommandModel::setError(const QString& error)
{
    if (m_error == error)
        return;
    m_error = error;
    emit errorChanged();
}
