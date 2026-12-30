# TeleLink privacy policy

**Effective 28 December 2026**

TeleLink is an independent app for using your Telegram account on Android, Windows, macOS and Linux, made by **Ruchira Edirisinghe**. It is not made by Telegram. This policy covers all of them.

## In short

- The developer runs no server and receives none of your data.
- There are no trackers, no analytics and no ads of our own. Telegram shows sponsored messages in some channels, and its terms require every app to show them.
- The app talks to Telegram, and during a call to the person you are calling. Once a day it also asks GitHub for the newest version, which you can switch off. Nobody else, unless you switch on an AI assistant yourself.
- The developer never uses your messages to train AI.

## What goes to Telegram

TeleLink is a window to your Telegram account, so what you do in it goes to Telegram, just as in Telegram's own app: your phone number and login, messages, photos, files, voice messages, calls, contacts you save, your online status, when you read a message, and your account settings. Telegram's [privacy policy](https://telegram.org/privacy) says what it does with this.

- **Ordinary chats** are kept in Telegram's cloud. Telegram can technically read them.
- **Secret chats** are encrypted from your device to the other person's. They are kept on these two devices only.
- **Looking for GIFs** sends your search words to Telegram's own GIF bot.
- **Your profile pictures and bio** go to Telegram when you change them.
- **Translations and voice messages as text** are made by Telegram when you ask for them.
- **Your API details,** the API ID and hash you made at my.telegram.org, identify the app to Telegram when it connects.
- **Reports** about messages, people, groups or channels go to Telegram's moderators when you send one, with the reason you chose and the text you wrote.
- **Your location** is read only when you choose to send it, and goes into the chat you picked.
- **Your phone's address book** is not read. When you send a contact, you pick that one person.

## Calls

Calls are encrypted from device to device. If a direct connection is used, both people's devices see each other's IP address. You can limit that in **Settings, Privacy and security, Direct calls**. Otherwise the encrypted call goes through Telegram's servers.

## What stays on your device

- the chat database with your login, encrypted
- your API ID and API hash, encrypted
- your settings, tags, spam marks, starred messages, quick replies and locks, encrypted
- photos, videos and files you received or sent, and your own wallpapers, not encrypted
- the key for the encryption, in Android Keystore, Windows Credential Manager, the Mac's keychain or the password store of your Linux desktop
- which accounts are open, and whether you accepted the terms and finished the welcome screens

The SPAM tag is a guess made on your device. Nothing about it is sent anywhere. Only your own **Report** goes to Telegram.

Android's cloud backup and the copy to a new phone are switched off for TeleLink, because a copy of the login would be a copy of your account.

## AI assistants on a computer

TeleLink on a computer can let an AI assistant on your computer, one that speaks the Model Context Protocol, use your account. **This is off until you switch it on** in **Settings, AI assistants**, and TeleLink contains no assistant itself, unless you enter a server of your own.

- What a connected assistant reads leaves TeleLink: chat names, usernames, messages, files it saves for you, and who read a message. It goes to the program you connected and, with most assistants, on to the company that runs it. That company's privacy policy applies from then on. Choose one that does not train on what you give it: Telegram's API terms forbid using its data for that.
- Other people's messages are among what it reads. Hide chats from assistants if the people in them would not want that.
- Secret chats, Telegram's login codes and the chats you hide are never handed over.
- A wish you give with `/tgmcp` starts the assistant program on your computer for that one chat. A wish from your phone goes there through your own Saved Messages, so Telegram's cloud holds it like any other message.
- Your rules, saved names, guides, away replies and who got one are kept on your computer, encrypted.
- If you enter the address of a TeamClaude server of your own, TeleLink can answer wishes and the chats you hand over with `/reply` through it, without another program. Your computer then sends that server, directly and encrypted, the key you made there, your wish and the latest messages of that one chat with the names of the people in it. The server passes them on to the company behind the assistant. What it keeps is up to whoever runs it. Use this only with a server of your own and for your own requests. Anthropic asks apps that are built on Claude to use API keys, so a Claude subscription behind the server is at your own risk. The key is kept encrypted with your rules. Leave the address empty and save to remove both.
- Files an assistant saves for you go to the TeleLink folder in your Downloads, not encrypted.
- Away replies and urgent alarms are made on your computer, without any assistant.

## The AI assistant on a phone

TeleLink on Android can let an assistant answer for you without a computer. **This is off until you switch it on** in **Settings, AI assistants** and enter a key of your own. The page names the company behind the assistant.

- It works only when you ask for an answer with the robot button, or in a chat where you let it keep answering, for two hours at most.
- Your phone then sends that company, directly and encrypted, your key, your wish, and what the assistant reads: mostly the latest messages of that chat with the names of the people in it. It can also look up other chats if your wish needs it, but not those you hide from it. The developer of TeleLink receives nothing.
- If you enter the address of a TeamClaude server of your own, all of this goes to that server instead, with the key you made there. It passes it on to the company. What the server keeps is up to whoever runs it. For this it gets only the latest messages of the chat it answers in, no other chats. Use this only with a server of your own and for your own requests. Anthropic asks apps that are built on Claude to use API keys, so a Claude subscription behind the server is at your own risk. With both a key and a server entered, you choose which one answers, and the other one receives nothing.
- That company's terms and privacy policy apply to what it receives, and say how long it keeps it. Hide chats if the people in them would not want this.
- Secret chats, Telegram's login codes and the chats you hide are never handed over.
- Your key and your rules are kept on your phone, encrypted. Leave the key empty and save to remove it.

## New versions

Once a day, and when you choose **Settings, Updates, Search for updates**, TeleLink asks GitHub which version is the newest. The question holds nothing about you, your account or your chats. As with every connection, GitHub sees your IP address, and [its privacy statement](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement) applies. Switch off **Tell me about new versions** and TeleLink only asks when you want it. Nothing is downloaded or installed by itself. When you choose **Download**, TeleLink loads the new version from GitHub and checks it against the checksum published there. It is installed when you choose **Install**.

## Links

Links and places open in your browser or maps app. A place opens on OpenStreetMap when there is no maps app, and always on a computer. From then on the privacy policy of that site applies.

## Permissions on Android

- **Internet and network state:** connecting to Telegram.
- **Microphone:** calls and voice messages, only while you use them.
- **Camera:** video calls and taking photos, only while you use them.
- **Photos and videos:** showing your gallery behind the paperclip. You can allow only some pictures, or none: then the phone's own picker is used. Nothing is sent until you choose it and press send.
- **Location:** only when you send your location.
- **Notifications, full screen and vibration:** messages and incoming calls.
- **Run at startup and background service:** staying connected without Google's push service. You can switch this off in **Settings, Notifications and sounds**.
- **Hide overlays:** keeps other apps from drawing over the login and the app lock.

## Permissions on a Mac

- **Microphone and camera:** calls and voice messages, only while you use them.
- **Downloads, Desktop and Documents:** showing your pictures and files behind the paperclip. Nothing is sent until you choose it and press send.
- **Notifications:** messages and incoming calls.

## Keeping and deleting your data

- **Downloaded files:** Settings, Data and storage, Clear downloaded files.
- **Everything of an account on this device:** log out in the settings. Your cloud chats stay with Telegram, secret chats are gone. Your tags stay on the device, encrypted, in case you come back.
- **Everything of TeleLink on this device:** uninstall it, or clear its storage in Android's settings. On Windows, uninstall it and say yes when it asks about your data. If you use it without the installer, delete the app, the TeleLink folder in AppData\Local and the TeleLink entry in Credential Manager. On a Mac, delete the app, the folder TeleLink in Library/Application Support and the TeleLink entry in Keychain Access. On Linux, remove the package or the file, the folder TeleLink in ~/.local/share and the TeleLink entry in your password store.
- **Your Telegram account:** only Telegram can delete it, at https://my.telegram.org.

The developer holds no copy, so there is nothing to request from the developer.

## Children

TeleLink is not directed at children. Telegram's own age rules apply.

## Changes

A new version of this policy appears here with a new date. Earlier versions stay visible in the history of this file on GitHub.

## Contact

Ruchira Edirisinghe, ruchira.ed@proton.me
