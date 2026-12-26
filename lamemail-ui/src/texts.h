#pragma once

#include <QDateTime>
#include <QObject>
#include <QString>
#include <QVariantList>
#include <QtQml/qqmlregistration.h>
#include <array>

enum class Lang { En, De };

struct DateLength {
    const char* name;
    const char* format;
};

#define SHOWN_TEXTS(TEXT)                                                                          \
    TEXT(wordmark)                                                                                 \
    TEXT(license)                                                                                  \
    TEXT(licenseLink)                                                                              \
    TEXT(version)                                                                                  \
    TEXT(infoSection)                                                                              \
    TEXT(infoHint)                                                                                 \
    TEXT(sourceCode)                                                                               \
    TEXT(projectLink)                                                                              \
    TEXT(issues)                                                                                   \
    TEXT(issuesLink)                                                                               \
    TEXT(licenseTitle)                                                                             \
    TEXT(thirdParty)                                                                               \
    TEXT(thirdPartyHint)                                                                           \
    TEXT(liabilityTitle)                                                                           \
    TEXT(liability)                                                                                \
    TEXT(unread)                                                                                   \
    TEXT(hits)                                                                                     \
    TEXT(empty)                                                                                    \
    TEXT(noResults)                                                                                \
    TEXT(emptyKind)                                                                                \
    TEXT(kindOnly)                                                                                 \
    TEXT(emptyTrash)                                                                               \
    TEXT(junkToTrash)                                                                              \
    TEXT(noAccounts)                                                                               \
    TEXT(commands)                                                                                 \
    TEXT(quote)                                                                                    \
    TEXT(to)                                                                                       \
    TEXT(replyAll)                                                                                 \
    TEXT(replyMode)                                                                                \
    TEXT(forwardMode)                                                                              \
    TEXT(modeTip)                                                                                  \
    TEXT(menuCut)                                                                                  \
    TEXT(menuCopy)                                                                                 \
    TEXT(menuPaste)                                                                                \
    TEXT(menuSelectAll)                                                                            \
    TEXT(ctrlKey)                                                                                  \
    TEXT(copied)                                                                                   \
    TEXT(attachTip)                                                                                \
    TEXT(quoteCommand)                                                                             \
    TEXT(quoteCommandHint)                                                                         \
    TEXT(signatureCommand)                                                                         \
    TEXT(signatureCommandHint)                                                                     \
    TEXT(noSignature)                                                                              \
    TEXT(attachCommand)                                                                            \
    TEXT(dateCommand)                                                                              \
    TEXT(dateCommandHint)                                                                          \
    TEXT(aiCommand)                                                                                \
    TEXT(aiCommandHint)                                                                            \
    TEXT(aiCommandOff)                                                                             \
    TEXT(aiThinking)                                                                               \
    TEXT(aiStop)                                                                                   \
    TEXT(aiAsks)                                                                                   \
    TEXT(aiAnswerPlaceholder)                                                                      \
    TEXT(aiSkip)                                                                                   \
    TEXT(gapLeft)                                                                                  \
    TEXT(aiReportTip)                                                                              \
    TEXT(aiReportHide)                                                                             \
    TEXT(foldedLines)                                                                              \
    TEXT(foldTip)                                                                                  \
    TEXT(syncFolder)                                                                               \
    TEXT(replyPlaceholder)                                                                         \
    TEXT(sendTip)                                                                                  \
    TEXT(saveDraftTip)                                                                             \
    TEXT(draftSaved)                                                                               \
    TEXT(discardTip)                                                                               \
    TEXT(discarding)                                                                               \
    TEXT(deleting)                                                                                 \
    TEXT(emptyingTrash)                                                                            \
    TEXT(sending)                                                                                  \
    TEXT(undo)                                                                                     \
    TEXT(undoKey)                                                                                  \
    TEXT(upToDate)                                                                                 \
    TEXT(archived)                                                                                 \
    TEXT(trashed)                                                                                  \
    TEXT(movedToInbox)                                                                             \
    TEXT(moved)                                                                                    \
    TEXT(current)                                                                                  \
    TEXT(lastSyncTip)                                                                              \
    TEXT(closingAfterSend)                                                                         \
    TEXT(replyRescued)                                                                             \
    TEXT(noText)                                                                                   \
    TEXT(newMail)                                                                                  \
    TEXT(ccKind)                                                                                   \
    TEXT(bccKind)                                                                                  \
    TEXT(senderPlaceholder)                                                                        \
    TEXT(subject)                                                                                  \
    TEXT(mailPlaceholder)                                                                          \
    TEXT(addressPlaceholder)                                                                       \
    TEXT(searchMail)                                                                               \
    TEXT(searchContacts)                                                                           \
    TEXT(searchFolders)                                                                            \
    TEXT(noFolder)                                                                                 \
    TEXT(noContacts)                                                                               \
    TEXT(noMatch)                                                                                  \
    TEXT(pickHint)                                                                                 \
    TEXT(shortcuts)                                                                                \
    TEXT(settings)                                                                                 \
    TEXT(feedSection)                                                                              \
    TEXT(feedHint)                                                                                 \
    TEXT(generalSection)                                                                           \
    TEXT(generalHint)                                                                              \
    TEXT(theme)                                                                                    \
    TEXT(themeSystem)                                                                              \
    TEXT(themeLight)                                                                               \
    TEXT(themeDark)                                                                                \
    TEXT(wheel)                                                                                    \
    TEXT(wheelHint)                                                                                \
    TEXT(closeToTray)                                                                              \
    TEXT(closeToTrayHint)                                                                          \
    TEXT(autostart)                                                                                \
    TEXT(flaggedFirst)                                                                             \
    TEXT(feedKinds)                                                                                \
    TEXT(feedKindsHint)                                                                            \
    TEXT(shadows)                                                                                  \
    TEXT(shadowsMissing)                                                                           \
    TEXT(notifications)                                                                            \
    TEXT(notificationsHint)                                                                        \
    TEXT(checkUpdates)                                                                             \
    TEXT(checkUpdatesHint)                                                                         \
    TEXT(updateAvailable)                                                                          \
    TEXT(downloadFolder)                                                                           \
    TEXT(downloadFolderHint)                                                                       \
    TEXT(downloadAll)                                                                              \
    TEXT(inlineImages)                                                                             \
    TEXT(showInline)                                                                               \
    TEXT(hideInline)                                                                               \
    TEXT(noTray)                                                                                   \
    TEXT(open)                                                                                     \
    TEXT(quit)                                                                                     \
    TEXT(accountsSection)                                                                          \
    TEXT(accountsHint)                                                                             \
    TEXT(commandsSection)                                                                          \
    TEXT(commandsHint)                                                                             \
    TEXT(test)                                                                                     \
    TEXT(edit)                                                                                     \
    TEXT(save)                                                                                     \
    TEXT(cancel)                                                                                   \
    TEXT(addAccount)                                                                               \
    TEXT(add)                                                                                      \
    TEXT(accountName)                                                                              \
    TEXT(accountNameHint)                                                                          \
    TEXT(imapServer)                                                                               \
    TEXT(imapHint)                                                                                 \
    TEXT(smtpServer)                                                                               \
    TEXT(smtpHint)                                                                                 \
    TEXT(login)                                                                                    \
    TEXT(password)                                                                                 \
    TEXT(passwordHint)                                                                             \
    TEXT(passwordMissing)                                                                          \
    TEXT(noSmtp)                                                                                   \
    TEXT(defaultPort)                                                                              \
    TEXT(copyToSentHint)                                                                           \
    TEXT(on)                                                                                       \
    TEXT(off)                                                                                      \
    TEXT(passwordUnknown)                                                                          \
    TEXT(sendingVia)                                                                               \
    TEXT(copyToSent)                                                                               \
    TEXT(archiveByYear)                                                                            \
    TEXT(archiveByYearHint)                                                                        \
    TEXT(color)                                                                                    \
    TEXT(signature)                                                                                \
    TEXT(signatureHint)                                                                            \
    TEXT(context)                                                                                  \
    TEXT(contextHint)                                                                              \
    TEXT(contextNone)                                                                              \
    TEXT(contextChoose)                                                                            \
    TEXT(contextWindow)                                                                            \
    TEXT(contextWindowHint)                                                                        \
    TEXT(checkMail)                                                                                \
    TEXT(checkMailHint)                                                                            \
    TEXT(checkingMail)                                                                             \
    TEXT(suspectedSpam)                                                                            \
    TEXT(suspectedPhishing)                                                                        \
    TEXT(suspectedFraud)                                                                           \
    TEXT(suspectedMalware)                                                                         \
    TEXT(suspectedOther)                                                                           \
    TEXT(aiAssessment)                                                                             \
    TEXT(suspicionDelete)                                                                          \
    TEXT(suspicionRead)                                                                            \
    TEXT(aiSection)                                                                                \
    TEXT(aiHint)                                                                                   \
    TEXT(aiModel)                                                                                  \
    TEXT(aiPrivacyTitle)                                                                           \
    TEXT(aiPrivacy)                                                                                \
    TEXT(aiProgram)                                                                                \
    TEXT(aiProgramHint)                                                                            \
    TEXT(aiProgramPlaceholder)                                                                     \
    TEXT(aiNotFound)                                                                               \
    TEXT(aiNoModel)                                                                                \
    TEXT(aiNotRunning)                                                                             \
    TEXT(aiAboutClaude)                                                                            \
    TEXT(aiAboutOllama)                                                                            \
    TEXT(removeAccount)                                                                            \
    TEXT(removeHint)                                                                               \
    TEXT(purge)                                                                                    \
    TEXT(remove)                                                                                   \
    TEXT(defaultFolders)                                                                           \
    TEXT(defaultFoldersHint)                                                                       \
    TEXT(kindsMissing)                                                                             \
    TEXT(folderSync)                                                                               \
    TEXT(folderSyncTip)                                                                            \
    TEXT(defaultFolder)                                                                            \
    TEXT(defaultFolderTip)                                                                         \
    TEXT(backTip)                                                                                  \
    TEXT(searchTip)                                                                                \
    TEXT(composeTip)                                                                               \
    TEXT(settingsTip)                                                                              \
    TEXT(quitTip)                                                                                  \
    TEXT(syncTip)                                                                                  \
    TEXT(starTip)                                                                                  \
    TEXT(unstarTip)                                                                                \
    TEXT(unreadTip)                                                                                \
    TEXT(readTip)                                                                                  \
    TEXT(archiveTip)                                                                               \
    TEXT(trashTip)                                                                                 \
    TEXT(inboxTip)                                                                                 \
    TEXT(folderTip)                                                                                \
    TEXT(deleteTip)                                                                                \
    TEXT(indented)

#define TEXT_FIELD(name) const char* name;
#define TEXT_PROPERTY(name)                                                                        \
    Q_PROPERTY(QString name READ name CONSTANT)                                                    \
    QString name() const { return QString::fromUtf8(texts().name); }

struct Texts {
    SHOWN_TEXTS(TEXT_FIELD)
    const char* exitedWithCode;
    const char* crashed;
    const char* openFailed;
    const char* aiReportFiles;
    const char* aiReportNoFolder;
    const char* aiReportHits;
    const char* aiReportEarlier;
    const char* aiReportFolderTitle;
    const char* aiReportNoFolderLine;
    const char* aiReportEmptyFolder;
    const char* aiReportSkipped;
    const char* aiReportSearchTitle;
    const char* aiReportNoHits;
    const char* aiReportEarlierTitle;
    const char* aiContextCut;
    const char* aiContextNotText;
    const char* aiContextEmptyFile;
    const char* aiContextLimit;
    const char* aiContextFolder;
    const char* sentTo;
    const char* newMails;
    const char* kindOther;
    const char* now;
    const char* minutesAgo;
    const char* yesterday;
    const char* starred;
    std::array<const char*, 7> icons;
    std::array<const char*, 4> flags;
    std::array<const char*, 3> days;
    std::array<const char*, 7> weekdays;
    std::array<const char*, 12> months;
    std::array<DateLength, 3> dateLengths;
};

Lang langFrom(const QString& locale);
Lang lang();
const Texts& texts(Lang lang);
const Texts& texts();

class Strings : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON

public:
    using QObject::QObject;

    SHOWN_TEXTS(TEXT_PROPERTY)
    Q_INVOKABLE QVariantList dates(const QDateTime& when) const;
};
