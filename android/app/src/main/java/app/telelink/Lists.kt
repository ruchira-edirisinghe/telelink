package app.telelink

import android.text.format.DateUtils
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.ui.draw.drawBehind
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.util.Calendar
import uniffi.telelink_core.CallRow
import uniffi.telelink_core.ChatKind
import uniffi.telelink_core.UpdateStep
import uniffi.telelink_core.ChatRow
import uniffi.telelink_core.Filter

@Composable
fun clock(seconds: Long): String = clock(seconds, LocalLongClock.current)

private val short = java.text.SimpleDateFormat("h:mm a", java.util.Locale.ENGLISH)
private val long = java.text.SimpleDateFormat("HH:mm", java.util.Locale.ENGLISH)
fun clock(seconds: Long, h24: Boolean): String = (if (h24) long else short).format(seconds * 1000)

/** "last seen 5 minutes ago". Telegram gives only a rough answer for people who hide the time. */
fun lastSeen(seen: Long, now: Long, h24: Boolean): String? {
    val ago = now - seen
    fun day(s: Long) = (s * 1000).let { (it + java.util.TimeZone.getDefault().getOffset(it)) / 86_400_000L }
    return when {
        seen == 0L -> null
        seen == -1L -> "last seen recently"
        seen == -2L -> "last seen within a week"
        seen < 0 -> "last seen within a month"
        ago < 60 -> "last seen just now"
        ago < 120 -> "last seen a minute ago"
        ago < 3600 -> "last seen ${ago / 60} minutes ago"
        day(now) == day(seen) -> "last seen at ${clock(seen, h24)}"
        day(now) - day(seen) == 1L -> "last seen yesterday at ${clock(seen, h24)}"
        else -> "last seen on ${java.text.SimpleDateFormat("d MMMM", java.util.Locale.ENGLISH).format(seen * 1000)}"
    }
}

/** What stands under a name: online, last seen, or how many people are there. */
@Composable
fun presence(c: ChatRow): String? {
    val h24 = LocalLongClock.current
    // "5 minutes ago" has to grow older while it is read.
    val now by androidx.compose.runtime.produceState(System.currentTimeMillis() / 1000, c.seen) { while (true) { value = System.currentTimeMillis() / 1000; kotlinx.coroutines.delay(30_000) } }
    fun of(n: UInt, one: String) = if (n == 1u) "1 $one" else "%,d ${one}s".format(java.util.Locale.ENGLISH, n.toLong())
    return when (c.kind) {
        ChatKind.PERSON -> if (c.online) "online" else lastSeen(c.seen, now, h24)
        ChatKind.GROUP -> if (c.members == 0u) "group" else if (c.here > 1u) "${of(c.members, "member")}, ${c.here} online" else of(c.members, "member")
        ChatKind.CHANNEL -> if (c.members == 0u) "channel" else of(c.members, "subscriber")
        ChatKind.BOT -> "bot"
        ChatKind.SAVED -> null
    }
}

@Composable
fun shortTime(seconds: Long): String {
    if (seconds == 0L) return ""
    val ms = seconds * 1000
    val midnight = Calendar.getInstance().apply {
        set(Calendar.HOUR_OF_DAY, 0); set(Calendar.MINUTE, 0); set(Calendar.SECOND, 0); set(Calendar.MILLISECOND, 0)
    }.timeInMillis
    val context = LocalContext.current
    return when {
        ms >= midnight -> clock(seconds)
        ms >= midnight - 86_400_000L -> "Yesterday"
        ms >= midnight - 6 * 86_400_000L -> DateUtils.formatDateTime(context, ms, DateUtils.FORMAT_SHOW_WEEKDAY or DateUtils.FORMAT_ABBREV_WEEKDAY)
        else -> DateUtils.formatDateTime(context, ms, DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_ABBREV_MONTH)
    }
}

fun length(seconds: UInt): String = "%d:%02d".format(seconds.toInt() / 60, seconds.toInt() % 60)

/** The title and whatever is in `head` stay at the top; only the list below them scrolls. It leaves room for the bars floating over its end. */
@Composable
fun Page(
    title: String, bars: Dp = 96.dp, note: @Composable () -> Unit = {}, start: Dp = 20.dp, head: @Composable () -> Unit = {}, gap: Dp = 8.dp, content: LazyListScope.() -> Unit,
) {
    val bottom = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    Column(Modifier.fillMaxSize().statusBarsPadding()) {
        // The same height and top as the round picture beside it.
        Box(Modifier.padding(start = start, end = 80.dp, top = 8.dp).heightIn(min = 56.dp), Alignment.CenterStart) {
            Column {
                Txt(title, size = if (start <= 20.dp) 34 else if (title.length > 17) 22 else 26, weight = FontWeight.Bold, lines = 1)
                note()
            }
        }
        Box(Modifier.padding(horizontal = 14.dp).padding(top = 8.dp)) { head() }
        LazyColumn(
            Modifier.weight(1f).fillMaxWidth().fadeStart(12.dp).fadeEnd(bottom + bars),
            contentPadding = PaddingValues(start = 14.dp, end = 14.dp, top = 12.dp, bottom = bottom + bars),
            verticalArrangement = Arrangement.spacedBy(gap), content = content,
        )
    }
}

@Composable
fun Field(
    value: String, hint: String, modifier: Modifier = Modifier, icon: Int? = null, lines: Int = 1,
    keyboard: KeyboardOptions = KeyboardOptions.Default, hide: VisualTransformation = VisualTransformation.None, change: (String) -> Unit,
) {
    Row(
        modifier.keepsKeys().heightIn(min = 50.dp).padding(horizontal = 18.dp, vertical = 8.dp),
        Arrangement.spacedBy(10.dp), Alignment.CenterVertically,
    ) {
        if (icon != null) Icon(icon, null, look.muted, 20.dp)
        BasicTextField(
            value, change, Modifier.weight(1f).semantics { contentDescription = hint },
            textStyle = TextStyle(color = look.text, fontSize = (16 * LocalTextScale.current).sp, lineHeight = (21 * LocalTextScale.current).sp, fontFamily = type),
            singleLine = lines == 1, maxLines = lines, keyboardOptions = keyboard, visualTransformation = hide,
            cursorBrush = SolidColor(look.accent),
        ) { inner ->
            Box(contentAlignment = Alignment.CenterStart) {
                if (value.isEmpty()) Txt(hint, size = 16, color = look.muted, lines = 1)
                inner()
            }
        }
        if (icon == R.drawable.ic_magnifying_glass && value.isNotEmpty()) Box(Modifier.size(34.dp).clip(CircleShape).clickable(role = Role.Button) { change("") }.semantics { contentDescription = "Clear the search" }, Alignment.Center) { Icon(R.drawable.ic_x, null, look.muted, 17.dp) }
    }
}

/** The same for a field that also has to know where its cursor is. */
@Composable
fun Field(
    value: TextFieldValue, hint: String, modifier: Modifier = Modifier, icon: Int? = null, lines: Int = 1, side: androidx.compose.ui.unit.Dp = 18.dp,
    keyboard: KeyboardOptions = KeyboardOptions.Default, send: () -> Unit = {}, change: (TextFieldValue) -> Unit,
) {
    Row(
        modifier.keepsKeys().heightIn(min = 50.dp).padding(horizontal = side, vertical = 8.dp),
        Arrangement.spacedBy(10.dp), Alignment.CenterVertically,
    ) {
        if (icon != null) Icon(icon, null, look.muted, 20.dp)
        BasicTextField(
            value, change, Modifier.weight(1f).semantics { contentDescription = hint },
            textStyle = TextStyle(color = look.text, fontSize = (16 * LocalTextScale.current).sp, lineHeight = (21 * LocalTextScale.current).sp, fontFamily = type),
            singleLine = lines == 1, maxLines = lines, keyboardOptions = keyboard, keyboardActions = androidx.compose.foundation.text.KeyboardActions(onSend = { send() }),
            cursorBrush = SolidColor(look.accent),
        ) { inner ->
            Box(contentAlignment = Alignment.CenterStart) {
                if (value.text.isEmpty()) Txt(hint, size = 16, color = look.muted, lines = 1)
                inner()
            }
        }
        if (icon == R.drawable.ic_magnifying_glass && value.text.isNotEmpty()) Box(Modifier.size(34.dp).clip(CircleShape).clickable(role = Role.Button) { change(TextFieldValue("")) }.semantics { contentDescription = "Clear the search" }, Alignment.Center) { Icon(R.drawable.ic_x, null, look.muted, 17.dp) }
    }
}

@Composable
fun Section(text: String) = Txt(text, Modifier.padding(start = 6.dp, top = 14.dp, bottom = 2.dp), size = 14, weight = FontWeight.SemiBold, color = look.muted)

@Composable
fun ChatsScreen(store: Store) {
    var query by rememberSaveable { mutableStateOf("") }
    val chats = store.chats
    val f = found(query, false, store)
    var menu by remember { mutableStateOf<ChatRow?>(null) }
    var tagging by remember { mutableStateOf<ChatRow?>(null) }
    var peeking by remember { mutableStateOf<ChatRow?>(null) }
    Page("Chats", 96.dp, {
        // The connection is mentioned only when it has been slow for a while, never on every start.
        when {
            store.offline -> Quiet(R.drawable.ic_wifi_slash, "No internet. New messages will arrive when it is back.")
            store.slow -> Quiet(R.drawable.ic_wifi_high, "Getting new messages")
            store.demo -> Quiet(R.drawable.ic_sparkle, "Sample chats. Nothing here is sent.")
        }
    }, head = { Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Field(query, "Search chats", Modifier.fillMaxWidth().resting(CircleShape), R.drawable.ic_magnifying_glass) { query = it }
        if (query.isBlank() && store.filter != Filter.CatchUp && store.filter != Filter.Archived) Filters(store)
    } }, gap = if (query.isBlank()) 0.dp else 8.dp) {
        // All chats lie on one sheet, but everything that was found stands by itself.
        if (query.isNotBlank()) { results(f, query, store) { menu = it }; return@Page }
        if (store.filter == Filter.Archived) item {
            Row(Modifier.fillMaxWidth().clip(Card).clickable { store.show(Filter.All) }.padding(12.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                Icon(R.drawable.ic_caret_left, null, look.accent, 18.dp)
                Txt("Back to your chats", weight = FontWeight.SemiBold, color = look.accent)
            }
        }
        if (store.filter == Filter.CatchUp) item {
            Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Alignment.CenterVertically) {
                Row(Modifier.clip(Card).clickable(role = Role.Button) { store.show(Filter.All) }.padding(12.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                    Icon(R.drawable.ic_caret_left, null, look.accent, 18.dp)
                    Txt("All chats", weight = FontWeight.SemiBold, color = look.accent)
                }
                Row(Modifier.clip(Card).clickable(role = Role.Button) { store.openPage("catch-up") }.padding(12.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                    Icon(R.drawable.ic_gear_six, null, look.accent, 18.dp)
                    Txt("Choose chats", weight = FontWeight.SemiBold, color = look.accent)
                }
            }
        }
        if (query.isBlank() && store.filter == Filter.All) {
            store.update?.let { u -> item("update") { Box(Modifier.animateItem().padding(bottom = 10.dp)) { UpdateCard(store, u) } } }
            if (store.catchUp.messages > 0u && store.pref("catch-up") == "1") item("catch-up") { Box(Modifier.animateItem().padding(bottom = 10.dp)) { CatchUpCard(store) } }
        }
        if (store.filter == Filter.All && query.isBlank() && store.tags.isNotEmpty() && store.pref("group-tags") == "1") byTag(chats, store.tags).forEach { (t, mine) ->
            item("tag${t?.id}") {
                Row(Modifier.animateItem().padding(start = 6.dp, top = 14.dp, bottom = 7.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                    if (t != null) TagDot(t, 11)
                    Txt(t?.name ?: "Everything else", size = 14, weight = FontWeight.SemiBold, color = look.muted)
                }
            }
            lines(store, mine) { menu = it }
        } else lines(store, chats) { menu = it }
        if (chats.isEmpty()) item {
            if (store.filter is Filter.Tag) Blank(R.drawable.art_empty, "Nothing with this tag", "Hold a chat and choose Add tags.")
            else if (store.filter == Filter.Archived) Blank(R.drawable.art_empty, "The archive is empty", "Hold a chat and choose Archive.")
            else if (store.filter == Filter.CatchUp) Blank(R.drawable.art_fast, "All caught up", "You have read everything here.")
            else if (store.filter == Filter.Unread) Blank(R.drawable.art_fast, "All read", "Chats with new messages show up here.")
            else Blank(R.drawable.art_empty, "No chats here yet", "They appear as soon as they arrive.")
        }
    }
    ChatMenu(store, menu, { tagging = it }, { peeking = it }) { menu = null }
    Peek(store, peeking) { peeking = null }
    TagSheet(store, tagging) { tagging = null }
}

/** All chats lie on one sheet; only its first and last row have round corners. */
private fun LazyListScope.lines(store: Store, chats: List<ChatRow>, menu: (ChatRow) -> Unit) = itemsIndexed(chats, { _, c -> c.id }, { _, _ -> "chat" }) { i, chat ->
    ChatLine(store, chat, Modifier.animateItem().arrive(), { menu(chat) }, i == 0, i == chats.lastIndex, store.drafts[chat.id]) { store.openChat(chat.id) }
}

/** The newest messages of a chat, without opening it, so nobody is told they were read. */
@Composable
private fun Peek(store: Store, c: ChatRow?, close: () -> Unit) {
    var last by remember { mutableStateOf(c) }
    if (c != null) last = c
    var rows by remember(c?.id) { mutableStateOf(c?.let { store.peek(it.id) }.orEmpty()) }
    // Older ones arrive from Telegram a moment later.
    LaunchedEffect(c?.id) { if (c != null) repeat(12) { kotlinx.coroutines.delay(400); rows = store.peeked(c.id) } }
    Sheet(c != null, close) {
        val chat = last ?: return@Sheet
        SheetTitle(chat.title)
        Txt("Only a look. Opening the chat marks its messages as read.", Modifier.padding(start = 6.dp, end = 6.dp, bottom = 6.dp), 14, color = look.muted)
        Box(Modifier.fillMaxWidth().clip(Card)) {
            Box(Modifier.matchParentSize()) { Behind(store, chat.id.toString()) }
            Column(Modifier.padding(10.dp)) {
                val shown = rows.takeLast(9)
                if (shown.isEmpty()) Txt("Nothing here yet", Modifier.padding(14.dp), color = look.muted)
                shown.forEachIndexed { i, m -> Bubble(m, joined(shown.getOrNull(i - 1), m), !joined(m, shown.getOrNull(i + 1)), chat.kind == ChatKind.GROUP, store, still = true) }
            }
        }
        SheetRow(R.drawable.ic_chat_circle, "Open the chat") { close(); store.openChat(chat.id) }
    }
}

@Composable
private fun ChatMenu(store: Store, c: ChatRow?, tag: (ChatRow) -> Unit, peek: (ChatRow) -> Unit, close: () -> Unit) {
    var last by remember { mutableStateOf(c) }
    if (c != null) last = c
    var asking by remember(c?.id) { mutableStateOf(false) }
    var saving by remember(c?.id) { mutableStateOf(false) }
    Sheet(c != null, close) {
        val chat = last ?: return@Sheet
        val group = chat.kind == ChatKind.GROUP || chat.kind == ChatKind.CHANNEL
        fun act(what: () -> Unit) { what(); close() }
        if (asking) {
            SheetTitle(if (group) "Leave ${chat.title}?" else "Delete the chat with ${chat.title}?")
            SheetRow(R.drawable.ic_trash, if (group) "Leave" else "Delete", true) { act { store.remove(chat) } }
            SheetRow(R.drawable.ic_x, "Cancel") { close() }
            return@Sheet
        }
        if (saving) { SaveForm(store, chat, close); return@Sheet }
        SheetTitle(chat.title)
        StrangerRows(store, chat, close) { saving = true }
        if (!chat.locked) SheetRow(R.drawable.ic_eye, "Peek without opening") { act { peek(chat) } }
        SheetRow(if (chat.pinned) R.drawable.ic_push_pin_slash else R.drawable.ic_push_pin, if (chat.pinned) "Unpin" else "Pin") { act { store.pinChat(chat) } }
        SheetRow(R.drawable.ic_tag, if (chat.tags.isEmpty()) "Add tags" else "Tags: ${chat.tags.joinToString { it.name }}") { act { tag(chat) } }
        SheetRow(if (chat.muted) R.drawable.ic_bell else R.drawable.ic_bell_slash, if (chat.muted) "Unmute" else "Mute") { act { store.mute(chat) } }
        if (store.pref("catch-up") == "1") {
            val caught = store.catches(chat.id)
            SheetRow(R.drawable.ic_lightning, if (caught) "Leave out of the catch-up message" else "Include in the catch-up message") { act { store.setCatches(chat.id, !caught) } }
        }
        if (chat.unread == 0u) SheetRow(R.drawable.ic_envelope_simple_open, "Mark as unread") { act { store.markUnread(chat) } }
        SheetRow(R.drawable.ic_archive, if (chat.archived) "Take out of the archive" else "Archive") { act { store.archive(chat) } }
        SheetRow(if (chat.locked) R.drawable.ic_lock_open else R.drawable.ic_lock, if (chat.locked) "Unlock this chat" else "Lock this chat") { act { store.lockChat(chat) } }
        SheetRow(R.drawable.ic_trash, if (group) "Leave" else "Delete", true) { asking = true }
    }
}

@Composable
private fun Quiet(icon: Int, text: String) = Row(Modifier.padding(top = 4.dp), Arrangement.spacedBy(7.dp), Alignment.CenterVertically) {
    Icon(icon, null, look.muted, 17.dp)
    Txt(text, size = 14, color = look.muted)
}

/** Stands above the chats until it is put away. */
@Composable
private fun UpdateCard(store: Store, u: uniffi.telelink_core.Update) = Column(
    Modifier.arrive().fillMaxWidth().clip(Card).background(look.card).padding(start = 16.dp, end = 6.dp, top = 12.dp, bottom = 12.dp), Arrangement.spacedBy(4.dp),
) {
    val step = store.updateStep
    Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
        Icon(R.drawable.ic_download_simple_fill, null, look.accent, 24.dp)
        Column(Modifier.weight(1f)) {
            Txt("TeleLink ${u.version}", size = 16, weight = FontWeight.SemiBold, lines = 1)
            Txt(if (step is UpdateStep.Failed) step.why else if (step is UpdateStep.Ready) "Ready to install" else "${(u.size + 999_999uL) / 1_000_000uL} MB", size = 13, color = look.muted)
        }
        GetUpdate(store)
        Box(Modifier.size(40.dp).clip(CircleShape).clickable(role = Role.Button, onClickLabel = "Not now") { store.hideUpdate() }, Alignment.Center) { Icon(R.drawable.ic_x, "Not now", look.muted, 16.dp) }
    }
    val all = u.notes.filter { !it.title }
    all.take(3).forEach { NewsLine(it.short, 14) }
    if (all.size > 3) Txt("Everything that is new", Modifier.clip(CircleShape).clickable(role = Role.Button) { store.news = false }.padding(vertical = 8.dp), 14, FontWeight.SemiBold, look.accent)
}

/** Download, how far that is, and Install, all in the same place. */
@Composable
private fun GetUpdate(store: Store) {
    val step = store.updateStep
    val part = (step as? UpdateStep.Loading)?.percent?.toInt()
    val fill = look.accent.copy(alpha = .3f)
    Box(
        Modifier.clip(CircleShape).background(if (part == null) look.mine else look.accent.copy(alpha = .18f))
            .drawBehind { if (part != null) drawRect(fill, size = size.copy(width = size.width * part / 100f)) }
            .clickable(part == null, role = Role.Button) { store.getUpdate() }.widthIn(min = 92.dp).padding(15.dp, 10.dp),
        Alignment.Center,
    ) {
        val says = when (step) { is UpdateStep.Loading -> "$part %"; is UpdateStep.Ready -> "Install"; is UpdateStep.Failed -> "Try again"; else -> "Download" }
        Txt(says, size = 15, weight = FontWeight.SemiBold, color = if (part == null) look.onMine else look.text)
    }
}

@Composable
private fun NewsLine(text: String, size: Int, lines: Int = Int.MAX_VALUE) = Row(Modifier.padding(horizontal = 4.dp, vertical = 2.dp), Arrangement.spacedBy(10.dp)) {
    Box(Modifier.padding(top = 7.dp).size(6.dp).clip(CircleShape).background(look.accent))
    Txt(text, Modifier.weight(1f), size, lines = lines)
}

/** What is new, in this version or in the newer one. */
@Composable
fun News(store: Store) {
    // The words stay while the panel goes away.
    val shown = remember { androidx.compose.runtime.mutableStateOf(true) }
    store.news?.let { shown.value = it }
    val u = store.newer.takeIf { !shown.value }
    Sheet(store.news != null, { store.news = null }) {
        SheetTitle("New in TeleLink ${u?.version ?: uniffi.telelink_core.myVersion()}")
        (u?.notes ?: remember { uniffi.telelink_core.news() }).forEach {
            if (it.title) Txt(it.text, Modifier.padding(start = 4.dp, top = 8.dp), 16, FontWeight.SemiBold) else NewsLine(it.text, 15)
        }
        if (u != null) Box(Modifier.fillMaxWidth().padding(top = 12.dp), Alignment.Center) { GetUpdate(store) }
    }
}

@Composable
private fun CatchUpCard(store: Store) {
    val c = store.catchUp
    val more = c.names.size - 2
    val names = c.names.take(2).joinToString(", ") + if (more > 0) " and $more more" else ""
    Row(
        Modifier.arrive().fillMaxWidth().clip(Card).background(look.mine).padding(start = 18.dp, end = 12.dp, top = 14.dp, bottom = 14.dp),
        Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Txt(if (c.messages == 1u) "1 new message" else "${c.messages} new messages", size = 18, weight = FontWeight.SemiBold, color = look.onMine)
            Txt(names, size = 14, color = look.mineMuted, lines = 1)
        }
        Box(
            Modifier.clip(CircleShape).background(look.onMine).clickable(role = Role.Button) { if (c.names.size > 1) store.show(Filter.CatchUp) else c.firstChat?.let(store::openChat) }
                .padding(horizontal = 17.dp, vertical = 11.dp),
        ) { Txt("Catch up", weight = FontWeight.SemiBold, color = look.mine) }
    }
}

@Composable
fun ChatLine(store: Store, c: ChatRow, modifier: Modifier, menu: () -> Unit, first: Boolean = true, end: Boolean = true, draft: String? = null, open: () -> Unit) {
    val (top, bottom) = (if (first) 24.dp else 0.dp) to (if (end) 24.dp else 0.dp)
    Row(
        modifier.fillMaxWidth().clip(RoundedCornerShape(top, top, bottom, bottom)).background(look.card)
            .combinedClickable(onLongClickLabel = "Chat options", onLongClick = menu, onClick = open).padding(horizontal = 14.dp, vertical = 9.dp),
        Arrangement.spacedBy(13.dp), Alignment.CenterVertically,
    ) {
        Face(c.id, c.title, c.avatar, 54.dp, c.online, saved = c.kind == ChatKind.SAVED)
        Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                if (c.spam) SpamMark()
                if (c.secret != null || c.locked) Icon(R.drawable.ic_lock_fill, if (c.locked) "Locked chat" else "Secret chat", look.accent, 15.dp)
                Txt(c.title, Modifier.weight(1f, false), 17, FontWeight.SemiBold, lines = 1)
                Badges(store, c.verified, c.premium, c.status)
                TagMarks(c.tags)
                if (c.muted) Icon(R.drawable.ic_bell_slash, "Muted", look.muted, 14.dp)
            }
            if (c.activity != null) Activity(c, 15)
            else if (!draft.isNullOrBlank()) Txt("Draft: $draft", size = 15, color = look.accent, lines = 1)
            else Hushed(c.preview, size = 15, color = if (c.unread > 0u) look.text else look.muted)
        }
        Column(horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(5.dp)) {
            Row(horizontalArrangement = Arrangement.spacedBy(5.dp), verticalAlignment = Alignment.CenterVertically) {
                if (draft.isNullOrBlank()) SentMark(c.sent)
                // The pin and the time share a small plate.
                Row(
                    if (c.pinned) Modifier.clip(CircleShape).background(look.muted.copy(alpha = .17f)).padding(horizontal = 7.dp, vertical = 1.dp) else Modifier,
                    Arrangement.spacedBy(3.dp), Alignment.CenterVertically,
                ) {
                    if (c.pinned) Icon(R.drawable.ic_push_pin_fill, "Pinned", look.muted, 12.dp)
                    Txt(shortTime(c.time), size = 13, color = look.muted, lines = 1)
                }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
            if (c.mentions > 0u) Mark(R.drawable.ic_at, "You are mentioned")
            if (c.hearts > 0u) Mark(R.drawable.ic_heart_fill, "Somebody reacted to your message")
            if (c.unread > 0u) {
                val quiet = c.muted
                Box(
                    Modifier.bump(c.unread).heightIn(min = 22.dp).widthIn(min = 22.dp).clip(CircleShape)
                        .background(if (quiet) look.quiet ?: look.muted.copy(alpha = .3f) else look.unread).padding(horizontal = 7.dp),
                    Alignment.Center,
                ) { Txt("${c.unread}", size = 13, weight = FontWeight.Bold, color = if (quiet && look.quiet == null) look.text else look.onUnread) }
            } else Spacer(Modifier.height(22.dp))
            }
        }
    }
}

@Composable
private fun Mark(icon: Int, what: String) = Box(Modifier.size(22.dp).clip(CircleShape).background(look.accent), Alignment.Center) { Icon(icon, what, look.onAccent, 14.dp) }

@Composable
fun CallsScreen(store: Store, call: (Talk) -> Unit) {
    val context = LocalContext.current
    var choosing by rememberSaveable { mutableStateOf(false) }
    var find by remember(choosing) { mutableStateOf("") }
    var link by remember { mutableStateOf<String?>(null) }
    Page("Calls", head = {
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp)) {
            BigButton(R.drawable.ic_video_camera_fill, "New call", true, Modifier.weight(1f)) { choosing = true }
            BigButton(R.drawable.ic_link, "Create link", false, Modifier.weight(1f)) { store.callLink { link = it } }
        }
    }) {
        item { Section("Recent") }
        items(store.calls, { it.id }) { c -> CallLine(c) { call(Talk(c.chatId, c.name, c.avatar, store.isGroup(c.chatId), c.video, if (c.chatId > 0) c.chatId else 0)) } }
        if (store.calls.isEmpty()) item { Blank(R.drawable.art_calls, "No calls yet", "Calls you make and miss are kept here.") }
    }
    Sheet(choosing, { choosing = false }) {
        SheetTitle("Who do you want to call?")
        Field(find, "Search people", Modifier.fillMaxWidth().clip(CircleShape).background(look.muted.copy(alpha = .14f)), R.drawable.ic_magnifying_glass) { find = it }
        // People somebody talks to without having saved them can be called too.
        val all = remember(find, store.contacts, store.people) {
            val book = store.contacts.map { Talk(it.userId, it.name, it.avatar, false, false, it.userId) }
            (book + store.people.map { it.talk(false) }).filter { it.user != 0L && it.user != store.myId() && it.name.contains(find.trim(), true) }.distinctBy { it.user }
        }
        if (all.isEmpty()) Txt("Nobody found", Modifier.padding(14.dp), color = look.muted)
        LazyColumn(Modifier.heightIn(max = 420.dp)) {
            items(all, { it.user }) { t ->
                val p = store.person(t.user)
                fun go(video: Boolean) { choosing = false; call(t.copy(video = video)) }
                Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).clickable(role = Role.Button) { go(false) }.padding(8.dp, 6.dp), Arrangement.spacedBy(11.dp), Alignment.CenterVertically) {
                    Face(t.user, t.name, t.avatar, 46.dp, p?.online == true)
                    Row(Modifier.weight(1f), Arrangement.spacedBy(5.dp), Alignment.CenterVertically) {
                        Txt(t.name, Modifier.weight(1f, false), 16, FontWeight.SemiBold, lines = 1)
                        if (p != null) Badges(store, p.verified, p.premium, p.status)
                    }
                    Soft(R.drawable.ic_phone_fill, "Voice call ${t.name}") { go(false) }
                    Soft(R.drawable.ic_video_camera_fill, "Video call ${t.name}") { go(true) }
                }
            }
        }
    }
    Sheet(link != null, { link = null }) {
        val url = link.orEmpty()
        SheetTitle("Your call link")
        Txt(url, Modifier.padding(6.dp), 16, color = look.accent)
        Txt("Anyone with this link can join the group call. It opens in the official Telegram apps; TeleLink cannot join group calls yet.", Modifier.padding(6.dp), 14, color = look.muted)
        SheetRow(R.drawable.ic_copy, "Copy") {
            context.getSystemService(android.content.ClipboardManager::class.java).setPrimaryClip(android.content.ClipData.newPlainText("Call link", url))
            link = null
        }
        SheetRow(R.drawable.ic_arrow_bend_up_right, "Share") {
            context.startActivity(android.content.Intent.createChooser(android.content.Intent(android.content.Intent.ACTION_SEND).setType("text/plain").putExtra(android.content.Intent.EXTRA_TEXT, url), null))
            link = null
        }
    }
}

private fun Store.isGroup(id: Long) = chats.any { it.id == id && it.kind == ChatKind.GROUP }
fun ChatRow.talk(video: Boolean) = Talk(id, title, avatar, kind == ChatKind.GROUP, video, userId)

@Composable
private fun BigButton(icon: Int, text: String, main: Boolean, modifier: Modifier, tap: () -> Unit) {
    val ink = if (main) look.onAccent else look.text
    Column(
        modifier.arrive().clip(Card).background(if (main) look.accent else look.card).clickable(role = Role.Button, onClick = tap).padding(18.dp),
        Arrangement.spacedBy(14.dp),
    ) {
        Icon(icon, null, ink, 28.dp)
        Txt(text, size = 17, weight = FontWeight.SemiBold, color = ink)
    }
}

@Composable
private fun CallLine(c: CallRow, again: () -> Unit) {
    Row(
        Modifier.arrive().fillMaxWidth().resting().padding(12.dp), Arrangement.spacedBy(13.dp), Alignment.CenterVertically,
    ) {
        Face(c.chatId, c.name, c.avatar, 58.dp)
        Column(Modifier.weight(1f), Arrangement.spacedBy(3.dp)) {
            Txt(c.name, size = 18, weight = FontWeight.SemiBold, color = if (c.missed) look.danger else look.text, lines = 1)
            Row(horizontalArrangement = Arrangement.spacedBy(5.dp), verticalAlignment = Alignment.CenterVertically) {
                Icon(if (c.outgoing) R.drawable.ic_arrow_up_right else R.drawable.ic_arrow_down_left, null, look.muted, 15.dp)
                val what = if (c.missed) "Missed" else length(c.seconds)
                Txt("$what, ${shortTime(c.time)}", size = 14, color = look.muted, lines = 1)
            }
        }
        Soft(if (c.video) R.drawable.ic_video_camera_fill else R.drawable.ic_phone_fill, "Call ${c.name}", again)
    }
}

@Composable
fun Soft(icon: Int, label: String, tap: () -> Unit) = Box(
    Modifier.size(48.dp).clip(CircleShape).background(look.accent.copy(alpha = .15f)).clickable(role = Role.Button, onClick = tap)
        .semantics { contentDescription = label },
    Alignment.Center,
) { Icon(icon, null, look.accent, 22.dp) }

@Composable
private fun PersonLine(store: Store, p: uniffi.telelink_core.Person, call: (Boolean) -> Unit, tap: () -> Unit) {
    val name = p.name
    Row(
        Modifier.arrive().fillMaxWidth().resting().clickable(onClick = tap).padding(12.dp),
        Arrangement.spacedBy(10.dp), Alignment.CenterVertically,
    ) {
        Face(p.userId, name, p.avatar, 48.dp, p.online)
        Column(Modifier.weight(1f)) {
            Row(horizontalArrangement = Arrangement.spacedBy(5.dp), verticalAlignment = Alignment.CenterVertically) {
                Txt(name, Modifier.weight(1f, false), 17, FontWeight.SemiBold, lines = 1)
                Badges(store, p.verified, p.premium, p.status)
            }
            if (p.online) Txt("online", size = 14, color = look.accent)
        }
        Soft(R.drawable.ic_phone_fill, "Voice call $name") { call(false) }
        Soft(R.drawable.ic_video_camera_fill, "Video call $name") { call(true) }
    }
}

@Composable
fun PeopleScreen(store: Store, call: (Talk) -> Unit) {
    var query by rememberSaveable { mutableStateOf("") }
    var making by remember { mutableStateOf<String?>(null) }
    val found = store.contacts.filter { it.name.contains(query.trim(), true) }
    Page("People", head = { Field(query, "Search people", Modifier.fillMaxWidth().resting(CircleShape), R.drawable.ic_magnifying_glass) { query = it } }) {
        if (query.isBlank()) item {
            Column(Modifier.fillMaxWidth().resting().padding(vertical = 4.dp)) {
                SheetRow(R.drawable.ic_user, "New contact") { making = "contact" }
                SheetRow(R.drawable.ic_lock, "New secret chat") { making = "secret" }
                SheetRow(R.drawable.ic_users_three, "New group") { making = "group" }
                SheetRow(R.drawable.ic_screencast, "New channel") { making = "channel" }
            }
        }
        items(found, { it.userId }) { p -> PersonLine(store, p, { call(Talk(p.userId, p.name, p.avatar, false, it, p.userId)) }) { store.openPerson(p.userId) } }
        if (found.isEmpty()) item { Blank(R.drawable.art_empty, "Nobody found", "Your Telegram contacts are listed here.") }
    }
    Sheet(making != null, { making = null }) {
        when (making) {
            "contact" -> Form("New contact", listOf(Triple("Phone number with country code", "", false), Triple("First name", "", false), Triple("Last name", "", false)), "Add") {
                if (it[0].isNotBlank() && it[1].isNotBlank()) { store.addContact(it[0].trim(), it[1].trim(), it[2].trim()); making = null } else store.problem = "A number and a first name are needed."
            }
            "secret" -> {
                SheetTitle("Secret chat with")
                Txt("End-to-end encrypted, and kept on this phone only.", Modifier.padding(horizontal = 6.dp), color = look.muted)
                LazyColumn(Modifier.heightIn(max = 420.dp)) { items(store.contacts, { it.userId }) { p -> SheetRow(null, p.name) { making = null; store.startSecret(p.userId) } } }
            }
            "channel" -> Form("New channel", listOf(Triple("Name", "", false), Triple("What it is about", "", false)), "Create") {
                if (it[0].isNotBlank()) { store.newChannel(it[0].trim(), it[1].trim()); making = null }
            }
            "group" -> {
                var name by remember { mutableStateOf("") }
                val chosen = remember { androidx.compose.runtime.mutableStateListOf<Long>() }
                SheetTitle("New group")
                FormField("Group name", name) { name = it }
                LazyColumn(Modifier.heightIn(max = 380.dp)) { items(store.contacts, { it.userId }) { p -> SheetRow(null, p.name, mark = p.userId in chosen) { if (!chosen.remove(p.userId)) chosen += p.userId } } }
                Pill("Create", Modifier.fillMaxWidth()) {
                    if (name.isBlank() || chosen.isEmpty()) store.problem = "Give it a name and choose someone." else { store.newGroup(name.trim(), chosen.toList()); making = null }
                }
            }
        }
    }
}
