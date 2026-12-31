package app.telelink

import android.app.Application
import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit
import java.security.KeyStore
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import uniffi.telelink_core.CallRow
import uniffi.telelink_core.CatchUp
import uniffi.telelink_core.Change
import uniffi.telelink_core.ChatRow
import uniffi.telelink_core.Config
import uniffi.telelink_core.Engine
import uniffi.telelink_core.Filter
import uniffi.telelink_core.Listener
import uniffi.telelink_core.Login
import uniffi.telelink_core.MessageRow
import uniffi.telelink_core.Ad
import uniffi.telelink_core.Answer
import uniffi.telelink_core.ApiKey
import uniffi.telelink_core.CallProtocol
import uniffi.telelink_core.CallStage
import uniffi.telelink_core.Folder
import uniffi.telelink_core.Found
import uniffi.telelink_core.Findings
import uniffi.telelink_core.Shared
import uniffi.telelink_core.LiveCall
import uniffi.telelink_core.Outgoing
import uniffi.telelink_core.Person
import uniffi.telelink_core.SendOptions
import uniffi.telelink_core.Sticker
import uniffi.telelink_core.StickerShelf
import uniffi.telelink_core.GifShelf
import uniffi.telelink_core.Picture as ProfilePicture
import uniffi.telelink_core.Setup
import uniffi.telelink_core.Theme
import java.util.concurrent.Executors
import uniffi.telelink_core.Page as SettingsPage
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import org.json.JSONObject
import uniffi.telelink_core.Network as Net
import uniffi.telelink_core.UpdateStep
import uniffi.telelink_core.keepApi
import uniffi.telelink_core.updateFits
import uniffi.telelink_core.keptApi
import uniffi.telelink_mcp.Changed
import uniffi.telelink_mcp.Helper
import uniffi.telelink_mcp.HelperNews
import uniffi.telelink_mcp.HelperNote
import uniffi.telelink_mcp.WaitView

/** An effect that plays once: around a reaction, or over the whole screen. */
data class Show(val id: Int, val message: Long, val key: String, val art: Sticker, val full: Boolean)

/** Something that waits until the phone knows its owner. */
class Knock(val then: () -> Unit)

val plainly = SendOptions(0, false, 0)

class TeleLinkApp : Application() {
    val store by lazy { Store(this) }
    val alerts by lazy { Alerts(this) }
}

/** The new rows, but with the old objects for everything that is the same, so only real changes are drawn again. */
private fun <T, K> settle(old: List<T>, new: List<T>, id: (T) -> K): List<T> {
    if (old == new) return old
    val before = old.associateBy(id)
    return new.map { n -> before[id(n)]?.takeIf { it == n } ?: n }
}

/** What the screens read. Everything here changes on the main thread. */
class Store(private val app: Application) {
    private val prefs = app.getSharedPreferences("telelink", Context.MODE_PRIVATE)
    private val main = Handler(Looper.getMainLooper())
    private var engine: Engine? = null
    private var front = false
    private var net = Net.OTHER

    private val folder = app.filesDir.resolve("telegram").path
    /** Where Telegram's files of the open account lie. The core counts the folders from the second account on. */
    fun home() = java.io.File(if (account > 0) "$folder-${account + 1}" else folder)
    /** The API details of the user's own Telegram app. Without them only the sample chats can be shown. */
    var api by mutableStateOf(runCatching { keptApi(folder, DatabaseKey.get(app)) }.getOrNull()); private set
    /** The open page of the guide to these details. Kept, because Android may close the app while the browser is in front. */
    var guide by mutableStateOf(prefs.getInt("guide", -1).takeIf { it >= 0 }); private set
    val needsGuide get() = !demo && (api == null || guide != null)

    fun openGuide(page: Int) { guide = page; prefs.edit { putInt("guide", page) } }
    fun changeApi() = openGuide(uniffi.telelink_core.apiSteps().size + 1)
    fun closeGuide() { guide = null; prefs.edit { remove("guide") } }
    fun skipGuide() { closeGuide(); start(true); problem = "These are sample chats. Settings, Leave sample chats brings you back." }

    fun keepApi(key: ApiKey): Boolean {
        if (!runCatching { keepApi(folder, DatabaseKey.get(app), key) }.getOrDefault(false)) return false
        api = key
        // The page that says it worked. The login waits behind it.
        openGuide(uniffi.telelink_core.apiSteps().size + 2)
        // The database belongs to the running engine, so it takes them over itself.
        engine?.changeApi(key) ?: start(false)
        return true
    }

    fun forgetApi() {
        uniffi.telelink_core.forgetApi(folder)
        stop()
        api = null
        closeGuide()
    }

    private fun stop() {
        endHelper()
        engines.values.forEach { it.shutDown() }
        engines.clear()
        engine = null
        started = false
    }

    var demo by mutableStateOf(prefs.getBoolean("demo", false)); private set
    var started by mutableStateOf(false); private set
    var login by mutableStateOf<Login>(Login.Starting); private set
    var slow by mutableStateOf(false); private set
    var offline by mutableStateOf(false); private set
    var chats by mutableStateOf<List<ChatRow>>(emptyList()); private set
    var people by mutableStateOf<List<ChatRow>>(emptyList()); private set
    var calls by mutableStateOf<List<CallRow>>(emptyList()); private set
    var catchUp by mutableStateOf(CatchUp(0u, emptyList(), null)); private set
    var messages by mutableStateOf<List<MessageRow>>(emptyList()); private set
    var open by mutableStateOf<ChatRow?>(null); private set
    var filter by mutableStateOf<Filter>(Filter.All); private set
    var problem by mutableStateOf<String?>(null)
    var contacts by mutableStateOf<List<Person>>(emptyList()); private set
    /** How many chats are in the archive, and how many of them have something new. */
    var boxed by mutableStateOf(0 to 0); private set
    var tags by mutableStateOf<List<uniffi.telelink_core.Tag>>(emptyList()); private set
    var folders by mutableStateOf<List<Folder>>(emptyList()); private set
    var stickers by mutableStateOf(StickerShelf(emptyList(), emptyList(), emptyList())); private set
    /** Every sticker of every pack in the library. */
    var everySticker by mutableStateOf<List<Sticker>>(emptyList()); private set
    /** Goes up when something about stickers or custom emoji arrived. */
    var stuck by mutableIntStateOf(0); private set
    var gifs by mutableStateOf(GifShelf(emptyList(), emptyList(), "", false)); private set
    /** How far the first loading after a login is. */
    var setup by mutableStateOf(Setup(false, 0u, "")); private set
    /** Profile pictures of the person or group they were asked for. */
    var slides by mutableStateOf<Pair<Long, List<ProfilePicture>>>(0L to emptyList()); private set
    var ad by mutableStateOf<Ad?>(null); private set
    var live by mutableStateOf<LiveCall?>(null); private set
    /** Goes up whenever a settings value changes, so pages read theirs again. */
    var revision by mutableIntStateOf(0); private set
    /** The settings pages open now, the front one last. */
    val pages = mutableStateListOf<String>()
    var welcomed by mutableStateOf(prefs.getBoolean("welcomed", false)); private set
    var prepared by mutableStateOf(prefs.getBoolean("prepared", false)); private set
    val calling = CallEngine(app, this)
    var shared by mutableStateOf<List<MessageRow>>(emptyList()); private set
    /** The photo or video on the whole screen. */
    var viewing by mutableStateOf<MessageRow?>(null)
    var profile by mutableStateOf(false)
    /** The pages of the card over a chat, the shown one last. */
    val cards = mutableStateListOf<String>()
    /** A group or channel a link leads to. */
    var invited by mutableStateOf<uniffi.telelink_core.Invite?>(null)
    /** The sticker pack being looked at. */
    var pack by mutableStateOf<Long?>(null)
    /** The sticker held down in the shelf. */
    var held by mutableStateOf<Sticker?>(null)
    /** The sheet for the emoji next to the user's own name is open. */
    var dressing by mutableStateOf(false)
    /** The group or channel that gets a new picture. */
    var framing by mutableStateOf<Long?>(null)
    /** Emoji, or messages, whose die was already thrown. */
    val rolled = HashSet<Long>()
    var pins by mutableStateOf<List<MessageRow>>(emptyList()); private set
    var hints by mutableStateOf<List<uniffi.telelink_core.Hint>>(emptyList()); private set
    /** The topic or comments on the screen. */
    var thread by mutableStateOf<uniffi.telelink_core.Thread?>(null); private set
    /** Hidden words and pictures the user looked at: when, and where they were tapped. */
    val bared = androidx.compose.runtime.mutableStateMapOf<Pair<Long, Long>, androidx.compose.ui.geometry.Offset>()
    /** Where the finger was put down last, for the dust to fly away from. */
    var finger = androidx.compose.ui.geometry.Offset.Zero
    /** A tag that was tapped, to be looked for in the open chat. */
    var seeking by mutableStateOf<String?>(null)
    /** Effects playing now. */
    val shows = mutableStateListOf<Show>()
    private var played = 0
    /** Goes up when what a message can be answered with arrived. */
    var chosen by mutableIntStateOf(0); private set
    /** A locked chat waiting for the phone's own check, and the one that passed it. */
    var knocking by mutableStateOf<Knock?>(null)
    private var passed = 0L

    /** The app lock covers everything but calls. */
    var locked by mutableStateOf(false); private set
    private var left = 0L
    /** Only ever there when the user turned the app lock on. */
    private val lockAfter get() = engine?.takeIf { it.pref("app-lock") == "1" }?.let { (it.pref("lock-after").toLongOrNull() ?: 60) * 1000 }
    val hasLock: Boolean get() { revision; return lockAfter != null }
    /** Locked, or put away long enough that it will be. */
    val shut: Boolean get() = lockAfter?.let { locked || (!front && SystemClock.elapsedRealtime() - left >= it) } == true
    fun unlocked() { locked = false; helper?.setLocked(false); read() }

    /** The setting a search led to. */
    var lit by mutableStateOf<String?>(null)

    /** Where a bot's button wants to lead. */
    var leaving by mutableStateOf<String?>(null)
    /** The web article being read. */
    var article by mutableStateOf<String?>(null)

    /** What was typed and not sent, by chat. Stays while the app runs. */
    val drafts = androidx.compose.runtime.mutableStateMapOf<Long, String>()

    private var seen: Network? = null
    /** Every account stays connected; `engine` is the one on the screen. */
    private val engines = HashMap<Int, Engine>()
    var account by mutableIntStateOf(0); private set
    var accounts by mutableStateOf(listOf(0)); private set
    /** Goes up when something changes in an account that is not on the screen. */
    private var elsewhere by mutableIntStateOf(0)


    private val alerts get() = (app as TeleLinkApp).alerts

    private fun network(kind: Net) {
        net = kind
        offline = kind == Net.NONE
        engines.values.forEach { it.setNetwork(kind) }
    }

    /** Everything needed to show one of the accounts in the list. */
    data class Account(val slot: Int, val id: Long, val name: String, val photo: String?, val unread: Int)

    private fun remember(slots: List<Int>, now: Int) {
        accounts = slots
        account = now
        connectHelper()
        if (!demo) prefs.edit { putString("accounts", slots.joinToString(",")).putInt("account", now) }
    }

    fun start(sample: Boolean) {
        endHelper()
        engines.values.forEach { it.shutDown() }
        engines.clear()
        demo = sample
        prefs.edit { putBoolean("demo", sample) }
        val saved = prefs.getString("accounts", null)?.split(",")?.mapNotNull { it.toIntOrNull() }.orEmpty().ifEmpty { listOf(0) }
        val slots = if (sample) listOf(0) else saved
        remember(slots, prefs.getInt("account", 0).takeIf { it in slots } ?: slots.first())
        slots.forEach(::engineFor)
        startHelper()
        started = true
        show(account)
    }

    private fun engineFor(slot: Int): Engine = engines.getOrPut(slot) {
        val sample = demo
        Engine(
            Config(
                demo = sample,
                apiId = api?.id ?: 0,
                apiHash = api?.hash.orEmpty(),
                dataDir = folder,
                account = slot.toUByte(),
                key = DatabaseKey.get(app),
                tdlibPath = "libtdjson.so",
                device = "${Build.MANUFACTURER} ${Build.MODEL}",
                system = "Android ${Build.VERSION.RELEASE}",
                version = BuildConfig.VERSION_NAME,
            ),
            object : Listener {
                override fun changed(change: Change) {
                    // After switching between samples and the real thing, old engines may still finish a sentence.
                    main.post { if (demo == sample) { if (slot == account) refresh(change) else other(slot, change) } }
                }
            },
        ).also {
            it.setNetwork(net)
            // The version for small phones begins with the heavy things off. Each can be turned on in the settings.
            if (BuildConfig.CALM && !prefs.getBoolean("calm$slot$sample", false)) {
                listOf("glass", "autoplay", "effects").forEach { name -> it.setPref(name, "0") }
                prefs.edit { putBoolean("calm$slot$sample", true) }
            }
        }
    }

    /** News from an account that is not on the screen. */
    private fun other(slot: Int, change: Change) {
        val e = engines[slot] ?: return
        when (change) {
            is Change.Notify -> alerts.message(slot, change, pref("previews") == "1" && e.chat(change.chatId)?.secret == null, e.myName())
            is Change.NotifyPhoto -> alerts.picture(slot, change)
            is Change.Unnotify -> alerts.clear(slot, change.chatId)
            is Change.Call -> e.liveCall()?.let { c ->
                // A phone rings for one call at a time. The free one is answered in its own account.
                if (live == null) switchTo(slot) else if (c.stage is CallStage.Incoming) e.endCall(c.id, 0, false)
            }
            is Change.Login -> if (e.login() == Login.LoggedOut) { alerts.forget(slot); forget(slot) }
            is Change.Chats, is Change.Settings -> elsewhere++
            else -> {}
        }
    }

    private fun forget(slot: Int) {
        if (accounts.size > 1) remember(accounts - slot, if (account == slot) (accounts - slot).first() else account)
    }

    fun switchTo(slot: Int) {
        if (slot == account) return
        if (live != null) { problem = "Finish the call first."; return }
        closeChat()
        engine?.setForeground(false)
        remember(if (slot in accounts) accounts else accounts + slot, slot)
        engineFor(slot)
        show(slot)
    }

    private fun show(slot: Int) {
        engine = engineFor(slot)
        known.clear()
        filter = Filter.All
        pages.clear()
        messages = emptyList()
        shared = emptyList()
        stickers = StickerShelf(emptyList(), emptyList(), emptyList())
        everySticker = emptyList()
        arts.clear()
        cards.clear()
        shows.clear()
        bared.clear()
        drafts.clear()
        pins = emptyList()
        hints = emptyList()
        thread = null
        passed = 0
        catchUp = CatchUp(0u, emptyList(), null)
        engine?.setForeground(front)
        listOf(Change.Login, Change.Link, Change.Chats, Change.Calls, Change.Folders, Change.Settings, Change.Wallpapers, Change.Setup, Change.Call).forEach(::refresh)
    }

    fun everyAccount(): List<Account> {
        elsewhere; revision; chats
        return accounts.mapNotNull { slot ->
            val e = engines[slot] ?: return@mapNotNull null
            val me = e.myId()
            Account(slot, me, e.myName().ifBlank { if (e.login() == Login.Ready) "You" else "Not logged in" }, e.chat(me)?.avatar, e.catchUp().messages.toInt())
        }
    }

    /** As many as Telegram's own apps give everybody. */
    val mayAdd get() = accounts.size < 3
    fun addAccount() = (0..2).firstOrNull { it !in accounts }?.let(::switchTo)

    /** Leaves a login that was only started. The account can be added again later. */
    fun dropAccount() {
        val slot = account
        val back = (accounts - slot).firstOrNull() ?: return
        switchTo(back)
        remember(accounts - slot, back)
    }

    fun leaveDemo() {
        stop()
        // Still the samples here, so the user's own accounts stay saved as they are.
        remember(listOf(0), 0)
        demo = false
        open = null
        pages.clear()
        prefs.edit { putBoolean("demo", false) }
        if (api != null) start(false)
    }

    private val back = Executors.newSingleThreadExecutor()
    private var listing = false
    private var listAgain = false
    private var reading = false
    private var readAgain = false

    /** Reads the lists away from the main thread, and once for many changes in a row. */
    private fun list() {
        val e = engine ?: return
        if (listing) { listAgain = true; return }
        listing = true
        val f = filter
        val here = open?.id
        back.execute {
            val every = e.chats(Filter.All)
            val some = if (f == Filter.All) every else e.chats(f)
            val folks = every.filter { it.kind == uniffi.telelink_core.ChatKind.PERSON && it.secret == null && !it.spam }
            val book = e.contacts()
            val marks = e.tags()
            val news = e.catchUp()
            val away = e.chats(Filter.Archived)
            val now = here?.let { e.chat(it) }
            main.post {
                listing = false
                if (e === engine) {
                    tags = marks
                    (filter as? Filter.Tag)?.let { t -> if (tags.none { it.id == t.id }) show(Filter.All) }
                    if (f == filter) chats = settle(chats, some) { it.id }
                    people = settle(people, folks) { it.id }
                    contacts = settle(contacts, book) { it.userId }
                    catchUp = news
                    boxed = away.size to away.count { it.unread > 0u }
                    if (open?.id == here && here != null) open = now
                }
                if (listAgain) { listAgain = false; list() }
            }
        }
    }

    /** Values of the settings, kept until something in them changes. Every bubble asks for some. */
    private val known = HashMap<String, Any?>()
    @Suppress("UNCHECKED_CAST")
    private fun <T> known(name: String, read: (Engine) -> T): T? { revision; val e = engine ?: return null; return known.getOrPut(name) { read(e) } as T }
    private fun changed() { known.clear(); revision++ }

    private fun refresh(change: Change) {
        val e = engine ?: return
        when (change) {
            is Change.Login -> {
                login = e.login()
                showNews(e)
                if (login == Login.Ready && !demo) Stay.update(app, this)
                if (login == Login.LoggedOut) {
                    alerts.forget(account)
                    pages.clear()
                    open = null
                    Stay.update(app, this)
                    // The others go on; only the last one leads back to the login screen.
                    if (accounts.size > 1) dropAccount()
                }
            }
            is Change.Link -> slow = e.linkIsSlow()
            is Change.Chats -> list()
            is Change.Setup -> setup = e.setup()
            is Change.Pictures -> slides = slides.first to e.pictures(slides.first)
            is Change.Messages -> if (change.chatId == open?.id) read()
            is Change.Calls -> calls = e.calls()
            is Change.Problem -> problem = change.text
            is Change.Said -> { problem = change.text; exported() }
            is Change.Stickers -> artSoon()
            is Change.OpenedAt -> { cards.clear(); pages.clear(); openChat(change.chatId, change.messageId) }
            is Change.Card -> card(change.page)
            is Change.Go -> if (cards.isNotEmpty() || pages.isEmpty() && open != null) card(change.page) else openPage(change.page)
            is Change.Invited -> invited = change.invite
            is Change.Pack -> pack = change.id
            is Change.Pins -> if (change.chatId == open?.id) pins = e.pins(change.chatId)
            is Change.Hints -> if (change.chatId == open?.id) hints = e.hints(change.chatId)
            is Change.Copy -> copy(change.text, change.said)
            is Change.Browse -> browse(change.url)
            is Change.LookForUpdate -> askForUpdate(e)
            is Change.GetUpdate -> getUpdate()
            is Change.News -> news = change.mine
            is Change.Update -> { alerts.newVersion(change.version); changed() }
            is Change.Effect -> if (change.chatId == open?.id && !locked && front) play(change)
            is Change.Choices -> chosen++
            is Change.Seen -> { asksSeen = false; watched++ }
            is Change.Folders -> { folders = e.folders(); changed() }
            is Change.Wallpapers -> { wallpapers = e.wallpapers(); changed() }
            is Change.Settings -> { changed(); list(); Launcher.use(app, e.pref("icon")) }
            is Change.Shared -> shared = e.shared()
            is Change.Opened -> { cards.clear(); pages.clear(); openChat(change.chatId) }
            is Change.Call -> {
                live = e.liveCall()
                calling.changed(live)
            }
            is Change.Commands -> if (change.chatId == open?.id) commands = e.commands(change.chatId)
            is Change.Web -> leaving = change.url
            is Change.CallSignal -> calling.signal(change.callId, change.data)
            is Change.Notify -> if (!front || open?.id != change.chatId) alerts.message(account, change, pref("previews") == "1" && e.chat(change.chatId)?.secret == null, if (accounts.size > 1) e.myName() else null)
            is Change.NotifyPhoto -> alerts.picture(account, change)
            is Change.Unnotify -> alerts.clear(account, change.chatId)
        }
    }

    private fun read() {
        val chat = open ?: return
        val e = engine ?: return
        if (reading) { readAgain = true; return }
        reading = true
        back.execute {
            val rows = e.messages(chat.id)
            val word = e.ad(chat.id)
            val far = e.isApart(chat.id)
            val top = e.pins(chat.id)
            val part = e.thread(chat.id)
            main.post {
                reading = false
                if (e === engine && open?.id == chat.id) {
                    messages = settle(messages, rows) { it.id }
                    ad = word
                    apart = far
                    pins = settle(pins, top) { it.id }
                    thread = part
                    if (front && !apart && !locked) messages.lastOrNull { !it.outgoing }?.let { e.markRead(chat.id, listOf(it.id)) }
                }
                if (readAgain) { readAgain = false; read() }
            }
        }
    }

    fun show(filter: Filter) {
        this.filter = filter
        engine?.loadList(filter)
        list()
    }

    fun openChat(id: Long, message: Long? = null) {
        val chat = engine?.chat(id) ?: return
        // The samples hold nothing worth a lock.
        if (chat.locked && !demo && passed != id) {
            knocking = Knock { passed = id; openChat(id, message) }
            return
        }
        if (open != null && open?.id != id) leave()
        open = chat
        pins = engine?.pins(id).orEmpty()
        thread = engine?.thread(id)
        hints = emptyList()
        messages = engine?.messages(id).orEmpty()
        ad = null
        target = null
        alerts.clear(account, id)
        engine?.openChat(id)
        commands = engine?.commands(id).orEmpty()
        apart = false
        if (message != null) goTo(message)
    }

    fun closeChat() {
        leave()
        viewing = null
        open = null
    }

    private fun leave() {
        open?.let { engine?.closeChat(it.id) }
        passed = 0
        profile = false
        cards.clear()
        shows.clear()
    }

    fun older() = open?.let { engine?.loadOlder(it.id) }
    fun send(what: Outgoing, how: SendOptions = plainly) = open?.let { engine?.send(it.id, what, how) }
    fun reply(slot: Int, chat: Long, text: String) = engines[slot]?.sendText(chat, text)
    fun read(slot: Int, chat: Long, message: Long) = engines[slot]?.markRead(chat, listOf(message))
    fun sendAlbum(all: List<Outgoing>, how: SendOptions) = open?.let { engine?.sendAlbum(it.id, all, how) }
    fun edit(message: Long, text: String, emoji: List<uniffi.telelink_core.CustomEmoji>) = open?.let { engine?.editText(it.id, message, text, emoji) }
    fun editable(m: MessageRow) = engine?.editable(m.chatId, m.id).orEmpty()
    fun draft(chat: Long): String = drafts[chat] ?: engine?.draft(chat).orEmpty()
    /** What was not sent goes to the user's other devices, as in every Telegram app. */
    fun keepDraft(chat: Long, text: String) {
        val secret = engine?.chat(chat)?.secret != null
        if (engine?.draft(chat).orEmpty().trim() != text.trim() && !secret) engine?.keepDraft(chat, text)
        if (text.isBlank()) drafts.remove(chat) else if (secret) drafts[chat] = text
    }
    fun tooLongBelow(text: String) = engine?.tooLongBelow(text) == true
    fun lookFor(chat: Long, word: String) { if (word.isEmpty()) hints = emptyList(); engine?.lookFor(chat, word) }
    fun deletable(messages: List<Long>) = open?.let { engine?.deletable(it.id, messages) }
    fun delete(messages: List<Long>, everyone: Boolean) = open?.let { engine?.deleteMessages(it.id, messages, everyone) }
    fun forward(messages: List<Long>, to: List<Long>, how: uniffi.telelink_core.ForwardOptions) = open?.let { from ->
        to.forEach { engine?.forward(from.id, messages, it, how) }
        if (to.size == 1) openChat(to[0]) else problem = "Forwarded to ${to.size} chats"
    }
    /** One tap reacts, or takes it back. A big one plays over the whole screen. */
    fun react(m: MessageRow, key: String, big: Boolean = false) = engine?.react(m.chatId, m.id, key, big || m.reactions.none { it.mine && it.key == key }, big)
    fun choices(m: MessageRow): uniffi.telelink_core.Choices? { chosen; return engine?.choices(m.chatId, m.id) }
    fun loadChoices(m: MessageRow) = engine?.loadChoices(m.chatId, m.id)
    /** How often a large emoji was tapped; each time it moves again. */
    val moved = androidx.compose.runtime.mutableStateMapOf<Long, Int>()
    fun tapped(m: MessageRow) {
        if (m.body == uniffi.telelink_core.Body.EMOJI && m.seconds == 0u) { rolled -= m.id; moved[m.id] = (moved[m.id] ?: 0) + 1 }
        engine?.tapped(m.chatId, m.id)
    }
    fun pin(m: MessageRow) = if (m.pinned) engine?.unpinMessage(m.chatId, m.id) else engine?.pinMessage(m.chatId, m.id)
    fun sendAgain(m: MessageRow) = engine?.sendAgain(m.chatId, m.id)
    fun stopPoll(m: MessageRow) = engine?.stopPoll(m.chatId, m.id)
    fun copyLink(m: MessageRow) = engine?.copyLink(m.chatId, m.id)
    fun isStarred(m: MessageRow) = engine?.isStarred(m.chatId, m.id) == true
    fun star(m: MessageRow, on: Boolean) = engine?.star(m.chatId, m.id, on)
    fun remind(m: MessageRow, at: Long) = engine?.remind(m.chatId, m.id, at)
    fun quickReplies() = engine?.quickReplies().orEmpty()
    fun isLocked(slot: Int, chat: Long) = engines[slot]?.chat(chat)?.locked == true
    fun isQuiet(hour: Int) = engine?.isQuiet(hour.toUInt()) == true
    fun nextUnseen(reactions: Boolean) = open?.let { engine?.nextUnseen(it.id, reactions) }
    fun goToDay(at: Long) = open?.let { engine?.goToDay(it.id, at) }
    fun comments(m: MessageRow) = engine?.openComments(m.chatId, m.id)
    fun closeThread() = open?.let { engine?.closeThread(it.id); thread = null; read() }
    fun join(chat: Long) = engine?.join(chat)
    fun joinByLink(url: String) = engine?.joinByLink(url)
    fun startBot(chat: Long) = engine?.startBot(chat)
    /** The core writes a file of its own; it moves to the place the user picked once it is complete. */
    private var exporting: Pair<java.io.File, android.net.Uri>? = null
    fun exportTo(chat: Long, to: android.net.Uri) {
        val file = app.cacheDir.resolve("chat.txt").apply { delete() }
        exporting = file to to
        problem = "Reading the chat"
        engine?.exportChat(chat, file.path)
    }
    private fun exported() {
        val (file, to) = exporting?.takeIf { it.first.exists() } ?: return
        exporting = null
        back.execute {
            val ok = runCatching { app.contentResolver.openOutputStream(to, "wt")!!.use { out -> file.inputStream().use { it.copyTo(out) } } }.isSuccess
            file.delete()
            if (!ok) main.post { problem = "The file could not be written there." }
        }
    }
    fun chatPhoto(chat: Long, path: String) = engine?.setChatPhoto(chat, path)

    // Names, links and pages about people

    fun person(id: Long): Person? = engine?.person(id)
    fun openName(name: String) = engine?.openName(name)
    fun openLink(url: String, shown: String) = engine?.openLink(url, shown)
    /** Shows a page about somebody or something over the chat. Somebody met in a group gets the page for that group. */
    fun card(page: String) {
        val who = page.removePrefix("person/")
        val full = if (who != page && '/' !in who && open?.kind == uniffi.telelink_core.ChatKind.GROUP) "$page/${open?.id}" else page
        engine?.openSettings(full)
        cards += full
    }
    /** Follows a row of a page. Returns false if it is just another page. */
    fun follow(to: String) = engine?.follow(to) == true
    fun copy(text: String, said: String = "Copied") {
        val clip = android.content.ClipData.newPlainText("TeleLink", text)
        app.getSystemService(android.content.ClipboardManager::class.java).setPrimaryClip(clip)
        problem = said
    }
    private fun browse(url: String) {
        val safe = uniffi.telelink_core.safeLink(url) ?: return
        val go = android.content.Intent(android.content.Intent.ACTION_VIEW, android.net.Uri.parse(safe)).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)
        if (runCatching { app.startActivity(go) }.isFailure) problem = "No app on this phone can open that link."
    }
    /** The phone's own check comes first; `knocking` asks for it. */
    fun lockChat(c: ChatRow) {
        if (!demo && !c.locked && !app.getSystemService(android.app.KeyguardManager::class.java).isDeviceSecure) {
            problem = "Set a PIN, pattern or password on this phone first."
            return
        }
        val go = {
            engine?.lockChat(c.id, !c.locked)
            if (!c.locked) alerts.hide(account, c.id)
            problem = if (c.locked) "This chat opens like the others again" else "Locked. TeleLink asks who you are before it opens this chat"
        }
        if (demo) go() else knocking = Knock(go)
    }

    // Telegram's pictures of emoji

    private val arts = HashMap<String, androidx.compose.runtime.MutableState<Sticker?>>()
    private var artComing = false
    /** Telegram's picture of an emoji, or of the custom one with this number. It is fetched by asking for it. */
    fun art(key: String): Sticker? {
        if (pref("art") != "1" && key.toLongOrNull() == null) return null
        return arts.getOrPut(key) { mutableStateOf(engine?.art(key)) }.value
    }
    /** Many pictures arrive one after the other; they are read together. */
    private fun artSoon() {
        if (artComing) return
        artComing = true
        main.postDelayed({
            artComing = false
            val e = engine ?: return@postDelayed
            stickers = e.stickers()
            gifs = e.gifs()
            if (everySticker.isNotEmpty()) everySticker = e.allStickers()
            arts.forEach { (key, state) -> if (state.value == null) state.value = e.art(key) }
            stuck++
        }, 150)
    }
    private fun play(c: Change.Effect) {
        // What bursts out of an emoji can come again before the last one is over.
        val burst = !c.full && c.key.isEmpty()
        if (!Pace.on || c.full && pref("effects") != "1") return
        if (shows.size < 5 && (burst || shows.none { it.message == c.messageId && it.key == c.key && it.full == c.full })) shows += Show(++played, c.messageId, c.key, c.sticker, c.full)
    }
    val isPremium: Boolean get() { revision; return engine?.isPremium() == true }
    fun emojiShelf(): List<uniffi.telelink_core.StickerSet> { stuck; return engine?.emojiShelf().orEmpty() }
    fun loadEmojiShelf() = engine?.loadEmojiShelf()
    fun statuses(): List<Long> { stuck; return engine?.statuses().orEmpty() }
    fun loadStatuses() { engine?.loadStatuses(); engine?.loadEmojiShelf() }
    fun setStatus(id: Long) = engine?.setStatus(id, 0)
    fun effects(): List<uniffi.telelink_core.MessageEffect> { stuck; return engine?.messageEffects().orEmpty() }
    fun loadEffects() = engine?.loadMessageEffects()
    fun tryEffect(id: Long) = open?.let { engine?.tryEffect(it.id, id) }
    fun vote(m: MessageRow, options: List<Int>) = engine?.vote(m.chatId, m.id, options)
    /** Tells the others what the user does here, or that they stopped. */
    fun doing(what: uniffi.telelink_core.Act?) = open?.let { engine?.doing(it.id, what) }
    fun busy(chat: Long) = engine?.busy(chat).orEmpty()
    private var watched by mutableIntStateOf(0)
    var asksSeen by mutableStateOf(false)
        private set
    fun seen(m: MessageRow): uniffi.telelink_core.Seen? { watched; return engine?.seen(m.chatId, m.id) }
    /** Who has read an own message. Channels and secret chats do not say, and nobody else reads the notes to oneself. */
    fun askSeen(m: MessageRow, chat: ChatRow) {
        asksSeen = m.outgoing && chat.secret == null && (chat.kind == uniffi.telelink_core.ChatKind.GROUP || chat.kind == uniffi.telelink_core.ChatKind.PERSON) &&
            m.delivery != uniffi.telelink_core.Delivery.SENDING && m.delivery != uniffi.telelink_core.Delivery.FAILED
        if (asksSeen) engine?.loadSeen(m.chatId, m.id)
    }
    fun download(file: Long) = engine?.download(file)
    fun want(files: List<Long>) = engine?.wantFiles(files)
    fun loadShared(what: Shared, more: Boolean = false) = open?.let { if (!more) shared = emptyList(); engine?.loadShared(it.id, what, more) }
    fun closeShared() = engine?.closeShared()
    /** Looks in the open chat, or everywhere. `done` hears back several times. */
    fun look(query: String, inChat: Boolean, online: Boolean, done: (Findings) -> Unit) {
        val back = object : Found { override fun found(findings: Findings) { main.post { done(findings) } } }
        if (!inChat) engine?.search(query, online, back) else open?.let { engine?.findInChat(it.id, query, online, back) }
    }
    fun stopSearch() = engine?.stopSearch()

    /** The message the open chat should show, until it is on the screen. */
    var target by mutableStateOf<Long?>(null)
    var commands by mutableStateOf<List<uniffi.telelink_core.Command>>(emptyList()); private set
    /** True while an older part of the chat is shown. */
    var apart by mutableStateOf(false); private set

    fun goTo(message: Long) = open?.let { target = message; engine?.goTo(it.id, message); read() }
    fun newer() = open?.let { engine?.loadNewer(it.id) }
    fun newest() = open?.let { engine?.goToNewest(it.id); read() }
    fun press(m: MessageRow, b: uniffi.telelink_core.Button) = engine?.pressButton(m.chatId, m.id, b)
    fun openAd() = open?.let { engine?.openAd(it.id) }
    fun loadStickers() = engine?.loadStickers()
    fun loadSet(id: Long) = engine?.loadStickerSet(id)
    fun loadEverySticker() { engine?.loadAllStickers(); everySticker = engine?.allStickers().orEmpty() }
    fun foundStickers(): uniffi.telelink_core.StickerSearch? { stuck; return engine?.stickerSearch() }
    fun findStickers(words: String) = engine?.findStickers(words)
    fun stickerSet(id: Long): uniffi.telelink_core.StickerSet? { stuck; return engine?.stickerSet(id) }
    fun hasSet(id: Long): Boolean { stuck; return engine?.hasStickerSet(id) == true }
    fun addSet(id: Long, on: Boolean) = engine?.addStickerSet(id, on)
    fun isFavourite(file: Long): Boolean { stuck; return engine?.isFavourite(file) == true }
    fun favourite(file: Long, on: Boolean) = engine?.favouriteSticker(file, on)
    fun forgetSticker(file: Long) = engine?.forgetSticker(file)
    fun openPerson(user: Long) = engine?.openPerson(user)
    fun newGroup(title: String, users: List<Long>) = engine?.newGroup(title, users)
    fun newChannel(title: String, about: String) = engine?.newChannel(title, about)
    fun addContact(phone: String, first: String, last: String) = engine?.addContact(phone, first, last)
    fun pinChat(c: ChatRow) = engine?.pinChat(c.id, !c.pinned)
    fun mute(c: ChatRow) = engine?.muteChat(c.id, if (c.muted) 0 else 2_000_000_000)
    fun archive(c: ChatRow) = engine?.archiveChat(c.id, !c.archived)
    fun markUnread(c: ChatRow) = engine?.markUnread(c.id, c.unread == 0u)
    fun remove(c: ChatRow) = engine?.removeChat(c.id)
    fun photo(path: String) = engine?.setPhoto(path)
    fun usePicture(id: Long) = engine?.usePicture(id)
    fun removePicture(id: Long) = engine?.removePicture(id)
    /** Asks for the profile pictures of somebody; `slides` gets them. */
    fun lookAt(chat: Long) { slides = chat to engine?.pictures(chat).orEmpty(); engine?.loadPictures(chat) }
    fun loadGifs() = engine?.loadGifs()
    fun findGifs(words: String) = engine?.findGifs(words)
    fun keepGif(file: Long, on: Boolean) = engine?.keepGif(file, on)
    fun recentEmoji() = engine?.recentEmoji().orEmpty()
    fun usedEmoji(emoji: String) = engine?.usedEmoji(emoji)
    fun skipSetup() = engine?.skipSetup()
    fun peek(chat: Long): List<MessageRow> { engine?.peek(chat); return engine?.messages(chat).orEmpty() }
    fun peeked(chat: Long) = engine?.messages(chat).orEmpty()
    fun autoDownload(chat: Long): String { revision; return engine?.autoDownload(chat).orEmpty() }
    fun setAutoDownload(chat: Long, what: String) = engine?.setAutoDownload(chat, what)
    fun findSettings(words: String): List<uniffi.telelink_core.SettingHit> {
        val low = words.trim().lowercase()
        val mine = if (low.isNotEmpty() && listOf("assistants", "ai", "claude", "tgmcp").any { it.startsWith(low) }) listOf(uniffi.telelink_core.SettingHit("ai", "", "AI assistants", "", "sparkle")) else emptyList()
        return mine + engine?.searchSettings(words).orEmpty()
    }

    // The assistant that runs in the app itself.

    private var helper: Helper? = null
    /** What waits for the user's yes, and what they closed without an answer. */
    private var waits by mutableStateOf<List<WaitView>>(emptyList())
    private val later = mutableStateListOf<String>()
    val asked: WaitView? get() = if (locked) null else waits.firstOrNull { it.id !in later }

    private fun ofHelper(page: String) = page == "ai" || page.startsWith("ai-")
    private fun helperAccounts() = accounts.map { uniffi.telelink_mcp.Account(it.toUByte(), engines[it]?.myName().orEmpty().ifBlank { "Account ${it + 1}" }) }

    private fun startHelper() {
        val sample = demo
        helper = Helper(folder, DatabaseKey.get(app), app.filesDir.resolve("assistant").path, sample, Web(app) { helper?.server() }, object : HelperNews {
            override fun came(note: HelperNote) { main.post { if (demo == sample) heard(note) } }
        })
        connectHelper()
    }

    /** Joins it with the account it works for, if it is switched on. */
    private fun connectHelper() {
        val h = helper ?: return
        h.meets(if (h.isOn()) engines[h.account().toInt()] else null)
    }

    private fun endHelper() {
        helper?.end()
        helper = null
        waits = emptyList()
        later.clear()
    }

    private fun heard(note: HelperNote) {
        when (note) {
            is HelperNote.Tell -> if (front) problem = note.text else alerts.helper(if (shut) "Your assistant has something to tell you" else note.text)
            is HelperNote.Waiting -> { waitsAgain(); if (!front) alerts.helper(if (shut) "Something waits for your yes" else "Your assistant wants to send a message. Tap to look at it.") }
            is HelperNote.Changed -> waitsAgain()
        }
        changed()
    }

    private fun waitsAgain() {
        waits = helper?.waiting().orEmpty()
        later.retainAll(waits.map { it.id }.toSet())
    }

    fun decide(w: WaitView, yes: Boolean, always: Boolean = false) {
        later += w.id
        helper?.decide(w.id, yes, always)
    }
    /** Closing a question is no answer. It stays on its page in the settings. */
    fun putOff() { asked?.let { later += it.id } }

    private fun setHelper(row: String, values: List<String>) {
        when (val done = helper?.change(row, values, helperAccounts())) {
            is Changed.Again -> connectHelper()
            is Changed.Back -> closePage()
            is Changed.Decide -> later -= done.id
            is Changed.Wrong -> problem = done.why
            else -> {}
        }
        changed()
    }

    val helperOn: Boolean get() { revision; return helper?.isOn() == true }
    /** It can answer in the account on the screen. */
    val helperReady: Boolean get() { revision; return helper?.let { it.isReady() && it.account().toInt() == account } == true }
    /** Whether it writes in this chat right now, and whether it answers here by itself. */
    fun helped(chat: Long): Pair<Boolean, Boolean> {
        revision
        val h = helper?.takeIf { it.account().toInt() == account } ?: return false to false
        return h.atWork(chat) to h.answers(chat)
    }

    /** The assistant answers here from now on, for two hours at most. */
    fun keepAnswering(chat: Long, words: String) {
        helper?.keepAnswering(chat, words.ifBlank { "Answer the way I would." })
        if (!demo && pref("background") != "1") problem = "Keep TeleLink open, or let it stay connected in Settings, Notifications. Otherwise the assistant stops when Android closes the app."
    }
    fun answerMyself(chat: Long) { helper?.stopAnswering(chat) }

    /**
     * "/tgmcp" on the phone. With an assistant on this phone, that one answers. Otherwise the wish goes to the
     * user's computer through their own Saved Messages, where TeleLink picks it up. The other person in the chat
     * never sees it.
     */
    fun wish(chat: Long, words: String) {
        if (helperReady) { helper?.ask(chat, words); return }
        if (demo) { problem = "Switch on the assistant in Settings, AI assistants, to see how it answers."; return }
        val part = engine?.thread(chat)
        if (part?.comments == true) { problem = "Assistants can't answer in comments yet."; return }
        engine?.sendText(myId(), "/tgmcp #$chat${part?.let { "/${it.id}" }.orEmpty()} $words")
        problem = "Asked. The answer comes from TeleLink on your computer, if it is open there."
    }

    fun theme(dark: Boolean): Theme? = known("theme/$dark") { it.theme(dark) }
    fun themes(dark: Boolean): List<Theme> = known("themes/$dark") { it.themes(dark) }.orEmpty()
    fun isDark(system: Boolean, hour: Int): Boolean { revision; return engine?.isDark(system, hour.toUInt()) ?: system }
    /** Something to show: a chat list, a login field, or that neither can come. */
    val ready get() = !started || login != Login.Starting && (login != Login.Ready || chats.isNotEmpty() || setup.running)
    fun email(v: String) = engine?.sendEmail(v)
    fun emailCode(v: String) = engine?.sendEmailCode(v)
    fun resend() = engine?.resendCode()

    fun pref(name: String): String = known("pref/$name") { it.pref(name) } ?: ""
    /** Returns the tag's number. */
    fun saveTag(id: Int, name: String, color: Int): Int = engine?.saveTag(id, name, color.toUByte()) ?: 0
    fun removeTag(id: Int) = engine?.removeTag(id)
    fun tagChats(chats: List<Long>, tag: Int, on: Boolean) = engine?.tagChats(chats, tag, on)
    fun tagged(tag: Int) = engine?.chats(Filter.Tag(tag)).orEmpty()
    fun tagsOf(chat: Long): List<Int>? { revision; return engine?.chat(chat)?.tags?.map { it.id } }
    fun catches(chat: Long): Boolean { revision; return engine?.catches(chat) == true }
    fun setCatches(chat: Long, on: Boolean) = engine?.setCatches(chat, on)
    fun setSpam(chat: Long, on: Boolean) = engine?.setSpam(chat, on)
    fun saveContact(user: Long, first: String, last: String) = engine?.saveContact(user, first, last)
    fun startSecret(user: Long) { profile = false; engine?.startSecret(user) }
    fun closeSecret(chat: Long) = engine?.closeSecret(chat)
    fun setTimer(chat: Long, seconds: Int) = engine?.setTimer(chat, seconds)
    fun secretPicture(chat: Long, done: (List<UInt>) -> Unit) = engine?.secretPicture(chat, object : uniffi.telelink_core.Pixels {
        override fun done(colors: List<UInt>) { main.post { done(colors) } }
    })
    /** Tells the sender it was seen or heard. Anything that disappears starts its time now. */
    fun opened(m: MessageRow) { if (!m.outgoing) engine?.openContent(m.chatId, m.id) }
    fun setPref(name: String, value: String) { if (name == "theme") engine?.setTheme(value) else engine?.setPref(name, value) }
    fun page(id: String): SettingsPage? = known("page/$id") { if (ofHelper(id)) helper?.page(id, helperAccounts()) else it.settingsPage(id) }
    fun openPage(id: String) { pages += id; if (!ofHelper(id)) engine?.openSettings(id) }
    fun closePage() { pages.removeLastOrNull() }
    fun set(page: String, row: String, values: List<String>) {
        if (ofHelper(page)) return setHelper(row, values)
        when (row) {
            "settings-save-ai" -> return lockAssistants(values)
            "settings-open-ai" -> return openAssistants(values.firstOrNull().orEmpty())
            "settings-drop-ai" -> { engine?.forgetAssistants(); return }
        }
        // Without a screen lock on the phone there would be nothing to ask for.
        if (row == "app-lock" && values.firstOrNull() == "1" && !app.getSystemService(android.app.KeyguardManager::class.java).isDeviceSecure) {
            problem = "Set a PIN, pattern or password on this phone first."
        } else engine?.setSetting(page, row, values)
    }

    // A password takes a moment on purpose, so both do it beside the screen.
    private fun lockAssistants(passwords: List<String>) {
        val (e, h) = (engine ?: return) to (helper ?: return)
        back.execute {
            val done = e.settingsFileWith(h.pack(), passwords.getOrElse(0) { "" }, passwords.getOrElse(1) { "" })
            main.post { if (done.good) toSave = done.said else problem = done.said }
        }
    }
    private fun openAssistants(password: String) {
        val (e, h) = (engine ?: return) to (helper ?: return)
        back.execute {
            val part = e.openAssistants(password)
            main.post {
                val done = part?.let { h.unpack(it) }
                if (done?.good == true) { e.forgetAssistants(); connectHelper(); changed() }
                problem = done?.said ?: "This is not the password of that file."
            }
        }
    }
    /** Not every device has an app for files. */
    fun pick(go: () -> Unit) { if (runCatching(go).isFailure) problem = "This phone has no app for files." }
    /** A settings file with the assistants in it, ready to be put where the user says. */
    var toSave by mutableStateOf<String?>(null)
    fun saveSettings(to: android.net.Uri, locked: Boolean = false) {
        val text = (if (locked) toSave else engine?.settingsFile()) ?: return run { problem = "That did not work. Try it once more." }
        toSave = null
        back.execute {
            val ok = runCatching { app.contentResolver.openOutputStream(to, "wt")!!.use { it.write(text.toByteArray()) } }.isSuccess
            main.post { problem = if (ok) "Saved. Open it in TeleLink on your other device: Settings, Settings file" else "The file could not be written there." }
        }
    }
    fun loadSettings(from: android.net.Uri) = back.execute {
        // Somebody may pick a film by mistake, so only the beginning is read.
        val start = ByteArray(1 shl 20)
        val text = runCatching {
            app.contentResolver.openInputStream(from)!!.use { var n = 0; while (true) { val more = it.read(start, n, start.size - n); if (more <= 0) break; n += more }; String(start, 0, n) }
        }.getOrNull()
        main.post {
            // Before the first start nothing runs yet that could take them.
            val done = text?.let { engine?.useSettingsFile(it) ?: uniffi.telelink_core.useSettingsFileFirst(folder, DatabaseKey.get(app), it) }
            if (done?.good == true && !welcomed) welcomed()
            problem = done?.said ?: "The file could not be read."
        }
    }

    /** The terms and the privacy policy were accepted. */
    var agreed by mutableStateOf(prefs.getBoolean("agreed", false)); private set
    fun agree() { agreed = true; prefs.edit { putBoolean("agreed", true) } }
    fun welcomed() { welcomed = true; prefs.edit { putBoolean("welcomed", true) } }
    fun prepared() { prepared = true; prefs.edit { putBoolean("prepared", true) } }

    /** One request to TDLib; the answer comes back on the main thread. */
    fun ask(request: JSONObject, done: (JSONObject) -> Unit) = engine?.ask(request.toString(), object : Answer {
        override fun done(json: String) { main.post { done(JSONObject(json)) } }
    })

    fun startCall(user: Long, video: Boolean, p: CallProtocol) = engine?.startCall(user, video, p)
    fun acceptCall(id: Int, p: CallProtocol) = engine?.acceptCall(id, p)
    fun endCall(id: Int, seconds: Int, lost: Boolean) = engine?.endCall(id, seconds, lost)
    fun signalCall(id: Int, data: ByteArray) = engine?.sendCallSignal(id, data)
    fun forgetCall() { if (live?.stage is CallStage.Ended) live = null }
    val inFront get() = front

    fun phone(v: String) = engine?.sendPhone(v)
    fun code(v: String) = engine?.sendCode(v)
    fun password(v: String) = engine?.sendPassword(v)
    fun logOut() = engine?.logOut()
    fun myName(): String { revision; return engine?.myName().orEmpty() }
    fun myId() = engine?.myId() ?: 0
    fun myPhoto() = engine?.chat(myId())?.avatar
    var wallpapers by mutableStateOf<List<uniffi.telelink_core.Wallpaper>>(emptyList())
        private set
    fun loadWallpapers() = engine?.loadWallpapers()
    fun wallpaper(place: String): uniffi.telelink_core.Wallpaper? = known("wall/$place") { it.wallpaper(place) }
    fun pickedWallpaper(place: String): String { revision; return engine?.pickedWallpaper(place).orEmpty() }
    fun setWallpaper(place: String, id: String) = engine?.setWallpaper(place, id)
    private fun withOwn() = everyChat().map { it.id.toString() }.filter { engine?.pickedWallpaper(it).orEmpty().isNotEmpty() }
    fun ownWallpapers(): Int { revision; return withOwn().size }
    fun sameWallpaper() = withOwn().forEach { engine?.setWallpaper(it, "") }

    /** Makes a group call that anyone with the link can join, without joining it. */
    fun callLink(done: (String) -> Unit) {
        if (demo) { problem = "Call links need a real account."; return }
        ask(JSONObject().put("@type", "createGroupCall").put("join_parameters", JSONObject.NULL)) { made ->
            val id = made.optInt("group_call_id")
            if (id == 0) problem = made.optString("message").ifBlank { "Telegram did not make a link." }
            else ask(JSONObject().put("@type", "getGroupCall").put("group_call_id", id)) { g ->
                val url = g.optString("invite_link")
                if (url.isBlank()) problem = "Telegram did not give a link." else done(url)
            }
        }
    }
    // Newer versions. The core decides when to ask, and what the answer means.
    /** Google Play brings its own updates. */
    private val fromPlay = runCatching {
        if (Build.VERSION.SDK_INT >= 30) app.packageManager.getInstallSourceInfo(app.packageName).installingPackageName
        else @Suppress("DEPRECATION") app.packageManager.getInstallerPackageName(app.packageName)
    }.getOrNull() == "com.android.vending"
    private fun lookForUpdate() { engine?.let { if (!fromPlay && it.updateDue()) it.lookForUpdate() } }
    private fun askForUpdate(e: Engine) = kotlin.concurrent.thread {
        val said = runCatching {
            val c = java.net.URL(uniffi.telelink_core.updateSource()).openConnection() as javax.net.ssl.HttpsURLConnection
            c.connectTimeout = 15_000
            c.readTimeout = 15_000
            c.setRequestProperty("User-Agent", "TeleLink")
            try { c.inputStream.use { String(it.readNBytesUpTo(1_000_000)) } } finally { c.disconnect() }
        }.getOrDefault("")
        e.updateAnswer(said, if (BuildConfig.CALM) "-low.apk" else "-high.apk")
    }
    private fun java.io.InputStream.readNBytesUpTo(most: Int): ByteArray {
        val out = java.io.ByteArrayOutputStream()
        val some = ByteArray(16_384)
        while (out.size() < most) { val n = read(some); if (n < 0) break; out.write(some, 0, n) }
        return out.toByteArray()
    }
    val update: uniffi.telelink_core.Update? get() = known("update") { it.updateCard() }
    /** Loads the new version, or installs it once it is here. */
    fun getUpdate() {
        val e = engine ?: return
        val u = e.update() ?: return
        // Google Play brings its own, and a release without a checksum has to be looked at by a person.
        if (fromPlay || u.digest.isEmpty() || u.size == 0uL) { browse(if (fromPlay) u.page else u.file); return }
        val file = java.io.File(app.cacheDir, "update/${u.file.substringAfterLast('/')}")
        when (e.updateStep()) {
            is UpdateStep.Loading -> return
            is UpdateStep.Ready -> if (file.exists()) { install(file); return }
            else -> {}
        }
        e.setUpdateStep(UpdateStep.Loading(0u))
        kotlin.concurrent.thread {
            val why = runCatching { load(e, u, file) }.getOrElse { "The connection was lost. What is here already is kept." }
            e.setUpdateStep(if (why == null) UpdateStep.Ready else UpdateStep.Failed(why))
            if (why == null) main.post { if (front) install(file) }
        }
    }
    /** What went wrong, or nothing. What was loaded before an interruption is kept and used. */
    private fun load(e: Engine, u: uniffi.telelink_core.Update, file: java.io.File): String? {
        if (updateFits(file.path, u.digest)) return null
        val half = java.io.File(file.path + ".part")
        // Older versions are of no use any more.
        file.parentFile?.listFiles()?.filter { it != half }?.forEach { it.delete() }
        file.parentFile?.mkdirs()
        val size = u.size.toLong()
        var tries = 0
        while (half.length() < size) {
            val before = half.length()
            runCatching { more(e, u.file, half, size) }
            if (half.length() > before) tries = 0 else if (++tries > 4) return "The connection was lost. What is here already is kept."
            if (half.length() < size) Thread.sleep(1500)
        }
        if (!updateFits(half.path, u.digest)) { half.delete(); return "The file was damaged on its way, so it was thrown away." }
        return if (half.renameTo(file)) null else "TeleLink could not write to its folder."
    }
    private fun more(e: Engine, from: String, half: java.io.File, size: Long) {
        val c = java.net.URL(from).openConnection() as javax.net.ssl.HttpsURLConnection
        c.connectTimeout = 20_000
        c.readTimeout = 30_000
        c.setRequestProperty("User-Agent", "TeleLink")
        c.setRequestProperty("Accept-Encoding", "identity")
        if (half.length() > 0) c.setRequestProperty("Range", "bytes=${half.length()}-")
        try {
            val on = c.responseCode == 206
            if (!on && c.responseCode != 200) return
            c.inputStream.use { from ->
                java.io.FileOutputStream(half, on).use { to ->
                    var here = if (on) half.length() else 0L
                    val some = ByteArray(65_536)
                    while (here < size) {
                        val n = from.read(some, 0, minOf(some.size.toLong(), size - here).toInt())
                        if (n < 0) break
                        to.write(some, 0, n)
                        here += n
                        e.setUpdateStep(UpdateStep.Loading((here * 100 / size).toInt().coerceAtMost(99).toUByte()))
                    }
                }
            }
        } finally { c.disconnect() }
    }
    /** Android asks the user, and checks that the new version comes from the same maker. */
    private fun install(file: java.io.File) {
        val at = androidx.core.content.FileProvider.getUriForFile(app, "${app.packageName}.files", file)
        val go = android.content.Intent(android.content.Intent.ACTION_VIEW).setDataAndType(at, "application/vnd.android.package-archive")
            .addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK or android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION)
        if (runCatching { app.startActivity(go) }.isFailure) problem = "This phone could not open the new version."
    }
    val updateStep: UpdateStep get() = known("update-step") { it.updateStep() } ?: UpdateStep.Idle
    /** The newer version, also when its card was put away. */
    val newer: uniffi.telelink_core.Update? get() = known("newer") { it.update() }
    /** What is new: in this version, or in the newer one. */
    var news by mutableStateOf<Boolean?>(null)
    private fun showNews(e: Engine) {
        if (e.login() != Login.Ready) return
        val waits = e.newsWaits()
        e.newsShown()
        if (waits) { news = true; java.io.File(app.cacheDir, "update").deleteRecursively() }
    }
    fun hideUpdate() { engine?.hideUpdateCard(); changed() }

    fun everyChat() = engine?.chats(Filter.All).orEmpty()
    fun reconnects() = engine?.reconnects().orEmpty()

    fun foreground(on: Boolean) {
        // The phone's own check for a locked chat is not a way out of the app.
        if (on) { if (shut && knocking == null) { locked = true; helper?.setLocked(true) } } else left = SystemClock.elapsedRealtime()
        front = on
        engine?.setForeground(on)
        if (on) read()
        if (on) lookForUpdate()
        if (on) waitsAgain()
    }

    // Last, because the first account already fills everything above.
    init {
        app.getSystemService(ConnectivityManager::class.java).registerDefaultNetworkCallback(
            object : ConnectivityManager.NetworkCallback() {
                override fun onCapabilitiesChanged(network: Network, caps: NetworkCapabilities) {
                    val kind = when {
                        caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) -> Net.WIFI
                        caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) -> Net.MOBILE
                        else -> Net.OTHER
                    }
                    // This also fires for signal strength, so only a different network counts as a change.
                    main.post { if (seen != network) { seen = network; network(kind) } }
                }

                override fun onLost(network: Network) {
                    main.post { if (seen == network) { seen = null; network(Net.NONE) } }
                }
            },
        )
        if (demo || api != null) start(demo)
        // A start is like coming back after a long time.
        locked = lockAfter != null
        helper?.setLocked(locked)
        kotlin.concurrent.thread { sweepOutbox(app) }
    }
}

/** A random database password, itself locked by a key that never leaves the phone's secure hardware. */
private object DatabaseKey {
    private const val NAME = "telelink-database"

    fun get(app: Context): String {
        val prefs = app.getSharedPreferences("telelink-key", Context.MODE_PRIVATE)
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        prefs.getString("key", null)?.let { saved ->
            val raw = Base64.decode(saved, Base64.NO_WRAP)
            cipher.init(Cipher.DECRYPT_MODE, wrapper(), GCMParameterSpec(128, raw, 0, 12))
            return Base64.encodeToString(cipher.doFinal(raw, 12, raw.size - 12), Base64.NO_WRAP)
        }
        val key = ByteArray(32).also { SecureRandom().nextBytes(it) }
        cipher.init(Cipher.ENCRYPT_MODE, wrapper())
        val saved = Base64.encodeToString(cipher.iv + cipher.doFinal(key), Base64.NO_WRAP)
        prefs.edit(commit = true) { putString("key", saved) }
        return Base64.encodeToString(key, Base64.NO_WRAP)
    }

    private fun wrapper(): SecretKey {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey(NAME, null) as? SecretKey)?.let { return it }
        val spec = KeyGenParameterSpec.Builder(NAME, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply { init(spec) }.generateKey()
    }
}
