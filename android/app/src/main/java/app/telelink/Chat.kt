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
    val list = remember(store.messages) { store.messages.asReversed() }
    val scroll = rememberLazyListState()
    val behind = rememberLayerBackdrop()
    val scope = rememberCoroutineScope()
    val bottom = WindowInsets.navigationBars.union(WindowInsets.ime).asPaddingValues().calculateBottomPadding()
    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    var menu by remember(chat.id) { mutableStateOf<MessageRow?>(null) }
    var reply by remember(chat.id) { mutableStateOf<MessageRow?>(null) }
    var edit by remember(chat.id) { mutableStateOf<MessageRow?>(null) }
    var forward by remember(chat.id) { mutableStateOf<MessageRow?>(null) }
    var reported by remember { mutableStateOf<Long?>(null) }
    var words by remember(chat.id) { mutableStateOf<String?>(null) }
    var calling by remember(chat.id) { mutableStateOf(false) }
    // What was here before the chat was opened stands still; only what comes afterwards moves.
    val before = remember(chat.id) { store.messages.lastOrNull()?.id ?: 0 }
    // Replies, stickers and long texts make the bar below taller.
    val density = LocalDensity.current
    var tall by remember(chat.id) { mutableStateOf(0.dp) }
    var finding by remember(chat.id) { mutableStateOf(false) }

    var lit by remember(chat.id) { mutableStateOf<Long?>(null) }

    val nearTop by remember { derivedStateOf { (scroll.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: 0) >= scroll.layoutInfo.totalItemsCount - 5 } }
    LaunchedEffect(nearTop, list.size) { if (nearTop && list.isNotEmpty()) store.older() }
    LaunchedEffect(list.firstOrNull()?.id) { if (store.target == null && !store.apart) if (list.firstOrNull()?.outgoing == true || scroll.firstVisibleItemIndex < 3) scroll.animateScrollToItem(0) }
    fun jump(id: Long) {
        val i = list.indexOfFirst { it.id == id }
        if (i >= 0) scope.launch { scroll.animateScrollToItem(i) } else store.goTo(id)
    }
    // A message from a search, or one far back, is shown as soon as it is loaded.
    LaunchedEffect(store.target, list) {
        val i = list.indexOfFirst { it.id == (store.target ?: return@LaunchedEffect) }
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
                Modifier.fillMaxSize().fadeStart(top + 84.dp), scroll, reverseLayout = true,
                contentPadding = PaddingValues(start = 12.dp, end = 12.dp, top = top + 76.dp, bottom = maxOf(tall, bottom + 10.dp) + 8.dp),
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
                        Box(Modifier.fillMaxWidth().grow(fresh, m.outgoing)) { Bubble(
                            m, follows, !joined(m, list.getOrNull(i - 1)), chat.kind == ChatKind.GROUP, store, false, ::jump, { if (chat.canSend) { reply = it; edit = null } }, { forward = it },
                        ) { if (m.body != Body.NOTICE) menu = m } }
                    }
                }
            }
            if (list.isEmpty()) Box(Modifier.fillMaxSize(), Alignment.Center) { 
                if (chat.kind == ChatKind.BOT) Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    Blank(R.drawable.art_empty, chat.title, "Press Start and the bot will answer.")
                    Pill("Start") { store.send(Outgoing.Text("/start")) }
                } else if (store.target == null) Blank(R.drawable.art_empty, "Nothing here yet", "Say hello to ${chat.title.substringBefore(' ')}.")
            }
        }
        CompositionLocalProvider(LocalBackdrop provides behind) {
            Row(Modifier.fillMaxWidth().statusBarsPadding().padding(12.dp, 8.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                Round(R.drawable.ic_caret_left, "Back", size = 52.dp) { if (finding) finding = false else store.closeChat() }
                if (finding) Finder(store, Modifier.weight(1f)) { finding = false; jump(it.messageId) } else {
                    Row(
                        Modifier.weight(1f).height(52.dp).glass().clickable(onClickLabel = "Chat details") { store.profile = true }.padding(start = 6.dp, end = 12.dp),
                        Arrangement.spacedBy(10.dp), Alignment.CenterVertically,
                    ) {
                        Face(chat.id, chat.title, chat.avatar, 40.dp, chat.online)
                        Column {
                            Row(horizontalArrangement = Arrangement.spacedBy(5.dp), verticalAlignment = Alignment.CenterVertically) {
                                if (chat.spam) SpamMark()
                                if (chat.secret != null) Icon(R.drawable.ic_lock_fill, "Secret chat", look.accent, 14.dp)
                                Txt(chat.title, size = 16, weight = FontWeight.SemiBold, lines = 1)
                            }
                            if (chat.activity == "typing") Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) { Txt("typing", size = 13, color = look.accent); Dots(look.accent, 4.dp) }
                            else (chat.activity ?: if (chat.timer > 0) "Messages last ${timerName(chat.timer)}" else presence(chat))?.let {
                                Txt(it, size = 13, color = if (chat.activity != null || chat.online && chat.timer == 0) look.accent else look.muted, lines = 1)
                            }
                        }
                    }
                    if (chat.kind == ChatKind.PERSON) Round(R.drawable.ic_phone_fill, "Call", size = 52.dp) { calling = true }
                    Round(R.drawable.ic_magnifying_glass, "Search in this chat", size = 52.dp) { finding = true }
                }
            }
            val far by remember { derivedStateOf { scroll.firstVisibleItemIndex > 12 } }
            AnimatedVisibility(far || store.apart, Modifier.align(Alignment.BottomEnd).padding(end = 14.dp, bottom = maxOf(tall, bottom + 10.dp) + 10.dp), scaleIn() + fadeIn(), scaleOut() + fadeOut()) {
                Round(R.drawable.ic_caret_left, "Newest messages", Modifier.graphicsLayer { rotationZ = -90f }, size = 46.dp) { store.newest(); scope.launch { scroll.scrollToItem(0) } }
            }
            val wait = Modifier.align(Alignment.BottomCenter).padding(start = 12.dp, end = 12.dp, bottom = bottom + 10.dp)
            if (!chat.canSend && chat.secret != null) SecretState(chat, wait)
            if (chat.canSend) Composer(
                Modifier.align(Alignment.BottomCenter).onSizeChanged { tall = with(density) { it.height.toDp() } }.padding(start = 12.dp, end = 12.dp, bottom = bottom + 10.dp), store, chat.id, reply, edit, commands,
            ) { reply = null; edit = null }
        }
        MessageMenu(store, menu, chat, { menu = null }, { reply = it; edit = null }, { edit = it; reply = null }, { forward = it }, { reported = it.id }) { words = it }
        ReportSheet(store, chat.id, reported?.let(::listOf)) { reported = null }
        CallChoice(calling, chat, { calling = false }, call)
        Sheet(forward != null, { forward = null }) {
            SheetTitle("Forward to")
            Column {
                store.chats.filter { it.canSend }.take(40).forEach { c ->
                    Row(
                        Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).clickable { forward?.let { store.forward(it.id, c.id) }; forward = null }.padding(8.dp),
                        Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
                    ) { Face(c.id, c.title, c.avatar, 42.dp); Txt(c.title, size = 16, weight = FontWeight.Medium, lines = 1) }
                }
            }
        }
        Sheet(words != null, { words = null }) {
            SheetTitle("In your words")
            Txt(words.orEmpty(), Modifier.padding(6.dp), 17)
        }
        AnimatedVisibility(store.profile, enter = androidx.compose.animation.slideInHorizontally { it }, exit = androidx.compose.animation.slideOutHorizontally { it }) { ProfileScreen(store, call) }
        BackHandler(store.profile) { store.profile = false }
        BackHandler(finding) { finding = false }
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

private val quick = listOf("❤", "👍", "🔥", "🎉", "😁", "😢", "🙏", "👏")

@Composable
private fun MessageMenu(
    store: Store, m: MessageRow?, chat: uniffi.telelink_core.ChatRow, close: () -> Unit, reply: (MessageRow) -> Unit, edit: (MessageRow) -> Unit,
    forward: (MessageRow) -> Unit, report: (MessageRow) -> Unit, words: (String) -> Unit,
) {
    var last by remember { mutableStateOf(m) }
    if (m != null) last = m
    var deleting by remember(m?.id) { mutableStateOf(false) }
    val clipboard = LocalClipboard.current
    val scope = rememberCoroutineScope()
    val it = last
    Sheet(m != null, close) {
        if (it == null) return@Sheet
        if (deleting) {
            SheetTitle("Delete this message?")
            SheetRow(R.drawable.ic_trash, "Delete for me", true) { store.delete(it.id, false); close() }
            if (it.outgoing || chat.kind == ChatKind.PERSON) SheetRow(R.drawable.ic_trash, "Delete for everyone", true) { store.delete(it.id, true); close() }
            return@Sheet
        }
        if (chat.secret == null) Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
            quick.forEach { e ->
                val on = it.reactions.any { r -> r.mine && r.emoji == e }
                Box(Modifier.arrive(small = .2f).size(42.dp).clip(CircleShape).background(if (on) look.accent.copy(alpha = .25f) else look.solid).clickable { store.react(it, e); close() }, Alignment.Center) { Txt(e, size = 24) }
            }
        }
        SheetRow(R.drawable.ic_arrow_bend_up_left, "Reply") { reply(it); close() }
        // Whoever protects a chat, or sends something to be seen once, does not want copies.
        val free = !chat.protected && !it.once
        if (free && it.text.isNotBlank()) SheetRow(R.drawable.ic_copy, "Copy") {
            scope.launch { clipboard.setClipEntry(ClipEntry(ClipData.newPlainText("Message", it.text))) }
            close()
        }
        if (it.outgoing && it.body == Body.TEXT) SheetRow(R.drawable.ic_pencil_simple_bold, "Edit") { edit(it); close() }
        if (free) SheetRow(R.drawable.ic_arrow_bend_up_right, "Forward") { forward(it); close() }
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
        if (chat.secret == null) SheetRow(R.drawable.ic_push_pin, "Pin") { store.pin(it); close() }
        if (chat.secret == null && !it.outgoing) SheetRow(R.drawable.ic_flag, "Report", true) { report(it); close() }
        SheetRow(R.drawable.ic_trash, "Delete", true) { deleting = true }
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
private fun Composer(modifier: Modifier, store: Store, chat: Long, reply: MessageRow?, edit: MessageRow?, commands: List<uniffi.telelink_core.Command>, done: () -> Unit) {
    var field by rememberSaveable(chat, stateSaver = TextFieldValue.Saver) { mutableStateOf(store.drafts[chat].orEmpty().let { TextFieldValue(it, TextRange(it.length)) }) }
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
    /** The assistant on the user's computer writes the next answer. */
    var wishing by remember(chat) { mutableStateOf(false) }
    // A draft shows in the list, and is there when the chat is opened again.
    androidx.compose.runtime.DisposableEffect(chat) { onDispose { if (!wishing && edit == null) { if (field.text.isBlank()) store.drafts.remove(chat) else store.drafts[chat] = field.text } } }
    var attach by remember { mutableStateOf(false) }
    var stickers by remember { mutableStateOf(false) }
    var timing by remember { mutableStateOf(false) }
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
    LaunchedEffect(edit?.id) { if (edit != null) { wishing = false; write(edit.text) } }
    androidx.compose.runtime.DisposableEffect(chat) { onDispose { recorder.stop(false) } }

    fun options(silent: Boolean = false, at: Long = 0) = SendOptions(reply?.id ?: 0, silent, at)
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
        if (edit != null) store.edit(edit.id, text.trim()) else store.send(Outgoing.Text(text.trim()), how)
        write("")
        done()
    }

    Column(modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        val fits = if (edit == null) fitting(commands, text) else emptyList()
        if (fits.isNotEmpty()) Commands(fits, Modifier.arrive(), { write(it.text + " ") }) { store.send(Outgoing.Text(it.text), options()); write(""); done() }
        val about = edit ?: reply
        Shown(about, expandVertically() + fadeIn(), shrinkVertically() + fadeOut()) { about -> Row(
            Modifier.fillMaxWidth().glass(RoundedCornerShape(20.dp)).padding(start = 16.dp, end = 4.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically,
        ) {
            Icon(if (edit != null) R.drawable.ic_pencil_simple_bold else R.drawable.ic_arrow_bend_up_left, null, look.accent, 18.dp)
            Column(Modifier.weight(1f)) {
                Txt(if (edit != null) "Editing" else "Replying to ${if (about.outgoing) "yourself" else about.sender}", size = 13, weight = FontWeight.SemiBold, color = look.accent, lines = 1)
                Txt(about.text.ifBlank { about.body.name.lowercase().replace('_', ' ').replaceFirstChar(Char::uppercase) }, size = 14, lines = 1)
            }
            Round(R.drawable.ic_x, "Cancel", fill = androidx.compose.ui.graphics.Color.Transparent) { if (edit != null) write(""); done() }
        } }
        AnimatedVisibility(wishing, enter = expandVertically() + fadeIn(), exit = shrinkVertically() + fadeOut()) {
            Row(Modifier.fillMaxWidth().glass(RoundedCornerShape(20.dp)).padding(start = 16.dp, end = 4.dp), Arrangement.spacedBy(11.dp), Alignment.CenterVertically) {
                Icon(R.drawable.ic_robot, null, look.accent, 22.dp)
                Column(Modifier.weight(1f).padding(vertical = 9.dp)) {
                    Txt("Your AI assistant answers here", size = 14, weight = FontWeight.SemiBold, color = look.accent)
                    Txt("It works in TeleLink on your computer, which has to be open. Only its answer is sent.", size = 13, color = look.muted)
                }
                Round(R.drawable.ic_x, "Cancel", fill = androidx.compose.ui.graphics.Color.Transparent) { wishing = false }
            }
        }
        if (recording) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Round(R.drawable.ic_trash, "Throw away", size = 52.dp, tint = look.danger) { recorder.stop(false); recording = false }
            Row(Modifier.weight(1f).height(52.dp).glass().padding(horizontal = 18.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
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
            Round(R.drawable.ic_paper_plane_tilt_fill, "Send voice message", size = 52.dp, tint = look.onAccent, fill = look.accent) {
                recorder.stop(true)?.let { store.send(it, options()) }
                recording = false
                done()
            }
        } else Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.Bottom) {
            Round(R.drawable.ic_paperclip, "Attach", size = 52.dp) { focus.clearFocus(); stickers = false; attach = true }
            Row(Modifier.weight(1f).glass(RoundedCornerShape(26.dp)), verticalAlignment = Alignment.Bottom) {
                Field(
                    field, if (wishing) "What should it say?" else "Message", Modifier.weight(1f).focusRequester(typing), lines = 6,
                    keyboard = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
                ) {
                    val new = it.text != text
                    field = it
                    val now = System.currentTimeMillis()
                    if (new && !wishing && it.text.isNotEmpty() && now - typed > 4000) { typed = now; store.typing() }
                }
                if (commands.isNotEmpty() && (text.isEmpty() || text == "/")) Box(
                    Modifier.size(42.dp, 50.dp).clip(CircleShape).clickable(role = Role.Button) { write(if (text.isEmpty()) "/" else "") }.semantics { contentDescription = "Bot commands" }, Alignment.Center,
                ) { Txt("/", size = 21, weight = FontWeight.Bold, color = if (text == "/") look.accent else look.muted) }
                if (text.isEmpty() && edit == null) Box(Modifier.size(42.dp, 50.dp).clip(CircleShape).clickable(role = Role.Button) { wishing = !wishing; if (wishing) runCatching { typing.requestFocus() } }.semantics { contentDescription = "Let your AI assistant answer" }, Alignment.Center) {
                    Icon(R.drawable.ic_robot, null, if (wishing) look.accent else look.muted, 23.dp)
                }
                Box(Modifier.size(46.dp, 50.dp).clip(CircleShape).clickable(role = Role.Button) { focus.clearFocus(); stickers = !stickers }.semantics { contentDescription = "Emoji, stickers and GIFs" }, Alignment.Center) {
                    Icon(R.drawable.ic_smiley, null, if (stickers) look.accent else look.muted)
                }
            }
            AnimatedContent(text.isBlank() && !wishing, transitionSpec = { (scaleIn(spring(.55f, Spring.StiffnessMediumLow), .4f) + fadeIn()) togetherWith (scaleOut(targetScale = .4f) + fadeOut()) }) { empty -> if (empty) Round(R.drawable.ic_microphone_fill, "Record a voice message", size = 52.dp, tint = look.onAccent, fill = look.accent) {
                haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                if (ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) mic.launch(Manifest.permission.RECORD_AUDIO)
                else if (recorder.start()) recording = true else store.problem = "The microphone is busy."
            } else Box(
                Modifier.size(52.dp).glass(CircleShape, look.accent).combinedClickable(role = Role.Button, onLongClickLabel = "Send silently or later", onLongClick = { timing = true }) { go() }
                    .semantics { contentDescription = "Send" }, Alignment.Center,
            ) { Icon(R.drawable.ic_paper_plane_tilt_fill, null, look.onAccent) } }
        }
        AnimatedVisibility(stickers, enter = expandVertically(spring(.85f, Spring.StiffnessMediumLow)) + fadeIn(), exit = shrinkVertically() + fadeOut()) { Picker(store, ::insert, ::erase) { store.send(it, options()); done() } }
    }
    BackHandler(stickers) { stickers = false }
    BackHandler(wishing) { wishing = false }
    // This one has a window of its own, which would lie over the app lock.
    if ((attach || timing) && !store.locked) androidx.compose.ui.window.Dialog(
        { attach = false; timing = false }, androidx.compose.ui.window.DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false),
    ) {
        Sheet(true, { attach = false; timing = false }) {
            if (timing) {
                SheetTitle("Send")
                SheetRow(R.drawable.ic_bell_slash, "Without a sound") { timing = false; go(options(silent = true)) }
                SheetRow(R.drawable.ic_calendar_blank, "At a certain time") { timing = false; pickTime(context) { go(options(at = it)) } }
            } else Attach(store, { attach = false }) { what -> scope.launch { what.forEach { store.send(it, options()) }; done() } }
        }
    }
}

private fun pickTime(context: Context, done: (Long) -> Unit) {
    val c = Calendar.getInstance()
    DatePickerDialog(context, { _, y, m, d ->
        TimePickerDialog(context, { _, h, min ->
            c.set(y, m, d, h, min, 0)
            // Telegram refuses times in the past.
            done(maxOf(c.timeInMillis / 1000, System.currentTimeMillis() / 1000 + 60))
        }, c.get(Calendar.HOUR_OF_DAY), c.get(Calendar.MINUTE), android.text.format.DateFormat.is24HourFormat(context)).show()
    }, c.get(Calendar.YEAR), c.get(Calendar.MONTH), c.get(Calendar.DAY_OF_MONTH)).apply { datePicker.minDate = System.currentTimeMillis() - 1000 }.show()
}

@Composable
private fun ColumnScope.Attach(store: Store, close: () -> Unit, send: (List<Outgoing>) -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var polling by remember { mutableStateOf(false) }
    var shot by rememberSaveable { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }

    fun take(uris: List<Uri>, file: Boolean) {
        if (uris.isEmpty()) return
        busy = true
        scope.launch {
            val all = withContext(Dispatchers.IO) {
                uris.mapNotNull { u -> fetch(context, u)?.let { outgoing(context, it, context.contentResolver.getType(u).orEmpty(), "", file) } }
            }
            if (all.size < uris.size) store.problem = "Some files could not be read."
            send(all)
            close()
        }
    }
    val media = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(20)) { take(it, false) }
    val files = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { take(it, true) }
    val music = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { take(it, false) }
    val photo = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { ok -> shot?.let { if (ok) { send(listOf(outgoing(context, File(it), "image/jpeg", ""))); close() } } }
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
    val all = listOf(
        Triple(R.drawable.ic_image_fill, "Photos") { media.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo)) },
        Triple(R.drawable.ic_camera, "Camera") { camera.launch(Manifest.permission.CAMERA) },
        Triple(R.drawable.ic_file_fill, "File") { files.launch(arrayOf("*/*")) },
        Triple(R.drawable.ic_music_note_fill, "Music") { music.launch(arrayOf("audio/*")) },
        Triple(R.drawable.ic_map_pin_fill, "Location") { place.launch(arrayOf(Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION)) },
        Triple(R.drawable.ic_user, "Contact") { contact.launch(Unit) },
        Triple(R.drawable.ic_chart_bar_horizontal, "Poll") { polling = true },
    )
    SheetTitle("Send")
    all.chunked(4).forEach { row ->
        Row(Modifier.fillMaxWidth()) {
            row.forEach { (icon, name, tap) ->
                Column(Modifier.weight(1f).arrive(40.dp, .4f).clip(RoundedCornerShape(20.dp)).clickable(role = Role.Button, onClick = tap).padding(vertical = 10.dp), Arrangement.spacedBy(7.dp), Alignment.CenterHorizontally) {
                    Box(Modifier.size(58.dp).clip(CircleShape).background(look.accent.copy(alpha = .16f)), Alignment.Center) { Icon(icon, null, look.accent, 26.dp) }
                    Txt(name, size = 13, weight = FontWeight.Medium, lines = 1)
                }
            }
            repeat(4 - row.size) { Box(Modifier.weight(1f)) }
        }
    }
    Txt("Links and articles: paste the address into the message. A preview is added by itself.", Modifier.padding(6.dp, 8.dp), 13, color = look.muted)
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
