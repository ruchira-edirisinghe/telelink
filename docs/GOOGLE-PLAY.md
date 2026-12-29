# TeleLink on Google Play

What goes into the Play Console, so that every release says the same. The texts and pictures of the listing are in [`fastlane/metadata/android/en-US`](../fastlane/metadata/android/en-US).

## The bundle

    bash tools/android-core.sh
    cd android && ./gradlew bundleHighRelease

The result is `android/app/build/outputs/bundle/highRelease/app-high-release.aab`. Raise `versionCode` for every upload. All native libraries must support 16 KB memory pages.

## Store settings

| Field | Answer |
| --- | --- |
| Type and category | App, Communication |
| Contact email | ruchira.ed@proton.me |
| Website | https://ruchiraedirisinghe.is-a.dev/ |
| Privacy policy | https://github.com/ruchira-edirisinghe/telelink/blob/main/PRIVACY.md |
| Ads | No ads of our own. Telegram shows sponsored messages in some channels, so answer **yes, contains ads**. |
| Target age | 18 and over. The app is not made for children. |
| Government, financial, health app | No |

## App access

The reviewers cannot log in: Telegram sends the code to a phone number. Choose **All or some functionality is restricted** and write:

> TeleLink works with an existing Telegram account. No account is needed for the review: on the first screen tap "Agree and continue", then "Skip", then "Skip for now". The app opens with built-in sample chats, where messages, tags, search, reporting, blocking and all settings can be tried. Nothing is sent. To see the login, open Settings and tap "Leave sample chats".

## Content rating

Communication app. Users can talk to each other: **yes**. User content is shared: **yes**. Users can block and report: **yes**. Location can be shared with other users: **yes**, only when they send it. No purchases.

## User content

- The terms are accepted on the first screen, before anything else opens.
- **Report** is in the menu of every message from somebody else, and in the profile of people, bots, groups and channels. It goes to Telegram's moderators, who can remove content and accounts.
- **Block** is in the profile of every person.

## Data safety

The developer receives nothing. Data goes from the phone to Telegram, because the user asks for it. Answer for what leaves the phone:

| Data | Collected | Why |
| --- | --- | --- |
| Phone number, name, user ID | Yes | App functionality, account |
| Messages, photos, videos, voice messages, files | Yes | App functionality |
| Precise and approximate location | Yes, optional | Only when the user sends a place |
| Contacts | Yes, optional | Only people the user saves or sends |
| Emails, web history, analytics, crash logs, device IDs for ads | No | |

- Encrypted on the way: **yes**
- Shared with third parties: **no**. A transfer the user starts, to the service they use, does not count as sharing.
- Deleting data: logging out or uninstalling removes it from the phone. The Telegram account itself is deleted at https://my.telegram.org/auth?to=delete.
- Account creation: TeleLink does not create accounts.

## Permission declarations

**Foreground service, special use**

> TeleLink keeps the user's own connection to Telegram open, so that messages and calls arrive while the app is closed. The developer runs no server, so there is no push service that could wake the app. The user turns it on on the "Never miss a message" page and can switch it off in Settings, Notifications and sounds. Without it, incoming calls would not ring.

**Foreground service, microphone and camera**

> Used only during a voice or video call, so that the call goes on when the user opens another app.

**Photos and videos**

> TeleLink is a messenger. Its paperclip shows the user's gallery next to the camera, and sending photos and videos from it is a core feature that people use many times a day. The user can allow only some pictures, or refuse, and then the system's photo picker is used.

**Full screen intent**

> Used only for incoming voice and video calls. Calling is a core feature of the app.

For each one Google wants a short video: turn the connection on, close the app, receive a call.

## A new personal developer account

Google asks for a closed test with at least 12 testers for 14 days in a row before the app can go public.
