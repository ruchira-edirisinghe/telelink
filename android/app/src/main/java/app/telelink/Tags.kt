package app.telelink

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import uniffi.telelink_core.ChatRow
import uniffi.telelink_core.Filter
import uniffi.telelink_core.Tag

/** For light and dark looks. No amber here: that one means unread. */
private val inks = listOf(
    0xFF0B5FD0 to 0xFF8CC2FF, 0xFFA32A66 to 0xFFFFA3CB, 0xFF2C6B35 to 0xFF97DB9C, 0xFF6B3EB0 to 0xFFCDB0FF,
    0xFF00685F to 0xFF7FDDD1, 0xFFA8401C to 0xFFFFAD8C, 0xFF7A4F2A to 0xFFDDBB9A, 0xFF47525F to 0xFFC1CBD8,
).map { (l, d) -> Color(l) to Color(d) }
private val inkNames = listOf("Blue", "Pink", "Green", "Violet", "Teal", "Red", "Brown", "Grey")

@Composable
fun tagInk(color: Int): Color = inks[Math.floorMod(color, inks.size)].let { if (look.dark) it.second else it.first }

@Composable
fun TagDot(t: Tag, size: Int = 9) = Box(Modifier.size(size.dp).clip(CircleShape).background(tagInk(t.color.toInt())).semantics { contentDescription = "Tagged ${t.name}" })

/** The first tag by name and the others as dots, so a long title keeps its place. */
@Composable
fun TagMarks(tags: List<Tag>) {
    val first = tags.firstOrNull() ?: return
    val ink = tagInk(first.color.toInt())
    Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
        Txt(first.name, Modifier.widthIn(max = 92.dp).clip(CircleShape).background(ink.copy(alpha = .15f)).padding(8.dp, 2.dp), 12, FontWeight.SemiBold, ink, 1)
        tags.drop(1).take(4).forEach { TagDot(it) }
    }
}

private val ideas = listOf("Work", "Friends", "Family", "Movies", "Study", "Shopping")

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Ideas(store: Store, made: (Int) -> Unit) {
    val left = ideas.filter { i -> store.tags.none { it.name.equals(i, true) } }.take(4)
    FlowRow(Modifier.padding(6.dp), Arrangement.spacedBy(7.dp), Arrangement.spacedBy(7.dp)) {
        left.forEach { name ->
            Row(
                Modifier.clip(CircleShape).background(look.accent.copy(alpha = .14f)).clickable(role = Role.Button) { made(store.saveTag(0, name, ideas.indexOf(name))) }.padding(13.dp, 9.dp),
                Arrangement.spacedBy(6.dp), Alignment.CenterVertically,
            ) { Icon(R.drawable.ic_plus, null, look.accent, 15.dp); Txt(name, size = 14, weight = FontWeight.SemiBold, color = look.accent) }
        }
    }
}

@Composable
private fun TagRow(t: Tag, on: Boolean, detail: String? = null, tap: () -> Unit) = Row(
    Modifier.arrive().fillMaxWidth().clip(RoundedCornerShape(18.dp)).selectable(on, role = Role.Checkbox, onClick = tap).heightIn(min = 54.dp).padding(horizontal = 14.dp),
    Arrangement.spacedBy(14.dp), Alignment.CenterVertically,
) {
    TagDot(t, 16)
    Txt(t.name, Modifier.weight(1f), 16, FontWeight.Medium, lines = 1)
    if (detail != null) Txt(detail, size = 14, color = look.muted)
    if (on) Box(Modifier.arrivePop()) { Icon(R.drawable.ic_check_circle_fill, "Chosen", look.accent) }
}

/** Puts tags on one chat, or takes them off. */
@Composable
fun TagSheet(store: Store, chat: ChatRow?, close: () -> Unit) {
    var last by remember { mutableStateOf(chat) }
    if (chat != null) last = chat
    var name by remember(chat?.id) { mutableStateOf("") }
    Sheet(chat != null, close) {
        val id = last?.id ?: return@Sheet
        val on = store.tagsOf(id).orEmpty()
        SheetTitle("Tags for ${last?.title}")
        store.tags.forEach { t -> TagRow(t, t.id in on) { store.tagChats(listOf(id), t.id, t.id !in on) } }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Box(Modifier.weight(1f)) { FormField("New tag", name) { name = it.take(24) } }
            if (name.isNotBlank()) Box(Modifier.arrivePop()) {
                Pill("Add") { store.tagChats(listOf(id), store.saveTag(0, name, store.tags.size), true); name = "" }
            }
        }
        if (name.isBlank()) Ideas(store) { store.tagChats(listOf(id), it, true) }
        Txt("Only you see your tags. They are kept on this phone.", Modifier.padding(6.dp, 2.dp), 13, color = look.muted)
        Pill("Done", Modifier.fillMaxWidth().padding(top = 6.dp), close)
    }
}

/** The page where tags are made, named, coloured and filled. */
@Composable
fun TagsPage(store: Store, edit: (Tag?) -> Unit) = Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
    if (store.tags.isEmpty()) Blank(R.drawable.art_empty, "Sort chats your way", "Put \"Work\" on work chats and \"Friends\" on friends. One chat can have several tags.")
    else Column(Modifier.arrive().fillMaxWidth().clip(Card).background(look.card).padding(vertical = 5.dp)) {
        store.tags.forEach { t ->
            val n = store.tagged(t.id).size
            TagRow(t, false, if (n == 1) "1 chat" else "$n chats") { edit(t) }
        }
    }
    Column(Modifier.arrive().fillMaxWidth().clip(Card).background(look.card).padding(vertical = 5.dp)) {
        SheetRow(R.drawable.ic_plus, "New tag") { edit(null) }
        SheetRow(R.drawable.ic_sort_ascending, "Group my chats by tag", mark = store.pref("group-tags") == "1") { store.setPref("group-tags", if (store.pref("group-tags") == "1") "0" else "1") }
    }
    Ideas(store) { id -> store.tags.find { it.id == id }?.let(edit) }
    Txt("Only you see your tags. They are kept on this phone, not on Telegram. To sort chats on all your devices, use Chat folders.", Modifier.padding(horizontal = 8.dp), 13, color = look.muted)
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun TagEditor(store: Store, on: Boolean, tag: Tag?, close: () -> Unit) = Sheet(on, close) {
    var name by remember(on, tag?.id) { mutableStateOf(tag?.name.orEmpty()) }
    var color by remember(on, tag?.id) { mutableIntStateOf(tag?.color?.toInt() ?: store.tags.size) }
    var query by remember(on, tag?.id) { mutableStateOf("") }
    val before = remember(on, tag?.id) { if (tag == null) emptyList() else store.tagged(tag.id).map { it.id } }
    val chosen = remember(on, tag?.id) { mutableStateListOf(*before.toTypedArray()) }
    SheetTitle(if (tag == null) "New tag" else "Change tag")
    FormField("Name, like Work or Movies", name) { name = it.take(24) }
    FlowRow(Modifier.fillMaxWidth().padding(6.dp, 8.dp), Arrangement.SpaceBetween) {
        inks.indices.forEach { i ->
            val here = Math.floorMod(color, inks.size) == i
            Box(
                Modifier.arrive(small = .3f).size(40.dp).clip(CircleShape).background(tagInk(i)).selectable(here, role = Role.RadioButton) { color = i }.semantics { contentDescription = inkNames[i] },
                Alignment.Center,
            ) { if (here) Box(Modifier.arrivePop()) { Icon(R.drawable.ic_check_bold, null, look.solid, 18.dp) } }
        }
    }
    Pill("Save", Modifier.fillMaxWidth()) {
        if (name.isBlank()) { store.problem = "Give the tag a name."; return@Pill }
        val id = store.saveTag(tag?.id ?: 0, name, Math.floorMod(color, inks.size))
        (chosen - before.toSet()).let { if (it.isNotEmpty()) store.tagChats(it, id, true) }
        (before - chosen.toSet()).let { if (it.isNotEmpty()) store.tagChats(it, id, false) }
        close()
    }
    if (tag != null) SheetRow(R.drawable.ic_trash, "Delete this tag", true) { store.removeTag(tag.id); close() }
    Section("Chats with this tag")
    FormField("Find a chat", query) { query = it }
    // Chosen ones first, as they were when the sheet opened, so nothing jumps while tapping.
    val all = remember(on, tag?.id) { store.everyChat().sortedByDescending { it.id in before } }
    all.filter { it.title.contains(query.trim(), true) }.take(80).forEach { c ->
        val yes = c.id in chosen
        Row(
            Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).selectable(yes, role = Role.Checkbox) { if (!chosen.remove(c.id)) chosen += c.id }.padding(8.dp),
            Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
        ) {
            Face(c.id, c.title, c.avatar, 40.dp)
            Txt(c.title, Modifier.weight(1f), 16, FontWeight.Medium, lines = 1)
            if (yes) Box(Modifier.arrivePop()) { Icon(R.drawable.ic_check_circle_fill, "Chosen", look.accent) }
        }
    }
}

/** Chats under the first of their tags, in the order of the tags, and the untagged ones last. */
fun byTag(chats: List<ChatRow>, tags: List<Tag>): List<Pair<Tag?, List<ChatRow>>> {
    val groups = chats.groupBy { it.tags.firstOrNull()?.id }
    return (tags.map<Tag, Tag?> { it } + null).mapNotNull { t -> groups[t?.id]?.let { t to it } }
}

/** A guess about a stranger. It leaves once they are saved or the user says it is wrong. */
@Composable
fun SpamMark() = Txt(
    "SPAM", Modifier.clip(RoundedCornerShape(7.dp)).background(Color(0xFFD02A1E)).padding(6.dp, 1.dp).semantics { contentDescription = "Likely spam" },
    11, FontWeight.Bold, Color.White, 1,
)

/** What can be done about someone who is not in the contacts. */
@Composable
fun StrangerRows(store: Store, chat: ChatRow, done: () -> Unit, save: () -> Unit) {
    if (chat.unsaved) SheetRow(R.drawable.ic_user, "Save to contacts", tap = save)
    if (chat.spam) SheetRow(R.drawable.ic_shield_check, "Not spam") { store.setSpam(chat.id, false); done() }
    else if (chat.unsaved && store.pref("spam-tags") == "1") SheetRow(R.drawable.ic_warning_circle_bold, "Mark as spam") { store.setSpam(chat.id, true); done() }
}

@Composable
fun androidx.compose.foundation.layout.ColumnScope.SaveForm(store: Store, chat: ChatRow, done: () -> Unit) {
    val named = chat.title.any { it.isLetter() }
    Form("Save to contacts", listOf(Triple("First name", if (named) chat.title.substringBefore(' ') else "", false), Triple("Last name", if (named) chat.title.substringAfter(' ', "") else "", false)), "Save") {
        if (it[0].isBlank()) store.problem = "A first name is needed." else { store.saveContact(chat.userId, it[0].trim(), it[1].trim()); done() }
    }
}
