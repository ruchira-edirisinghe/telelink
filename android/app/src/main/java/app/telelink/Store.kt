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
import uniffi.telelink_core.keepApi
import uniffi.telelink_core.keptApi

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
    var tags by mutableStateOf<List<uniffi.telelink_core.Tag>>(emptyList()); private set
    var folders by mutableStateOf<List<Folder>>(emptyList()); private set
    var stickers by mutableStateOf(StickerShelf(emptyList(), emptyList(), emptyList())); private set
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
    /** The app lock covers everything but calls. */
    var locked by mutableStateOf(false); private set
    private var left = 0L
    /** Only ever there when the user turned the app lock on. */
    private val lockAfter get() = engine?.takeIf { it.pref("app-lock") == "1" }?.let { (it.pref("lock-after").toLongOrNull() ?: 60) * 1000 }
    val hasLock: Boolean get() { revision; return lockAfter != null }
    /** Locked, or put away long enough that it will be. */
    val shut: Boolean get() = lockAfter?.let { locked || (!front && SystemClock.elapsedRealtime() - left >= it) } == true
    fun unlocked() { locked = false; read() }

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
        if (!demo) prefs.edit { putString("accounts", slots.joinToString(",")).putInt("account", now) }
    }

    fun start(sample: Boolean) {
        engines.values.forEach { it.shutDown() }
        engines.clear()
        demo = sample
        prefs.edit { putBoolean("demo", sample) }
        val saved = prefs.getString("accounts", null)?.split(",")?.mapNotNull { it.toIntOrNull() }.orEmpty().ifEmpty { listOf(0) }
        val slots = if (sample) listOf(0) else saved
        remember(slots, prefs.getInt("account", 0).takeIf { it in slots } ?: slots.first())
        slots.forEach(::engineFor)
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
        ).also { it.setNetwork(net) }
    }

    /** News from an account that is not on the screen. */
    private fun other(slot: Int, change: Change) {
        val e = engines[slot] ?: return
        when (change) {
            is Change.Notify -> alerts.message(slot, change, pref("previews") == "1" && e.chat(change.chatId)?.secret == null, e.myName())
            is Change.Unnotify -> alerts.clear(slot, change.chatId)
            is Change.Call -> e.liveCall()?.let { c ->
                // A phone rings for one call at a time. The free one is answered in its own account.
                if (live == null) switchTo(slot) else if (c.stage is CallStage.Incoming) e.endCall(c.id, 0, false)
            }
            is Change.Login -> if (e.login() == Login.LoggedOut) forget(slot)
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
        demo = false
        open = null
        pages.clear()
        remember(listOf(0), 0)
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
                if (login == Login.Ready && !demo) Stay.update(app, this)
                if (login == Login.LoggedOut) {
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
            is Change.Stickers -> { stickers = e.stickers(); gifs = e.gifs() }
            is Change.Folders -> { folders = e.folders(); changed() }
            is Change.Wallpapers -> { wallpapers = e.wallpapers(); changed() }
            is Change.Settings -> { changed(); list(); Launcher.use(app, e.pref("icon")) }
            is Change.Shared -> shared = e.shared()
            is Change.Opened -> openChat(change.chatId)
            is Change.Call -> {
                live = e.liveCall()
                calling.changed(live)
            }
            is Change.Commands -> if (change.chatId == open?.id) commands = e.commands(change.chatId)
            is Change.Web -> leaving = change.url
            is Change.CallSignal -> calling.signal(change.callId, change.data)
            is Change.Notify -> if (!front || open?.id != change.chatId) alerts.message(account, change, pref("previews") == "1" && e.chat(change.chatId)?.secret == null, if (accounts.size > 1) e.myName() else null)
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
            main.post {
                reading = false
                if (e === engine && open?.id == chat.id) {
                    messages = settle(messages, rows) { it.id }
                    ad = word
                    apart = far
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
        open = engine?.chat(id) ?: return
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
        open?.let { engine?.closeChat(it.id) }
        profile = false
        viewing = null
        open = null
    }

    fun older() = open?.let { engine?.loadOlder(it.id) }
    fun send(what: Outgoing, how: SendOptions = SendOptions(0, false, 0)) = open?.let { engine?.send(it.id, what, how) }
    fun reply(slot: Int, chat: Long, text: String) = engines[slot]?.sendText(chat, text)
    fun read(slot: Int, chat: Long, message: Long) = engines[slot]?.markRead(chat, listOf(message))
    fun edit(message: Long, text: String) = open?.let { engine?.editText(it.id, message, text) }
    fun delete(message: Long, everyone: Boolean) = open?.let { engine?.deleteMessages(it.id, listOf(message), everyone) }
    fun forward(message: Long, to: Long) = open?.let { engine?.forward(it.id, listOf(message), to); openChat(to) }
    fun react(m: MessageRow, emoji: String) = engine?.react(m.chatId, m.id, emoji, m.reactions.none { it.mine && it.emoji == emoji })
    fun pin(m: MessageRow) = engine?.pinMessage(m.chatId, m.id)
    fun vote(m: MessageRow, options: List<Int>) = engine?.vote(m.chatId, m.id, options)
    fun typing() = open?.let { engine?.typing(it.id) }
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
    fun readAll() = engine?.readAll()
    fun skipSetup() = engine?.skipSetup()
    fun peek(chat: Long): List<MessageRow> { engine?.peek(chat); return engine?.messages(chat).orEmpty() }
    fun peeked(chat: Long) = engine?.messages(chat).orEmpty()
    fun autoDownload(chat: Long): String { revision; return engine?.autoDownload(chat).orEmpty() }
    fun setAutoDownload(chat: Long, what: String) = engine?.setAutoDownload(chat, what)
    fun findSettings(words: String) = engine?.searchSettings(words).orEmpty()

    /**
     * "/tgmcp" on the phone. The assistant runs on the user's computer, so the wish goes there through their own
     * Saved Messages, where TeleLink on the computer picks it up. The other person in the chat never sees it.
     */
    fun wish(chat: Long, words: String) {
        if (demo) { problem = "Your assistant answers in your own chats, after you log in."; return }
        engine?.sendText(myId(), "/tgmcp #$chat $words")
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
    fun page(id: String): SettingsPage? = known("page/$id") { it.settingsPage(id) }
    fun openPage(id: String) { pages += id; engine?.openSettings(id) }
    fun closePage() { pages.removeLastOrNull() }
    fun set(page: String, row: String, values: List<String>) {
        // Without a screen lock on the phone there would be nothing to ask for.
        if (row == "app-lock" && values.firstOrNull() == "1" && !app.getSystemService(android.app.KeyguardManager::class.java).isDeviceSecure) {
            problem = "Set a PIN, pattern or password on this phone first."
        } else engine?.setSetting(page, row, values)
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
    fun everyChat() = engine?.chats(Filter.All).orEmpty()
    fun reconnects() = engine?.reconnects().orEmpty()

    fun foreground(on: Boolean) {
        if (on) { if (shut) locked = true } else left = SystemClock.elapsedRealtime()
        front = on
        engine?.setForeground(on)
        if (on) read()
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
