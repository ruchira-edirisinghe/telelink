# TeleLink

An unofficial Telegram client for Android and the desktop. It reconnects by itself instead of
waiting on "Connecting".

| Folder | What it is |
| --- | --- |
| `core` | Shared Rust engine: login, chats, messages, the reconnect rules and the sample chats |
| `android` | Kotlin and Jetpack Compose app |
| `desktop` | Rust and GPUI app |
| `bindgen` | Writes the Kotlin bindings for `core` |
| `tools` | Icon and Android build scripts |

## Logging in

People who use TeleLink only need their phone number. The API ID below belongs to the app, not to the
person: whoever builds TeleLink gets one once, and everybody who installs that build shares it.

1. Get an API ID at https://my.telegram.org, under API development tools.
2. Copy `secrets.properties.example` to `secrets.properties` and fill it in. Git ignores that file.
3. Build TDLib from https://github.com/tdlib/td with the JSON interface. Put `libtdjson.so` in
   `android/app/src/main/jniLibs/<abi>/` and `tdjson.dll` next to `telelink.exe`.

Without these the apps open with sample chats.

## Building

    bash tools/android-core.sh
    cd android && ./gradlew assembleRelease
    cargo build --release -p telelink-desktop
    cargo test -p telelink-core

## Credits

TDLib (Boost), Phosphor Icons (MIT), Onest (OFL), Backdrop by Kyant (Apache-2.0), GPUI and
gpui-kit (Apache-2.0). Not affiliated with Telegram.
