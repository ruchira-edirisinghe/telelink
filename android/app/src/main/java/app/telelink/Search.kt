package app.telelink

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import uniffi.telelink_core.ChatRow
import uniffi.telelink_core.Command
import uniffi.telelink_core.Findings
import uniffi.telelink_core.Hit

val nothing = Findings(emptyList(), emptyList(), emptyList(), emptyList(), true)

/** What a search finds: this device answers on every key, the server only when typing pauses. */
@Composable
fun found(query: String, chat: Boolean, store: Store): Findings {
    var now by remember { mutableStateOf(nothing) }
    val words = query.trim()
    LaunchedEffect(words) {
        if (words.isEmpty()) { store.stopSearch(); now = nothing; return@LaunchedEffect }
        store.look(words, chat, false) { now = it }
        delay(300)
        store.look(words, chat, true) { now = it }
    }
    return now
}

/** The text with the words that were looked for standing out. */
@Composable
fun Marked(text: String, query: String, size: Int = 15, lines: Int = 2) {
    val ink = look.accent
    val shown = remember(text, query, ink) { buildAnnotatedString {
        append(text)
        query.trim().split(' ').filter { it.isNotEmpty() }.forEach { w ->
            var i = text.indexOf(w, ignoreCase = true)
            while (i >= 0) { addStyle(SpanStyle(ink, fontWeight = FontWeight.SemiBold), i, i + w.length); i = text.indexOf(w, i + w.length, true) }
        }
    } }
    val big = size * LocalTextScale.current
    BasicText(shown, style = TextStyle(look.text, big.sp, lineHeight = (big * 1.32f).sp, fontFamily = type), maxLines = lines, overflow = TextOverflow.Ellipsis)
}

fun LazyListScope.results(f: Findings, query: String, store: Store, menu: (ChatRow) -> Unit) {
    items(f.chats, { it.id }) { c -> ChatLine(store, c, Modifier, { menu(c) }) { store.openChat(c.id) } }
    if (f.people.isNotEmpty()) {
        item("people") { Section("People") }
        items(f.people, { "p${it.userId}" }) { p -> Line({ store.openPerson(p.userId) }, { Face(p.userId, p.name, p.avatar, 46.dp, p.online) }) { Row(horizontalArrangement = Arrangement.spacedBy(5.dp), verticalAlignment = Alignment.CenterVertically) { Txt(p.name, Modifier.weight(1f, false), 16, FontWeight.SemiBold, lines = 1); Badges(store, p.verified, p.premium, p.status) } } }
    }
    if (f.messages.isNotEmpty()) {
        item("messages") { Section("Messages") }
        items(f.messages, { "m${it.chatId}/${it.messageId}" }) { m -> HitLine(m, query) { store.openChat(m.chatId, m.messageId) } }
    }
    if (f.public.isNotEmpty()) {
        item("public") { Section("On Telegram") }
        items(f.public, { "g${it.id}" }) { c -> ChatLine(store, c, Modifier, {}) { store.openChat(c.id) } }
    }
    val none = f.chats.isEmpty() && f.people.isEmpty() && f.messages.isEmpty() && f.public.isEmpty()
    if (!f.done) item("more") { Row(Modifier.fillMaxWidth().padding(14.dp), Arrangement.spacedBy(9.dp, Alignment.CenterHorizontally), Alignment.CenterVertically) {
        Dots(look.muted, 5.dp)
        Txt(if (none) "Looking further back" else "Looking for more", size = 14, color = look.muted)
    } } else if (none) item("none") { Blank(R.drawable.art_empty, "Nothing found", "Check the spelling, or try fewer words.") }
}

@Composable
private fun Line(open: () -> Unit, face: @Composable () -> Unit, text: @Composable () -> Unit) = Row(
    Modifier.fillMaxWidth().resting().clickable(role = Role.Button, onClick = open).padding(12.dp), Arrangement.spacedBy(13.dp), Alignment.CenterVertically,
) { face(); Column(Modifier.weight(1f)) { text() } }

@Composable
private fun HitLine(m: Hit, query: String, open: () -> Unit) = Line(open, { Face(m.chatId, m.chat, m.avatar, 46.dp) }) {
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        Txt(m.chat, Modifier.weight(1f), 16, FontWeight.SemiBold, lines = 1)
        Txt(shortTime(m.time), size = 13, color = look.muted)
    }
    if (m.outgoing || m.sender.isNotBlank() && m.sender != m.chat) Txt(if (m.outgoing) "You" else m.sender, size = 13, color = look.muted, lines = 1)
    Marked(m.text, query)
}

@Composable
fun Finder(store: Store, modifier: Modifier, close: () -> Unit, pick: (Hit) -> Unit) {
    // A tag that was tapped is looked for right away.
    var query by remember { mutableStateOf(store.seeking.orEmpty().also { store.seeking = null }) }
    val context = androidx.compose.ui.platform.LocalContext.current
    val f = found(query, true, store)
    Column(modifier.clip(RoundedCornerShape(26.dp)).background(look.solid)) {
        Field(query, "Search in this chat", Modifier.fillMaxWidth(), R.drawable.ic_magnifying_glass) { query = it }
        if (query.isBlank()) Row(Modifier.fillMaxWidth().clickable(role = Role.Button) { pickDay(context, false) { d -> d.set(java.util.Calendar.HOUR_OF_DAY, 0); d.set(java.util.Calendar.MINUTE, 0); store.goToDay(d.timeInMillis / 1000); close() } }.padding(18.dp, 12.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            Icon(R.drawable.ic_calendar_blank, null, look.accent, 21.dp)
            Txt("Go to a day", weight = FontWeight.Medium, color = look.accent)
        }
        LazyColumn(Modifier.heightIn(max = 340.dp)) {
            items(f.messages, { it.messageId }) { m ->
                Column(Modifier.fillMaxWidth().clickable { pick(m) }.padding(18.dp, 10.dp)) {
                    Marked(m.text, query)
                    Txt("${if (m.outgoing) "You" else m.sender}, ${shortTime(m.time)}", size = 13, color = look.muted)
                }
            }
            if (query.isNotBlank() && !f.done) item { Row(Modifier.padding(18.dp, 12.dp), Arrangement.spacedBy(9.dp), Alignment.CenterVertically) { Dots(look.muted, 5.dp); Txt("Looking further back", size = 14, color = look.muted) } }
            else if (query.isNotBlank() && f.messages.isEmpty()) item { Txt("Nothing found", Modifier.padding(18.dp, 12.dp), color = look.muted) }
        }
    }
}

/** The bots' commands that fit what is typed after "/". */
fun fitting(all: List<Command>, text: String): List<Command> {
    if (!text.startsWith("/") || text.any { it.isWhitespace() }) return emptyList()
    val word = text.drop(1).substringBefore('@')
    return all.filter { it.command.startsWith(word, true) }
}

@Composable
fun Commands(all: List<Command>, modifier: Modifier, fill: (Command) -> Unit, send: (Command) -> Unit) = LazyColumn(modifier.fillMaxWidth().clip(RoundedCornerShape(24.dp)).background(look.solid).heightIn(max = 290.dp)) {
    val several = all.map { it.botId }.distinct().size > 1
    items(all, { it.text }) { c ->
        Row(Modifier.fillMaxWidth().clickable(onClickLabel = "Send", role = Role.Button) { send(c) }.heightIn(min = 48.dp).padding(start = 18.dp, end = 4.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
            if (several) Face(c.botId, c.bot, null, 26.dp)
            Column(Modifier.weight(1f).padding(vertical = 7.dp)) {
                Txt("/${c.command}", weight = FontWeight.SemiBold, color = look.accent, lines = 1)
                if (c.description.isNotBlank()) Txt(c.description, size = 14, color = look.muted, lines = 1)
            }
            // For commands that need a word after them.
            Box { Round(R.drawable.ic_pencil_simple_bold, "Write more after /${c.command}", tint = look.muted, fill = androidx.compose.ui.graphics.Color.Transparent) { fill(c) } }
        }
    }
}
