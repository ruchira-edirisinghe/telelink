# TeleLink

<img src="assets/brand/icon.png" width="96" alt="">

A free and open source app for your Telegram account, on Android and Windows. It reconnects by itself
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

## Your data

There is no server of our own, no tracking and no ads of our own. The app talks to Telegram, and nobody else.

- [Privacy policy](PRIVACY.md)
- [Terms of use](TERMS.md)
- [Security, and how to report a problem](SECURITY.md)
- [Threat model](docs/THREAT-MODEL.md)

## Build it yourself

| Folder | What it is |
| --- | --- |
| `core` | Shared Rust engine: login, chats, messages, the reconnect rules and the sample chats |
| `android` | Kotlin and Jetpack Compose app |
| `desktop` | Rust and GPUI app |
| `bindgen` | Writes the Kotlin bindings for `core` |
| `tools` | Icon, licence and Android build scripts |

    cargo test -p telelink-core
    cargo build --release -p telelink-desktop
    bash tools/android-core.sh
    cd android && ./gradlew assembleDebug

You need Rust, for the desktop app also CMake, and for Android a JDK 17 and the Android SDK with NDK 27.3.13750724.
If CMake complains about old projects, set `CMAKE_POLICY_VERSION_MINIMUM=3.5`.

The apps then open with sample chats. To log in with your own build:

1. Get an API ID at https://my.telegram.org, under API development tools. It belongs to the app you build, not
   to the people who use it. They only need their phone number.
2. Copy `secrets.properties.example` to `secrets.properties` and fill it in. Git ignores that file. Never publish it.
3. Build [TDLib](https://github.com/tdlib/td) with the JSON interface. Put `libtdjson.so` in
   `android/app/src/main/jniLibs/<abi>/` and `tdjson.dll` next to `telelink.exe`.

A signed Android release also needs `android/keystore.properties` with `storeFile`, `storePassword`, `keyAlias`
and `keyPassword`. Git ignores that file too.

## Helping

Read [CONTRIBUTING.md](CONTRIBUTING.md) first. Changes reach `main` only through pull requests that pass the checks.

## Licence

Copyright (C) 2026 Ruchira Edirisinghe

TeleLink is free software: you can use it, change it and share it under the terms of the
[GNU General Public License](LICENSE), version 3 or any later version. It comes without any warranty.

It is built on TDLib, GPUI, gpui-kit, ntgcalls, Phosphor Icons, the Onest font, Backdrop by Kyant and many more.
All of them, with their licences, are in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).
