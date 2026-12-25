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
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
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
    Box(Modifier.fillMaxSize()) {
        Page("Settings") {
            item { Me(store) }
            item { Group { Line(R.drawable.ic_user_circle, "Accounts", if (store.accounts.size > 1) "${store.accounts.size} accounts. Hold your picture to switch" else "Add another one") { accounts = true } } }
            if (store.demo) item {
                Row(
                    Modifier.fillMaxWidth().clip(Card).background(look.mine).clickable(role = Role.Button) { store.leaveDemo() }.padding(18.dp, 15.dp),
                    Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
                ) {
                    Icon(R.drawable.ic_sign_out, null, look.onMine)
                    Column { Txt("Leave sample chats", size = 16, weight = FontWeight.SemiBold, color = look.onMine); Txt("Go to the login screen", size = 14, color = look.mineMuted) }
                }
            }
            rows(store, if (store.demo) page.copy(sections = page.sections.map { s -> s.copy(rows = s.rows.filter { it.id != "log-out" }) }) else page) { asking = it }
            item {
                val fixes = store.reconnects().size
                val state = if (store.offline) "No internet" else if (store.slow) "Reconnecting" else "Connected"
                Txt("$state. Reconnected by itself $fixes ${if (fixes == 1) "time" else "times"} since the app opened.\nTeleLink ${BuildConfig.VERSION_NAME}, an independent app that uses the Telegram API.", Modifier.padding(8.dp, 12.dp), 13, color = look.muted)
            }
        }
        Asking(store, asking) { asking = null }
        Accounts(store, accounts) { accounts = false }
    }
}

@Composable
private fun Me(store: Store) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        if (uri != null) scope.launch {
            val f = withContext(Dispatchers.IO) { fetch(context, uri)?.let { outgoing(context, it, "image/jpeg", "") } }
            (f as? Outgoing.Photo)?.let { store.photo(it.path) } ?: run { store.problem = "That picture could not be read." }
        }
    }
    val name = store.myName().ifBlank { "You" }
    Row(Modifier.arrive().fillMaxWidth().clip(Card).background(look.card).clickable { store.openPage("profile") }.padding(16.dp), Arrangement.spacedBy(15.dp), Alignment.CenterVertically) {
        Face(store.myId(), name, store.myPhoto(), 68.dp)
        Column(Modifier.weight(1f)) {
            Txt(name, size = 22, weight = FontWeight.SemiBold, lines = 1)
            Txt(if (store.demo) "Looking around with sample chats" else "Edit your profile", size = 14, color = look.muted)
        }
        Soft(R.drawable.ic_camera, "Change your photo") { pick.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) }
    }
}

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
        if (s.rows.isNotEmpty()) item { Group { s.rows.forEach { SettingLine(store, page.id, it, ask) } } }
        if (s.note.isNotEmpty()) item { Txt(s.note, Modifier.padding(horizontal = 8.dp), 13, color = look.muted) }
    }
}

@Composable
private fun Group(content: @Composable ColumnScope.() -> Unit) = Column(Modifier.arrive().fillMaxWidth().clip(Card).background(look.card).padding(vertical = 5.dp), content = content)

@android.annotation.SuppressLint("DiscouragedApi")
@Composable
private fun icon(name: String): Int? {
    val context = LocalContext.current
    // The core names icons, not Android's numbers for them.
    return remember(name) { if (name.isEmpty()) null else context.resources.getIdentifier("ic_" + name.replace('-', '_'), "drawable", context.packageName).takeIf { it != 0 } }
}

@Composable
private fun SettingLine(store: Store, page: String, r: Setting, ask: (Pair<String, Setting>) -> Unit) {
    val context = LocalContext.current
    when (val k = r.kind) {
        is RowKind.Toggle -> Row(
            Modifier.fillMaxWidth().toggleable(k.on, role = Role.Switch) { store.set(page, r.id, listOf(if (it) "1" else "0")) }.heightIn(min = 56.dp).padding(18.dp, 9.dp),
            Arrangement.spacedBy(13.dp), Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f)) {
                Txt(r.title, size = 16, weight = FontWeight.Medium)
                if (r.detail.isNotEmpty()) Txt(r.detail, size = 14, color = look.muted)
            }
            Switch(k.on)
        }
        is RowKind.Link -> Line(icon(r.icon), r.title, r.detail) {
            if (k.page.startsWith("open:")) openLink(context, k.page.removePrefix("open:")) else store.openPage(k.page)
        }
        is RowKind.Action -> Line(icon(r.icon), r.title, r.detail, k.danger) { if (k.confirm.isEmpty()) store.set(page, r.id, emptyList()) else ask(page to r) }
        is RowKind.Info -> Line(icon(r.icon), r.title, r.detail)
        else -> Line(icon(r.icon), r.title, r.detail) { ask(page to r) }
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
                store.everyChat().forEach { c ->
                    val on = c.id in chosen
                    Row(
                        Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).selectable(on, role = Role.Checkbox) { if (!chosen.remove(c.id)) chosen += c.id }.padding(8.dp),
                        Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
                    ) {
                        Face(c.id, c.title, c.avatar, 40.dp)
                        Txt(c.title, Modifier.weight(1f), 16, FontWeight.Medium, lines = 1)
                        if (on) Icon(R.drawable.ic_check_circle_fill, "Chosen", look.accent)
                    }
                }
                Pill("Save", Modifier.fillMaxWidth()) { set(chosen.map { it.toString() }) }
            }
            else -> {}
        }
    }
}

val themes = listOf(
    "lagoon" to "Lagoon", "neon" to "Neon", "classic" to "Classic", "orchid" to "Orchid", "sunset" to "Sunset", "forest" to "Forest", "rose" to "Rose", "graphite" to "Graphite",
)

/** Small live pictures of each theme. */
@Composable
fun Themes(store: Store, modifier: Modifier = Modifier) {
    val now = store.pref("theme")
    val dark = look.dark
    Row(modifier.fillMaxWidth().bleed(14.dp).horizontalScroll(rememberScrollState()).padding(horizontal = 14.dp, vertical = 6.dp), Arrangement.spacedBy(10.dp)) {
        themes.forEach { (id, name) ->
            val p = remember(id, dark) { palette(id, dark) }
            Column(
                Modifier.clip(RoundedCornerShape(24.dp)).selectable(now == id, role = Role.RadioButton) { store.setPref("theme", id) }.padding(3.dp),
                Arrangement.spacedBy(7.dp), Alignment.CenterHorizontally,
            ) {
                Box(Modifier.size(84.dp, 118.dp).clip(RoundedCornerShape(21.dp)).background(p.base).background(Brush.linearGradient(listOf(p.sea, p.base, p.sand)))) {
                    Box(Modifier.align(Alignment.CenterStart).offset(9.dp, (-14).dp).size(46.dp, 20.dp).clip(RoundedCornerShape(10.dp)).background(p.theirs))
                    Box(Modifier.align(Alignment.CenterEnd).offset((-9).dp, 12.dp).size(50.dp, 20.dp).clip(RoundedCornerShape(10.dp)).background(p.mine))
                    if (now == id) Box(Modifier.align(Alignment.TopEnd).padding(7.dp).arrivePop().size(22.dp).clip(CircleShape).background(p.accent), Alignment.Center) { Icon(R.drawable.ic_check_bold, "Chosen", p.onAccent, 13.dp) }
                }
                Txt(name, size = 14, weight = if (now == id) FontWeight.SemiBold else FontWeight.Normal)
            }
        }
    }
}

@Composable
private fun Switch(on: Boolean) {
    val x by animateDpAsState(if (on) 23.dp else 3.dp, androidx.compose.animation.core.spring(.6f, 500f))
    val fill by androidx.compose.animation.animateColorAsState(if (on) look.accent else look.muted.copy(alpha = .45f))
    val knob by androidx.compose.animation.animateColorAsState(if (on) look.onAccent else look.solid)
    Box(Modifier.width(50.dp).height(30.dp).clip(CircleShape).background(fill)) {
        Box(Modifier.offset(x = x, y = 3.dp).size(24.dp).clip(CircleShape).background(knob))
    }
}

@Composable
private fun Line(icon: Int?, title: String, text: String?, danger: Boolean = false, tap: (() -> Unit)? = null) {
    val ink = if (danger) look.danger else look.text
    Row(
        Modifier.fillMaxWidth().then(if (tap != null) Modifier.clickable(role = Role.Button, onClick = tap) else Modifier).heightIn(min = 56.dp).padding(18.dp, 9.dp),
        Arrangement.spacedBy(15.dp), Alignment.CenterVertically,
    ) {
        if (icon != null) Icon(icon, null, if (danger) ink else look.accent, 23.dp)
        Column(Modifier.weight(1f)) {
            Txt(title, size = 16, weight = FontWeight.Medium, color = ink)
            if (!text.isNullOrEmpty()) Txt(text, size = 14, color = look.muted)
        }
        if (tap != null && !danger) Icon(R.drawable.ic_caret_right, null, look.muted, 15.dp)
    }
}
