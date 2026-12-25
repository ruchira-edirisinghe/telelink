package app.telelink

import android.text.format.DateFormat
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
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.util.Calendar
import uniffi.telelink_core.CallRow
import uniffi.telelink_core.ChatKind
import uniffi.telelink_core.ChatRow
import uniffi.telelink_core.Filter

@Composable
fun clock(seconds: Long): String = DateFormat.getTimeFormat(LocalContext.current).format(seconds * 1000)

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
    title: String, bars: Dp = 96.dp, note: @Composable () -> Unit = {}, start: Dp = 20.dp, head: @Composable () -> Unit = {}, content: LazyListScope.() -> Unit,
) {
    val bottom = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    Column(Modifier.fillMaxSize().statusBarsPadding()) {
        // The same height and top as the round picture beside it.
        Box(Modifier.padding(start = start, end = 80.dp, top = 8.dp).heightIn(min = 56.dp), Alignment.CenterStart) {
            Column {
                Txt(title, size = if (start > 20.dp) 26 else 34, weight = FontWeight.Bold, lines = 1)
                note()
            }
        }
        Box(Modifier.padding(horizontal = 14.dp).padding(top = 8.dp)) { head() }
        LazyColumn(
            Modifier.weight(1f).fillMaxWidth().fadeStart(12.dp).fadeEnd(bottom + bars),
            contentPadding = PaddingValues(start = 14.dp, end = 14.dp, top = 12.dp, bottom = bottom + bars),
            verticalArrangement = Arrangement.spacedBy(8.dp), content = content,
        )
    }
}

@Composable
fun Field(
    value: String, hint: String, modifier: Modifier = Modifier, icon: Int? = null, lines: Int = 1,
    keyboard: KeyboardOptions = KeyboardOptions.Default, hide: VisualTransformation = VisualTransformation.None, change: (String) -> Unit,
) {
    Row(
        modifier.heightIn(min = 50.dp).padding(horizontal = 18.dp, vertical = 8.dp),
        Arrangement.spacedBy(10.dp), Alignment.CenterVertically,
    ) {
        if (icon != null) Icon(icon, null, look.muted, 20.dp)
        BasicTextField(
            value, change, Modifier.weight(1f).semantics { contentDescription = hint },
            textStyle = TextStyle(color = look.text, fontSize = 16.sp, lineHeight = 21.sp, fontFamily = Onest),
            singleLine = lines == 1, maxLines = lines, keyboardOptions = keyboard, visualTransformation = hide,
            cursorBrush = SolidColor(look.accent),
        ) { inner ->
            Box(contentAlignment = Alignment.CenterStart) {
                if (value.isEmpty()) Txt(hint, size = 16, color = look.muted, lines = 1)
                inner()
            }
        }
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
    Page("Chats", 166.dp, {
        // The connection is mentioned only when it has been slow for a while, never on every start.
        when {
            store.offline -> Quiet(R.drawable.ic_wifi_slash, "No internet. New messages will arrive when it is back.")
            store.slow -> Quiet(R.drawable.ic_wifi_high, "Getting new messages")
            store.demo -> Quiet(R.drawable.ic_sparkle, "Sample chats. Nothing here is sent.")
        }
    }, head = { Field(query, "Search chats", Modifier.fillMaxWidth().clip(CircleShape).background(look.card), R.drawable.ic_magnifying_glass) { query = it } }) {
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
            if (store.people.isNotEmpty()) item { Favourites(store) }
            if (store.catchUp.messages > 0u && store.pref("catch-up") == "1") item { CatchUpCard(store) }
        }
        if (store.filter == Filter.All && query.isBlank() && store.tags.isNotEmpty() && store.pref("group-tags") == "1") byTag(chats, store.tags).forEach { (t, mine) ->
            item("tag${t?.id}") {
                Row(Modifier.animateItem().padding(start = 6.dp, top = 12.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                    if (t != null) TagDot(t, 11)
                    Txt(t?.name ?: "Everything else", size = 14, weight = FontWeight.SemiBold, color = look.muted)
                }
            }
            items(mine, { it.id }) { chat -> ChatLine(chat, Modifier.animateItem().arrive(), { menu = chat }) { store.openChat(chat.id) } }
        } else items(chats, { it.id }) { chat -> ChatLine(chat, Modifier.animateItem().arrive(), { menu = chat }) { store.openChat(chat.id) } }
        if (query.isBlank() && store.filter == Filter.All) item {
            Row(Modifier.fillMaxWidth().clip(Card).clickable { store.show(Filter.Archived) }.padding(18.dp, 14.dp), Arrangement.spacedBy(13.dp), Alignment.CenterVertically) {
                Icon(R.drawable.ic_archive, null, look.muted, 22.dp)
                Txt("Archived chats", color = look.muted, weight = FontWeight.Medium)
            }
        }
        if (chats.isEmpty()) item {
            if (store.filter is Filter.Tag) Blank(R.drawable.art_empty, "Nothing with this tag", "Hold a chat and choose Add tags.")
            else if (store.filter == Filter.CatchUp) Blank(R.drawable.art_fast, "All caught up", "You have read everything here.")
            else if (store.filter == Filter.Unread) Blank(R.drawable.art_fast, "All read", "Chats with new messages show up here.")
            else Blank(R.drawable.art_empty, "No chats here yet", "They appear as soon as they arrive.")
        }
    }
    ChatMenu(store, menu, { tagging = it }) { menu = null }
    TagSheet(store, tagging) { tagging = null }
}

@Composable
private fun ChatMenu(store: Store, c: ChatRow?, tag: (ChatRow) -> Unit, close: () -> Unit) {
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
        SheetRow(if (chat.pinned) R.drawable.ic_push_pin_slash else R.drawable.ic_push_pin, if (chat.pinned) "Unpin" else "Pin") { act { store.pinChat(chat) } }
        SheetRow(R.drawable.ic_tag, if (chat.tags.isEmpty()) "Add tags" else "Tags: ${chat.tags.joinToString { it.name }}") { act { tag(chat) } }
        SheetRow(if (chat.muted) R.drawable.ic_bell else R.drawable.ic_bell_slash, if (chat.muted) "Unmute" else "Mute") { act { store.mute(chat) } }
        if (store.pref("catch-up") == "1") {
            val caught = store.catches(chat.id)
            SheetRow(R.drawable.ic_lightning, if (caught) "Leave out of the catch-up message" else "Include in the catch-up message") { act { store.setCatches(chat.id, !caught) } }
        }
        if (chat.unread == 0u) SheetRow(R.drawable.ic_envelope_simple_open, "Mark as unread") { act { store.markUnread(chat) } }
        SheetRow(R.drawable.ic_archive, if (chat.archived) "Take out of the archive" else "Archive") { act { store.archive(chat) } }
        SheetRow(R.drawable.ic_trash, if (group) "Leave" else "Delete", true) { asking = true }
    }
}

@Composable
private fun Quiet(icon: Int, text: String) = Row(Modifier.padding(top = 4.dp), Arrangement.spacedBy(7.dp), Alignment.CenterVertically) {
    Icon(icon, null, look.muted, 17.dp)
    Txt(text, size = 14, color = look.muted)
}

@Composable
private fun Favourites(store: Store) {
    val people = store.people.filter { !it.unsaved }.sortedByDescending { it.pinned }.take(8)
    Row(Modifier.bleed(14.dp).horizontalScroll(rememberScrollState()).padding(horizontal = 14.dp, vertical = 8.dp), Arrangement.spacedBy(14.dp)) {
        people.forEach { p ->
            Column(
                Modifier.arrive(small = .6f).clip(RoundedCornerShape(18.dp)).clickable(role = Role.Button) { store.openChat(p.id) }.padding(4.dp),
                Arrangement.spacedBy(5.dp), Alignment.CenterHorizontally,
            ) {
                Face(p.id, p.title, p.avatar, 60.dp, p.online)
                Txt(p.title.substringBefore(' '), Modifier.widthIn(max = 66.dp), 13, FontWeight.Medium, lines = 1)
            }
        }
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
        ) { Txt("Catch up", weight = FontWeight.SemiBold, color = LightLook.mine) }
    }
}

@Composable
fun ChatLine(c: ChatRow, modifier: Modifier, menu: () -> Unit, open: () -> Unit) {
    Row(
        modifier.fillMaxWidth().clip(Card).background(look.card).combinedClickable(onLongClickLabel = "Chat options", onLongClick = menu, onClick = open).padding(12.dp),
        Arrangement.spacedBy(13.dp), Alignment.CenterVertically,
    ) {
        Face(c.id, c.title, c.avatar, 52.dp, c.online)
        Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                if (c.spam) SpamMark()
                if (c.secret != null) Icon(R.drawable.ic_lock_fill, "Secret chat", look.accent, 15.dp)
                Txt(c.title, Modifier.weight(1f, false), 17, FontWeight.SemiBold, lines = 1)
                TagMarks(c.tags)
                if (c.pinned) Icon(R.drawable.ic_push_pin, "Pinned", look.muted, 15.dp)
            }
            if (c.activity == "typing") Row(horizontalArrangement = Arrangement.spacedBy(7.dp), verticalAlignment = Alignment.CenterVertically) { Txt("typing", size = 15, color = look.accent, lines = 1); Dots(look.accent) }
            else Txt(c.activity ?: c.preview, size = 15, color = if (c.activity != null) look.accent else if (c.unread > 0u) look.text else look.muted, lines = 1)
        }
        Column(horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(5.dp)) {
            Txt(shortTime(c.time), size = 13, color = look.muted)
            if (c.unread > 0u) {
                val quiet = c.muted
                Box(
                    Modifier.bump(c.unread).heightIn(min = 22.dp).widthIn(min = 22.dp).clip(CircleShape)
                        .background(if (quiet) look.muted.copy(alpha = .3f) else look.unread).padding(horizontal = 7.dp),
                    Alignment.Center,
                ) { Txt("${c.unread}", size = 13, weight = FontWeight.Bold, color = if (quiet) look.text else look.onUnread) }
            } else Spacer(Modifier.size(22.dp))
        }
    }
}

@Composable
fun CallsScreen(store: Store, call: (Talk) -> Unit) {
    val context = LocalContext.current
    var choosing by rememberSaveable { mutableStateOf(false) }
    var link by remember { mutableStateOf<String?>(null) }
    Page("Calls", head = {
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp)) {
            BigButton(R.drawable.ic_video_camera_fill, if (choosing) "Close" else "New call", true, Modifier.weight(1f)) { choosing = !choosing }
            BigButton(R.drawable.ic_link, "Create link", false, Modifier.weight(1f)) { store.callLink { link = it } }
        }
    }) {
        if (choosing) {
            item { Section("Who do you want to call?") }
            items(store.people, { "new${it.id}" }) { p -> PersonLine(p, call) { call(p.talk(true)) } }
        }
        item { Section("Recent") }
        items(store.calls, { it.id }) { c -> CallLine(c) { call(Talk(c.chatId, c.name, c.avatar, store.isGroup(c.chatId), c.video, if (c.chatId > 0) c.chatId else 0)) } }
        if (store.calls.isEmpty()) item { Blank(R.drawable.art_calls, "No calls yet", "Calls you make and miss are kept here.") }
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
        Modifier.arrive().fillMaxWidth().clip(Card).background(look.card).padding(12.dp), Arrangement.spacedBy(13.dp), Alignment.CenterVertically,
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
private fun PersonLine(p: ChatRow, call: (Talk) -> Unit, tap: () -> Unit) = PersonLine(p.id, p.title, p.avatar, p.online, { call(p.talk(it)) }, tap)

@Composable
private fun PersonLine(id: Long, name: String, avatar: String?, online: Boolean, call: (Boolean) -> Unit, tap: () -> Unit) {
    Row(
        Modifier.arrive().fillMaxWidth().clip(Card).background(look.card).clickable(onClick = tap).padding(12.dp),
        Arrangement.spacedBy(10.dp), Alignment.CenterVertically,
    ) {
        Face(id, name, avatar, 48.dp, online)
        Column(Modifier.weight(1f)) {
            Txt(name, size = 17, weight = FontWeight.SemiBold, lines = 1)
            if (online) Txt("Online", size = 14, color = look.muted)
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
    Page("People", head = { Field(query, "Search people", Modifier.fillMaxWidth().clip(CircleShape).background(look.card), R.drawable.ic_magnifying_glass) { query = it } }) {
        if (query.isBlank()) item {
            Column(Modifier.fillMaxWidth().clip(Card).background(look.card).padding(vertical = 4.dp)) {
                SheetRow(R.drawable.ic_user, "New contact") { making = "contact" }
                SheetRow(R.drawable.ic_lock, "New secret chat") { making = "secret" }
                SheetRow(R.drawable.ic_users_three, "New group") { making = "group" }
                SheetRow(R.drawable.ic_screencast, "New channel") { making = "channel" }
            }
        }
        items(found, { it.userId }) { p -> PersonLine(p.userId, p.name, p.avatar, p.online, { call(Talk(p.userId, p.name, p.avatar, false, it, p.userId)) }) { store.openPerson(p.userId) } }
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
                store.contacts.forEach { p -> SheetRow(null, p.name) { making = null; store.startSecret(p.userId) } }
            }
            "channel" -> Form("New channel", listOf(Triple("Name", "", false), Triple("What it is about", "", false)), "Create") {
                if (it[0].isNotBlank()) { store.newChannel(it[0].trim(), it[1].trim()); making = null }
            }
            "group" -> {
                var name by remember { mutableStateOf("") }
                val chosen = remember { androidx.compose.runtime.mutableStateListOf<Long>() }
                SheetTitle("New group")
                FormField("Group name", name) { name = it }
                store.contacts.forEach { p -> SheetRow(null, p.name, mark = p.userId in chosen) { if (!chosen.remove(p.userId)) chosen += p.userId } }
                Pill("Create", Modifier.fillMaxWidth()) {
                    if (name.isBlank() || chosen.isEmpty()) store.problem = "Give it a name and choose someone." else { store.newGroup(name.trim(), chosen.toList()); making = null }
                }
            }
        }
    }
}
