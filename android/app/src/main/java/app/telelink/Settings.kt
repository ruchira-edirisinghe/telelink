package app.telelink

import android.content.Intent
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.telelink_core.Outgoing
import uniffi.telelink_core.Page as SettingsPage
import uniffi.telelink_core.Row as Setting
import uniffi.telelink_core.RowKind

/** The first settings page, under its own tab and behind the picture at the top right. */
@Composable
fun SettingsScreen(store: Store) {
    var asking by remember { mutableStateOf<Pair<String, Setting>?>(null) }
    var accounts by remember { mutableStateOf(false) }
    val page = store.page("root") ?: return
    val keys = androidx.compose.ui.platform.LocalSoftwareKeyboardController.current
    var query by androidx.compose.runtime.saveable.rememberSaveable { mutableStateOf("") }
    val hits = remember(query, store.revision) { if (query.isBlank()) emptyList() else store.findSettings(query).filter { !(store.demo && it.row == "log-out") } }
    Box(Modifier.fillMaxSize()) {
        Page("Settings", head = { Field(query, "Search settings", Modifier.fillMaxWidth().resting(androidx.compose.foundation.shape.CircleShape), R.drawable.ic_magnifying_glass) { query = it } }) {
            if (query.isNotBlank()) {
                if (hits.isEmpty()) item { Blank(R.drawable.art_empty, "Nothing found", "Try another word, such as sound or font.") }
                else item(query) { Group { hits.forEach { h -> Line(icon(h.icon), h.title, h.path) {
                    // The row is lit for a moment, so nobody has to look for it again.
                    store.lit = h.row
                    query = ""
                    keys?.hide()
                    if (h.page != "root") store.openPage(h.page)
                } } } }
                return@Page
            }
            item { Me(store) }
            item { Group { Line(R.drawable.ic_user_circle_fill, "Accounts", if (store.accounts.size > 1) "${store.accounts.size} accounts. Hold your picture to switch" else "Add another one", tint = 1) { accounts = true } } }
            item { Group { Line(R.drawable.ic_sparkle, "AI assistants", if (store.helperOn) "One answers on this phone" else "Let one answer for you, without your computer") { store.openPage("ai") } } }
            if (store.demo) item {
                Row(
                    Modifier.fillMaxWidth().clip(Card).background(Brush.verticalGradient(listOf(look.mine, look.mineTo))).clickable(role = Role.Button) { store.leaveDemo() }.padding(18.dp, 15.dp),
                    Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
                ) {
                    Icon(R.drawable.ic_sign_out, null, look.onMine)
                    Column { Txt("Leave sample chats", size = 16, weight = FontWeight.SemiBold, color = look.onMine); Txt("Go to the login screen", size = 14, color = look.mineMuted) }
                }
            }
            rows(store, if (store.demo) page.copy(sections = page.sections.map { s -> s.copy(rows = s.rows.filter { it.id != "log-out" }) }) else page) { asking = it }
            item {
                val state = if (store.offline) "No internet" else if (store.slow) "Reconnecting" else "Connected"
                Txt("$state\nTeleLink ${BuildConfig.VERSION_NAME}, an independent app that uses the Telegram API.", Modifier.padding(8.dp, 12.dp), 13, color = look.muted)
            }
        }
        Asking(store, asking) { asking = null }
        Accounts(store, accounts) { accounts = false }
    }
}

@Composable
private fun Me(store: Store) {
    val pick = pickPhoto(store)
    val name = store.myName().ifBlank { "You" }
    Row(Modifier.arrive().fillMaxWidth().resting().clickable { store.openPage("profile") }.padding(16.dp), Arrangement.spacedBy(15.dp), Alignment.CenterVertically) {
        Face(store.myId(), name, store.myPhoto(), 68.dp)
        Column(Modifier.weight(1f)) {
            Txt(name, size = 22, weight = FontWeight.SemiBold, lines = 1)
            Txt(if (store.demo) "Looking around with sample chats" else "Edit your profile", size = 14, color = look.muted)
        }
        Soft(R.drawable.ic_camera, "Change your photo") { pick() }
    }
}

/** A page about a person, a group or a message, over whatever is on the screen. */
@Composable
fun Cards(store: Store) {
    var asking by remember { mutableStateOf<Pair<String, Setting>?>(null) }
    var last by remember { mutableStateOf("") }
    store.cards.lastOrNull()?.let { last = it }
    Sheet(store.cards.isNotEmpty(), { store.cards.removeLastOrNull() }) {
        val page = store.page(last) ?: return@Sheet
        val who = last.removePrefix("person/").takeIf { it != last }?.substringBefore('/')?.toLongOrNull()
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
            if (store.cards.size > 1) Round(R.drawable.ic_caret_left, "Back", size = 40.dp, fill = Color.Transparent) { store.cards.removeLastOrNull() }
            Box(Modifier.weight(1f)) { if (who == null) SheetTitle(page.title) }
            Round(R.drawable.ic_x, "Close", size = 40.dp, fill = Color.Transparent) { store.cards.clear() }
        }
        val high = (androidx.compose.ui.platform.LocalConfiguration.current.screenHeightDp * .7f).dp
        androidx.compose.foundation.lazy.LazyColumn(Modifier.heightIn(max = high), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (who != null) item { Column(Modifier.fillMaxWidth().padding(bottom = 8.dp), Arrangement.spacedBy(5.dp), Alignment.CenterHorizontally) {
                val p = store.person(who)
                val name = p?.name.orEmpty().ifBlank { page.title }
                Face(who, name, p?.avatar, 96.dp, p?.online == true)
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                    Txt(name, Modifier.weight(1f, false), 22, FontWeight.Bold, align = androidx.compose.ui.text.style.TextAlign.Center)
                    if (p != null) Badges(store, p.verified, p.premium, p.status, 20.dp)
                }
                if (p?.online == true) Txt("online", size = 14, color = look.accent)
            } }
            if (page.loading) item { Box(Modifier.fillMaxWidth().padding(14.dp), Alignment.Center) { Dots(look.accent, 7.dp) } }
            rows(store, page) { asking = it }
        }
    }
    Asking(store, asking) { asking = null }
    val frame = pickPhoto(store) { path -> store.framing?.let { store.chatPhoto(it, path) } }
    LaunchedEffect(store.framing) { if (store.framing != null) frame() }
}

/** Follows a row that leads somewhere. */
private fun lead(store: Store, context: android.content.Context, to: String) {
    when {
        to.startsWith("open:") -> openLink(context, to.removePrefix("open:"))
        to.startsWith("status:") -> if (store.isPremium || store.demo) store.dressing = true else store.problem = "Telegram gives an emoji next to the name only to accounts with Premium."
        to.startsWith("photo:") -> { store.framing = null; store.framing = to.removePrefix("photo:").toLongOrNull() }
        store.follow(to) -> {}
        store.cards.isNotEmpty() || store.pages.isEmpty() && store.open != null || to.startsWith("person/") || to.startsWith("message/") -> store.card(to)
        else -> store.openPage(to)
    }
}

/** Some words of the core are for the app to say: `at:` and a time becomes that time here. */
@Composable
private fun said(text: String): String = if (!text.startsWith("at:")) text else text.removePrefix("at:").toLongOrNull()?.let {
    "${java.text.SimpleDateFormat("d MMMM yyyy", java.util.Locale.ENGLISH).format(it * 1000)}, ${clock(it)}"
} ?: text

/** Any other settings page. The core says what is on it. */
@Composable
fun SettingsPageScreen(store: Store, id: String) {
    var asking by remember { mutableStateOf<Pair<String, Setting>?>(null) }
    var tag by remember { mutableStateOf<uniffi.telelink_core.Tag?>(null) }
    var tagging by remember { mutableStateOf(false) }
    val page = store.page(id) ?: return
    val context = LocalContext.current
    Together(id) { Box(Modifier.fillMaxSize().background(look.base)) {
        Water()
        Page(page.title, 24.dp, { if (page.loading) Txt("Reading your settings", size = 14, color = look.muted) }, start = 72.dp) {
            if (page.intro.isNotEmpty()) item {
                Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 4.dp), Arrangement.spacedBy(6.dp), Alignment.CenterHorizontally) {
                    icon("/" + page.picture)?.let { Art(it, 132.dp) }
                    Txt(page.intro, color = look.muted, align = androidx.compose.ui.text.style.TextAlign.Center)
                }
            }
            if (id == "profile") item { MyPictures(store) }
            if (id == "look" || id == "look-more") item { Sample(store) }
            if (id == "look") item { Themes(store) }
            if (id == "tags") item { TagsPage(store) { tag = it; tagging = true } }
            if (id == "wallpaper" || id.startsWith("wallpaper/")) item { Wallpapers(store, id.removePrefix("wallpaper").removePrefix("/")) }
            rows(store, page) { asking = it }
            if (id == "notifications") item {
                val alerts = (context.applicationContext as TeleLinkApp).alerts
                Group {
                    if (!alerts.fullScreen) Line(R.drawable.ic_phone, "Let calls fill the screen", "Android asks for this once. Without it, a call is only a small notification.") { alerts.allowFullScreen() }
                    Line(R.drawable.ic_bell, "Sounds and vibration", "Opens this phone's own settings") {
                        context.startActivity(Intent(android.provider.Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(android.provider.Settings.EXTRA_APP_PACKAGE, context.packageName))
                    }
                    Line(R.drawable.ic_lightning, "Let TeleLink run in the background", "Needed on some phones, so messages arrive while it is closed") { allowBackground(context) }
                }
            }
        }
        Box(Modifier.statusBarsPadding().padding(12.dp, 8.dp)) { Round(R.drawable.ic_caret_left, "Back", fill = look.solid) { store.closePage() } }
        Asking(store, asking) { asking = null }
        TagEditor(store, tagging, tag) { tagging = false }
    } }
}

private fun LazyListScope.rows(store: Store, page: SettingsPage, ask: (Pair<String, Setting>) -> Unit) {
    page.sections.forEach { s ->
        if (s.title.isNotEmpty()) item { Section(s.title) }
        if (s.rows.isNotEmpty()) item { Group {
            if (s.chart.isNotEmpty()) Ring(s.chart)
            s.rows.forEach { row ->
                val light by androidx.compose.animation.core.animateFloatAsState(if (store.lit == row.id && row.id.isNotEmpty()) .24f else 0f, androidx.compose.animation.core.tween(400))
                if (store.lit == row.id) androidx.compose.runtime.LaunchedEffect(row.id) { kotlinx.coroutines.delay(2000); store.lit = null }
                Box(Modifier.background(look.accent.copy(alpha = light))) { SettingLine(store, page.id, row, ask) }
            }
        } }
        if (s.note.isNotEmpty()) item { Txt(s.note, Modifier.padding(horizontal = 8.dp), 13, color = look.muted) }
    }
}

@Composable
private fun Group(content: @Composable ColumnScope.() -> Unit) = Column(Modifier.arrive().fillMaxWidth().resting().padding(vertical = 5.dp), content = content)

@android.annotation.SuppressLint("DiscouragedApi")
@Composable
private fun icon(name: String): Int? {
    val context = LocalContext.current
    // The core names icons, not Android's numbers for them.
    return remember(name) { if (name.isEmpty()) null else context.resources.getIdentifier(if (name[0] == '/') name.drop(1) else "ic_" + name.replace('-', '_'), "drawable", context.packageName).takeIf { it != 0 } }
}

@Composable
private fun SettingLine(store: Store, page: String, r: Setting, ask: (Pair<String, Setting>) -> Unit) {
    val context = LocalContext.current
    val who = r.icon.removePrefix("face:").takeIf { it != r.icon }?.toLongOrNull()
    when (val k = r.kind) {
        is RowKind.Choice -> when {
            r.id == "pref/font" -> Fonts(k) { store.set(page, r.id, listOf(it)) }
            r.id == "pref/text" -> Steps(r, k) { store.set(page, r.id, listOf(it)) }
            k.options.size < 5 && k.options.sumOf { it.label.length } < 30 -> Segments(r, k) { store.set(page, r.id, listOf(it)) }
            else -> Line(icon(r.icon), r.title, r.detail) { ask(page to r) }
        }
        is RowKind.Toggle -> Row(
            Modifier.fillMaxWidth().toggleable(k.on, role = Role.Switch) { store.set(page, r.id, listOf(if (it) "1" else "0")) }.heightIn(min = 56.dp).padding(18.dp, 9.dp),
            Arrangement.spacedBy(13.dp), Alignment.CenterVertically,
        ) {
            if (who != null) Face(who, r.title, store.person(who)?.avatar, 40.dp)
            Column(Modifier.weight(1f)) {
                Txt(said(r.title), size = 16, weight = FontWeight.Medium)
                if (r.detail.isNotEmpty()) Txt(said(r.detail), size = 14, color = look.muted)
            }
            Switch(k.on)
        }
        is RowKind.Link -> Line(icon(if (r.tint > 0u) r.icon + "-fill" else r.icon) ?: icon(r.icon), r.title, r.detail, tint = r.tint.toInt(), face = who, store = store) { lead(store, context, k.page) }
        is RowKind.Action if r.id == "settings-save" -> {
            val go = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) { if (it != null) store.saveSettings(it) }
            Line(icon(r.icon), r.title, r.detail, store = store) { store.pick { go.launch("TeleLink settings.json") } }
        }
        // Some file managers call it a text and some nothing at all, so every file can be picked.
        is RowKind.Action if r.id == "settings-load" -> {
            val go = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { if (it != null) store.loadSettings(it) }
            Line(icon(r.icon), r.title, r.detail, store = store) { store.pick { go.launch(arrayOf("*/*")) } }
        }
        is RowKind.Action -> Line(icon(r.icon), r.title, r.detail, k.danger, r.tint.toInt(), who, store) { if (k.confirm.isEmpty()) store.set(page, r.id, emptyList()) else ask(page to r) }
        is RowKind.Info -> Line(icon(r.icon), r.title, r.detail, face = who, store = store)
        else -> {
            if (r.id == "settings-save-ai") {
                val go = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) { if (it != null) store.saveSettings(it, true) else store.toSave = null }
                androidx.compose.runtime.LaunchedEffect(store.toSave) { if (store.toSave != null) store.pick { go.launch("TeleLink settings.json") } }
            }
            Line(icon(r.icon), r.title, r.detail, face = who, store = store) { ask(page to r) }
        }
    }
}

@Composable
private fun Asking(store: Store, asked: Pair<String, Setting>?, close: () -> Unit) {
    var last by remember { mutableStateOf(asked) }
    if (asked != null) last = asked
    Sheet(asked != null, close) {
        val (page, r) = last ?: return@Sheet
        fun set(v: List<String>) { store.set(page, r.id, v); close() }
        when (val k = r.kind) {
            is RowKind.Choice -> {
                SheetTitle(r.title)
                k.options.forEach { SheetRow(null, it.label, mark = it.value == k.selected) { set(listOf(it.value)) } }
            }
            is RowKind.Form -> Form(r.title, k.fields.map { Triple(it.label, it.value, it.secret) }, k.submit, ::set)
            is RowKind.Action -> {
                SheetTitle(k.confirm)
                SheetRow(R.drawable.ic_check_bold, "Yes", k.danger) { set(emptyList()) }
                SheetRow(R.drawable.ic_x, "Cancel") { close() }
            }
            is RowKind.Chats -> {
                val chosen = remember(r.id) { mutableStateListOf(*k.selected.toTypedArray()) }
                SheetTitle(r.title)
                var find by remember(r.id) { mutableStateOf("") }
                Field(find, "Search", Modifier.fillMaxWidth().clip(CircleShape).background(look.muted.copy(alpha = .14f)), R.drawable.ic_magnifying_glass) { find = it }
                // Only people can be members, admins or friends.
                val people = "people" in r.id
                val all = remember(find, r.id) { store.everyChat().filter { (!people || it.kind == uniffi.telelink_core.ChatKind.PERSON) && it.title.contains(find.trim(), true) } }
                androidx.compose.foundation.lazy.LazyColumn(Modifier.heightIn(max = 380.dp)) { items(all.size, { all[it].id }) { i -> val c = all[i]; Pick(c, c.id in chosen) { if (!chosen.remove(c.id)) chosen += c.id } } }
                Pill("Save", Modifier.fillMaxWidth()) { set(chosen.map { it.toString() }) }
            }
            else -> {}
        }
    }
}

/** Every theme as a small picture of itself on its own background, Telegram's first. */
@Composable
fun Themes(store: Store) {
    val now = store.theme(look.dark)?.id
    val all = store.themes(look.dark)
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        listOf(true to "From Telegram", false to "TeleLink").forEach { (telegram, title) ->
            Section(title)
            Row(Modifier.fillMaxWidth().bleed(14.dp).horizontalScroll(rememberScrollState()).padding(horizontal = 14.dp, vertical = 3.dp), Arrangement.spacedBy(10.dp)) {
                all.filter { it.telegram == telegram }.forEach { t ->
                    val p = remember(t.colors) { t.colors.palette }
                    val on = now == t.id
                    Column(
                        Modifier.width(92.dp).clip(RoundedCornerShape(22.dp)).selectable(on, role = Role.RadioButton) { store.setPref("theme", t.id) }.padding(3.dp),
                        Arrangement.spacedBy(7.dp), Alignment.CenterHorizontally,
                    ) {
                        Box(Modifier.size(86.dp, 112.dp).clip(RoundedCornerShape(20.dp)).background(p.base)) {
                            androidx.compose.runtime.CompositionLocalProvider(LocalLook provides p) { Wall(t.wallpaper, Modifier.fillMaxSize(), true) }
                            Box(Modifier.align(Alignment.CenterStart).offset(9.dp, (-16).dp).size(46.dp, 20.dp).clip(RoundedCornerShape(9.dp, 9.dp, 9.dp, 3.dp)).background(p.theirs))
                            Box(Modifier.align(Alignment.CenterEnd).offset((-9).dp, 12.dp).size(48.dp, 20.dp).clip(RoundedCornerShape(9.dp, 9.dp, 3.dp, 9.dp)).background(Brush.verticalGradient(listOf(p.mine, p.mineTo))))
                            if (on) Box(Modifier.align(Alignment.TopEnd).padding(7.dp).arrivePop().size(24.dp).clip(CircleShape).background(p.accent), Alignment.Center) { Icon(R.drawable.ic_check_bold, "Chosen", p.onAccent, 14.dp) }
                        }
                        Txt(t.name, size = 13, weight = if (on) FontWeight.SemiBold else FontWeight.Medium, color = if (on) look.accent else look.text, lines = 1)
                    }
                }
            }
        }
    }
}

/** Two bubbles on the chosen background, to see what a choice does. */
@Composable
private fun Sample(store: Store) = Box(Modifier.fillMaxWidth().height(136.dp).clip(Card)) {
    Behind(store, "")
    Column(Modifier.fillMaxSize().padding(horizontal = 10.dp), Arrangement.Center) {
        val m = remember { sample("How does this look?", false) to sample("Very nice!", true) }
        Bubble(m.first, false, true, false, store, still = true)
        Bubble(m.second, false, true, false, store, still = true)
    }
}

private fun sample(text: String, mine: Boolean) = uniffi.telelink_core.MessageRow(
    id = if (mine) 2 else 1, chatId = 0, senderId = 0, sender = if (mine) "" else "Asha", face = null, role = "", text = text, time = System.currentTimeMillis() / 1000, outgoing = mine,
    delivery = if (mine) uniffi.telelink_core.Delivery.READ else uniffi.telelink_core.Delivery.RECEIVED, body = uniffi.telelink_core.Body.TEXT,
    seconds = 0u, media = null, reply = null, reactions = emptyList(), forwarded = null, edited = false, link = null, poll = null, once = false, buttons = emptyList(),
    spans = emptyList(), origin = 0, originMessage = 0, spoiler = false, above = false, album = 0, pinned = false, views = 0u, answers = 0u, thread = false, signature = "",
    effect = 0, premium = false, status = 0, accent = 0, verified = false,
)

/** All answers next to each other, if they are few and short. */
@Composable
private fun Segments(r: Setting, k: RowKind.Choice, pick: (String) -> Unit) = Column(Modifier.fillMaxWidth().padding(16.dp, 9.dp), Arrangement.spacedBy(9.dp)) {
    Row(horizontalArrangement = Arrangement.spacedBy(13.dp), verticalAlignment = Alignment.CenterVertically) {
        icon(r.icon)?.let { Icon(it, null, look.accent, 22.dp) }
        Txt(r.title, size = 16, weight = FontWeight.Medium)
    }
    val at by androidx.compose.animation.core.animateFloatAsState(k.options.indexOfFirst { it.value == k.selected }.coerceAtLeast(0).toFloat(), androidx.compose.animation.core.spring(.75f, 500f))
    val ink = look.accent
    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(15.dp)).background(look.muted.copy(alpha = .16f)).padding(3.dp).drawBehind {
        val w = size.width / k.options.size
        drawRoundRect(ink, androidx.compose.ui.geometry.Offset(at * w, 0f), androidx.compose.ui.geometry.Size(w, size.height), androidx.compose.ui.geometry.CornerRadius(12.dp.toPx()))
    }) {
        k.options.forEach { o ->
            val on = o.value == k.selected
            Box(Modifier.weight(1f).clip(RoundedCornerShape(12.dp)).selectable(on, role = Role.RadioButton) { pick(o.value) }.heightIn(min = 40.dp).padding(3.dp), Alignment.Center) {
                // They share one line, so they grow less than the rest.
                CompositionLocalProvider(LocalTextScale provides LocalTextScale.current.coerceAtMost(1.1f)) {
                    Txt(o.label, size = 13, weight = FontWeight.SemiBold, color = if (on) look.onAccent else look.text, lines = 1)
                }
            }
        }
    }
}

/** Sizes from small to large, as steps on a line. */
@Composable
private fun Steps(r: Setting, k: RowKind.Choice, pick: (String) -> Unit) = Column(Modifier.fillMaxWidth().padding(16.dp, 9.dp), Arrangement.spacedBy(4.dp)) {
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(13.dp), Alignment.CenterVertically) {
        icon(r.icon)?.let { Icon(it, null, look.accent, 22.dp) }
        Txt(r.title, Modifier.weight(1f), 16, FontWeight.Medium)
        Txt(r.detail, size = 14, color = look.muted)
    }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Txt("A", size = 13, color = look.muted)
        val now = k.options.indexOfFirst { it.value == k.selected }.coerceAtLeast(0)
        val at by androidx.compose.animation.core.animateFloatAsState(now.toFloat(), androidx.compose.animation.core.spring(.75f, 500f))
        val (on, off) = look.accent to look.muted.copy(alpha = .35f)
        Row(Modifier.weight(1f).drawBehind {
            val step = size.width / k.options.size
            val y = size.height / 2
            fun x(i: Float) = step * (i + .5f)
            drawLine(off, androidx.compose.ui.geometry.Offset(x(0f), y), androidx.compose.ui.geometry.Offset(x(k.options.size - 1f), y), 4.dp.toPx())
            drawLine(on, androidx.compose.ui.geometry.Offset(x(0f), y), androidx.compose.ui.geometry.Offset(x(at), y), 4.dp.toPx())
            k.options.indices.forEach { drawCircle(if (it <= at) on else off, 4.dp.toPx(), androidx.compose.ui.geometry.Offset(x(it.toFloat()), y)) }
            drawCircle(on, 10.dp.toPx(), androidx.compose.ui.geometry.Offset(x(at), y))
        }) {
            k.options.forEach { o -> Box(Modifier.weight(1f).height(44.dp).selectable(o.value == k.selected, role = Role.RadioButton) { pick(o.value) }.semantics { contentDescription = o.label }) }
        }
        Txt("A", size = 22, color = look.muted)
    }
}

/** Every font shows itself. */
@Composable
private fun Fonts(k: RowKind.Choice, pick: (String) -> Unit) = Column(Modifier.padding(8.dp, 4.dp), Arrangement.spacedBy(6.dp)) {
    k.options.chunked(3).forEach { row ->
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            row.forEach { o ->
                val on = o.value == k.selected
                androidx.compose.runtime.CompositionLocalProvider(LocalFont provides typeface(o.value)) {
                    Column(
                        Modifier.weight(1f).clip(RoundedCornerShape(16.dp)).background(look.accent.copy(alpha = if (on) .18f else 0f)).selectable(on, role = Role.RadioButton) { pick(o.value) }.padding(vertical = 10.dp),
                        Arrangement.spacedBy(2.dp), Alignment.CenterHorizontally,
                    ) {
                        Box(Modifier.height(36.dp), Alignment.Center) { Txt("Aa", size = 25, weight = FontWeight.SemiBold, color = if (on) look.accent else look.text) }
                        Txt(o.label, size = 13, weight = FontWeight.Medium, color = if (on) look.accent else look.muted, lines = 1)
                    }
                }
            }
        }
    }
}

private val rings = listOf(0xFF257DE0, 0xFFF47230, 0xFF00B894, 0xFF6A4CE2, 0xFFEE7FAC, 0xFF008A17).map(::Color) to listOf(0xFF338CED, 0xFFE76624, 0xFF00A888, 0xFF9887EF, 0xFFE24D8B, 0xFF0AAC23).map(::Color)

/** What takes how much, as a ring with its words beside it. */
@Composable
private fun Ring(parts: List<uniffi.telelink_core.Slice>) {
    val inks = if (look.dark) rings.second else rings.first
    val all = parts.sumOf { it.value }.coerceAtLeast(1)
    val grown = remember { androidx.compose.animation.core.Animatable(if (Pace.on) 0f else 1f) }
    androidx.compose.runtime.LaunchedEffect(Unit) { grown.animateTo(1f, androidx.compose.animation.core.tween(700)) }
    Row(Modifier.fillMaxWidth().padding(16.dp, 12.dp), Arrangement.spacedBy(18.dp), Alignment.CenterVertically) {
        Box(Modifier.size(116.dp).drawBehind {
            val w = 14.dp.toPx()
            val gap = if (parts.size > 1) 5f else 0f
            var from = -90f
            parts.forEachIndexed { i, s ->
                val turn = 360f * s.value / all * grown.value
                drawArc(inks[i % 6], from + gap / 2, (turn - gap).coerceAtLeast(1.5f), false, androidx.compose.ui.geometry.Offset(w / 2, w / 2), androidx.compose.ui.geometry.Size(size.width - w, size.height - w), style = androidx.compose.ui.graphics.drawscope.Stroke(w))
                from += turn
            }
        }, Alignment.Center) { Txt(android.text.format.Formatter.formatShortFileSize(LocalContext.current, parts.sumOf { it.value }), size = 16, weight = FontWeight.Bold) }
        Column(Modifier.weight(1f), Arrangement.spacedBy(7.dp)) {
            parts.forEachIndexed { i, s ->
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.size(9.dp).clip(CircleShape).background(inks[i % 6]))
                    Txt(s.label, Modifier.weight(1f), 14)
                    Txt(s.shown, size = 14, color = look.muted)
                }
            }
        }
    }
}

/** The user's own pictures: look through them, add one, make an older one the main one, remove one. */
@Composable
private fun MyPictures(store: Store) {
    val me = store.myId()
    androidx.compose.runtime.LaunchedEffect(me) { store.lookAt(me) }
    val all = if (store.slides.first == me) store.slides.second else emptyList()
    var at by remember { mutableStateOf(0) }
    var removing by remember { mutableStateOf<Long?>(null) }
    val pick = pickPhoto(store)
    Column(verticalArrangement = Arrangement.spacedBy(9.dp)) {
        if (all.isEmpty()) Box(Modifier.fillMaxWidth(), Alignment.Center) { Face(me, store.myName().ifBlank { "You" }, store.myPhoto(), 128.dp) }
        else Slides(store, all, "you") { at = it }
        Group {
            Line(R.drawable.ic_camera, if (all.isEmpty()) "Add a profile picture" else "Add another picture", "Your older ones stay, and people can look through them") { pick() }
            all.getOrNull(at)?.let { shown ->
                if (at > 0) Line(R.drawable.ic_check_circle, "Make this my main picture", null) { store.usePicture(shown.id) }
                if (removing == shown.id) Line(R.drawable.ic_trash, "Tap again to remove it", null, true) { removing = null; store.removePicture(shown.id) }
                else Line(R.drawable.ic_trash, "Remove this picture", null, true) { removing = shown.id }
            }
        }
    }
}

/** Lets the user choose a photo and makes it their profile picture. */
@Composable
private fun pickPhoto(store: Store, use: (String) -> Unit = { store.photo(it) }): () -> Unit {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        if (uri != null) scope.launch {
            val f = withContext(Dispatchers.IO) { fetch(context, uri)?.let { outgoing(context, it, "image/jpeg", "") } }
            (f as? Outgoing.Photo)?.let { use(it.path) } ?: run { store.problem = "That picture could not be read." }
        }
    }
    return { pick.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) }
}

@Composable
fun Switch(on: Boolean) {
    val x by animateDpAsState(if (on) 23.dp else 3.dp, androidx.compose.animation.core.spring(.6f, 500f))
    val fill by androidx.compose.animation.animateColorAsState(if (on) look.accent else look.muted.copy(alpha = .45f))
    val knob by androidx.compose.animation.animateColorAsState(if (on) look.onAccent else look.solid)
    Box(Modifier.width(50.dp).height(30.dp).clip(CircleShape).background(fill)) {
        Box(Modifier.offset(x = x, y = 3.dp).size(24.dp).clip(CircleShape).background(knob))
    }
}

private val tiles = listOf(0xFF5F6B7A, 0xFF2F7DE1, 0xFF1F8F4E, 0xFFD0572A, 0xFF7C5CD6, 0xFFC93F7B, 0xFF13868D, 0xFFC93C3C, 0xFF5F6B7A).map(::Color)

/** `tint` 1 to 8 puts the icon on a coloured tile, for the first page. */
@Composable
private fun Line(icon: Int?, title: String, text: String?, danger: Boolean = false, tint: Int = 0, face: Long? = null, store: Store? = null, tap: (() -> Unit)? = null) {
    val ink = if (danger) look.danger else look.text
    Row(
        Modifier.fillMaxWidth().then(if (tap != null) Modifier.clickable(role = Role.Button, onClick = tap) else Modifier).heightIn(min = 56.dp).padding(18.dp, 9.dp),
        Arrangement.spacedBy(15.dp), Alignment.CenterVertically,
    ) {
        if (face != null) Face(face, title, store?.person(face)?.avatar, 40.dp)
        else if (icon != null && tint > 0) Box(Modifier.size(34.dp).clip(RoundedCornerShape(11.dp)).background(tiles[tint.coerceAtMost(8)]), Alignment.Center) { Icon(icon, null, Color.White, 20.dp) }
        else if (icon != null) Icon(icon, null, if (danger) ink else look.accent, 23.dp)
        Column(Modifier.weight(1f)) {
            Txt(said(title), size = 16, weight = FontWeight.Medium, color = ink)
            if (!text.isNullOrEmpty() && !text.startsWith("state:")) Txt(said(text), size = 14, color = look.muted)
        }
        if (text?.startsWith("state:") == true) {
            val on = text == "state:on"
            Txt(if (on) "ACTIVE" else "INACTIVE", Modifier.clip(CircleShape).background(Color(if (on) 0xFF1F8F4E else 0xFFC93C3C)).padding(11.dp, 5.dp), 12, FontWeight.Bold, Color.White)
        }
        if (tap != null && !danger) Icon(R.drawable.ic_caret_right, null, look.muted, 15.dp)
    }
}
