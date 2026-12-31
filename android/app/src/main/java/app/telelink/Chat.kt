package app.telelink

import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.togetherWith
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.expandVertically
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.Spring
import android.Manifest
import android.app.DatePickerDialog
import android.app.TimePickerDialog
import android.content.ClipData
import android.content.Context
import android.content.pm.PackageManager
import android.location.LocationManager
import android.net.Uri
import android.provider.ContactsContract
import android.text.format.DateUtils
import androidx.activity.compose.BackHandler
import androidx.compose.ui.focus.focusRequester
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.Canvas
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.ClipEntry
import androidx.compose.ui.platform.LocalClipboard
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import androidx.core.location.LocationManagerCompat
import com.kyant.backdrop.backdrops.layerBackdrop
import com.kyant.backdrop.backdrops.rememberLayerBackdrop
import java.io.File
import java.util.Calendar
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import uniffi.telelink_core.Body
import uniffi.telelink_core.ChatKind
import uniffi.telelink_core.Filter
import uniffi.telelink_core.MessageRow
import uniffi.telelink_core.Outgoing
import uniffi.telelink_core.SendOptions
import uniffi.telelink_core.Sticker

@Composable
fun ChatScreen(store: Store, call: (Talk) -> Unit) {
    // Kept while the screen slides away, when the store has already forgotten the chat.
    var last by remember { mutableStateOf(store.open) }
    if (store.open != null) last = store.open
    val chat = last ?: return
    // Pictures sent together are one row, drawn by the first of them. The words, the time and the state belong to all.
    val albums = remember(store.messages) { store.messages.filter { it.album != 0L && (it.body == Body.PHOTO || it.body == Body.VIDEO) }.groupBy { it.album }.filterValues { it.size > 1 } }
    val list = remember(store.messages) { store.messages.asReversed().mapNotNull { m ->
        val all = albums[m.album]?.takeIf { m in it } ?: return@mapNotNull m
        if (all.first() != m) null else (all.find { it.text.isNotBlank() } ?: m).copy(id = m.id, delivery = all.last().delivery, time = all.last().time, reactions = all.flatMap { it.reactions }, reply = m.reply, buttons = m.buttons)
    } }
    fun row(id: Long): Int = list.indexOfFirst { m -> m.id == id || m.album != 0L && albums[m.album]?.any { it.id == id } == true }
    val scroll = rememberLazyListState()
    val behind = rememberLayerBackdrop()
    val scope = rememberCoroutineScope()
    val bottom = WindowInsets.navigationBars.union(WindowInsets.ime).asPaddingValues().calculateBottomPadding()
    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    var menu by remember(chat.id) { mutableStateOf<MessageRow?>(null) }
    var reply by remember(chat.id) { mutableStateOf<MessageRow?>(null) }
    // Only this part of it is answered.
    var quote by remember(chat.id) { mutableStateOf<uniffi.telelink_core.Quote?>(null) }
    var marking by remember(chat.id) { mutableStateOf<MessageRow?>(null) }
    var edit by remember(chat.id) { mutableStateOf<MessageRow?>(null) }
    var forward by remember(chat.id) { mutableStateOf<List<Long>?>(null) }
    var deleting by remember(chat.id) { mutableStateOf<List<Long>?>(null) }
    /** Messages chosen to do something with all of them. */
    val picked = remember(chat.id) { mutableStateListOf<Long>() }
    var reported by remember { mutableStateOf<Long?>(null) }
    var words by remember(chat.id) { mutableStateOf<String?>(null) }
    var calling by remember(chat.id) { mutableStateOf(false) }
    // What was here before the chat was opened stands still; only what comes afterwards moves.
    val before = remember(chat.id) { store.messages.lastOrNull()?.id ?: 0 }
    // Replies, stickers and long texts make the bar below taller.
    val density = LocalDensity.current
    var tall by remember(chat.id) { mutableStateOf(0.dp) }
    var high by remember(chat.id) { mutableStateOf(0.dp) }
    var finding by remember(chat.id) { mutableStateOf(false) }
    LaunchedEffect(store.seeking) { if (store.seeking != null) finding = true }

    var lit by remember(chat.id) { mutableStateOf<Long?>(null) }

    val nearTop by remember { derivedStateOf { (scroll.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: 0) >= scroll.layoutInfo.totalItemsCount - 5 } }
    LaunchedEffect(nearTop, list.size) { if (nearTop && list.isNotEmpty()) store.older() }
    LaunchedEffect(list.firstOrNull()?.id) { if (store.target == null && !store.apart) if (list.firstOrNull()?.outgoing == true || scroll.firstVisibleItemIndex < 3) scroll.animateScrollToItem(0) }
    fun jump(id: Long) {
        val i = row(id)
        if (i >= 0) scope.launch { scroll.animateScrollToItem(i) } else store.goTo(id)
    }
    // A message from a search, or one far back, is shown as soon as it is loaded.
    LaunchedEffect(store.target, list) {
        val i = row(store.target ?: return@LaunchedEffect)
        if (i >= 0) { scroll.scrollToItem(i, -500); lit = store.target; store.target = null }
    }
    LaunchedEffect(lit) { if (lit != null) { kotlinx.coroutines.delay(1600); lit = null } }
    val nearEnd by remember { derivedStateOf { scroll.firstVisibleItemIndex < 4 } }
    LaunchedEffect(nearEnd, list.size, store.apart) { if (nearEnd && store.apart && store.target == null && list.isNotEmpty()) store.newer() }
    val commands = remember(chat.id, store.commands) { store.commands }

    Box(Modifier.fillMaxSize()) {
        Box(Modifier.fillMaxSize().seen(behind)) {
            Behind(store, chat.id.toString())
            LazyColumn(
                Modifier.fillMaxSize().fadeStart(maxOf(top + 84.dp, high + 8.dp)), scroll, reverseLayout = true,
                contentPadding = PaddingValues(start = 12.dp, end = 12.dp, top = maxOf(top + 76.dp, high), bottom = maxOf(tall, bottom + 10.dp) + 8.dp),
            ) {
                // Telegram's terms: a channel's sponsored message has to stay visible.
                store.ad?.let { ad ->
                    item("ad") {
                        val context = LocalContext.current
                        Column(Modifier.padding(top = 12.dp).fillMaxWidth().resting().padding(16.dp), Arrangement.spacedBy(4.dp)) {
                            Txt("Sponsored", size = 13, color = look.muted)
                            Txt(ad.title, size = 16, weight = FontWeight.SemiBold)
                            Txt(ad.text)
                            if (ad.url.isNotBlank()) Pill(ad.button.ifBlank { "Open" }, Modifier.padding(top = 6.dp)) { store.openAd(); openLink(context, ad.url) }
                        }
                    }
                }
                itemsIndexed(list, { _, m -> m.id }, { _, m -> m.body }) { i, m ->
                    val older = list.getOrNull(i + 1)
                    val newDay = older == null || day(older.time) != day(m.time)
                    val follows = joined(older, m)
                    val glow by animateFloatAsState(if (lit == m.id) .22f else 0f)
                    Column((if (LocalMotion.current) Modifier.animateItem(fadeInSpec = null) else Modifier).background(look.accent.copy(alpha = glow), RoundedCornerShape(20.dp))) {
                        if (newDay) Day(m.time)
                        // A sent message gets a new number later; it must not appear a second time.
                        val fresh = i < 3 && m.id != before && before != 0L && (!m.outgoing || store.demo || m.delivery == uniffi.telelink_core.Delivery.SENDING)
                        val album = albums[m.album].orEmpty()
                        val ids = if (album.isEmpty()) listOf(m.id) else album.map { it.id }
                        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                            if (picked.isNotEmpty() && m.body != Body.NOTICE) Icon(if (m.id in picked) R.drawable.ic_check_circle_fill else R.drawable.ic_check_circle, if (m.id in picked) "Chosen" else null, if (m.id in picked) look.accent else look.muted, 25.dp, Modifier.padding(end = 6.dp))
                            Box(Modifier.weight(1f).grow(fresh, m.outgoing)) {
                                Bubble(
                                    m, follows, !joined(m, list.getOrNull(i - 1)), chat.kind == ChatKind.GROUP, store, false, album, ::jump, { if (chat.canSend) { reply = it; quote = null; edit = null } }, { forward = ids },
                                ) { if (it.body != Body.NOTICE) menu = it }
                                if (picked.isNotEmpty() && m.body != Body.NOTICE) Box(Modifier.matchParentSize().clickable(remember { androidx.compose.foundation.interaction.MutableInteractionSource() }, null) { if (m.id in picked) picked.removeAll(ids) else picked += ids })
                            }
                        }
                    }
                }
            }
            if (list.isEmpty()) Box(Modifier.fillMaxSize(), Alignment.Center) { 
                if (chat.kind == ChatKind.BOT) Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    Blank(R.drawable.art_empty, chat.title, "Press Start and the bot will answer.")
                    Pill("Start") { store.startBot(chat.id) }
                } else if (store.target == null) Blank(R.drawable.art_empty, "Nothing here yet", "Say hello to ${chat.title.substringBefore(' ')}.")
            }
        }
        CompositionLocalProvider(LocalBackdrop provides behind) {
            Column(Modifier.fillMaxWidth().onSizeChanged { high = with(density) { it.height.toDp() } }.statusBarsPadding().padding(12.dp, 8.dp), Arrangement.spacedBy(7.dp)) { if (picked.isNotEmpty()) ChosenBar(store, chat, picked, { picked.clear() }, { forward = picked.toList() }) { deleting = picked.toList() } else Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                Round(R.drawable.ic_caret_left, "Back", size = 52.dp) { if (finding) finding = false else store.closeChat() }
                if (finding) Finder(store, Modifier.weight(1f), { finding = false }) { finding = false; jump(it.messageId) } else {
                    Row(
                        Modifier.weight(1f).height(52.dp).glass().clickable(onClickLabel = "Chat details") { store.profile = true }.padding(start = 6.dp, end = 12.dp),
                        Arrangement.spacedBy(10.dp), Alignment.CenterVertically,
                    ) {
                        Face(chat.id, chat.title, chat.avatar, 40.dp, chat.online, saved = chat.kind == ChatKind.SAVED)
                        Column {
                            Row(horizontalArrangement = Arrangement.spacedBy(5.dp), verticalAlignment = Alignment.CenterVertically) {
                                if (chat.spam) SpamMark()
                                if (chat.secret != null || chat.locked) Icon(R.drawable.ic_lock_fill, if (chat.locked) "Locked chat" else "Secret chat", look.accent, 14.dp)
                                Txt(chat.title, Modifier.weight(1f, false), size = 16, weight = FontWeight.SemiBold, lines = 1)
                                Badges(store, chat.verified, chat.premium, chat.status)
                            }
                            if (chat.activity != null) Activity(chat, 13)
                            else (if (chat.timer > 0) "Messages last ${timerName(chat.timer)}" else presence(chat))?.let {
                                Txt(it, size = 13, color = if (chat.online && chat.timer == 0) look.accent else look.muted, lines = 1)
                            }
                        }
                    }
                    if (chat.kind == ChatKind.PERSON) Round(R.drawable.ic_phone_fill, "Call", size = 52.dp) { calling = true }
                    if (chat.topics) Round(R.drawable.ic_article, "Topics", size = 52.dp) { store.card("topics/${chat.id}") }
                    Round(R.drawable.ic_magnifying_glass, "Search in this chat", size = 52.dp) { finding = true }
                }
            }
                if (!finding && picked.isEmpty()) Strips(store, chat, ::jump)
            }
            val far by remember { derivedStateOf { scroll.firstVisibleItemIndex > 12 } }
            Column(Modifier.align(Alignment.BottomEnd).padding(end = 14.dp, bottom = maxOf(tall, bottom + 10.dp) + 10.dp), Arrangement.spacedBy(10.dp)) {
                Unseen(store, chat)
                AnimatedVisibility(far || store.apart, enter = scaleIn() + fadeIn(), exit = scaleOut() + fadeOut()) {
                    Round(R.drawable.ic_caret_left, "Newest messages", Modifier.graphicsLayer { rotationZ = -90f }, size = 46.dp) { store.newest(); scope.launch { scroll.scrollToItem(0) } }
                }
            }
            val wait = Modifier.align(Alignment.BottomCenter).onSizeChanged { tall = with(density) { it.height.toDp() } }.padding(start = 8.dp, end = 8.dp, bottom = bottom + 8.dp)
            val writes = chat.canSend && (chat.joined || chat.kind == ChatKind.PERSON || chat.kind == ChatKind.BOT || chat.kind == ChatKind.SAVED)
            if (!chat.canSend && chat.secret != null) SecretState(chat, wait) else if (!writes) JoinBar(store, chat, wait)
            if (writes) Column(wait) {
                BusyRow(store, chat)
                Composer(Modifier, store, chat, reply, quote, edit, commands) { reply = null; quote = null; edit = null }
            }
        }
        OverAll(store)
        // Before the sheets, because the last one here hears it first.
        BackHandler(finding) { finding = false }
        BackHandler(picked.isNotEmpty()) { picked.clear() }
        MessageMenu(store, menu, chat, { menu = null }, { reply = it; quote = null; edit = null }, { marking = it }, { edit = it; reply = null; quote = null }, { forward = listOf(it.id) }, { reported = it.id }, { picked += it.id }, { deleting = listOf(it.id) }) { words = it }
        DeleteSheet(store, chat, deleting, { picked.clear() }) { deleting = null }
        StickerSheet(store, reply?.id ?: 0, quote) { reply = null; quote = null }
        MarkSheet(store, marking, chat.canSend && chat.secret == null, { marking = null }) { m, part ->
            // The words of an album may belong to another picture than the one that stands for it. Telegram looks for them there.
            reply = albums[m.album]?.takeIf { all -> all.any { it.id == m.id } }?.find { it.text.isNotBlank() } ?: m; quote = part; edit = null
        }
        ReportSheet(store, chat.id, reported?.let(::listOf)) { reported = null }
        CallChoice(calling, chat, { calling = false }, call)
        ForwardSheet(store, forward, { picked.clear() }) { forward = null }
        Sheet(words != null, { words = null }) {
            SheetTitle("In your words")
            Txt(words.orEmpty(), Modifier.padding(6.dp), 17)
        }
        AnimatedVisibility(store.profile, enter = androidx.compose.animation.slideInHorizontally { it }, exit = androidx.compose.animation.slideOutHorizontally { it }) { ProfileScreen(store, call) }
        BackHandler(store.profile) { store.profile = false }
        Shown(store.viewing, fadeIn() + scaleIn(initialScale = .86f), fadeOut() + scaleOut(targetScale = .9f)) { Viewer(store, it) }
        Shown(store.article, slideInVertically { it / 3 } + fadeIn(), slideOutVertically { it / 3 } + fadeOut()) { Article(store, it) }
    }
}

/** Keeps showing what is there while it leaves. */
@Composable
private fun <T : Any> Shown(what: T?, enter: androidx.compose.animation.EnterTransition, exit: androidx.compose.animation.ExitTransition, content: @Composable (T) -> Unit) {
    var last by remember { mutableStateOf(what) }
    if (what != null) last = what
    AnimatedVisibility(what != null, enter = enter, exit = exit) { last?.let { content(it) } }
}

/** One call button everywhere; this asks which kind. */
@Composable
fun CallChoice(on: Boolean, chat: uniffi.telelink_core.ChatRow, close: () -> Unit, call: (Talk) -> Unit) = Sheet(on, close) {
    SheetTitle("Call ${chat.title}")
    SheetRow(R.drawable.ic_phone_fill, "Voice call") { close(); call(chat.talk(false)) }
    SheetRow(R.drawable.ic_video_camera_fill, "Video call") { close(); call(chat.talk(true)) }
}

internal fun day(seconds: Long) = (seconds * 1000).let { (it + java.util.TimeZone.getDefault().getOffset(it)) / 86_400_000L }

@Composable
private fun Day(seconds: Long) = Box(Modifier.fillMaxWidth().padding(vertical = 14.dp), Alignment.Center) {
    val text = DateUtils.getRelativeTimeSpanString(seconds * 1000, System.currentTimeMillis(), DateUtils.DAY_IN_MILLIS).toString()
    Txt(text, Modifier.clip(CircleShape).background(look.solid.copy(alpha = .72f)).padding(12.dp, 5.dp), 13, FontWeight.Medium, look.muted)
}

@Composable
private fun DeleteSheet(store: Store, chat: uniffi.telelink_core.ChatRow, ids: List<Long>?, done: () -> Unit, close: () -> Unit) {
    var last by remember { mutableStateOf(ids) }
    if (ids != null) last = ids
    Sheet(ids != null, close) {
        val all = last ?: return@Sheet
        SheetTitle(if (all.size == 1) "Delete this message?" else "Delete ${all.size} messages?")
        val may = remember(all) { store.deletable(all) }
        if (may?.forMe == false && !may.forAll) Txt("Here you can only delete your own messages.", Modifier.padding(6.dp), color = look.muted)
        if (may?.forMe != false) SheetRow(R.drawable.ic_trash, "Delete for me", true) { store.delete(all, false); done(); close() }
        if (may?.forAll == true) SheetRow(R.drawable.ic_trash, "Delete for everyone", true) { store.delete(all, true); done(); close() }
        SheetRow(R.drawable.ic_x, "Cancel", tap = close)
    }
}

/** What has a text of its own that can be changed. */
private val written = setOf(Body.TEXT, Body.EMOJI, Body.PHOTO, Body.VIDEO, Body.GIF, Body.FILE, Body.AUDIO, Body.VOICE)

@Composable
private fun MessageMenu(
    store: Store, m: MessageRow?, chat: uniffi.telelink_core.ChatRow, close: () -> Unit, reply: (MessageRow) -> Unit, mark: (MessageRow) -> Unit, edit: (MessageRow) -> Unit,
    forward: (MessageRow) -> Unit, report: (MessageRow) -> Unit, pick: (MessageRow) -> Unit, delete: (MessageRow) -> Unit, words: (String) -> Unit,
) {
    var last by remember { mutableStateOf(m) }
    if (m != null) last = m
    var reacting by remember(m?.id) { mutableStateOf(false) }
    var reminding by remember(m?.id) { mutableStateOf(false) }
    var more by remember(m?.id) { mutableStateOf(false) }
    LaunchedEffect(m?.id) { if (m != null) store.askSeen(m, chat) }
    val scope = rememberCoroutineScope()
    val it = last
    val apart = it != null && chat.secret == null && !reacting && !reminding && !more
    // The reactions stand on their own over the menu, and open to all of them.
    Sheet(m != null, close, if (apart) ({ QuickReactions(store, it, { reacting = true }, close) }) else null) {
        if (it == null) return@Sheet
        if (reacting) return@Sheet AllReactions(store, it, close)
        if (reminding) {
            SheetTitle("Remind me")
            Txt("Telegram sends it to your Saved messages at that time, on every device.", Modifier.padding(horizontal = 6.dp), color = look.muted)
            return@Sheet Moments { at -> store.remind(it, at); close() }
        }
        val text = it.body == Body.TEXT || it.body == Body.EMOJI
        // Whoever protects a chat, or sends something to be seen once, does not want copies.
        val free = !chat.protected && !it.once
        // The order is the one of Telegram. What is needed less often is behind "More".
        if (more) {
            if (it.body == Body.STICKER) it.media?.let { s -> StickerDeeds(store, s, close) }
            if (it.body == Body.GIF && free) it.media?.let { g -> SheetRow(R.drawable.ic_gif, "Keep with my GIFs") { store.keepGif(g.file, true); store.problem = "Kept with your GIFs"; close() } }
            if (it.outgoing && it.poll?.closed == false) SheetRow(R.drawable.ic_hourglass, "Close the poll") { store.stopPoll(it); close() }
            if (free) {
                val on = store.isStarred(it)
                SheetRow(if (on) R.drawable.ic_star_fill else R.drawable.ic_star, if (on) "Remove the star" else "Star") {
                    store.star(it, !on)
                    if (!on) store.problem = "Starred. Find it under Settings, Starred messages"
                    close()
                }
                SheetRow(R.drawable.ic_clock_bold, "Remind me") { reminding = true }
            }
            SheetRow(R.drawable.ic_info, "About this message") { close(); store.card("message/${it.chatId}/${it.id}") }
            return@Sheet
        }
        if (it.outgoing && it.delivery == uniffi.telelink_core.Delivery.FAILED) SheetRow(R.drawable.ic_arrow_counter_clockwise, "Try again") { store.sendAgain(it); close() }
        if (chat.canSend) SheetRow(R.drawable.ic_arrow_bend_up_left, "Reply") { reply(it); close() }
        if (it.outgoing && !it.once && it.body in written) SheetRow(R.drawable.ic_pencil_simple_bold, if (text) "Edit" else "Edit Caption") { edit(it); close() }
        if (free && it.text.isNotBlank()) SheetRow(R.drawable.ic_copy, "Copy") { store.copy(it.text); close() }
        // Hidden words could be read by marking them.
        if (free && it.text.isNotBlank() && it.spans.none { s -> s.mark is uniffi.telelink_core.Mark.Spoiler }) SheetRow(R.drawable.ic_text_t, "Select text") { close(); mark(it) }
        if (chat.secret == null && it.text.isNotBlank() && it.body != Body.CALL) SheetRow(R.drawable.ic_translate, "Translate") {
            close()
            val ask = JSONObject().put("@type", "translateMessageText").put("chat_id", it.chatId).put("message_id", it.id).put("to_language_code", store.pref("translate")).put("tone", "")
            store.ask(ask) { a -> words(a.optString("text").ifBlank { a.optString("message").ifBlank { "Translation needs a real account." } }) }
        }
        if (chat.secret == null && (it.body == Body.VOICE || it.body == Body.VIDEO_NOTE)) SheetRow(R.drawable.ic_text_aa, "Turn into text") {
            close()
            store.ask(JSONObject().put("@type", "recognizeSpeech").put("chat_id", it.chatId).put("message_id", it.id)) { a ->
                if (a.optString("@type") == "error") store.problem = "Telegram gives accounts without Premium only a few of these a week."
                else scope.launch { words(heard(store, it) ?: "Telegram could not make out the words.") }
            }
        }
        if (chat.kind == ChatKind.GROUP || chat.kind == ChatKind.CHANNEL) SheetRow(R.drawable.ic_link, "Copy Message Link") { store.copyLink(it); close() }
        if (chat.secret == null && (chat.manages || chat.kind != ChatKind.CHANNEL)) SheetRow(if (it.pinned) R.drawable.ic_push_pin_slash else R.drawable.ic_push_pin, if (it.pinned) "Unpin" else "Pin") { store.pin(it); close() }
        if (free) SheetRow(R.drawable.ic_arrow_bend_up_right, "Forward") { forward(it); close() }
        SheetRow(R.drawable.ic_check_circle, "Select") { pick(it); close() }
        SeenRow(store, it) { close(); store.card("message/${it.chatId}/${it.id}") }
        if (chat.secret == null) SheetRow(R.drawable.ic_dots_three, "More") { more = true }
        if (chat.secret == null && !it.outgoing) SheetRow(R.drawable.ic_flag, "Report", true) { report(it); close() }
        SheetRow(R.drawable.ic_trash, "Delete", true) { close(); delete(it) }
    }
}

/** Telegram works on the text for a few seconds and puts it into the message. */
private suspend fun heard(store: Store, m: MessageRow): String? {
    repeat(15) {
        kotlinx.coroutines.delay(1000)
        val v = kotlinx.coroutines.suspendCancellableCoroutine<JSONObject> { go ->
            store.ask(JSONObject().put("@type", "getMessage").put("chat_id", m.chatId).put("message_id", m.id)) { if (go.isActive) go.resumeWith(Result.success(it)) }
        }
        val note = v.optJSONObject("content")?.let { it.optJSONObject("voice_note") ?: it.optJSONObject("video_note") }
        val r = note?.optJSONObject("speech_recognition_result")
        when (r?.optString("@type")) {
            "speechRecognitionResultText" -> return r.optString("text")
            "speechRecognitionResultError" -> return null
        }
    }
    return null
}

@Composable
private fun Composer(modifier: Modifier, store: Store, row: uniffi.telelink_core.ChatRow, reply: MessageRow?, quote: uniffi.telelink_core.Quote?, edit: MessageRow?, commands: List<uniffi.telelink_core.Command>, done: () -> Unit) {
    val chat = row.id
    var field by rememberSaveable(chat, stateSaver = TextFieldValue.Saver) { mutableStateOf(store.draft(chat).let { TextFieldValue(it, TextRange(it.length)) }) }
    val text = field.text
    fun write(new: String) { field = TextFieldValue(new, TextRange(new.length)) }
    /** Where the cursor is, not at the end. */
    fun insert(what: String) { val at = field.selection; field = TextFieldValue(text.replaceRange(at.min, at.max, what), TextRange(at.min + what.length)) }
    fun erase() {
        val at = field.selection
        if (!at.collapsed) return insert("")
        if (at.min == 0) return
        // A family or a flag is one picture made of many letters.
        val cut = java.text.BreakIterator.getCharacterInstance().run { setText(text); preceding(at.min) }.coerceAtLeast(0)
        field = TextFieldValue(text.removeRange(cut, at.min), TextRange(cut))
    }
    /** Custom emoji put into the text. In the field they look like the emoji they stand for. */
    val custom = remember(chat) { mutableStateListOf<uniffi.telelink_core.CustomEmoji>() }
    /** Puts signs around the selected words that Telegram turns into a style. */
    fun wrap(sign: String) {
        val (a, b) = field.selection.min to field.selection.max
        val words = text.substring(a, b)
        if (words.isBlank()) return
        val new = if (sign == "[") "[$words](https://)" else sign + words + sign
        // For a link the cursor waits where the address goes.
        field = TextFieldValue(text.replaceRange(a, b, new), TextRange(a + new.length - if (sign == "[") 1 else 0))
    }
    /** The assistant on the user's computer writes the next answer. */
    var wishing by remember(chat) { mutableStateOf(false) }
    /** What was being written when a change of an old message began. It comes back afterwards. */
    var begun by rememberSaveable(chat) { mutableStateOf<String?>(null) }
    // A draft shows in the list, and is there when the chat is opened again.
    androidx.compose.runtime.DisposableEffect(chat) { onDispose { if (!wishing) store.keepDraft(chat, begun ?: field.text); store.lookFor(chat, "") } }
    val word = if (wishing || !field.selection.collapsed) null else wordAt(text, field.selection.min)
    LaunchedEffect(word?.second) { store.lookFor(chat, word?.second.orEmpty()) }
    var attach by remember { mutableStateOf(false) }
    var stickers by remember { mutableStateOf(false) }
    var timing by remember { mutableStateOf(false) }
    var showing by remember { mutableStateOf(false) }
    var quick by remember { mutableStateOf(false) }
    var typed by remember { mutableStateOf(0L) }
    val context = LocalContext.current
    val focus = LocalFocusManager.current
    val typing = remember { androidx.compose.ui.focus.FocusRequester() }
    val haptic = LocalHapticFeedback.current
    val scope = rememberCoroutineScope()
    val recorder = remember { Recorder(context) }
    var recording by remember { mutableStateOf(false) }
    val mic = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { if (it) { if (recorder.start()) recording = true } else store.problem = "Voice messages need the microphone." }
    LaunchedEffect(recording) { if (recording) recorder.listen() }
    LaunchedEffect(recording) { while (recording) { store.doing(uniffi.telelink_core.Act.SPEAK); kotlinx.coroutines.delay(4000) } }
    LaunchedEffect(edit?.id) {
        if (edit != null) { wishing = false; custom.clear(); if (begun == null) begun = text; write(store.editable(edit)) }
        else begun?.let { write(it); begun = null }
    }
    val keys = androidx.compose.ui.platform.LocalSoftwareKeyboardController.current
    // Once the menu it was chosen in has gone.
    LaunchedEffect(edit?.id, reply?.id, quote) { if (edit != null || reply != null) { kotlinx.coroutines.delay(300); runCatching { typing.requestFocus() }; keys?.show() } }
    androidx.compose.runtime.DisposableEffect(chat) { onDispose { recorder.stop(false) } }

    val (busy, helped) = store.helped(chat)
    /** What is for the assistant is not typed to the other person. */
    fun wishes(text: String) = text.trimStart().let { it.startsWith("/tgmcp", true) && it.getOrNull(6)?.isWhitespace() != false }
    fun changed(to: TextFieldValue) {
        val new = to.text != text
        field = to
        val now = System.currentTimeMillis()
        if (new && !wishing && !wishes(to.text) && to.text.isNotEmpty() && now - typed > 4000) { typed = now; store.doing(uniffi.telelink_core.Act.TYPE) }
    }
    fun options(silent: Boolean = false, at: Long = 0) = SendOptions(reply?.id ?: 0, silent, at, quote = quote)
    fun go(how: SendOptions = options()) {
        if (text.isBlank()) return
        haptic.performHapticFeedback(HapticFeedbackType.ContextClick)
        val typed = text.trim()
        val wish = if (wishing) typed else if (edit == null && typed.startsWith("/tgmcp", true) && typed.getOrNull(6)?.isWhitespace() != false) typed.drop(6).trim() else null
        if (wish != null) {
            if (wish.isEmpty()) { wishing = true; write(""); return }
            store.wish(chat, wish)
            wishing = false
            write("")
            return done()
        }
        if (edit != null) store.edit(edit.id, typed, custom.toList()) else store.send(Outgoing.Text(typed), how.copy(emoji = custom.toList()))
        custom.clear()
        write("")
        done()
    }

    Column(modifier.keepsKeys().fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        val fits = if (edit == null) fitting(commands, text) else emptyList()
        if (fits.isNotEmpty()) Commands(fits, Modifier.arrive(), { write(it.text + " ") }) { store.send(Outgoing.Text(it.text), options()); write(""); done() }
        if (word != null && store.hints.isNotEmpty()) Hints(store, Modifier.arrive()) { new ->
            field = TextFieldValue(text.replaceRange(word.first, field.selection.min, "$new "), TextRange(word.first + new.length + 1))
            store.lookFor(chat, "")
        }
        val about = edit ?: reply
        Shown(about, expandVertically() + fadeIn(), shrinkVertically() + fadeOut()) { about -> Row(
            Modifier.fillMaxWidth().glass(RoundedCornerShape(20.dp)).padding(start = 16.dp, end = 4.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically,
        ) {
            Icon(if (edit != null) R.drawable.ic_pencil_simple_bold else R.drawable.ic_arrow_bend_up_left, null, look.accent, 18.dp)
            Column(Modifier.weight(1f)) {
                Txt(if (edit != null) "Editing" else "Replying to ${if (about.outgoing) "yourself" else about.sender}", size = 13, weight = FontWeight.SemiBold, color = look.accent, lines = 1)
                if (quote != null && edit == null) Hushed("“${uniffi.telelink_core.veiled(quote.text, quote.spans).replace('\n', ' ')}”", size = 14) else Hushed(inShort(about), size = 14)
            }
            Round(R.drawable.ic_x, "Cancel", fill = androidx.compose.ui.graphics.Color.Transparent) { if (edit != null) write(""); done() }
        } }
        AnimatedVisibility(wishing, enter = expandVertically() + fadeIn(), exit = shrinkVertically() + fadeOut()) {
            Row(Modifier.fillMaxWidth().glass(RoundedCornerShape(20.dp)).padding(start = 16.dp, end = 4.dp), Arrangement.spacedBy(11.dp), Alignment.CenterVertically) {
                Icon(R.drawable.ic_robot, null, look.accent, 22.dp)
                Column(Modifier.weight(1f).padding(vertical = 9.dp)) {
                    Txt("Your AI assistant answers here", size = 14, weight = FontWeight.SemiBold, color = look.accent)
                    Txt(if (store.helperReady) "Say what you want, or just send. Only its answer goes to the chat." else "It works in TeleLink on your computer, which has to be open. Only its answer is sent.", size = 13, color = look.muted)
                    if (store.helperReady) Txt("Let it keep answering here", Modifier.padding(top = 4.dp).clip(CircleShape).background(look.accent.copy(alpha = .15f)).clickable(role = Role.Button) { store.keepAnswering(chat, text.trim()); wishing = false; write("") }.padding(14.dp, 9.dp), 14, FontWeight.SemiBold, look.accent)
                    else Txt("Set one up on this phone", Modifier.padding(top = 4.dp).clip(CircleShape).background(look.accent.copy(alpha = .15f)).clickable(role = Role.Button) { focus.clearFocus(); store.openPage("ai") }.padding(14.dp, 9.dp), 14, FontWeight.SemiBold, look.accent)
                }
                Round(R.drawable.ic_x, "Cancel", fill = androidx.compose.ui.graphics.Color.Transparent) { wishing = false }
            }
        }
        AnimatedVisibility(helped && !wishing, enter = expandVertically() + fadeIn(), exit = shrinkVertically() + fadeOut()) { HelperStrip { store.answerMyself(chat) } }
        if (recording) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
            Round(R.drawable.ic_trash, "Throw away", size = 50.dp, tint = look.danger) { recorder.stop(false); recording = false; store.doing(null) }
            Row(Modifier.weight(1f).height(50.dp).glass().padding(horizontal = 18.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                Box(Modifier.breathe().size(10.dp).clip(CircleShape).background(look.danger))
                Txt(length(recorder.seconds.toUInt()), weight = FontWeight.SemiBold)
                val ink = look.accent
                Canvas(Modifier.weight(1f).height(26.dp)) {
                    val step = 5.dp.toPx()
                    recorder.bars.takeLast((size.width / step).toInt()).forEachIndexed { i, v ->
                        val h = size.height * (.12f + .88f * v / 31f)
                        drawRoundRect(ink, Offset(i * step, (size.height - h) / 2), Size(3.dp.toPx(), h), CornerRadius(2.dp.toPx()))
                    }
                }
            }
            Round(R.drawable.ic_paper_plane_tilt_fill, "Send voice message", size = 50.dp, tint = look.onAccent, fill = look.accent) {
                recorder.stop(true)?.let { store.send(it, options()) }
                recording = false
                done()
            }
        } else Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(6.dp), Alignment.Bottom) {
            // Also next to the text, not only right on it.
            val begin = { runCatching { typing.requestFocus() }; keys?.show(); Unit }
            Row(Modifier.weight(1f).aura(edit == null && (wishing || busy || helped || wishes(text)), busy).glass(RoundedCornerShape(25.dp)).clickable(remember { androidx.compose.foundation.interaction.MutableInteractionSource() }, null, onClick = begin), verticalAlignment = Alignment.Bottom) {
                // Everything that belongs to a message is in the field, so most of the width is for writing.
                Box(Modifier.size(46.dp, 50.dp).clip(CircleShape).clickable(role = Role.Button) { focus.clearFocus(); stickers = false; attach = true }.semantics { contentDescription = "Attach" }, Alignment.Center) {
                    Icon(R.drawable.ic_paperclip, null, look.muted, 23.dp)
                }
                Field(
                    field, if (wishing) "What to say?" else "Message", Modifier.weight(1f).focusRequester(typing), lines = 6, side = 2.dp,
                    keyboard = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, imeAction = if (store.pref("enter") == "1") androidx.compose.ui.text.input.ImeAction.Send else androidx.compose.ui.text.input.ImeAction.Default, platformImeOptions = if (store.pref("private-keys") == "1" || row.secret != null) androidx.compose.ui.text.input.PlatformImeOptions("nm") else null),
                    send = { if (text.isNotBlank()) go(options()) },
                ) { changed(it) }
                // One button at most next to the smiley, so there is room to write. In a group "/" is typed.
                val slash = row.kind == ChatKind.BOT && commands.isNotEmpty()
                if (slash && (text.isEmpty() || text == "/")) Box(
                    Modifier.size(40.dp, 50.dp).clip(CircleShape).clickable(role = Role.Button) { write(if (text.isEmpty()) "/" else "") }.semantics { contentDescription = "Bot commands" }, Alignment.Center,
                ) { Txt("/", size = 21, weight = FontWeight.Bold, color = if (text == "/") look.accent else look.muted) }
                if (!slash && text.isEmpty() && edit == null) Box(Modifier.size(40.dp, 50.dp).clip(CircleShape).clickable(role = Role.Button) { wishing = !wishing; if (wishing) runCatching { typing.requestFocus() } }.semantics { contentDescription = "Let your AI assistant answer" }, Alignment.Center) {
                    Icon(R.drawable.ic_robot, null, if (wishing) look.accent else look.muted, 23.dp)
                }
                Box(Modifier.size(44.dp, 50.dp).clip(CircleShape).clickable(role = Role.Button) { focus.clearFocus(); stickers = !stickers }.semantics { contentDescription = "Emoji, stickers and GIFs" }, Alignment.Center) {
                    Icon(R.drawable.ic_smiley, null, if (stickers) look.accent else look.muted, 23.dp)
                }
            }
            AnimatedContent(text.isBlank() && !wishing, transitionSpec = { (scaleIn(spring(.55f, Spring.StiffnessMediumLow), .4f) + fadeIn()) togetherWith (scaleOut(targetScale = .4f) + fadeOut()) }) { empty -> if (empty) Round(R.drawable.ic_microphone_fill, "Record a voice message", size = 50.dp, tint = look.onAccent, fill = look.accent) {
                haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                focus.clearFocus()
                if (ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) mic.launch(Manifest.permission.RECORD_AUDIO)
                else if (recorder.start()) recording = true else store.problem = "The microphone is busy."
            } else Box(
                Modifier.size(50.dp).glass(CircleShape, look.accent).combinedClickable(role = Role.Button, onLongClickLabel = "Send silently or later", onLongClick = { if (edit == null && !wishing) timing = true else go() }) { go() }
                    .semantics { contentDescription = "Send" }, Alignment.Center,
            ) { Icon(R.drawable.ic_paper_plane_tilt_fill, null, look.onAccent) } }
        }
        // Under the field, because Android puts its own bar for selected words above it.
        if (!field.selection.collapsed && store.pref("markdown") == "1") Marks(Modifier.arrive(), ::wrap)
        AnimatedVisibility(stickers, enter = expandVertically(spring(.85f, Spring.StiffnessMediumLow)) + fadeIn(), exit = shrinkVertically() + fadeOut()) { Picker(store, ::insert, { one -> insert(one.emoji); custom += one }, ::erase) { store.send(it, options()); done() } }
    }
    BackHandler(stickers) { stickers = false }
    BackHandler(wishing) { wishing = false }
    // This one has a window of its own, which would lie over the app lock.
    val shut = { attach = false; timing = false; showing = false; quick = false }
    if ((attach || timing) && !store.locked) androidx.compose.ui.window.Dialog(
        shut, androidx.compose.ui.window.DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false),
    ) {
        Sheet(true, shut) {
            if (showing) EffectRows(store) { shut(); go(options().copy(effect = it)) }
            else if (timing) {
                SheetTitle("Send")
                SheetRow(R.drawable.ic_bell_slash, "Without a sound") { shut(); go(options(silent = true)) }
                if ('.' in text) SheetRow(R.drawable.ic_link, "Without a card for the link") { shut(); go(options().copy(bare = true)) }
                if (row.kind == ChatKind.PERSON && row.secret == null) SheetRow(R.drawable.ic_sparkle, "With an effect") { showing = true }
                if (row.secret == null) { Txt("Or at a certain time", Modifier.padding(horizontal = 14.dp).padding(top = 6.dp), color = look.muted); Moments { shut(); go(options(at = it)) } }
            } else if (quick) {
                SheetTitle("Quick replies")
                val all = store.quickReplies()
                if (all.isEmpty()) Txt("Write down what you send often, and it is one tap away here.", Modifier.padding(horizontal = 6.dp), color = look.muted)
                all.forEach { SheetRow(R.drawable.ic_lightning, it) { shut(); insert(it) } }
                SheetRow(R.drawable.ic_pencil_simple_bold, "Change your quick replies") { shut(); store.card("quick") }
            } else {
                // The words under files are those of the message field, so nothing gets lost on the way there and back.
                // A change of an old message and a wish stay where they are.
                val lent = remember { edit == null && !wishing && !wishes(text) }
                var apart by remember { mutableStateOf(TextFieldValue("")) }
                Attach(store, row, if (lent) field else apart, { if (lent) changed(it) else apart = it }, { attach = false }, { quick = true }) { what, words, together, how -> scope.launch {
                    var next = how.copy(replyTo = reply?.id ?: 0, quote = quote, emoji = if (words && lent) custom.toList() else emptyList())
                    if (words && lent) { custom.clear(); write(""); store.keepDraft(chat, "") }
                    if (together && what.size > 1) store.sendAlbum(what, next) else what.forEach { store.send(it, next); next = next.copy(replyTo = 0) }
                    done()
                } }
            }
        }
    }
}

/** Android's own view for text: it has the handles everybody knows, and says what is marked. */
private class Markable(context: android.content.Context) : android.widget.TextView(context) {
    var told: ((Int, Int) -> Unit)? = null
    override fun onSelectionChanged(from: Int, to: Int) {
        super.onSelectionChanged(from, to)
        told?.invoke(minOf(from, to), maxOf(from, to))
    }
}

/** Marks a part of a message, to copy it or to answer just that. */
@Composable
private fun MarkSheet(store: Store, m: MessageRow?, quotes: Boolean, close: () -> Unit, answer: (MessageRow, uniffi.telelink_core.Quote) -> Unit) {
    var last by remember { mutableStateOf(m) }
    if (m != null) last = m
    Sheet(m != null, close) {
        val it = last ?: return@Sheet
        var part by remember(m?.id) { mutableStateOf(0 to 0) }
        val (ink, light) = with(look) { android.graphics.Color.argb(1f, text.red, text.green, text.blue) to android.graphics.Color.argb(.3f, accent.red, accent.green, accent.blue) }
        val face = androidx.compose.ui.platform.LocalFontFamilyResolver.current.resolve(type).value as? android.graphics.Typeface
        val tall = with(androidx.compose.ui.platform.LocalDensity.current) { 300.dp.roundToPx() }
        val big = 17 * LocalTextScale.current
        SheetTitle("Select text")
        Txt("Hold a word, then drag the handles.", Modifier.padding(horizontal = 6.dp), 14, color = look.muted)
        androidx.compose.ui.viewinterop.AndroidView(
            { context -> Markable(context).apply { setTextIsSelectable(true); setLineSpacing(0f, 1.15f); maxHeight = tall } },
            Modifier.padding(vertical = 6.dp).fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(look.muted.copy(alpha = .13f)).padding(16.dp, 12.dp),
        ) { view ->
            view.told = { from, to -> part = maxOf(from, 0) to maxOf(to, 0) }
            view.setTextColor(ink)
            view.highlightColor = light
            view.typeface = face
            view.textSize = big
            if (view.text.toString() != it.text) view.text = it.text
        }
        val (from, to) = part
        val chosen = if (from == to) null else uniffi.telelink_core.quote(it, from.toUInt(), to.toUInt())
        if (quotes && chosen != null) SheetRow(R.drawable.ic_arrow_bend_up_left, "Quote and reply") { answer(it, chosen); close() }
        SheetRow(R.drawable.ic_copy, if (from == to) "Copy everything" else "Copy") { store.copy(if (from == to) it.text else it.text.substring(from, minOf(to, it.text.length))); close() }
    }
}

@Composable
private fun ColumnScope.Attach(store: Store, chat: uniffi.telelink_core.ChatRow, words: TextFieldValue, write: (TextFieldValue) -> Unit, close: () -> Unit, quick: () -> Unit, give: (List<Outgoing>, Boolean, Boolean, SendOptions) -> Unit) {
    val send = { all: List<Outgoing> -> give(all, false, false, plainly) }
    /** What was picked, waiting for its last touches. */
    var ready by remember { mutableStateOf<List<File>>(emptyList()) }
    var kinds by remember { mutableStateOf<List<String>>(emptyList()) }
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var polling by remember { mutableStateOf(false) }
    var shot by rememberSaveable { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    /** Sent as files, without making them smaller. */
    var raw by remember { mutableStateOf(false) }

    fun take(uris: List<Uri>) {
        if (uris.isEmpty()) return
        busy = true
        scope.launch {
            val all = withContext(Dispatchers.IO) { uris.mapNotNull { u -> fetch(context, u)?.let { it to context.contentResolver.getType(u).orEmpty() } } }
            if (all.size < uris.size) store.problem = "Some files could not be read."
            ready = all.map { it.first }
            kinds = all.map { it.second }
            busy = false
            if (all.isEmpty()) close()
        }
    }
    fun send(what: List<File>, types: List<String>, caption: String, plain: Boolean, together: Boolean, how: SendOptions) {
        busy = true
        scope.launch {
            val all = withContext(Dispatchers.IO) { what.mapIndexed { i, f -> outgoing(context, f, types[i], if (i == 0) caption else "", plain) } }
            // Pictures and files can't stand in one album.
            val one = all.all { it is Outgoing.Photo || it is Outgoing.Video } || all.all { it is Outgoing.File } || all.all { it is Outgoing.Audio }
            give(all, true, together && one, how)
            close()
        }
    }
    val media = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(20)) { take(it) }
    val files = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { raw = true; take(it) }
    val music = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { take(it) }
    val photo = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { ok -> shot?.let { if (ok) { ready = listOf(File(it)); kinds = listOf("image/jpeg") } } }
    val camera = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        if (ok) {
            val f = File(outbox(context), "camera-${System.currentTimeMillis()}.jpg")
            shot = f.path
            photo.launch(FileProvider.getUriForFile(context, "${context.packageName}.files", f))
        } else store.problem = "Taking a photo needs the camera."
    }
    val contact = rememberLauncherForActivityResult(object : androidx.activity.result.contract.ActivityResultContract<Unit, Uri?>() {
        // Picking a number this way needs no permission to read the whole address book.
        override fun createIntent(context: Context, input: Unit) = android.content.Intent(android.content.Intent.ACTION_PICK, ContactsContract.CommonDataKinds.Phone.CONTENT_URI)
        override fun parseResult(resultCode: Int, intent: android.content.Intent?) = intent?.data
    }) { uri ->
        uri ?: return@rememberLauncherForActivityResult
        val want = arrayOf(ContactsContract.CommonDataKinds.Phone.NUMBER, ContactsContract.CommonDataKinds.Phone.DISPLAY_NAME)
        runCatching { context.contentResolver.query(uri, want, null, null, null)?.use { if (it.moveToFirst()) send(listOf(Outgoing.Contact(it.getString(0), it.getString(1).orEmpty(), "", 0))) } }
        close()
    }
    val place = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { ok ->
        if (ok.values.any { it }) { busy = true; here(context) { l -> if (l != null) send(listOf(l)) else store.problem = "This phone could not find where it is. Is location on?"; close() } }
        else store.problem = "Sending where you are needs the location permission."
    }

    if (polling) {
        var question by remember { mutableStateOf("") }
        val options = remember { mutableStateListOf("", "") }
        var many by remember { mutableStateOf(false) }
        SheetTitle("New poll")
        FormField("Question", question) { question = it }
        options.forEachIndexed { i, o -> FormField("Answer ${i + 1}", o) { options[i] = it; if (i == options.lastIndex && it.isNotBlank() && options.size < 10) options += "" } }
        SheetRow(R.drawable.ic_checks_bold, "Allow several answers", mark = many) { many = !many }
        Pill("Send poll", Modifier.fillMaxWidth()) {
            val real = options.filter { it.isNotBlank() }
            if (question.isBlank() || real.size < 2) store.problem = "A poll needs a question and two answers." else { send(listOf(Outgoing.Poll(question.trim(), real, many, true))); close() }
        }
        return
    }
    if (busy) { SheetTitle("One moment"); Txt("Getting it ready to send.", Modifier.padding(6.dp), color = look.muted); return }
    if (ready.isNotEmpty()) return Ready(store, chat, words, write, ready, kinds, raw, { raw = it }, { i, f -> ready = ready.toMutableList().also { it[i] = f }; kinds = kinds.toMutableList().also { it[i] = "image/jpeg" } }) { caption, together, how -> send(ready, kinds, caption, raw, together, how) }
    val pick = { media.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo)) }
    val ways = listOf(
        Way(R.drawable.ic_map_pin_fill, "Location") { place.launch(arrayOf(Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION)) },
        Way(R.drawable.ic_user, "Contact") { contact.launch(Unit) },
        Way(R.drawable.ic_chart_bar_horizontal, "Poll") { polling = true },
        Way(R.drawable.ic_music_note_fill, "Music") { music.launch(arrayOf("audio/*")) },
        Way(R.drawable.ic_lightning_fill, "Quick reply") { quick() },
    )
    AttachPanel(store, ways, { camera.launch(Manifest.permission.CAMERA) }, pick, { files.launch(arrayOf("*/*")) }) { all, whole -> raw = whole; take(all) }
}

/** The last look at pictures and files before they are sent. */
@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
@Composable
private fun ColumnScope.Ready(store: Store, chat: uniffi.telelink_core.ChatRow, words: TextFieldValue, write: (TextFieldValue) -> Unit, all: List<File>, kinds: List<String>, raw: Boolean, plain: (Boolean) -> Unit, changed: (Int, File) -> Unit, send: (String, Boolean, SendOptions) -> Unit) {
    val person = chat.kind == ChatKind.PERSON
    val caption = words.text
    // The field below the sheet asks for its own word, so only what is asked here is shown here.
    val word = if (words.selection.collapsed) wordAt(caption, words.selection.min) else null
    LaunchedEffect(word?.second) { store.lookFor(chat.id, word?.second.orEmpty()) }
    androidx.compose.runtime.DisposableEffect(Unit) { onDispose { store.lookFor(chat.id, "") } }
    var editing by remember { mutableStateOf<Int?>(null) }
    var hide by remember { mutableStateOf(false) }
    var above by remember { mutableStateOf(false) }
    var together by remember { mutableStateOf(true) }
    var silent by remember { mutableStateOf(false) }
    var vanish by remember { mutableStateOf(0) }
    val pictures = kinds.any { it.startsWith("image/") || it.startsWith("video/") }
    // Whoever was writing goes on writing here.
    val typing = remember { androidx.compose.ui.focus.FocusRequester() }
    LaunchedEffect(Unit) { if (caption.isNotBlank()) runCatching { typing.requestFocus() } }
    SheetTitle(if (all.size == 1) "Send this?" else "Send ${all.size} files?")
    Row(Modifier.fillMaxWidth().horizontalScroll(androidx.compose.foundation.rememberScrollState()).padding(bottom = 6.dp), Arrangement.spacedBy(7.dp)) {
        all.forEachIndexed { i, f ->
            Box(Modifier.size(if (all.size == 1) 190.dp else 112.dp).clip(RoundedCornerShape(20.dp)).background(look.muted.copy(alpha = .16f)), Alignment.Center) {
                if (kinds[i].startsWith("image/")) {
                    Picture(f.path, "Picture ${i + 1}", Modifier.fillMaxSize(), 480)
                    if (hide && !raw) Veil(f.path, 0f, null, Modifier.fillMaxSize())
                    Box(Modifier.align(Alignment.BottomEnd).padding(6.dp).size(42.dp).clip(CircleShape).background(androidx.compose.ui.graphics.Color(0x8C000000)).clickable(role = Role.Button) { editing = i }.semantics { contentDescription = "Edit picture ${i + 1}" }, Alignment.Center) {
                        Icon(R.drawable.ic_pencil_simple_bold, null, androidx.compose.ui.graphics.Color.White, 20.dp)
                    }
                } else Column(Modifier.padding(10.dp), Arrangement.spacedBy(7.dp), Alignment.CenterHorizontally) {
                    Icon(if (kinds[i].startsWith("video/")) R.drawable.ic_play_fill else R.drawable.ic_file_fill, null, look.accent, 32.dp)
                    Txt(f.name, size = 12, lines = 2, align = androidx.compose.ui.text.style.TextAlign.Center)
                }
            }
        }
    }
    fun go() {
        val soft = !raw && pictures
        send(caption.trim(), together, SendOptions(0, silent, 0, spoiler = hide && soft, above = above && soft && caption.isNotBlank(), vanish = if (soft) vanish else 0))
    }
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.Bottom) {
        Field(
            words, "Add a caption", Modifier.weight(1f).focusRequester(typing).clip(RoundedCornerShape(20.dp)).background(look.muted.copy(alpha = .14f)), lines = 5,
            keyboard = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
        ) { write(it) }
        // The large button is behind the keyboard then.
        if (WindowInsets.isImeVisible) Round(R.drawable.ic_paper_plane_tilt_fill, "Send now", size = 50.dp, tint = look.onAccent, fill = look.accent) { go() }
    }
    if (store.tooLongBelow(caption)) Txt("This is too long for a caption. It is sent as its own message right after.", Modifier.padding(horizontal = 14.dp), 14, color = look.muted)
    // Below the field, which would go behind the keyboard otherwise.
    if (word != null && store.hints.isNotEmpty()) Hints(store, Modifier.arrive(), look.accent.copy(alpha = .1f)) { new ->
        write(TextFieldValue(caption.replaceRange(word.first, words.selection.min, "$new "), TextRange(word.first + new.length + 1)))
        store.lookFor(chat.id, "")
    }
    if (kinds.any { it.startsWith("image/") }) SwitchRow(R.drawable.ic_file, "Send as files, without making them smaller", raw) { plain(!raw) }
    if (!raw && pictures) {
        SwitchRow(R.drawable.ic_eye_slash, "Hide as a spoiler", hide) { hide = !hide }
        if (caption.isNotBlank()) SwitchRow(R.drawable.ic_text_aa, "Caption above the picture", above) { above = !above }
        if (person) {
            // Telegram allows this between two people only.
            Txt("How long it can be seen", Modifier.padding(horizontal = 14.dp).padding(top = 6.dp), color = look.muted)
            androidx.compose.foundation.layout.FlowRow(Modifier.padding(6.dp), Arrangement.spacedBy(7.dp), Arrangement.spacedBy(7.dp)) {
                listOf(0 to "Always", -1 to "Once", 5 to "5 s", 30 to "30 s", 60 to "1 min").forEach { (v, name) -> Chip(name, vanish == v) { vanish = v } }
            }
        }
    }
    editing?.let { i -> PhotoEditor(all[i], { editing = null }) { f -> changed(i, f); editing = null } }
    if (all.size > 1) SwitchRow(R.drawable.ic_squares_four, "Keep them together", together) { together = !together }
    SwitchRow(R.drawable.ic_bell_slash, "Send without a sound", silent) { silent = !silent }
    Pill("Send", Modifier.fillMaxWidth().padding(top = 6.dp)) { go() }
}

@android.annotation.SuppressLint("MissingPermission")
private fun here(context: Context, done: (Outgoing?) -> Unit) {
    val m = context.getSystemService(LocationManager::class.java)
    val from = listOf(LocationManager.GPS_PROVIDER, LocationManager.NETWORK_PROVIDER).filter { runCatching { m.isProviderEnabled(it) }.getOrDefault(false) }
    val known = from.mapNotNull { runCatching { m.getLastKnownLocation(it) }.getOrNull() }.maxByOrNull { it.time }
    // Where the phone was a minute ago is good enough and much faster.
    if (known != null && System.currentTimeMillis() - known.time < 60_000) return done(Outgoing.Location(known.latitude, known.longitude))
    val use = from.lastOrNull() ?: return done(null)
    runCatching {
        LocationManagerCompat.getCurrentLocation(m, use, null as android.os.CancellationSignal?, ContextCompat.getMainExecutor(context)) { l ->
            done((l ?: known)?.let { Outgoing.Location(it.latitude, it.longitude) })
        }
    }.onFailure { done(null) }
}
