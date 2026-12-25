# Helping with TeleLink

TeleLink is free and open. You are welcome to help.

## How a change gets in

1. **Open an issue first** and say what is wrong or what you would like. That saves you work if it does not fit the app.
2. Fork the repository, make the change on a branch, and open a pull request. One change per pull request.
3. The checks have to pass, and every pull request is read before it goes in.

`main` and the release tags are protected: no direct pushes, no force pushes, no deleting.

## What cannot go in

TeleLink follows [Telegram's API terms](https://core.telegram.org/api/terms), because breaking them would put everybody's access at risk. So please no:

- hiding of read receipts, online status or typing
- removing or hiding of sponsored messages
- saving of messages that were deleted, or of view-once media
- false views or members, bulk messages or collecting data about people
- use of messages to train AI models

## Before you open a pull request

- Run `cargo test -p telelink-core`, and `cargo test -p telelink-desktop` or the Android build for the app you changed.
- Say on which device you tried it. Without a Mac, the macOS check builds and opens the app for you. The sample chats work without an account or an API ID.
- Keep the promises in the [privacy policy](PRIVACY.md): no tracking, no ads of our own, no server of our own.
- A change to permissions, storage, links or files also needs a change to the [threat model](docs/THREAT-MODEL.md).
- Never commit or build in an API ID, a key or a login, not even an old one.
- Only add code and pictures that you made or that have a licence allowing this use.
- Your change is published under the same [licence](LICENSE) as the rest, GPL-3.0-or-later with the [additional terms](NOTICE) on credit.

## Found a security problem?

Please do not open an issue. Follow [SECURITY.md](SECURITY.md) to report it privately.
