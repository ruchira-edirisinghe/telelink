use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum ChatKind {
    Person,
    Group,
    Channel,
    Bot,
    Saved,
}

/// How messages can be deleted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct Deletable {
    pub for_me: bool,
    pub for_all: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum Filter {
    All,
    Unread,
    Groups,
    Channels,
    Archived,
    Folder { id: i32 },
    /// Chats with one of the user's own tags, archived ones too.
    Tag { id: i32 },
    /// The unread chats behind the catch-up message.
    CatchUp,
}

/// A word the user puts on chats to find them again. Kept on this device only; nobody else sees it.
#[derive(Clone, Debug, PartialEq, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct Tag {
    pub id: i32,
    pub name: String,
    /// One of the eight colours the apps have for tags.
    pub color: u8,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Folder {
    pub id: i32,
    pub name: String,
}

/// An end-to-end encrypted chat. It lives only on the two devices that made it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum Secret {
    /// Waiting until the other person is online.
    Pending,
    Ready,
    Closed,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct ChatRow {
    pub id: i64,
    pub title: String,
    /// Hidden words are drawn as "▒", one for each letter.
    pub preview: String,
    /// Seconds since 1970, or 0 when the chat is empty.
    pub time: i64,
    pub unread: u32,
    pub kind: ChatKind,
    pub pinned: bool,
    pub muted: bool,
    pub online: bool,
    /// When they were last online: seconds since 1970, or -1 for lately, -2 for this week, -3 for this month.
    /// 0 if Telegram does not say.
    pub seen: i64,
    /// How many people are in a group or channel, and how many of them are online. 0 if it is not known.
    pub members: u32,
    pub here: u32,
    pub avatar: Option<String>,
    /// The other person, or 0 for groups and channels.
    pub user_id: i64,
    pub archived: bool,
    /// False in channels the user only reads.
    pub can_send: bool,
    /// "typing", "Asha is choosing a sticker" and so on, and the picture that moves with it.
    pub activity: Option<String>,
    pub act: Option<Act>,
    /// How far the last message got, if the user sent it.
    pub sent: Option<Delivery>,
    /// Set for end-to-end encrypted chats.
    pub secret: Option<Secret>,
    /// Saving and forwarding are not allowed here.
    pub protected: bool,
    /// Seconds until new messages delete themselves, or 0.
    pub timer: i32,
    /// In the order the user keeps them.
    pub tags: Vec<Tag>,
    /// A person who is not in the contacts.
    pub unsaved: bool,
    /// Looks like spam. Never true for contacts.
    pub spam: bool,
    /// False for public groups and channels the user only looks at.
    pub joined: bool,
    /// The user may change the group or channel, or look after its members.
    pub manages: bool,
    /// Messages that mention the user, and reactions to theirs, not seen yet.
    pub mentions: u32,
    pub hearts: u32,
    /// The group is split into topics.
    pub topics: bool,
    /// People waiting to be let in.
    pub waiting: u32,
    /// There are messages to be sent later.
    pub scheduled: bool,
    /// Opens only with this device's fingerprint, face or PIN.
    pub locked: bool,
    pub premium: bool,
    /// The custom emoji next to the name, or 0. `Engine::art` has its picture.
    pub status: i64,
    /// Which of Telegram's name colours the person has.
    pub accent: i32,
    /// Telegram checked that this is who it says.
    pub verified: bool,
}

/// What somebody does in a chat right now. Each has its own small moving picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum Act {
    Type,
    /// Recording a voice message.
    Speak,
    /// Recording a video.
    Film,
    /// A photo, video or file goes up.
    Send,
    Sticker,
    Play,
}

/// Somebody who does something, or who has seen something.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Doer {
    pub id: i64,
    pub name: String,
    pub avatar: Option<String>,
    pub act: Act,
    /// "typing", "sending a file".
    pub words: String,
}

/// Who has seen a message. With a single other person there is only the time they read it, in seconds since 1970.
#[derive(Clone, Debug, Default, PartialEq, uniffi::Record)]
pub struct Seen {
    pub at: i64,
    pub people: Vec<Doer>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum Delivery {
    Received,
    Sending,
    Sent,
    Read,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum Body {
    Text,
    /// One emoji by itself. It moves, and `media` is its picture. `seconds` is what a die shows.
    Emoji,
    Photo,
    Video,
    Gif,
    Voice,
    VideoNote,
    Sticker,
    File,
    Audio,
    Location,
    Contact,
    Poll,
    Call,
    /// Something that happened in the chat, such as a new member.
    Notice,
    Other,
}

/// The file, place or person a message carries. Fields that do not apply stay empty.
#[derive(Clone, Debug, Default, PartialEq, uniffi::Record)]
pub struct Media {
    pub file: i64,
    /// Set once the file is on this device.
    pub path: Option<String>,
    pub thumb_file: i64,
    pub thumb: Option<String>,
    pub size: i64,
    /// Bytes moved so far while it downloads or uploads.
    pub moved: i64,
    pub active: bool,
    pub width: u32,
    pub height: u32,
    /// File name, song title, place name or contact name.
    pub name: String,
    /// Song artist, address or phone number.
    pub detail: String,
    pub mime: String,
    pub waveform: Vec<u8>,
    pub latitude: f64,
    pub longitude: f64,
    pub user_id: i64,
    /// A sticker's file that plays over the chat, or 0.
    pub effect: i64,
    pub tone: u8,
    /// A sticker without colours of its own.
    pub plain: bool,
    /// The pack a sticker belongs to, or 0.
    pub set: i64,
}

/// How a part of a text looks, or what it leads to.
#[derive(Clone, Debug, PartialEq, uniffi::Enum)]
pub enum Mark {
    Bold,
    Italic,
    Underline,
    Strike,
    Code,
    Block { language: String },
    Quote,
    /// Hidden until it is tapped.
    Spoiler,
    Link { url: String },
    /// Somebody's public name, without the @.
    Name { name: String },
    /// A person without a public name.
    Person { user_id: i64 },
    Hashtag,
    Command,
    /// A picture somebody with Premium put in place of the emoji. `Engine::art` has it, under this number.
    Emoji { id: i64 },
}

/// `start` and `end` count UTF-16 units, as Telegram does.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Span {
    pub start: u32,
    pub end: u32,
    pub mark: Mark,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Reply {
    pub message_id: i64,
    pub sender: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Reaction {
    /// An emoji, or the number of a custom one. `Engine::art` has a picture for both.
    pub key: String,
    /// What to show until then.
    pub emoji: String,
    pub count: u32,
    pub mine: bool,
    /// Paid for with Stars, so it can only be looked at here.
    pub paid: bool,
}

/// What can be answered to a message with one tap.
#[derive(Clone, Debug, Default, PartialEq, uniffi::Record)]
pub struct Choices {
    /// Emoji and numbers of custom ones, the likeliest first.
    pub keys: Vec<String>,
    /// Any custom emoji may be used too.
    pub custom: bool,
    /// They sort the user's own saved messages.
    pub tags: bool,
}

/// A custom emoji in a text that is about to be sent.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct CustomEmoji {
    pub emoji: String,
    pub id: i64,
}

/// Something that plays once when a message arrives.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct MessageEffect {
    pub id: i64,
    pub emoji: String,
    pub premium: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Looking {
    #[default]
    No,
    Now,
    Failed,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct LinkCard {
    pub url: String,
    pub site: String,
    pub title: String,
    pub text: String,
    /// The article can be read inside the app.
    pub article: bool,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct PollOption {
    pub text: String,
    pub percent: u32,
    pub chosen: bool,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Poll {
    pub question: String,
    pub options: Vec<PollOption>,
    pub voters: u32,
    pub closed: bool,
    pub multiple: bool,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Person {
    pub user_id: i64,
    pub name: String,
    pub online: bool,
    pub avatar: Option<String>,
    pub verified: bool,
    pub premium: bool,
    /// The custom emoji next to the name, or 0.
    pub status: i64,
}

/// The tabs of a chat's shared media.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum Shared {
    PhotosAndVideos,
    Files,
    Voice,
    Music,
    Links,
    Gifs,
}

/// Everything a chat can send.
#[derive(Clone, Debug, PartialEq, uniffi::Enum)]
pub enum Outgoing {
    Text { text: String },
    Photo { path: String, caption: String, width: u32, height: u32 },
    Video { path: String, caption: String, seconds: u32, width: u32, height: u32 },
    VideoNote { path: String, seconds: u32, length: u32 },
    Voice { path: String, seconds: u32, waveform: Vec<u8> },
    Audio { path: String, caption: String, title: String, artist: String, seconds: u32 },
    File { path: String, caption: String },
    Sticker { file: i64, width: u32, height: u32, emoji: String },
    Gif { file: i64, width: u32, height: u32, seconds: u32 },
    Location { latitude: f64, longitude: f64 },
    Contact { phone: String, first_name: String, last_name: String, user_id: i64 },
    Poll { question: String, options: Vec<String>, multiple: bool, anonymous: bool },
}

/// The part of a message that is answered, as `quote` cuts it out.
#[derive(Clone, Debug, Default, PartialEq, uniffi::Record)]
pub struct Quote {
    pub text: String,
    /// Where it begins in the message, in UTF-16 units.
    pub at: u32,
    pub spans: Vec<Span>,
}

#[derive(Clone, Debug, Default, PartialEq, uniffi::Record)]
pub struct SendOptions {
    /// The message being answered, or 0.
    pub reply_to: i64,
    pub silent: bool,
    /// When to send it, in seconds since 1970, or 0 for now.
    pub at: i64,
    /// Photos and videos are blurred until they are tapped.
    #[uniffi(default = false)]
    pub spoiler: bool,
    /// The caption goes above the picture.
    #[uniffi(default = false)]
    pub above: bool,
    /// Seconds a photo or video can be seen after it was opened, -1 for once, 0 for ever. Only between two people.
    #[uniffi(default = 0)]
    pub vanish: i32,
    /// Do not show a card for the first link.
    #[uniffi(default = false)]
    pub bare: bool,
    /// Custom emoji in the text, in the order they stand there. Only for accounts with Premium.
    #[uniffi(default = [])]
    pub emoji: Vec<CustomEmoji>,
    /// One of `Engine::message_effects`, or 0. Only between two people.
    #[uniffi(default = 0)]
    pub effect: i64,
    /// Only this part of the message is answered.
    #[uniffi(default = None)]
    pub quote: Option<Quote>,
}

/// What a forwarded message says about where it is from.
#[derive(Clone, Debug, Default, PartialEq, uniffi::Record)]
pub struct ForwardOptions {
    /// Leaves out who wrote it, as if the user had.
    pub hide_sender: bool,
    pub hide_caption: bool,
    pub silent: bool,
}

/// A group or channel behind an invite link.
#[derive(Clone, Debug, Default, PartialEq, uniffi::Record)]
pub struct Invite {
    pub url: String,
    pub title: String,
    pub about: String,
    pub members: u32,
    pub channel: bool,
    /// An admin has to let people in.
    pub asks: bool,
}

/// Somebody or something that fits what is being typed.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Hint {
    pub user_id: i64,
    pub title: String,
    pub detail: String,
    /// What takes the place of the typed word.
    pub text: String,
}

/// A message the user marked to find it again. Kept on this device only.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Star {
    pub chat: i64,
    pub message: i64,
    pub who: String,
    pub text: String,
}

/// The part of a chat on the screen: a topic of a group, or the comments under a post.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Thread {
    pub id: i64,
    pub title: String,
    pub comments: bool,
}

#[derive(Clone, Debug, Default, PartialEq, uniffi::Record)]
pub struct Sticker {
    pub file: i64,
    pub path: Option<String>,
    pub thumb_file: i64,
    pub thumb: Option<String>,
    pub width: u32,
    pub height: u32,
    pub emoji: String,
    /// "webp", "tgs" or "webm".
    pub format: String,
    /// The number of a custom emoji, or 0.
    pub custom: i64,
    /// It has no colours of its own and takes those of the text.
    pub plain: bool,
    /// Only accounts with Premium can send it.
    pub premium: bool,
    /// Skin tone, 0 for none. `film` needs it.
    pub tone: u8,
    /// The pack it belongs to, or 0.
    pub set: i64,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct StickerSet {
    pub id: i64,
    pub title: String,
    pub count: u32,
    /// Whether it is one of the user's own.
    pub installed: bool,
    /// Empty until the set is opened.
    pub stickers: Vec<Sticker>,
}

/// The account's own stickers, as in every other Telegram app it uses.
#[derive(Clone, Debug, Default, PartialEq, uniffi::Record)]
pub struct StickerShelf {
    pub recent: Vec<Sticker>,
    pub favourites: Vec<Sticker>,
    pub sets: Vec<StickerSet>,
}

/// What a search for stickers found. `stickers` in the packs are only the first few.
#[derive(Clone, Debug, Default, PartialEq, uniffi::Record)]
pub struct StickerSearch {
    pub words: String,
    pub looking: bool,
    pub sets: Vec<StickerSet>,
    pub stickers: Vec<Sticker>,
}

#[derive(Clone, Debug, Default, PartialEq, uniffi::Record)]
pub struct Gif {
    pub file: i64,
    pub path: Option<String>,
    /// A still picture of it, or 0 if there is none.
    pub thumb_file: i64,
    pub thumb: Option<String>,
    /// A tiny JPEG to show until then.
    pub mini: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub seconds: u32,
}

#[derive(Clone, Debug, Default, PartialEq, uniffi::Record)]
pub struct GifShelf {
    pub saved: Vec<Gif>,
    pub found: Vec<Gif>,
    /// What `found` was looked for with.
    pub words: String,
    pub looking: bool,
}

/// One of the pictures of a person or group.
#[derive(Clone, Debug, Default, PartialEq, uniffi::Record)]
pub struct Picture {
    pub id: i64,
    pub date: i64,
    pub file: i64,
    pub path: Option<String>,
    pub thumb_file: i64,
    pub thumb: Option<String>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Ad {
    pub message_id: i64,
    pub title: String,
    pub text: String,
    pub button: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct CallServer {
    pub id: i64,
    pub ipv4: String,
    pub ipv6: String,
    pub port: i32,
    pub username: Option<String>,
    pub password: Option<String>,
    pub turn: bool,
    pub stun: bool,
    pub tcp: bool,
    pub peer_tag: Option<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Enum)]
pub enum CallStage {
    /// Waiting for the other phone; `ringing` once it has the call.
    Waiting { ringing: bool },
    Incoming,
    Securing,
    Ready {
        servers: Vec<CallServer>,
        key: Vec<u8>,
        versions: Vec<String>,
        p2p: bool,
        parameters: String,
    },
    Ended { reason: String },
}

/// The one-to-one call going on now.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct LiveCall {
    pub id: i32,
    pub user_id: i64,
    pub name: String,
    pub avatar: Option<String>,
    pub outgoing: bool,
    pub video: bool,
    pub stage: CallStage,
    /// Both sides see the same four emoji when nobody is listening in.
    pub emoji: Vec<String>,
}

/// What the call engine can speak, passed on to the other side.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct CallProtocol {
    pub min_layer: i32,
    pub max_layer: i32,
    pub p2p: bool,
    pub reflector: bool,
    pub versions: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct MessageRow {
    pub id: i64,
    pub chat_id: i64,
    pub sender: String,
    /// The person, or the group or channel speaking in its own name.
    pub sender_id: i64,
    /// Their picture, once it is on this device.
    pub face: Option<String>,
    /// "admin", "owner" or the title a group gave them; mostly empty.
    pub role: String,
    pub text: String,
    pub time: i64,
    pub outgoing: bool,
    pub delivery: Delivery,
    pub body: Body,
    pub seconds: u32,
    pub media: Option<Media>,
    pub reply: Option<Reply>,
    pub reactions: Vec<Reaction>,
    /// Bold words, links, mentions and so on, in the text above.
    pub spans: Vec<Span>,
    /// Who wrote it first, when it was forwarded.
    pub forwarded: Option<String>,
    /// That person or chat, and the message there. 0 if they do not want to be found.
    pub origin: i64,
    pub origin_message: i64,
    /// The picture is hidden until it is tapped.
    pub spoiler: bool,
    /// The caption goes above the picture.
    pub above: bool,
    /// Pictures sent together share this number.
    pub album: i64,
    pub pinned: bool,
    /// How often a post was seen, and how many answers or comments it has.
    pub views: u32,
    pub answers: u32,
    /// The post can be commented on.
    pub thread: bool,
    /// The name of the admin who wrote a post.
    pub signature: String,
    pub edited: bool,
    pub link: Option<LinkCard>,
    pub poll: Option<Poll>,
    /// Disappears after it was opened. It must not be shown before that, saved or passed on.
    pub once: bool,
    /// Rows of buttons a bot put under it.
    pub buttons: Vec<Vec<Button>>,
    /// Plays once with the message, or 0.
    pub effect: i64,
    /// About the sender: Premium, the custom emoji next to the name, and the name's colour.
    pub premium: bool,
    pub status: i64,
    pub accent: i32,
    pub verified: bool,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct CallRow {
    pub id: i64,
    pub chat_id: i64,
    pub name: String,
    pub time: i64,
    pub seconds: u32,
    pub video: bool,
    pub missed: bool,
    pub outgoing: bool,
    pub avatar: Option<String>,
}

/// A message a search found.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Hit {
    pub chat_id: i64,
    pub message_id: i64,
    /// The chat's title.
    pub chat: String,
    pub avatar: Option<String>,
    pub sender: String,
    pub text: String,
    pub time: i64,
    pub outgoing: bool,
}

#[derive(Clone, Debug, Default, PartialEq, uniffi::Record)]
pub struct Findings {
    pub chats: Vec<ChatRow>,
    /// Contacts there is no chat with yet.
    pub people: Vec<Person>,
    pub messages: Vec<Hit>,
    /// Public chats the user is not in.
    pub public: Vec<ChatRow>,
    /// False while something may still turn up.
    pub done: bool,
}

/// Something a bot understands.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Command {
    pub command: String,
    pub description: String,
    /// The bot's name.
    pub bot: String,
    pub bot_id: i64,
    /// What to send.
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, uniffi::Enum)]
pub enum ButtonAct {
    /// Tells the bot; the text is not sent as a message.
    Call { data: String },
    Open { url: String },
    /// Sends the button's own text.
    Say,
    /// Games, payments and mini apps.
    Other,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Button {
    pub text: String,
    pub act: ButtonAct,
}

/// What the catch-up card shows.
#[derive(Clone, Debug, Default, PartialEq, uniffi::Record)]
pub struct CatchUp {
    pub messages: u32,
    pub names: Vec<String>,
    pub first_chat: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Enum)]
pub enum Login {
    Starting,
    Phone,
    Code { sent_to: String },
    Password { hint: String },
    Email,
    EmailCode { sent_to: String },
    /// Show the link as a QR code for a logged-in phone to scan.
    Qr { link: String },
    /// The code has to be typed into Telegram's email or website step first.
    Unsupported { reason: String },
    Ready,
    LoggedOut,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum Link {
    Offline,
    Connecting,
    Updating,
    Ready,
}

impl Link {
    /// "Updating" already has a working connection, so it counts as connected.
    pub fn is_up(self) -> bool {
        matches!(self, Link::Updating | Link::Ready)
    }
}

#[derive(Clone, Debug, PartialEq, uniffi::Enum)]
pub enum Change {
    Login,
    /// Play this once, over everything if `full`. Otherwise around the reaction `key`, or out of the message itself if that is empty.
    Effect { chat_id: i64, message_id: i64, key: String, sticker: Sticker, full: bool },
    /// What a message can be answered with arrived.
    Choices { chat_id: i64, message_id: i64 },
    /// Who has seen this message is known now.
    Seen { chat_id: i64, message_id: i64 },
    Link,
    Chats,
    Messages { chat_id: i64 },
    Calls,
    Problem { text: String },
    Stickers,
    Folders,
    Settings,
    /// The first loading after a login got further, or is over.
    Setup,
    Shared,
    /// The list of wallpapers, or one of their pictures, arrived.
    Wallpapers,
    /// Profile pictures of the person or group they were asked for.
    Pictures,
    /// A chat the user asked for is ready to open.
    Opened { chat_id: i64 },
    /// A link leads to this message.
    OpenedAt { chat_id: i64, message_id: i64 },
    /// Show who this is; it is a settings page.
    Card { page: String },
    /// Open this settings page on top of the one shown.
    Go { page: String },
    /// A link asks the user to join.
    Invited { invite: Invite },
    /// A link leads to a pack of stickers. `sticker_set` has it.
    Pack { id: i64 },
    /// The pinned messages of a chat arrived.
    Pins { chat_id: i64 },
    /// People, tags or other things that fit what is being typed.
    Hints { chat_id: i64 },
    /// Something short to put on the clipboard.
    Copy { text: String, said: String },
    /// Something went well.
    Said { text: String },
    /// The call going on now changed or ended.
    Call,
    /// The commands of a chat's bots arrived or changed.
    Commands { chat_id: i64 },
    /// Open this page in the browser.
    Browse { url: String },
    /// Fetch `update_source` and give the answer to `Engine::update_answer`.
    LookForUpdate,
    /// There is a newer version, which nobody was told about before.
    Update { version: String },
    /// Download the new version, or install it once it is here.
    GetUpdate,
    /// Show what is new: in the version that is running, or in the newer one.
    News { mine: bool },
    /// A bot's button wants this page opened.
    Web { url: String },
    /// Connection data for the call engine.
    CallSignal { call_id: i32, data: Vec<u8> },
    /// `who` wrote it. `photo` is the picture of the chat and `face` theirs, if they are on this device already.
    Notify { chat_id: i64, message_id: i64, title: String, sender: String, text: String, silent: bool, who: i64, photo: Option<String>, face: Option<String> },
    /// The pictures for a notification that came without one of them.
    NotifyPhoto { chat_id: i64, message_id: i64, photo: Option<String>, face: Option<String> },
    /// The chat was read, here or on another device.
    Unnotify { chat_id: i64 },
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ChatRec {
    pub title: String,
    pub kind: Option<ChatKind>,
    pub user_id: i64,
    pub preview: String,
    pub draft: Option<String>,
    pub time: i64,
    pub unread: u32,
    pub order: i64,
    pub pinned: bool,
    pub muted: bool,
    pub photo_file: i64,
    pub avatar: Option<String>,
    pub read_outbox: i64,
    pub archive_order: i64,
    pub folders: HashMap<i32, i64>,
    pub supergroup: i64,
    pub secret: i32,
    pub protected: bool,
    pub timer: i32,
    pub busy: Vec<crate::engine::doing::Busy>,
    /// The last message, if the user sent it, and how far it got.
    pub last_own: Option<(i64, Delivery)>,
    pub mentions: u32,
    pub hearts: u32,
    pub waiting: u32,
    pub status: i64,
    pub scheduled: bool,
    /// Members online now, while the chat is open.
    pub here: u32,
    /// Set while Telegram offers to report or block the other person.
    pub stranger: Option<crate::spam::Stranger>,
    /// Telegram's own spam mark.
    pub marked: bool,
    /// The most sales talk seen in one of their messages.
    pub pitch: u8,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct FileRec {
    pub path: Option<String>,
    pub size: i64,
    pub moved: i64,
    pub active: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct UserRec {
    pub name: String,
    pub bot: bool,
    pub online: bool,
    pub seen: i64,
    pub contact: bool,
    pub close: bool,
    pub username: String,
    pub photo_file: i64,
    /// Verified by Telegram, or Telegram's own support.
    pub trusted: bool,
    /// Telegram warns about this account.
    pub scam: bool,
    pub verified: bool,
    pub premium: bool,
    /// The custom emoji next to the name, or 0.
    pub status: i64,
    pub accent: i32,
}

/// Which unread chats the catch-up message counts.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CatchRules {
    pub people: bool,
    pub groups: bool,
    pub channels: bool,
    pub bots: bool,
    pub muted: bool,
    /// Single chats go before the kinds, and leaving out goes before including.
    pub always: Vec<i64>,
    pub never: Vec<i64>,
}

impl CatchRules {
    pub fn take(&self, r: &ChatRow) -> bool {
        if self.never.contains(&r.id) {
            return false;
        }
        if self.always.contains(&r.id) {
            return true;
        }
        let kind = match r.kind {
            ChatKind::Person | ChatKind::Saved => self.people,
            ChatKind::Group => self.groups,
            ChatKind::Channel => self.channels,
            ChatKind::Bot => self.bots,
        };
        kind && (self.muted || !r.muted)
    }
}

#[derive(Default)]
pub(crate) struct State {
    /// Where the look for a newer version is.
    pub looking: Looking,
    pub login: Option<Login>,
    pub link: Option<Link>,
    pub me: i64,
    pub chats: HashMap<i64, ChatRec>,
    pub users: HashMap<i64, UserRec>,
    pub messages: HashMap<i64, BTreeMap<i64, MessageRow>>,
    pub calls: Vec<CallRow>,
    pub files: HashMap<i64, FileRec>,
    pub folders: Vec<Folder>,
    pub stickers: StickerShelf,
    /// Name colours beyond the seven built in ones, with the one each comes closest to.
    pub accents: HashMap<i32, i32>,
    /// The custom emoji this account added.
    pub emoji_sets: Vec<StickerSet>,
    pub all_stickers: Vec<Sticker>,
    pub sticker_search: StickerSearch,
    /// Packs that were looked at, with all their stickers.
    pub sticker_packs: HashMap<i64, StickerSet>,
    /// Stickers that were sent a second time because their key had run out.
    pub sent_again: HashSet<i64>,
    pub gifs: GifShelf,
    /// The chat whose profile pictures these are.
    pub pictures: (i64, Vec<Picture>),
    pub walls: Vec<crate::Wallpaper>,
    /// Wallpapers set for one chat in another Telegram app.
    pub chat_walls: HashMap<i64, crate::Wallpaper>,
    pub ads: HashMap<i64, Ad>,
    pub call: Option<LiveCall>,
    /// Supergroups and channels where the user may post.
    pub posting: HashMap<i64, bool>,
    /// By supergroup, or by chat for small groups.
    pub members: HashMap<i64, u32>,
    /// Everything Telegram says about a group or channel, under the same numbers.
    pub groups: HashMap<i64, serde_json::Value>,
    /// The topic or comments a chat shows now.
    pub threads: HashMap<i64, Thread>,
    /// How long a caption may be, which is more with Premium. Zero until Telegram has said it.
    pub caption: usize,
    /// Who has seen the message whose menu is open: its chat, itself, and the answer.
    pub seen: Option<(i64, i64, Seen)>,
    pub pins: HashMap<i64, Vec<MessageRow>>,
    pub hints: (i64, Vec<Hint>),
    /// Chats behind this device's lock.
    pub locked: Vec<i64>,
    /// Pinned on this device only, below the ones Telegram knows about.
    pub pinned: Vec<i64>,
    pub stars: Vec<Star>,
    pub secrets: HashMap<i32, Secret>,
    pub tags: Vec<Tag>,
    pub tagged: BTreeMap<i64, Vec<i32>>,
    /// Chats where the user decided about spam themselves.
    pub spam: BTreeMap<i64, bool>,
    /// The country this account is used in, two letters.
    pub home: String,
    pub open: Option<i64>,
    /// Chats showing an older part, with newer messages not loaded in between.
    pub apart: std::collections::HashSet<i64>,
    /// Bot, command and description for each chat.
    pub commands: HashMap<i64, Vec<(i64, String, String)>>,
    pub contacts: Vec<i64>,
    /// The colour themes Telegram offers to everybody.
    pub themes: Vec<serde_json::Value>,
    /// Groups, and what the people running them are called there.
    pub admins: HashMap<i64, HashMap<i64, String>>,
    /// Small profile photo to the person it shows.
    pub face_files: HashMap<i64, i64>,
    /// The shared media page open now.
    pub shared: BTreeMap<i64, MessageRow>,
    pub shared_of: Option<(i64, Shared)>,
}

impl State {
    pub fn kind(&self, c: &ChatRec) -> ChatKind {
        match c.kind.unwrap_or(ChatKind::Person) {
            ChatKind::Person if c.user_id != 0 && c.user_id == self.me => ChatKind::Saved,
            ChatKind::Person if self.users.get(&c.user_id).is_some_and(|u| u.bot) => ChatKind::Bot,
            k => k,
        }
    }

    fn secret(&self, c: &ChatRec) -> Option<Secret> {
        (c.secret != 0).then(|| self.secrets.get(&c.secret).copied().unwrap_or(Secret::Pending))
    }

    /// Forgets the older part of a chat. Returns false if there was none.
    pub fn rejoin(&mut self, chat: i64) -> bool {
        let was = self.apart.remove(&chat);
        if was {
            self.messages.remove(&chat);
        }
        was
    }

    pub fn title(&self, c: &ChatRec) -> String {
        if self.kind(c) == ChatKind::Saved { "Saved messages".into() } else { c.title.clone() }
    }

    fn unsaved(&self, c: &ChatRec) -> bool {
        self.kind(c) == ChatKind::Person && self.users.get(&c.user_id).is_some_and(|u| !u.contact && !u.trusted)
    }

    /// Saving someone always clears it; after that the user's own word counts, then Telegram's, then the guess.
    fn spam(&self, id: i64, c: &ChatRec) -> bool {
        let user = self.users.get(&c.user_id);
        if user.is_some_and(|u| u.contact || u.trusted) || self.kind(c) == ChatKind::Saved {
            return false;
        }
        if let Some(said) = self.spam.get(&id) {
            return *said;
        }
        if c.marked || user.is_some_and(|u| u.scam) {
            return true;
        }
        // Nobody answers spam, so a chat the user wrote in is not spam.
        let answered = c.preview.starts_with("You: ") || self.messages.get(&id).is_some_and(|m| m.values().any(|m| m.outgoing));
        self.unsaved(c) && !answered && c.stranger.as_ref().is_some_and(|s| crate::spam::likely(s, c.pitch, &self.home, crate::demo::now()))
    }

    /// What Telegram says about the group or channel behind a chat.
    pub fn group(&self, id: i64) -> Option<&serde_json::Value> {
        let c = self.chats.get(&id)?;
        self.groups.get(&if c.supergroup != 0 { c.supergroup } else { id })
    }

    /// Whether the user may do something in a group, by the name of the right.
    pub fn may(&self, id: i64, right: &str) -> bool {
        let status = self.group(id).map(|g| &g["status"]);
        match status.map(crate::parse::kind) {
            Some("chatMemberStatusCreator") => true,
            Some("chatMemberStatusAdministrator") => status.is_some_and(|s| s["rights"][right] == true),
            _ => false,
        }
    }

    pub fn joined(&self, id: i64) -> bool {
        self.group(id).is_none_or(|g| match crate::parse::kind(&g["status"]) {
            "chatMemberStatusLeft" | "chatMemberStatusBanned" => false,
            "chatMemberStatusCreator" | "chatMemberStatusRestricted" => g["status"]["is_member"] == true,
            _ => true,
        })
    }

    pub fn row(&self, id: i64) -> Option<ChatRow> {
        let c = self.chats.get(&id)?;
        let kind = self.kind(c);
        let joined = self.joined(id);
        let activity = crate::engine::doing::said(&c.busy, kind != ChatKind::Person);
        let running = self.group(id).is_some_and(|g| matches!(crate::parse::kind(&g["status"]), "chatMemberStatusCreator" | "chatMemberStatusAdministrator"));
        Some(ChatRow {
            id,
            title: self.title(c),
            preview: match &c.draft {
                _ if self.locked.contains(&id) => "Locked chat".into(),
                Some(d) => format!("Draft: {d}"),
                None => c.preview.clone(),
            },
            time: c.time,
            unread: c.unread,
            kind,
            pinned: c.pinned || self.pinned.contains(&id),
            muted: c.muted,
            online: self.users.get(&c.user_id).is_some_and(|u| u.online && !u.bot) && c.user_id != self.me,
            seen: self.users.get(&c.user_id).filter(|u| !u.bot && c.user_id != self.me).map_or(0, |u| u.seen),
            members: self.members.get(&if c.supergroup != 0 { c.supergroup } else { id }).copied().unwrap_or(0),
            here: c.here,
            avatar: c.avatar.clone(),
            user_id: c.user_id,
            archived: c.archive_order != 0,
            can_send: match self.secret(c) {
                Some(s) => s == Secret::Ready,
                None if kind == ChatKind::Channel => self.posting.get(&c.supergroup).copied().unwrap_or(false),
                // Some public groups let everybody write, others only their members.
                None => joined || self.group(id).is_some_and(|g| g["join_to_send_messages"] != true && crate::parse::kind(&g["status"]) == "chatMemberStatusLeft" && g["has_linked_chat"] == true),
            },
            activity: activity.as_ref().map(|a| a.0.clone()),
            act: activity.map(|a| a.1),
            sent: c.last_own.filter(|_| c.draft.is_none() && !self.locked.contains(&id)).map(|(last, how)| match how {
                // Notes to oneself count as read.
                Delivery::Sent if last <= c.read_outbox || id == self.me => Delivery::Read,
                how => how,
            }),
            secret: self.secret(c),
            protected: c.protected || c.secret != 0,
            timer: c.timer,
            tags: self.tagged.get(&id).map_or(vec![], |on| self.tags.iter().filter(|t| on.contains(&t.id)).cloned().collect()),
            unsaved: self.unsaved(c),
            spam: self.spam(id, c),
            joined,
            manages: running,
            mentions: c.mentions,
            hearts: c.hearts,
            topics: self.group(id).is_some_and(|g| g["is_forum"] == true),
            waiting: if running { c.waiting } else { 0 },
            scheduled: c.scheduled,
            locked: self.locked.contains(&id),
            premium: self.users.get(&c.user_id).is_some_and(|u| u.premium) && kind == ChatKind::Person,
            status: self.users.get(&c.user_id).map_or(c.status, |u| u.status),
            accent: self.users.get(&c.user_id).map_or(0, |u| self.accent(u.accent)),
            verified: self.verified(id),
        })
    }

    /// People, bots, groups and channels alike.
    pub fn verified(&self, id: i64) -> bool {
        let chat = self.chats.get(&id);
        let user = chat.map_or(id, |c| c.user_id);
        self.users.get(&user).is_some_and(|u| u.verified) || self.group(id).is_some_and(|g| g["verification_status"]["is_verified"] == true)
    }

    fn accent(&self, id: i32) -> i32 {
        self.accents.get(&id).copied().unwrap_or(id).rem_euclid(7)
    }

    pub fn person(&self, id: i64) -> Person {
        let (user, chat) = (self.users.get(&id), self.chats.get(&id));
        Person {
            user_id: id,
            name: user.map(|u| u.name.clone()).or_else(|| chat.map(|c| self.title(c))).unwrap_or_default(),
            online: user.is_some_and(|u| u.online && !u.bot),
            avatar: chat.and_then(|c| c.avatar.clone()).or_else(|| self.files.get(&user?.photo_file)?.path.clone()),
            verified: self.verified(id),
            premium: user.is_some_and(|u| u.premium),
            status: user.map(|u| u.status).or_else(|| chat.map(|c| c.status)).unwrap_or(0),
        }
    }

    pub fn premium(&self) -> bool {
        self.users.get(&self.me).is_some_and(|u| u.premium)
    }

    pub fn sticker(&self, mut s: Sticker) -> Sticker {
        s.path = self.files.get(&s.file).and_then(|f| f.path.clone());
        s.thumb = self.files.get(&s.thumb_file).and_then(|f| f.path.clone());
        s
    }

    pub fn gif_shelf(&self) -> GifShelf {
        let path = |f: i64| self.files.get(&f).and_then(|f| f.path.clone());
        let fill = |l: &[Gif]| l.iter().cloned().map(|g| Gif { path: path(g.file), thumb: path(g.thumb_file), ..g }).collect::<Vec<_>>();
        GifShelf { saved: fill(&self.gifs.saved), found: fill(&self.gifs.found), words: self.gifs.words.clone(), looking: self.gifs.looking }
    }

    pub fn emoji_shelf(&self) -> Vec<StickerSet> {
        self.emoji_sets.iter().map(|s| StickerSet { stickers: s.stickers.iter().cloned().map(|s| self.sticker(s)).collect(), ..s.clone() }).collect()
    }

    pub fn pack(&self, p: &StickerSet) -> StickerSet {
        let installed = p.installed || self.stickers.sets.iter().any(|s| s.id == p.id);
        StickerSet { installed, stickers: p.stickers.iter().cloned().map(|s| self.sticker(s)).collect(), title: p.title.clone(), ..*p }
    }

    pub fn shelf(&self) -> StickerShelf {
        let fill = |l: &[Sticker]| l.iter().cloned().map(|s| self.sticker(s)).collect::<Vec<_>>();
        StickerShelf {
            recent: fill(&self.stickers.recent),
            favourites: fill(&self.stickers.favourites),
            sets: self
                .stickers
                .sets
                .iter()
                .map(|s| StickerSet { stickers: fill(&s.stickers), title: s.title.clone(), ..*s })
                .collect(),
        }
    }

    pub fn list(&self, filter: Filter) -> Vec<ChatRow> {
        // Order 0 means the chat is not in the main list (archived, left or deleted).
        let place = |c: &ChatRec| match filter {
            Filter::Archived => c.archive_order,
            Filter::Folder { id } => c.folders.get(&id).copied().unwrap_or(0),
            Filter::Tag { .. } => c.order.max(c.archive_order),
            _ => c.order,
        };
        let mut ids: Vec<_> = self.chats.iter().filter(|(_, c)| place(c) != 0).collect();
        let whole = !matches!(filter, Filter::Archived | Filter::Folder { .. });
        ids.sort_by_cached_key(|(id, c)| {
            let here = self.pinned.iter().position(|p| p == *id).map_or(0, |i| self.pinned.len() - i);
            std::cmp::Reverse((if whole { (c.pinned, here) } else { (false, 0) }, place(c), **id))
        });
        ids.into_iter()
            .filter(|(i, c)| match filter {
                Filter::All | Filter::Archived | Filter::Folder { .. } => true,
                Filter::Tag { id } => self.tagged.get(*i).is_some_and(|on| on.contains(&id)),
                // Which of them count is up to the user's rules; `catching` applies those.
                Filter::Unread | Filter::CatchUp => c.unread > 0,
                Filter::Groups => self.kind(c) == ChatKind::Group,
                Filter::Channels => self.kind(c) == ChatKind::Channel,
            })
            .filter_map(|(id, _)| self.row(*id))
            .collect()
    }

    pub fn catching(&self, rules: &CatchRules) -> Vec<ChatRow> {
        self.list(Filter::CatchUp).into_iter().filter(|r| rules.take(r)).collect()
    }

    pub fn catch_up(&self, rules: &CatchRules) -> CatchUp {
        let rows = self.catching(rules);
        CatchUp {
            messages: rows.iter().map(|r| r.unread).sum(),
            names: rows.iter().map(|r| r.title.clone()).collect(),
            first_chat: rows.first().map(|r| r.id),
        }
    }

    pub fn history(&self, chat_id: i64) -> Vec<MessageRow> {
        let read = self.chats.get(&chat_id).map_or(0, |c| c.read_outbox);
        self.messages
            .get(&chat_id)
            .into_iter()
            .flat_map(|m| m.values().cloned())
            .map(|m| self.filled(m, read))
            .collect()
    }

    pub fn shared(&self) -> Vec<MessageRow> {
        self.shared.values().rev().cloned().map(|m| self.filled(m, 0)).collect()
    }

    /// Adds what is only known now: whether it was read and where its files are.
    fn filled(&self, mut m: MessageRow, read: i64) -> MessageRow {
        if let Some(u) = self.users.get(&m.sender_id) {
            (m.premium, m.status, m.accent) = (u.premium, u.status, self.accent(u.accent));
        }
        m.verified = self.verified(m.sender_id);
        if !m.outgoing && m.sender_id != 0 {
            let photo = self.users.get(&m.sender_id).and_then(|u| self.files.get(&u.photo_file)).and_then(|f| f.path.clone());
            m.face = photo.or_else(|| self.chats.get(&m.sender_id).and_then(|c| c.avatar.clone()));
            m.role = match self.admins.get(&m.chat_id).and_then(|a| a.get(&m.sender_id)) {
                Some(role) => role.clone(),
                // Speaking in the group's own name is something only its admins can do.
                None if m.sender_id == m.chat_id && self.chats.get(&m.chat_id).is_some_and(|c| c.kind == Some(ChatKind::Group)) => "admin".into(),
                None => String::new(),
            };
        }
        {
                if m.delivery == Delivery::Sent && m.id <= read {
                    m.delivery = Delivery::Read;
                }
                if let Some(media) = &mut m.media {
                    if let Some(f) = self.files.get(&media.file) {
                        media.path = f.path.clone();
                        (media.moved, media.active) = (f.moved, f.active);
                        media.size = media.size.max(f.size);
                    }
                    if let Some(f) = self.files.get(&media.thumb_file) {
                        media.thumb = f.path.clone();
                    }
                }
        }
        m
    }
}
