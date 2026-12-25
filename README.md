# TeleLink

<img src="assets/brand/icon.png" width="96" alt="">

A free and open source app for your Telegram account, on Android, Windows and macOS. It reconnects by itself
instead of waiting on "Connecting".

> TeleLink is an independent, unofficial app that uses the Telegram API. It is not made by Telegram.

**Still early.** Everything has been tried with the built-in sample chats. Logging in and calling with real
accounts has not been tested widely yet.

## What it does

- Chats, groups, channels and secret chats, with photos, files, voice messages, stickers and polls
- Voice and video calls between two people
- Your own tags for chats, a catch-up message for what you missed, and a red SPAM mark for likely spam
- Search in everything, `/` commands for bots, scheduled messages
- Up to three accounts, eight colour themes, and wallpapers for each chat
- An app lock with fingerprint, face or PIN
- On a computer: AI assistants can read and write for you, by rules you set

## Get it

Download it from the [latest release](https://github.com/ruchira-edirisinghe/telelink/releases/latest):

| For | File | Needs |
| --- | --- | --- |
| Windows | `TeleLink-Setup-<version>.exe` | Windows 10 or later, 64 bit |
| Mac | `TeleLink-<version>.dmg` | macOS 14 with an Apple chip, macOS 12 with an Intel processor |
| Android | `telelink-<version>.apk` | Android 8 or later |

The computer apps are not signed with a paid certificate yet, so the system warns the first time:

- **Windows:** choose **More info**, then **Run anyway**.
- **Mac:** drag TeleLink into Applications and open it. After the warning, open **System Settings, Privacy & Security**,
  scroll down and choose **Open Anyway**. After an update, the Mac may ask once for your password, so that TeleLink
  can reach the key to its own chats.

Calls do not work on Macs with an Intel processor, because nobody makes the call library for them. The rest does.

## Your own API details

Telegram lets an app log in only with an **API ID** and an **API hash**. TeleLink comes without any: you make your
own at [my.telegram.org](https://my.telegram.org), once, for free. The app shows every step, opens the right pages
and checks what you enter. You can skip that and look around with sample chats first.

The details work like a password. They are kept encrypted on your device and go to Telegram only.

## AI assistants (Windows and Mac)

TeleLink on a computer can be an MCP server, so an AI assistant on it can work with your account over the
connection the app already has. No second login and no second set of API details are needed.

1. Switch it on in **Settings, AI assistants**.
2. Open **Connect an assistant** and copy the command or the JSON into your assistant's settings.
3. Decide which chats it may write to freely, which ones need your yes, and which it never sees.

By default every message waits until you say yes in the app. Files always do. The same page has saved names, guides,
a line under each message, away replies, urgent alarms, pauses by moderators, and desks for several assistants.
TeleLink has to be open for all of this.

The tools and settings follow [telegram-mcp](https://github.com/iddhi-sulakshana/telegram-mcp) by Iddhi Sulakshana,
and its `config.json` can be brought over. Its pushes to a phone are not part of TeleLink.

## Your data

There is no server of our own, no tracking and no ads of our own. The app talks to Telegram, and to nobody else
unless you connect an AI assistant yourself.

- [Privacy policy](PRIVACY.md)
- [Terms of use](TERMS.md)
- [Security, and how to report a problem](SECURITY.md)
- [Threat model](docs/THREAT-MODEL.md)

## Build it yourself

| Folder | What it is |
| --- | --- |
| `core` | Shared Rust engine: login, chats, messages, the reconnect rules and the sample chats |
| `mcp` | The MCP server for AI assistants, and the rules it follows |
| `android` | Kotlin and Jetpack Compose app |
| `desktop` | Rust and GPUI app |
| `bindgen` | Writes the Kotlin bindings for `core` |
| `tools` | Icon, licence, Android and macOS build scripts |

    cargo test -p telelink-core -p telelink-mcp
    cargo build --release -p telelink-desktop
    bash tools/android-core.sh
    cd android && ./gradlew assembleDebug

You need Rust, for the desktop app also CMake, and for Android a JDK 17 and the Android SDK with NDK 27.3.13750724.
If CMake complains about old projects, set `CMAKE_POLICY_VERSION_MINIMUM=3.5`.

The apps then open with sample chats. To log in with your own build:

1. Build [TDLib](https://github.com/tdlib/td) with the JSON interface. Put `libtdjson.so` in
   `android/app/src/main/jniLibs/<abi>/` and `tdjson.dll` next to `telelink.exe`.
2. Follow the steps in the app to enter your own API details. No key is ever built into the app.

A signed Android release also needs `android/keystore.properties` with `storeFile`, `storePassword`, `keyAlias`
and `keyPassword`. Git ignores that file. `./gradlew bundleRelease` makes the bundle for Google Play, and
[docs/GOOGLE-PLAY.md](docs/GOOGLE-PLAY.md) has the answers for its forms.

The Windows installer needs [Inno Setup 6](https://jrsoftware.org/isinfo.php): `py tools/installer.py` puts it
into `dist`. It installs for one user, without administrator rights.

On a Mac, `bash tools/macos-tdlib.sh` builds TDLib and `bash tools/macos-part.sh` the app for that Mac's processor.
`tools/macos-app.sh` joins the parts of both kinds of Mac into one app and packs the `.dmg`. The macOS check on GitHub
does all of this, and keeps the result with each run.

## Helping

Read [CONTRIBUTING.md](CONTRIBUTING.md) first. Changes reach `main` only through pull requests that pass the checks.

## Licence

Copyright (C) 2026 Ruchira Edirisinghe

TeleLink is free software: you can use it, change it and share it under the terms of the
[GNU General Public License](LICENSE), version 3 or any later version. It comes without any warranty.

**Making your own app from it? Please do, and give credit.** The [additional terms](NOTICE) under section 7 of the
licence require every version made from TeleLink to keep the copyright notices and to show this line in its About screen:

> Based on TeleLink by Ruchira Edirisinghe
> https://github.com/ruchira-edirisinghe/telelink

Your version also needs to say that it is a different one, with its own name and logo.

It is built on TDLib, GPUI, gpui-kit, ntgcalls, Phosphor Icons, the Onest font, Backdrop by Kyant and many more.
All of them, with their licences, are in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).
