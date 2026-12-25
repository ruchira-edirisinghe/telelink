<div align="center">

<img src="assets/brand/icon.png" width="112" alt="TeleLink icon">

# TeleLink

**Your Telegram, calmer and faster.**<br>
A free and open source app for Android, Windows, Mac and Linux.

[![Latest release](https://img.shields.io/github/v/release/ruchira-edirisinghe/telelink?label=download&color=1FA391)](https://github.com/ruchira-edirisinghe/telelink/releases/latest)
[![Licence](https://img.shields.io/badge/licence-GPL--3.0--or--later-1FA391)](LICENSE)

[Download](#download) · [First start](#first-start) · [Assistants](#let-an-assistant-help) · [Your data](#your-data) · [Build it](#build-it-yourself) · [Credits](#thank-you)

</div>

<img src="docs/pictures/telelink.webp" alt="TeleLink on a computer and on a phone, with the sample chats">

> TeleLink is an independent, unofficial app that uses the Telegram API. It is not made by Telegram.

## Why another one

Telegram's own app can sit on "Connecting" for minutes. TeleLink notices a dead connection, starts a new one by itself
and shows your chats in the meantime. Everything else grew around that: one calm list, real chat bubbles, and settings
you can read without a manual.

## What you get

**Chatting**
- Private chats, groups, channels and secret chats, with photos, videos, files, voice messages, polls and places
- Emoji, stickers and GIFs in one picker, replies by swiping, drafts, scheduled messages, `/` commands
- Faces and names beside group messages, and a green dot for people who are online
- Voice and video calls between two people

**Keeping order**
- Your own tags, a catch-up card for what you missed, and a red SPAM mark for likely spam
- Search in everything. Hold a chat to read it without opening it
- Up to three accounts

**Making it yours**
- Telegram's own colour themes with their backgrounds, and eight more
- Five fonts, any text size, round or square bubbles, big or small list, and a wallpaper for each chat
- Several profile pictures as a slideshow, and your bio

**Staying in control**
- Choose what downloads by itself for private chats, groups and channels, or for a single chat
- An app lock with fingerprint, face or PIN. It is off until you choose it
- No tracking, and no server of our own

<img src="docs/pictures/phone.webp" alt="Four screens of the phone app: chats, a group, themes and settings">

## Download

Everything is in the [latest release](https://github.com/ruchira-edirisinghe/telelink/releases/latest).

| For | File | Needs |
| --- | --- | --- |
| Android | `telelink-<version>.apk` | Android 8 or later |
| Windows | `TeleLink-Setup-<version>.exe` | Windows 10 or later, 64 bit |
| Mac | `TeleLink-<version>.dmg` | macOS 14 with an Apple chip, macOS 12 with an Intel processor |
| Ubuntu, Debian, Mint | `.deb` | Ubuntu 22.04 or later, or as new, 64 bit |
| Other Linux | `.AppImage` or `.tar.gz` | glibc 2.35 or later, a graphics driver with Vulkan or OpenGL, 64 bit |

The apps are not signed with a paid certificate yet, so your system warns the first time.

<details>
<summary><b>Windows</b> says it protected your PC</summary>

Choose **More info**, then **Run anyway**.
</details>

<details>
<summary><b>Mac</b> says it cannot check the app</summary>

Drag TeleLink into Applications and open it. After the warning, open **System Settings, Privacy & Security**, scroll
down and choose **Open Anyway**. After an update, the Mac may ask once for your password, so that TeleLink can reach the
key to its own chats. Calls do not work on Macs with an Intel processor, because nobody makes the call library for them.
</details>

<details>
<summary><b>Android</b> asks about unknown apps</summary>

Allow your browser or file manager to install apps, then open the file again.
</details>

<details>
<summary><b>Linux</b>: how to start it</summary>

- `.deb`: `sudo apt install ./<file>.deb`
- AppImage: make the file executable, then open it.
- TeleLink keeps the key to your chats in your desktop's password store. GNOME Keyring and KWallet both work. Without
  one you can look at the sample chats, but not log in.
</details>

**Still early.** Everything has been tried with the built-in sample chats. Logging in and calling with real accounts has
not been tested widely yet, so [tell me](https://github.com/ruchira-edirisinghe/telelink/issues) what goes wrong.

## First start

1. **Look around.** The sample chats need no account.
2. **Get your own API details.** Telegram lets an app log in only with an **API ID** and an **API hash**. TeleLink comes
   without any: you make yours at [my.telegram.org](https://my.telegram.org), once, for free. The app shows every step,
   opens the right pages and checks what you enter.
3. **Log in** with your phone number or a QR code. TeleLink then gets your chats ready once, with a bar that shows how
   far it is.

The API details work like a password. They are kept encrypted on your device and go to Telegram only.

<img src="docs/pictures/desktop.webp" alt="The desktop app in a dark and in a light theme">

## Let an assistant help

TeleLink on a computer can be an MCP server, so an AI assistant on it can work with your account over the connection the
app already has. No second login is needed. This is off until you switch it on.

1. Switch it on in **Settings, AI assistants**.
2. Open **Connect an assistant** and copy the command or the JSON into your assistant's settings.
3. Decide which chats it may write to freely, which ones need your yes, and which it never sees.

**`/tgmcp` in any chat.** Tap the robot beside the message field and say what you want, such as *"tell them I will be ten
minutes late"*. An assistant program on your computer reads that chat and
writes the reply; the app says which one it needs. From the phone, the wish travels through your own
Saved Messages, and TeleLink has to be open on the computer.

By default every message waits until you say yes. Files always do. The same page has saved names, guides, a line under
each message, away replies, urgent alarms, and desks for several assistants. The rules and tools follow
[telegram-mcp](https://github.com/iddhi-sulakshana/telegram-mcp), and its `config.json` can be brought over.

## Your data

There is no server of our own, no tracking and no ads of our own. The app talks to Telegram, and to nobody else unless you
connect an AI assistant yourself.

[Privacy policy](PRIVACY.md) · [Terms of use](TERMS.md) · [Security, and how to report a problem](SECURITY.md) · [Threat model](docs/THREAT-MODEL.md)

## Build it yourself

| Folder | What it is |
| --- | --- |
| `core` | Shared Rust engine: login, chats, messages, the reconnect rules and the sample chats |
| `mcp` | The MCP server for AI assistants, and the rules it follows |
| `android` | Kotlin and Jetpack Compose app |
| `desktop` | Rust and GPUI app |
| `bindgen` | Writes the Kotlin bindings for `core` |
| `tools` | Icons, pictures, licence texts, and the build scripts for each system |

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

On Linux, `bash tools/linux-needs.sh` installs what the build needs, `bash tools/linux-tdlib.sh` builds TDLib and
`bash tools/linux-app.sh` packs the `.deb`, the AppImage and the `.tar.gz`. This is made for Ubuntu 22.04.

## Helping

Bug reports, ideas and pull requests are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) first. Changes reach `main` only
through pull requests that pass the checks.

## Thank you

TeleLink stands on the work of others:

| | |
| --- | --- |
| [telegram-mcp](https://github.com/iddhi-sulakshana/telegram-mcp) by Iddhi Sulakshana | the tools and rules for AI assistants |
| [TDLib](https://github.com/tdlib/td) by Telegram | the library that talks to Telegram |
| [GPUI](https://gpui.rs) by Zed Industries | draws the desktop app |
| [GPUI Component](https://github.com/longbridge/gpui-component) by Longbridge | text fields and scroll bars on the desktop |
| [NTgCalls](https://github.com/pytgcalls/ntgcalls) | voice and video calls |
| [Backdrop](https://github.com/Kyant0/AndroidLiquidGlass) by Kyant | the glass on Android |
| [Phosphor Icons](https://phosphoricons.com) | every small icon, and the drawings behind the chats |
| Onest, Inter, Nunito, Lora and Atkinson Hyperlegible | the fonts |

All parts, with their licences, are in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).

## Licence

Copyright (C) 2026 Ruchira Edirisinghe

TeleLink is free software: you can use it, change it and share it under the terms of the
[GNU General Public License](LICENSE), version 3 or any later version. It comes without any warranty.

**Making your own app from it? Please do, and give credit.** The [additional terms](NOTICE) under section 7 of the
licence require every version made from TeleLink to keep the copyright notices and to show this line in its About screen:

> Based on TeleLink by Ruchira Edirisinghe
> https://github.com/ruchira-edirisinghe/telelink

Your version also needs to say that it is a different one, with its own name and logo.

---

Made by [Ruchira Edirisinghe](https://ruchiraedirisinghe.is-a.dev/)
