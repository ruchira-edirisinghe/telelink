package app.telelink

import android.app.Activity
import android.app.DatePickerDialog
import android.app.KeyguardManager
import android.app.TimePickerDialog
import android.content.Context
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import java.util.Calendar
import uniffi.telelink_core.Body
import uniffi.telelink_core.ChatKind
import uniffi.telelink_core.ChatRow
import uniffi.telelink_core.ForwardOptions
import uniffi.telelink_core.Media
import uniffi.telelink_core.MessageRow
import uniffi.telelink_core.Outgoing
import uniffi.telelink_core.SendOptions
import uniffi.telelink_core.Sticker
import uniffi.telelink_core.StickerSet

/** What stands in a message's menu until Telegram said what fits. */
private val quick = listOf("❤", "👍", "🔥", "🎉", "😁", "😢", "🙏")

/** A line of a message, for bars that have room for one. */
fun inShort(m: MessageRow): String = hush(m).replace('\n', ' ').ifBlank {
    when (m.body) {
        Body.VIDEO_NOTE -> "Video message"
        Body.GIF -> "GIF"
        Body.VOICE -> "Voice message"
        else -> m.body.name.lowercase().replaceFirstChar(Char::uppercase)
    }
}

@Composable
fun Chip(text: String, on: Boolean = false, tap: () -> Unit) = Box(
    Modifier.clip(CircleShape).background(if (on) look.accent else look.accent.copy(alpha = .14f)).selectable(on, role = Role.Button, onClick = tap).padding(15.dp, 10.dp),
) { Txt(text, size = 14, weight = FontWeight.SemiBold, color = if (on) look.onAccent else look.accent, lines = 1) }

/** A date and then a time, from Android's own pickers. */
fun pickTime(context: Context, done: (Long) -> Unit) = pickDay(context, true) { c ->
    TimePickerDialog(context, { _, h, min ->
        c.set(Calendar.HOUR_OF_DAY, h)
        c.set(Calendar.MINUTE, min)
        c.set(Calendar.SECOND, 0)
        // Telegram refuses times in the past.
        done(maxOf(c.timeInMillis / 1000, System.currentTimeMillis() / 1000 + 60))
    }, c.get(Calendar.HOUR_OF_DAY), c.get(Calendar.MINUTE), android.text.format.DateFormat.is24HourFormat(context)).show()
}

fun pickDay(context: Context, ahead: Boolean, done: (Calendar) -> Unit) {
    val c = Calendar.getInstance()
    DatePickerDialog(context, { _, y, m, d -> c.set(y, m, d); done(c) }, c.get(Calendar.YEAR), c.get(Calendar.MONTH), c.get(Calendar.DAY_OF_MONTH)).apply {
        if (ahead) datePicker.minDate = System.currentTimeMillis() - 1000 else datePicker.maxDate = System.currentTimeMillis()
    }.show()
}

/** Times to choose from without typing. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun Moments(go: (Long) -> Unit) {
    val context = LocalContext.current
    fun on(days: Int, hour: Int) = Calendar.getInstance().apply { add(Calendar.DAY_OF_YEAR, days); set(Calendar.HOUR_OF_DAY, hour); set(Calendar.MINUTE, 0); set(Calendar.SECOND, 0) }.timeInMillis / 1000
    val now = System.currentTimeMillis() / 1000
    FlowRow(Modifier.padding(6.dp), Arrangement.spacedBy(8.dp), Arrangement.spacedBy(8.dp)) {
        Chip("In an hour") { go(now + 3600) }
        if (Calendar.getInstance().get(Calendar.HOUR_OF_DAY) < 18) Chip("This evening") { go(on(0, 19)) }
        Chip("Tomorrow morning") { go(on(1, 9)) }
        Chip("In a week") { go(now + 7 * 86_400) }
        Chip("Choose a time") { pickTime(context, go) }
    }
}

// Things that lie over every screen

/** Pages about people, chats and messages, and whatever a link leads to. */
@Composable
fun Overlays(store: Store) {
    Cards(store)
    Sheet(store.invited != null, { store.invited = null }) {
        var last by remember { mutableStateOf(store.invited) }
        store.invited?.let { last = it }
        val i = last ?: return@Sheet
        SheetTitle(i.title)
        Txt(if (i.channel) "Channel, ${many(i.members)} subscribers" else "Group, ${many(i.members)} members", Modifier.padding(horizontal = 6.dp), color = look.muted)
        if (i.about.isNotBlank()) Txt(i.about, Modifier.padding(6.dp))
        if (i.asks) Txt("An admin looks at your request before you are let in.", Modifier.padding(6.dp), color = look.muted)
        SheetRow(R.drawable.ic_plus, if (i.asks) "Ask to join" else "Join") { store.invited = null; store.joinByLink(i.url) }
        SheetRow(R.drawable.ic_x, "Cancel") { store.invited = null }
    }
    PackSheet(store)
    News(store)
    StatusSheet(store)
    WaitSheet(store)
    Knocking(store)
}

/** Asks the phone who is there before a locked chat opens, or is locked or unlocked. */
@Composable
private fun Knocking(store: Store) {
    val guard = LocalContext.current.getSystemService(KeyguardManager::class.java)
    fun done(ok: Boolean) { val k = store.knocking; store.knocking = null; if (ok) k?.then?.invoke() }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { done(it.resultCode == Activity.RESULT_OK) }
    LaunchedEffect(store.knocking) {
        if (store.knocking == null) return@LaunchedEffect
        // Taking the screen lock off the phone already needed the PIN.
        @Suppress("DEPRECATION")
        val screen = if (guard.isDeviceSecure) guard.createConfirmDeviceCredentialIntent("TeleLink", "This chat is locked") else null
        if (screen == null) done(true) else if (runCatching { ask.launch(screen) }.isFailure) done(false)
    }
}

// Stickers

/** One sticker to tap or hold. Still while choosing; fifty moving ones at once would only heat the phone. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun StickerTile(store: Store, s: Sticker, tap: () -> Unit) {
    val haptic = LocalHapticFeedback.current
    Box(Modifier.aspectRatio(1f).clip(RoundedCornerShape(14.dp)).combinedClickable(onLongClickLabel = "Sticker options", onLongClick = { haptic.performHapticFeedback(HapticFeedbackType.LongPress); store.held = s }) { tap() }.padding(5.dp)) {
        if (s.thumb != null || s.format == "webp") Picture(s.thumb ?: s.path, "${s.emoji} Sticker", Modifier.fillMaxSize(), 160, ContentScale.Fit)
        else StickerView(s.path, s.thumb, s.format, "${s.emoji} Sticker", Modifier.fillMaxSize(), 160)
        if (s.premium && !store.isPremium) Box(Modifier.align(Alignment.BottomEnd).size(20.dp).clip(CircleShape).background(look.solid), Alignment.Center) { Icon(R.drawable.ic_lock_fill, "Needs Premium", look.muted, 12.dp) }
    }
}

/** Sends it, or says why that is not possible. */
fun give(store: Store, s: Sticker, how: SendOptions): Boolean {
    if (s.premium && !store.isPremium) { store.problem = "Telegram lets only accounts with Premium send this sticker."; return false }
    store.send(Outgoing.Sticker(s.file, s.width, s.height, s.emoji), how)
    return true
}

/** The whole pack, with a button to add it. */
@Composable
private fun PackSheet(store: Store) {
    var last by remember { mutableStateOf(0L) }
    store.pack?.let { last = it }
    LaunchedEffect(store.pack) { store.pack?.let(store::loadSet) }
    val close = { store.pack = null }
    Sheet(store.pack != null, close) {
        val s = store.stickerSet(last)
        if (s == null) {
            SheetTitle("Stickers")
            Box(Modifier.fillMaxWidth().height(160.dp), Alignment.Center) { Dots(look.accent, 8.dp) }
            return@Sheet SheetRow(R.drawable.ic_x, "Cancel", tap = close)
        }
        SheetTitle(s.title)
        Txt(count(s) + if (s.installed) ", with yours" else "", Modifier.padding(horizontal = 6.dp), color = look.muted)
        LaunchedEffect(s.stickers.size) { store.want(s.stickers.take(60).flatMap { listOf(it.thumbFile, it.file) }) }
        LazyVerticalGrid(GridCells.Adaptive(74.dp), Modifier.fillMaxWidth().height((minOf(4, (s.stickers.size + 3) / 4) * 84).coerceAtLeast(84).dp)) {
            items(s.stickers, { it.file }) { one -> StickerTile(store, one) { if (store.open?.canSend == true && give(store, one, plainly)) close() } }
        }
        if (s.installed) SheetRow(R.drawable.ic_trash, "Remove this pack from my stickers", true) { store.addSet(s.id, false); close() }
        else Pill("Add sticker pack", Modifier.fillMaxWidth().padding(top = 6.dp)) { store.addSet(s.id, true); close() }
        SheetRow(R.drawable.ic_x, "Cancel", tap = close)
    }
}

fun count(s: StickerSet) = if (s.count == 1u) "1 sticker" else "${s.count} stickers"

/** What can be done with a sticker that is held down in the shelf. */
@Composable
fun StickerSheet(store: Store, reply: Long, quote: uniffi.telelink_core.Quote?, sent: () -> Unit) {
    var last by remember { mutableStateOf(store.held) }
    store.held?.let { last = it }
    var later by remember(store.held) { mutableStateOf(false) }
    val close = { store.held = null }
    Sheet(store.held != null, close) {
        val s = last ?: return@Sheet
        if (later) {
            SheetTitle("Send later")
            Moments { at -> close(); if (give(store, s, SendOptions(reply, false, at, quote = quote))) sent() }
            return@Sheet
        }
        Box(Modifier.fillMaxWidth().height(130.dp), Alignment.Center) { StickerView(s.path, s.thumb, s.format, "${s.emoji} Sticker", Modifier.size(124.dp)) }
        if (store.open?.canSend == true) {
            SheetRow(R.drawable.ic_bell_slash, "Send without a sound") { close(); if (give(store, s, SendOptions(reply, true, 0, quote = quote))) sent() }
            if (store.open?.secret == null) SheetRow(R.drawable.ic_clock_bold, "Send later") { later = true }
        }
        Favourite(store, s.file, close)
        if (store.stickers.recent.any { it.file == s.file }) SheetRow(R.drawable.ic_clock_clockwise, "Remove from recent") { store.forgetSticker(s.file); close() }
        if (s.set != 0L) PackDeeds(store, s.set, store.stickers.sets.any { it.id == s.set } || store.hasSet(s.set), close)
    }
}

/** The same for a sticker somebody sent. */
@Composable
fun StickerDeeds(store: Store, m: Media, close: () -> Unit) {
    if (m.set != 0L) PackDeeds(store, m.set, store.hasSet(m.set), close)
    Favourite(store, m.file, close)
}

@Composable
private fun PackDeeds(store: Store, set: Long, own: Boolean, close: () -> Unit) {
    if (!own) return SheetRow(R.drawable.ic_plus, "Add sticker pack") { close(); store.pack = set }
    SheetRow(R.drawable.ic_sticker, "Show the whole pack") { close(); store.pack = set }
    SheetRow(R.drawable.ic_trash, "Remove pack from library", true) { store.addSet(set, false); close() }
}

@Composable
private fun Favourite(store: Store, file: Long, close: () -> Unit) {
    val on = store.isFavourite(file)
    SheetRow(if (on) R.drawable.ic_star_fill else R.drawable.ic_star, if (on) "Remove from favourites" else "Add to favourites") {
        store.favourite(file, !on)
        store.problem = if (on) "No longer a favourite" else "With your favourites now"
        close()
    }
}

// Reactions and custom emoji

/** The likeliest reactions, over the menu of a message. Holding one makes it a big one. */
@Composable
fun QuickReactions(store: Store, m: MessageRow, more: () -> Unit, done: () -> Unit) {
    LaunchedEffect(m.id) { store.loadChoices(m) }
    val found = store.choices(m)
    val keys = (found?.keys ?: quick)
    if (keys.isEmpty()) return
    Row(Modifier.clip(CircleShape).background(look.solid).padding(5.dp), Arrangement.spacedBy(1.dp), Alignment.CenterVertically) {
        keys.take(7).forEach { key -> Reacting(store, m, key, 41.dp, true, done) }
        if (found != null && (found.custom || found.keys.size > 7)) Box(Modifier.size(41.dp).clip(CircleShape).clickable(role = Role.Button, onClick = more), Alignment.Center) { Icon(R.drawable.ic_caret_down_bold, "All reactions", size = 18.dp) }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun Reacting(store: Store, m: MessageRow, key: String, size: Dp, moving: Boolean, done: () -> Unit) {
    val haptic = LocalHapticFeedback.current
    val on = m.reactions.any { it.mine && it.key == key }
    Box(
        Modifier.arrive(small = .2f).size(size).clip(CircleShape).background(look.accent.copy(alpha = if (on) .3f else 0f)).combinedClickable(
            role = Role.Button, onLongClickLabel = "React over the whole screen",
            onLongClick = { haptic.performHapticFeedback(HapticFeedbackType.LongPress); done(); store.react(m, key, true) },
        ) { done(); store.react(m, key) }, Alignment.Center,
    ) { Emoji(store, key, if (key.toLongOrNull() == null) key else "", size * .76f, moving = moving) }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ColumnScope.AllReactions(store: Store, m: MessageRow, done: () -> Unit) {
    val c = store.choices(m) ?: return
    LaunchedEffect(Unit) { if (c.custom) store.loadEmojiShelf() }
    SheetTitle(if (c.tags) "Tag this message" else "React")
    Txt("Hold one and it plays over the whole screen.", Modifier.padding(horizontal = 6.dp), color = look.muted)
    var find by remember { mutableStateOf("") }
    Field(find, "Search", Modifier.fillMaxWidth().clip(CircleShape).background(look.muted.copy(alpha = .13f))) { find = it }
    // The same emoji may be written with and without the sign that asks for colour.
    fun plain(s: String) = s.replace("\uFE0F", "")
    val fits = remember(find) { if (find.isBlank()) null else uniffi.telelink_core.findEmoji(find.trim()).map { plain(it.text) }.toSet() }
    val keys = if (fits == null) c.keys else c.keys.filter { plain(it) in fits }
    if (keys.isEmpty()) Txt("No reaction with this name can be used here.", Modifier.padding(6.dp), color = look.muted)
    FlowRow(Modifier.fillMaxWidth()) { keys.forEachIndexed { i, key -> Reacting(store, m, key, 48.dp, i < 14, done) } }
    if (c.custom && fits == null) CustomEmoji(store, emptyList()) { id, _ -> done(); store.react(m, "$id") }
}

/** The custom emoji of this account, one set at a time. `first` stands in front of the sets. */
@Composable
fun CustomEmoji(store: Store, first: List<Long>, modifier: Modifier = Modifier.height(260.dp), pick: (Long, String) -> Unit) {
    val sets = store.emojiShelf()
    val names = (if (first.isEmpty()) emptyList() else listOf("Suggested")) + sets.map { it.title }
    if (names.isEmpty()) return
    var at by remember { mutableIntStateOf(0) }
    val now = at.coerceAtMost(names.lastIndex)
    val shown = if (first.isNotEmpty() && now == 0) first.map { it to "" } else sets[if (first.isEmpty()) now else now - 1].stickers.map { it.custom to it.emoji }
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(6.dp, 5.dp), Arrangement.spacedBy(6.dp)) { names.forEachIndexed { i, n -> Chip(n, i == now) { at = i } } }
    LazyVerticalGrid(GridCells.Adaptive(46.dp), modifier.fillMaxWidth()) {
        items(shown, { it.first }) { (id, plain) ->
            Box(Modifier.aspectRatio(1f).clip(RoundedCornerShape(13.dp)).clickable { pick(id, plain) }, Alignment.Center) { Emoji(store, "$id", plain, 34.dp) }
        }
    }
}

/** The emoji next to the user's own name. */
@Composable
private fun StatusSheet(store: Store) {
    LaunchedEffect(store.dressing) { if (store.dressing) store.loadStatuses() }
    val close = { store.dressing = false }
    Sheet(store.dressing, close) {
        SheetTitle("Emoji next to my name")
        Txt("Everybody sees it behind your name.", Modifier.padding(horizontal = 6.dp), color = look.muted)
        if ((store.person(store.myId())?.status ?: 0L) != 0L) SheetRow(R.drawable.ic_x, "Take it away") { store.setStatus(0); close() }
        val all = store.statuses()
        if (all.isEmpty()) Box(Modifier.fillMaxWidth().height(120.dp), Alignment.Center) { Dots(look.accent, 8.dp) }
        CustomEmoji(store, all) { id, _ -> store.setStatus(id); close() }
    }
}

/** What can play when a message arrives. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ColumnScope.EffectRows(store: Store, send: (Long) -> Unit) {
    LaunchedEffect(Unit) { store.loadEffects() }
    var now by remember { mutableStateOf(0L) }
    val all = store.effects()
    SheetTitle("Send with an effect")
    Txt("It plays once when the message is seen.", Modifier.padding(horizontal = 6.dp), color = look.muted)
    if (all.isEmpty()) Box(Modifier.fillMaxWidth().height(110.dp), Alignment.Center) { Dots(look.accent, 8.dp) }
    FlowRow(Modifier.fillMaxWidth()) {
        all.forEach { f ->
            Box(Modifier.size(48.dp).clip(RoundedCornerShape(14.dp)).background(look.accent.copy(alpha = if (now == f.id) .3f else 0f)).clickable { now = f.id; store.tryEffect(f.id) }, Alignment.Center) { Emoji(store, f.emoji, f.emoji, 33.dp) }
        }
    }
    if (now != 0L) Pill("Send", Modifier.fillMaxWidth().padding(top = 6.dp)) { send(now) }
}

// Around the open chat

/** A bar under the chat's name that leads somewhere. */
@Composable
private fun Strip(icon: Int, title: String, text: String, tap: () -> Unit, end: @Composable () -> Unit) = Row(
    Modifier.arrive(8.dp).fillMaxWidth().glass(RoundedCornerShape(22.dp)).clickable(role = Role.Button, onClick = tap).heightIn(min = 46.dp).padding(start = 16.dp, end = 4.dp),
    Arrangement.spacedBy(11.dp), Alignment.CenterVertically,
) {
    Icon(icon, null, look.accent, 19.dp)
    Column(Modifier.weight(1f).padding(vertical = 5.dp)) {
        Txt(title, size = 13, weight = FontWeight.SemiBold, color = look.accent, lines = 1)
        if (text.isNotBlank()) Hushed(text, size = 14)
    }
    end()
}

/** The topic or comments on the screen, the pinned messages, and people who want to come in. */
@Composable
fun Strips(store: Store, chat: ChatRow, jump: (Long) -> Unit) {
    val clear = androidx.compose.ui.graphics.Color.Transparent
    store.thread?.let { t ->
        Strip(if (t.comments) R.drawable.ic_chat_circle else R.drawable.ic_article, t.title, if (t.comments) "Under one post" else "Topic", { if (chat.topics) store.card("topics/${chat.id}") }) {
            Round(R.drawable.ic_x, "Show the whole chat", size = 40.dp, fill = clear) { store.closeThread() }
        }
    }
    val pins = store.pins
    var at by remember(chat.id) { mutableIntStateOf(0) }
    if (pins.isNotEmpty()) {
        val i = at % pins.size
        Strip(R.drawable.ic_push_pin, if (pins.size == 1) "Pinned message" else "Pinned message ${pins.size - i} of ${pins.size}", inShort(pins[i]), { at++; jump(pins[i].id) }) {
            if (pins.size > 1) Round(R.drawable.ic_caret_right, "The next pinned message", size = 40.dp, fill = clear) { at++ }
        }
    }
    if (chat.waiting > 0u) Strip(R.drawable.ic_hourglass, if (chat.waiting == 1u) "1 person wants to join" else "${chat.waiting} people want to join", "", { store.card("requests/${chat.id}") }) {
        Icon(R.drawable.ic_caret_right, null, look.muted, 13.dp, Modifier.padding(end = 10.dp))
    }
}

/** What stands at the bottom of a chat nobody can write in, or that the user has not joined. */
@Composable
fun JoinBar(store: Store, chat: ChatRow, modifier: Modifier) {
    if (chat.kind == ChatKind.PERSON || chat.secret != null) return
    if (!chat.joined) return Pill(if (chat.kind == ChatKind.CHANNEL) "Join this channel" else "Join this group", modifier.fillMaxWidth()) { store.join(chat.id) }
    Row(modifier.fillMaxWidth().glass().clickable(role = Role.Button) { store.mute(chat) }.height(52.dp), Arrangement.spacedBy(9.dp, Alignment.CenterHorizontally), Alignment.CenterVertically) {
        Icon(if (chat.muted) R.drawable.ic_bell else R.drawable.ic_bell_slash, null, look.accent, 20.dp)
        Txt(if (chat.muted) "Unmute" else "Mute", size = 16, weight = FontWeight.SemiBold, color = look.accent)
    }
}

/** Buttons that lead to where the user was mentioned, or got a reaction. */
@Composable
fun Unseen(store: Store, chat: ChatRow) = listOf(Triple(chat.mentions, R.drawable.ic_at, false), Triple(chat.hearts, R.drawable.ic_heart, true)).forEach { (n, icon, hearts) ->
    if (n > 0u) Box {
        Round(icon, if (hearts) "Reactions to your messages" else "Where you are mentioned", size = 46.dp, tint = look.accent) { store.nextUnseen(hearts) }
        Txt("$n", Modifier.align(Alignment.TopEnd).offset(3.dp, (-5).dp).clip(CircleShape).background(look.unread).padding(6.dp, 1.dp), 12, FontWeight.Bold, look.onUnread)
    }
}

/** Takes the place of the bar on top while messages are being chosen. */
@Composable
fun ChosenBar(store: Store, chat: ChatRow, picked: List<Long>, stop: () -> Unit, forward: () -> Unit, delete: () -> Unit) {
    val all = store.messages.filter { it.id in picked }
    val free = !chat.protected && all.none { it.once }
    Row(Modifier.fillMaxWidth().height(52.dp).glass().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        val clear = androidx.compose.ui.graphics.Color.Transparent
        Round(R.drawable.ic_x, "Stop choosing", fill = clear) { stop() }
        Txt(if (picked.size == 1) "1 message" else "${picked.size} messages", Modifier.weight(1f).padding(start = 4.dp), 16, FontWeight.SemiBold, lines = 1)
        if (free && all.any { it.text.isNotBlank() }) Round(R.drawable.ic_copy, "Copy", fill = clear) {
            store.copy(all.filter { it.text.isNotBlank() }.joinToString("\n") { if (all.size == 1) it.text else "${if (it.outgoing) "You" else it.sender}: ${it.text}" })
            stop()
        }
        if (free) Round(R.drawable.ic_arrow_bend_up_right, "Forward", fill = clear) { forward() }
        Round(R.drawable.ic_trash, "Delete", tint = look.danger, fill = clear) { delete() }
    }
}

/** To one chat or many, with or without the name of who wrote it. */
@Composable
fun ForwardSheet(store: Store, messages: List<Long>?, done: () -> Unit, close: () -> Unit) {
    var last by remember { mutableStateOf(messages) }
    if (messages != null) last = messages
    Sheet(messages != null, close) {
        val ids = last ?: return@Sheet
        var find by remember(messages) { mutableStateOf("") }
        val to = remember(messages) { mutableStateListOf<Long>() }
        var hide by remember(messages) { mutableStateOf(false) }
        var bare by remember(messages) { mutableStateOf(false) }
        var silent by remember(messages) { mutableStateOf(false) }
        SheetTitle(if (ids.size == 1) "Forward to" else "Forward ${ids.size} messages to")
        Field(find, "Find a chat", Modifier.fillMaxWidth().clip(CircleShape).background(look.muted.copy(alpha = .14f)), R.drawable.ic_magnifying_glass) { find = it }
        val all = remember(find, store.chats) { store.everyChat().filter { it.canSend && it.title.contains(find.trim(), true) }.take(60) }
        LazyColumn(Modifier.heightIn(max = 300.dp)) { items(all, { it.id }) { c -> Pick(c, c.id in to) { if (!to.remove(c.id)) to += c.id } } }
        val some = store.messages.filter { it.id in ids }
        SwitchRow(R.drawable.ic_eye_slash, "Hide who wrote it", hide) { hide = !hide }
        if (some.any { it.text.isNotBlank() && it.body != Body.TEXT && it.body != Body.EMOJI }) SwitchRow(R.drawable.ic_text_aa, "Without the caption", bare) { bare = !bare }
        SwitchRow(R.drawable.ic_bell_slash, "Send without a sound", silent) { silent = !silent }
        Pill(if (to.size < 2) "Forward" else "Forward to ${to.size} chats", Modifier.fillMaxWidth().padding(top = 6.dp)) {
            if (to.isEmpty()) store.problem = "Choose at least one chat." else { store.forward(ids, to.toList(), ForwardOptions(hide, bare, silent)); done(); close() }
        }
    }
}

@Composable
fun Pick(c: ChatRow, on: Boolean, tap: () -> Unit) = Row(
    Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).selectable(on, role = Role.Checkbox, onClick = tap).padding(8.dp, 7.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
) {
    Face(c.id, c.title, c.avatar, 42.dp, saved = c.kind == ChatKind.SAVED)
    Txt(c.title, Modifier.weight(1f), 16, FontWeight.Medium, lines = 1)
    if (on) Icon(R.drawable.ic_check_circle_fill, "Chosen", look.accent)
}

@Composable
fun SwitchRow(icon: Int, text: String, on: Boolean, tap: () -> Unit) = Row(
    Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).selectable(on, role = Role.Switch, onClick = tap).heightIn(min = 52.dp).padding(horizontal = 14.dp), Arrangement.spacedBy(15.dp), Alignment.CenterVertically,
) {
    Icon(icon, null, look.text, 22.dp)
    Txt(text, Modifier.weight(1f), 16, FontWeight.Medium)
    Switch(on)
}

// While writing

/** The word that is being typed, if it can be completed: where it begins, and the word. */
fun wordAt(text: String, cursor: Int): Pair<Int, String>? {
    if (cursor !in 0..text.length) return null
    val from = text.take(cursor).indexOfLast { it.isWhitespace() } + 1
    val word = text.substring(from, cursor)
    return if (word.length in 1..39 && word[0] in "@#:") from to word else null
}

@Composable
fun Hints(store: Store, modifier: Modifier, fill: androidx.compose.ui.graphics.Color = look.solid, take: (String) -> Unit) = LazyColumn(modifier.fillMaxWidth().clip(RoundedCornerShape(24.dp)).background(fill).heightIn(max = 260.dp)) {
    items(store.hints) { h ->
        Row(Modifier.fillMaxWidth().clickable(role = Role.Button) { take(h.text) }.heightIn(min = 50.dp).padding(16.dp, 6.dp), Arrangement.spacedBy(11.dp), Alignment.CenterVertically) {
            if (h.userId != 0L) Face(h.userId, h.title, store.person(h.userId)?.avatar, 34.dp)
            Txt(h.title, Modifier.weight(1f, false), 16, FontWeight.Medium, lines = 1)
            Txt(h.detail, size = 14, color = look.muted, lines = 1)
        }
    }
}

/** Styles for the selected words. */
@Composable
fun Marks(modifier: Modifier, wrap: (String) -> Unit) = Row(modifier.clip(CircleShape).background(look.solid).padding(4.dp)) {
    listOf(
        Triple(R.drawable.ic_text_b, "Bold", "**"), Triple(R.drawable.ic_text_italic, "Italic", "__"), Triple(R.drawable.ic_text_strikethrough, "Struck through", "~~"),
        Triple(R.drawable.ic_eye_slash, "Spoiler, hidden until it is tapped", "||"), Triple(R.drawable.ic_code, "Code", "`"), Triple(R.drawable.ic_link, "Link", "["),
    ).forEach { (icon, name, sign) -> Box(Modifier.size(44.dp).clip(CircleShape).clickable(role = Role.Button) { wrap(sign) }.semantics { contentDescription = name }, Alignment.Center) { Icon(icon, null, look.accent, 21.dp) } }
}
