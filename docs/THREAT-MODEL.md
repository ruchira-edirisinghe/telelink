# Threat model

Who might want the user's data, what stops them, and where in the code that happens. Read [SECURITY.md](../SECURITY.md) first for the short version and for how to report a problem.

## What is worth protecting

1. **The login.** Whoever has the chat database and its key can act as the user.
2. **Messages, contacts and calls,** on the device and on the way.
3. **The user's API hash,** which could be used to run another app in their name.
4. **What the user adds here only:** tags, spam marks, wallpapers and settings.

## Where trust ends

```
 other people's messages, files, links, bots, ads      not trusted
 AI assistants, if the user switches one on            trusted only as far as the rules go
                      |
 Telegram's servers --+-- TDLib -- core -- app -- user's device
                      |                     |
 the other side of a call           other apps, other people at the device
```

Telegram's servers are trusted with ordinary chats, because that is how Telegram works. In secret chats and calls they are not.

## Threats and answers

| Threat | Answer | Where |
| --- | --- | --- |
| Someone reads the network | MTProto encryption by TDLib, Telegram's own library. TeleLink has no encryption protocol of its own. Web traffic without encryption is switched off on Android. | TDLib, `AndroidManifest.xml` |
| Telegram's servers read along | Secret chats and calls are encrypted from device to device. The key picture and the call's four emoji let both people check that nobody sits in between. | `Secret.kt`, `Call.kt`, `sheet.rs`, `call.rs` |
| Another app or a stolen disk image reads the chat database | It is encrypted with 32 random bytes. The key is wrapped by Android Keystore, or kept in Windows Credential Manager or the Mac's keychain. | `Store.kt` (`DatabaseKey`), `store.rs` (`key`) |
| The API hash is stolen from the device or the app | Every user brings their own, so none is built into the app. It is encrypted like the settings, never written to a log, never shown again, and kept out of Android's saved screen state. | `apikey.rs`, `vault.rs`, `Api.kt`, `api.rs` |
| The settings file gives away tags and chats | XChaCha20-Poly1305 with a separate key made from the database key. A changed file is refused. | `vault.rs` |
| A copy of the login lands in a backup or on another phone | Cloud backup and device transfer are off for everything. | `AndroidManifest.xml`, `no_backup.xml` |
| Someone picks up the unlocked device | App lock with the phone's own check, Windows Hello, or Touch ID and the Mac's password. While locked, notifications show neither name nor text, and nothing is marked as read. A single chat can be locked too: it asks the same way before it opens, and its notifications never show the text. | `Lock.kt`, `More.kt`, `lock.rs` |
| The phone's home screen tells who you write with | Android shows a person's picture in a notification only for a conversation it knows, by name and picture. TeleLink takes it off the list behind its icon three seconds later. A locked chat is never handed over. Locking a chat or leaving an account takes back what was. | `Alerts.kt` |
| Screens end up in screenshots or recent apps | Secret chats, protected chats and view-once media cannot be captured. Newer versions of macOS do not fully keep to that. With the app lock on, recent apps show no chats. | `MainActivity.kt`, `alert.rs` |
| A link starts a program, opens a file or logs in to a stranger's server | Only `https`, `http` and `tg` addresses leave the app. Characters that break out of a command line or hide the real address are encoded. The address behind a bot's button is shown before it opens. | `safety.rs` |
| A received file is a program | The desktop app opens only a fixed list of harmless types. Everything else is shown in its folder. Received files get Windows' internet mark or the Mac's quarantine mark. Android's own installer rules apply on the phone, and TeleLink has no permission to install apps. | `files.rs` |
| TeleLink looks through all your pictures and files | The paperclip lists them only when you open it, and keeps the list and the small pictures in memory. Nothing is sent before you choose it and press send. On Android you can allow only some pictures or none. Pictures are read with a limit on their unpacked size. | `Attach.kt`, `attach.rs` |
| A sticker, picture or pattern is made to exhaust or trick the app | Limits on unpacked size, and no access to other files from pictures. | `Media.kt`, `Wallpaper.kt`, `wall.rs`, `wallpaper.rs` |
| Another app sends TeleLink a forged request | Only the first screen can be opened from outside. Answering a call needs a random word that only our own notification has. Services, receivers and the file provider are closed. | `Alerts.kt`, `MainActivity.kt`, `AndroidManifest.xml` |
| The file provider hands out the database | Media folders are shared one by one. The database's folder is not among them. | `res/xml/files.xml` |
| Something is drawn over the login to steal the code | Android 12 and later hide other apps' overlays while logging in and on the lock screen. | `MainActivity.kt` |
| A planted library runs inside the desktop app | Libraries load only from the app's folder and from Windows, never from the current folder, the search path or another computer. TDLib is loaded by its full path. On macOS the hardened runtime ignores the variables that add libraries. | `guard.rs`, `store.rs`, `entitlements.plist` |
| A message tricks a connected AI assistant into sending something | Sending needs the user's yes in the app unless they freed that chat, and files always do. The assistant cannot say yes itself, change the rules, move a name the rules use, or type the commands that hand it a chat. Other people's words are quoted line by line. At most 20 messages go out a minute. | `mcp/src/service/`, `config.rs` |
| A chat tricks an assistant that carries out a `/tgmcp` wish | Only the user's own typed message starts one, never a forwarded one. It frees a single message in that one chat for 15 minutes, no file. If the assistant looks into any other chat first, that message waits for the user's yes too. The program that is started gets TeleLink's tools and nothing else, and runs in an empty folder. | `mcp/src/service/asking.rs`, `desktop/src/assist.rs` |
| An assistant reads what it should not | Off by default. Secret chats, login codes and hidden chats are treated as if they did not exist, and while the app is locked every call is refused. | `mcp/src/service.rs`, `tooling.rs` |
| An assistant sends or swaps a private file | Hidden folders, keys, passwords, browser data and the app's own folder are refused, links between files are followed first, and the file must be the same when the user says yes. | `mcp/src/files.rs`, `sending.rs` |
| Another program or a website talks to the assistants' door | It listens on this computer only, on a random port. Both sides prove that they know a secret made at every start, which lies in the user's own folder and never crosses the connection. | `mcp/src/link.rs` |
| The key for the assistant in the app is stolen, or sent elsewhere | It is encrypted with the other rules, never shown again and never exported. The app sends it to one fixed address over HTTPS, and follows no redirects. The key for a server of the user's own goes to that address only, and has to be entered again when the address changes. On a computer the system's curl sends it. It gets the key and the chat through its input, because every program can see what another one was started with. | `mcp/src/phone.rs`, `own.rs`, `Helper.kt`, `desktop/src/wire.rs` |
| A chat steers what the user's own server writes | The server has no tools: it sees one chat and returns words. TeleLink sends them to that chat only, under the same rules, and only if they come in the agreed form. Which chat it is never comes from a text. | `mcp/src/own.rs` |
| People in a chat make the assistant in the app answer without end | It stops by itself after two hours, and after 40 rounds in an hour. Each round has a limited number of steps. | `mcp/src/inside.rs`, `mind.rs` |
| Private text ends up in logs | TDLib's log is set to fatal errors only. | `tdjson.rs` |
| A dependency has a known hole or is swapped | Fixed versions with checksums, a check against the RustSec database for every change and every week, and pinned build steps. | `Cargo.lock`, `deny.toml`, `.github/` |
| A forged answer to the search for updates | It travels over HTTPS. Only the version and the name of a file are read from it, and only plain ones; the address is always our own page at GitHub. It opens in the browser: TeleLink never downloads or installs anything itself. | `updates.rs` |
| Bad code gets into the app | `main` takes changes only through pull requests that pass the checks. Pushes with secrets are blocked. | GitHub rules |

## What is left

- **Malware running as the user, or a rooted phone.** It can do what the user can do, including reading the key. No app can stop that.
- **Downloaded photos, videos and files are not encrypted.** On Android other apps cannot reach them. On a computer, programs of the same user can. Full disk encryption (BitLocker, FileVault) protects them when the device is switched off.
- **What an assistant has read is out of our hands.** It goes to the company behind it. An assistant can also be tricked into telling one chat what it read in another, if both are freed for sending.
- **Programs of the same user can read the secret for assistants** while the feature is on, and then use the same tools under the same rules.
- **The app lock is a cover, not encryption.** It stops people, not programs.
- **Ordinary cloud chats are readable by Telegram.** Use a secret chat when that matters.
- **A direct call shows both sides each other's IP address.** Settings, Privacy and security, Direct calls changes that.
- **The API hash has to be typed or pasted once,** so it can stay in the clipboard until something else is copied. It gives no access to the account or its chats.
- **The desktop app folder** can be written to by the user when it is not under Program Files, so a program of the same user could replace the app itself.

## When something changes

A pull request that adds a permission, a server, a file type that opens, a way in from other apps, or a place where data is stored must update this file.
