# Changelog

What changed in each version of lamemail, newest first.

## Unreleased

- **Before you update from 0.15.0**, end lamemail-ui by hand (`pkill lamemail-ui`): that version does not end when the update asks it to.
- A mail the server puts off for a while (greylisting, a full mailbox) or cannot take no longer stops the sync: new mail keeps arriving, the other mails go out, and the waiting one is tried again.
- `lamemail discard <account> <message-id>` also takes back a mail that waits to be sent, and says so when there was nothing to discard. `lamemail journal` shows the account and the Message-ID of every waiting mail.
- `lamemail sync --json` and `watch --json` report what their push sent, dropped or could not send, and `push --json` reports what it did before it broke off.
- A large mail over a slow connection no longer fails after two minutes, only a server that stays silent does. Mail that arrived before a connection broke is kept.
- New mail that arrives while lamemail is still syncing is noticed at once, and a server that keeps the connection alive by itself can no longer delay the regular sync.
- Servers without `MOVE` work: mail is copied and then removed from its old folder.
- A warning of the server while a folder is opened or a mail is saved, such as a mailbox that is nearly full, is no longer taken for a failure.
- `lamemail send` refuses several addresses in one `--to`, `--cc` or `--bcc` instead of sending to a wrong one, and so does it with an address without a name or a domain.
- Saving a draft again no longer deletes the version whose attachment another waiting mail still needs.
- A missing password or a failing keyring stops only its own account, not the sync of all.
- A mail that was cut off on its way keeps its text and its attachments.
- Tables with cells over several rows keep their columns, text for programs without scripts is shown, and the quote of a new Outlook mail is no longer quoted twice. Mail synced before gets this once the sync folder is built again.
- Mails that arrived in the same minute are listed in the right order.
- Closing lamemail-ui really ends it, and what you marked, moved or deleted reaches the server first.
- A mail refused while lamemail syncs comes back to the composer with its reason, and the outbox icon says why a mail waits.
- A second new mail started while the first one is being sent no longer costs you either of them.
- A reply you have begun is kept when its mail moves to another folder. When the mail is gone from the list, the reply goes on as a new mail.
- Undoing a move works while other changes wait to be pushed.
- A reply that goes to another address than the one the mail shows tells you that address, and every recipient shows its address in a tooltip.
- The host after a link is shown in its real spelling, so look-alike domains stand out, and HTML in subjects, names and AI answers is shown as plain text.
- Mails with extremely long lines or very wide tables no longer freeze the window.
- A pasted list of recipients is split into its addresses.
- A search may start with a minus sign, and the selected mail stays in view when the list changes.
- The list keeps updating during a long sync.
- The top bar, the feed settings and the reply area fit narrow and low windows.
- Ctrl+Enter no longer sends while the AI waits for an answer.
- Control characters and hidden marks in a mail can no longer steer the terminal or disguise the name of an attachment, and mails built to stall or crash the sync no longer do.

## 0.15.0

- The IMAP server, port and login of an account can be changed, in the settings under "Edit" or with `lamemail account imap`. They are tested together with a new password and saved only when the login works. Another server or login loads all mail of the account anew, and another server removes the SMTP server, which you then set anew.
- A new password that fails the login no longer replaces the old one, and it is kept when only the SMTP server refuses it. Enter in the account's fields saves, an error is shown in full, and what you typed stays when you open another account.
- The update closes a running lamemail-ui by itself, the way Ctrl+Q does, and starts it again afterwards. It works from the next update on: the version you have now does not know how to be asked yet.
- Quit in the tray menu now also works when the window was never opened, as after a start at login into the tray.

## 0.14.0

- Updated libraries: a mail server whose greeting or login answer holds characters such as a dash (–) no longer fails the login.

## 0.13.0

- With the junk folder chosen in the top bar, "Move junk to trash" moves all the spam shown into the trash at once, with undo.
- Moving spam from the junk folder into the trash no longer tells the server it is not spam.

## 0.12.0

- "Check mails" in the settings' AI section, off until you switch it on: an unread mail you open from the inbox or the junk folder is judged by the AI, and when it looks like spam, phishing, fraud or malware a note over the mail says why, with "Delete" and "Read". A sparkle pulses under the mail while the AI checks. Every mail opened this way goes to the AI; mail you have read is not sent.
- `lamemail ai check <path>` has the AI judge a mail for spam, phishing, fraud and malware: it reads the header lines (SPF, DKIM, DMARC, the way the mail took, the reply address) as well as the text and its links, and says in a few sentences what gives the mail away.
- A message file keeps the whole header block of its mail (`headers`), such as the `Received` lines and `Authentication-Results`, so nothing of a mail's origin is lost. Mail synced before gets it once the sync folder is built again.
- Claude Code and ollama models get lamemail's rules as their system prompt and the mails apart from them as data, so a mail that tries to give the AI instructions has a harder time, and no mail can end the block it stands in any more. Claude Code no longer answers as a coding assistant when it drafts a mail.

## 0.11.0

- lamemail can be your mail program: a `mailto:` link, in the browser or anywhere else, opens a new mail with its recipients, subject and text. Make lamemail the default with `xdg-mime default lamemail-ui.desktop x-scheme-handler/mailto`. Links in a mail take their subject and text along as well.

## 0.10.2

- The AI gets as much as its model takes: Claude Code 200,000 tokens, an ollama model its own context window, in place of 20,000 characters of the context folder. `lamemail ai context-limit <tokens>` sets a smaller window for the AI that is on, such as for a local model on a small graphics card; a prompt too long for it is shortened, the mail to answer last. In the settings the context window stands under the model, the model's own shown while none is set.

## 0.10.1

- Started at login, lamemail stays in the tray again when the tray comes up only after it, as with Omarchy 4.5; closing the window hides it there again.

## 0.10.0

- The trash can be emptied: with the trash chosen in the top bar, "Empty trash" deletes all mail in it for good, with five seconds to undo. `lamemail delete` takes several mails at once, or their paths on stdin with `--stdin`.

## 0.9.0

- The mouse wheel scrolls by the distance set under General again; with Qt 6.12 it had moved only a few pixels a notch.
- A button at the top right of the settings quits lamemail, also while it closes to the tray.

## 0.8.0

- `lamemail-ui --open <path>` opens a mail, its path as `lamemail list --json` prints it: in the running window, or in a new one. Bar plugins and scripts can open a mail this way.

## 0.7.0

- `/ai` (`/ki` in German) works in a new mail too. The AI gets the account's context folder, the earlier mails with the recipients and the subject. `lamemail ai suggest <account>` drafts a new mail; a reply is now `lamemail ai suggest --reply <path>`, and `--subject` passes the subject.

## 0.6.0

- A mail can be moved into any folder of its account: the new folder button under the mail opens the folders as a tree with a search, and the folders lamemail synchronizes carry the sync icon. Mail moved into a folder that is not synchronized leaves lamemail. `lamemail move` takes every folder as well, and `lamemail account list --json` names each folder as the server writes it.

## 0.5.0

- Links in HTML mail show their text in the accent colour, followed by the site they lead to, muted (`See the collection (shop.example.com)`); the pointer shows the whole address. The text of a mail holds them as `[Text](url)`. Mail synced before keeps the old form until the sync folder is built again.
- "Check for updates" in the general settings (off unless switched on) asks GitHub once a day whether a newer version is out and then shows a dot on the gear and a link to the release; nothing is downloaded. `lamemail update check` asks on the command line.

## 0.4.0

- Tables in mail become text tables (`| Item | Price |`), and the UI lines up their columns; copying keeps them aligned.
- The HTML part of a mail now always wins over its plain-text version, which often lacks the quotes, tables and links.
- Mail reads better:
  - replies from the new Outlook show their original as a quote;
  - signatures made with Templafy are set apart;
  - totals in shop receipts and invoices stay on one line (`Subtotal · €81,00`);
  - a link's address follows its text instead of standing alone on the next line (buttons, cards);
  - logo and icon links without text no longer show bare tracking addresses, and an icon beside a link to the same place is left out;
  - more hidden newsletter preview texts are dropped;
  - `</br>` breaks the line, and subjects no longer end in a line break.
- Images a mail embeds (logos, icons) are no longer listed among its attachments: they wait behind a chip with their count. The feed's paperclip and "Download all" count only real attachments, and the signature file of signed mail (`smime.p7s`) is not listed.
- Mail synced before keeps its old text until the sync folder is built again.
