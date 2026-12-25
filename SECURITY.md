# TeleLink security

## Report a problem

Please report a security problem privately, not in a public issue:

- on GitHub, open the Security tab of this repository and choose **Report a vulnerability**, or
- write to ruchira.ed@proton.me.

Say what you did, what happened, and which version and system you used. Please never send your login, your chat database or other people's messages. You get an answer within a week. Fixes are made for the latest version only, and you are named in the release notes if you like.

You may test on your own accounts and devices. Please do not test on other people's accounts or on Telegram's servers. Problems in Telegram itself belong in [Telegram's bug bounty program](https://core.telegram.org/bug-bounty).

## How your data is protected

- **On the way:** the connection to Telegram is made by TDLib, Telegram's own library. TeleLink adds no encryption protocol of its own.
- **Secret chats and calls:** encrypted from device to device, with a key picture or four emoji to compare.
- **On the device:** the chat database and your settings are encrypted. The key is random, and kept with Android Keystore, in Windows Credential Manager, in the Mac's keychain or in the password store of a Linux desktop.
- **App lock:** fingerprint, face, PIN or the Mac's password after a while away, with names and texts hidden from notifications.
- **Backups:** off, so your login does not travel to other devices.
- **Links:** only web and Telegram links open. The address behind a bot's button is shown first.
- **Files:** on a computer only harmless kinds open directly, and received files carry the system's internet mark.
- **Other apps:** they cannot answer calls, reach the chat database or draw over the login.
- **Releases:** signed on Android. Compare the checksum in the release notes with your download.

The [threat model](docs/THREAT-MODEL.md) goes through each danger and names the code that answers it.

## What it does not protect against

- **A device that is already taken over,** by malware or by somebody who knows your PIN.
- **Files you downloaded.** They are not encrypted a second time. Use device encryption on Windows and FileVault on a Mac.
- **Telegram reading ordinary chats.** Only secret chats and calls are hidden from Telegram.
- **The other person.** They can always keep what you send them.

No app can promise that it can never be broken into. TeleLink has not been checked by an independent security company.

## Known weak spots

- The Android build of TDLib still uses OpenSSL 1.1.1w, the version Telegram's own build script chooses. It no longer gets free security updates.
- The call library is a release candidate.
- Some libraries of the desktop app are no longer maintained. None of them has a known hole. The list is in [deny.toml](deny.toml).
- The Windows and macOS apps are not signed with a paid certificate yet, so the system warns when they are started for the first time.
- On macOS, TDLib is loaded without a check of who signed it, because the app has no signature with a name. The variables that load strange libraries are still ignored.
- On Linux there is no app lock yet, windows with secret chats can be recorded, and received files are not marked as coming from the internet.
- Since macOS 15, some programs can record windows that asked not to be recorded, also those with secret chats.

## Protect your account

- Turn on **two-step verification** in Settings, Privacy and security.
- Look at **Devices** now and then, and log out what you do not know.
- Never give a login code to anybody. TeleLink's maker will never ask for one.
- Only install TeleLink from this repository's releases, or build it yourself.
