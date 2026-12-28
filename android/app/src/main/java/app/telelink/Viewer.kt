package app.telelink

import androidx.compose.foundation.interaction.collectIsDraggedAsState
import kotlinx.coroutines.launch
import kotlinx.coroutines.delay
import androidx.compose.foundation.layout.aspectRatio
import android.content.ContentValues
import android.content.Context
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import android.widget.VideoView
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChanged
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.telelink_core.Body
import uniffi.telelink_core.ChatKind
import uniffi.telelink_core.MessageRow
import uniffi.telelink_core.Shared

/** Photos and videos on the whole screen. Swiping goes through the others in the chat. */
@Composable
fun Viewer(store: Store, start: MessageRow) {
    val from = if (store.profile && store.shared.any { it.id == start.id }) store.shared.asReversed() else store.messages
    val all = if (start.once) from.filter { it.id == start.id } else from.filter { !it.once && (it.body == Body.PHOTO || it.body == Body.VIDEO || it.body == Body.GIF) }
    val list = if (all.any { it.id == start.id }) all else listOf(start)
    val pager = rememberPagerState(list.indexOfFirst { it.id == start.id }.coerceAtLeast(0)) { list.size }
    var bars by remember { mutableStateOf(true) }
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val now = list.getOrNull(pager.currentPage) ?: return
    fun keep() { now.media?.path?.let { path -> scope.launch { store.problem = if (withContext(Dispatchers.IO) { save(context, File(path), now.body == Body.PHOTO) }) "Saved to your gallery." else "It could not be saved." } } }
    val ask = androidx.activity.compose.rememberLauncherForActivityResult(androidx.activity.result.contract.ActivityResultContracts.RequestPermission()) { if (it) keep() else store.problem = "Saving needs access to your photos." }
    LaunchedEffect(now.id) { now.media?.let { if (it.path == null && !it.active && it.file != 0L) store.download(it.file) } }
    BackHandler(store.viewing != null) { store.viewing = null }
    // Its time starts once it is really on the screen. The copy shown here is already loaded by then.
    if (start.once) LaunchedEffect(now.media?.path) { if (now.media?.path != null) { delay(500); store.opened(start) } }
    CompositionLocalProvider(LocalLook provides DarkLook) {
        Box(Modifier.fillMaxSize().background(Color.Black)) {
            HorizontalPager(pager, Modifier.fillMaxSize(), key = { list[it].id }) { i ->
                val m = list[i]
                val path = m.media?.path
                Box(Modifier.fillMaxSize(), Alignment.Center) {
                    if (path == null) {
                        Picture(m.media?.thumb, null, Modifier.fillMaxSize(), 400, ContentScale.Fit)
                        val media = m.media
                        if (media == null || media.file == 0L) Txt("This sample has no picture behind it.", color = look.muted)
                        else Progress(media.moved, media.size)
                    } else if (m.body == Body.PHOTO) Zoom({ bars = !bars }) { Picture(path, m.text.ifBlank { "Photo" }, Modifier.fillMaxSize(), 2560, ContentScale.Fit) }
                    else if (i == pager.currentPage) Film(path, m.body == Body.GIF, bars) { bars = !bars }
                }
            }
            AnimatedVisibility(bars, Modifier.align(Alignment.TopCenter), fadeIn(), fadeOut()) {
                Row(Modifier.fillMaxWidth().background(Color(0x80000000)).statusBarsPadding().padding(10.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                    Round(R.drawable.ic_caret_left, "Back", fill = Color.Transparent) { store.viewing = null }
                    Column(Modifier.weight(1f)) {
                        Txt(if (now.outgoing) "You" else now.sender, size = 16, weight = FontWeight.SemiBold, lines = 1)
                        Txt("${shortTime(now.time)}, ${pager.currentPage + 1} of ${list.size}", size = 13, color = look.muted, lines = 1)
                    }
                    now.media?.path?.takeIf { !now.once && store.open?.protected != true }?.let { path ->
                        Round(R.drawable.ic_download_simple, "Save to the gallery", fill = Color.Transparent) {
                            val write = android.Manifest.permission.WRITE_EXTERNAL_STORAGE
                            if (Build.VERSION.SDK_INT < 29 && context.checkSelfPermission(write) != android.content.pm.PackageManager.PERMISSION_GRANTED) ask.launch(write) else keep()
                        }
                        Round(R.drawable.ic_arrow_bend_up_right, "Share", fill = Color.Transparent) { openFile(context, path, if (now.body == Body.PHOTO) "image/jpeg" else "video/mp4", true) }
                    }
                }
            }
            if (now.text.isNotBlank()) AnimatedVisibility(bars, Modifier.align(Alignment.BottomCenter), fadeIn(), fadeOut()) {
                Txt(now.text, Modifier.fillMaxWidth().background(Color(0x80000000)).navigationBarsPadding().padding(18.dp, 14.dp).padding(bottom = if (now.body == Body.VIDEO) 74.dp else 0.dp), 16)
            }
        }
    }
}

/** Pinch to zoom, drag to look around, double tap for a closer look. */
@Composable
private fun Zoom(tap: () -> Unit, content: @Composable () -> Unit) {
    var scale by remember { mutableFloatStateOf(1f) }
    var at by remember { mutableStateOf(Offset.Zero) }
    Box(
        Modifier.fillMaxSize()
            .pointerInput(Unit) {
                detectTapGestures(
                    onDoubleTap = { p ->
                        if (scale > 1f) { scale = 1f; at = Offset.Zero } else { scale = 2.6f; at = (Offset(size.width / 2f, size.height / 2f) - p) * 1.6f }
                    },
                    onTap = { tap() },
                )
            }
            .pointerInput(Unit) {
                awaitEachGesture {
                    awaitFirstDown(requireUnconsumed = false)
                    do {
                        val e = awaitPointerEvent()
                        val zoom = e.calculateZoom()
                        // A single finger still turns the page until the picture is zoomed in.
                        if (scale > 1f || e.changes.size > 1) {
                            scale = (scale * zoom).coerceIn(1f, 6f)
                            val x = size.width * (scale - 1) / 2
                            val y = size.height * (scale - 1) / 2
                            at = (at + e.calculatePan()).let { Offset(it.x.coerceIn(-x, x), it.y.coerceIn(-y, y)) }
                            e.changes.forEach { if (it.positionChanged()) it.consume() }
                        }
                    } while (e.changes.any { it.pressed })
                }
            }
            .graphicsLayer { scaleX = scale; scaleY = scale; translationX = at.x; translationY = at.y },
    ) { content() }
}

@Composable
private fun Film(path: String, loop: Boolean, bars: Boolean, tap: () -> Unit) {
    val context = LocalContext.current
    val view = remember(path) { VideoView(context) }
    var playing by remember { mutableStateOf(true) }
    var place by remember { mutableFloatStateOf(0f) }
    var long by remember { mutableStateOf(0) }
    DisposableEffect(path) {
        Player.stop()
        view.setOnPreparedListener { it.isLooping = loop; long = it.duration; view.start() }
        view.setOnCompletionListener { playing = false; place = 1f }
        view.setVideoPath(path)
        onDispose { view.stopPlayback() }
    }
    LaunchedEffect(playing) { while (playing) { if (long > 0) place = view.currentPosition.toFloat() / long; delay(100) } }
    Box(Modifier.fillMaxSize().pointerInput(Unit) { detectTapGestures { tap() } }, Alignment.Center) {
        AndroidView({ view })
        if (bars && !loop) Row(
            Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(16.dp).fillMaxWidth().clip(CircleShape).background(Color(0xB3202527)).padding(6.dp),
            Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
        ) {
            Box(Modifier.size(48.dp).clip(CircleShape).clickable { if (playing) view.pause() else view.start(); playing = !playing }, Alignment.Center) {
                Icon(if (playing) R.drawable.ic_pause_fill else R.drawable.ic_play_fill, if (playing) "Pause" else "Play", Color.White)
            }
            Canvas(
                Modifier.weight(1f).height(40.dp).semantics { contentDescription = "Position" }.pointerInput(long) {
                    detectTapGestures { place = it.x / size.width; view.seekTo((place * long).toInt()) }
                },
            ) {
                val h = 5.dp.toPx()
                val y = (size.height - h) / 2
                drawRoundRect(Color(0x59FFFFFF), Offset(0f, y), Size(size.width, h), CornerRadius(h))
                drawRoundRect(Color.White, Offset(0f, y), Size(size.width * place, h), CornerRadius(h))
            }
            Txt("${length((long * place / 1000).toUInt())} / ${length((long / 1000).toUInt())}", Modifier.padding(end = 14.dp), 13, color = Color.White)
        }
    }
}

private fun save(context: Context, file: File, photo: Boolean): Boolean = runCatching {
    val name = "TeleLink-${System.currentTimeMillis()}.${file.extension.ifBlank { if (photo) "jpg" else "mp4" }}"
    val home = if (photo) MediaStore.Images.Media.EXTERNAL_CONTENT_URI else MediaStore.Video.Media.EXTERNAL_CONTENT_URI
    val what = ContentValues().apply {
        put(MediaStore.MediaColumns.DISPLAY_NAME, name)
        put(MediaStore.MediaColumns.MIME_TYPE, if (photo) "image/jpeg" else "video/mp4")
        if (Build.VERSION.SDK_INT >= 29) put(MediaStore.MediaColumns.RELATIVE_PATH, "${if (photo) Environment.DIRECTORY_PICTURES else Environment.DIRECTORY_MOVIES}/TeleLink")
    }
    val uri = context.contentResolver.insert(home, what)!!
    runCatching { context.contentResolver.openOutputStream(uri)!!.use { to -> file.inputStream().use { it.copyTo(to) } } }
        // An empty picture would stay in the gallery otherwise.
        .onFailure { runCatching { context.contentResolver.delete(uri, null, null) } }.getOrThrow()
}.isSuccess

private val tabs = listOf(
    Shared.PHOTOS_AND_VIDEOS to "Media", Shared.FILES to "Files", Shared.VOICE to "Voice", Shared.MUSIC to "Music", Shared.LINKS to "Links", Shared.GIFS to "GIFs",
)

/** Who a chat is with, what can be done with it, and everything that was shared in it. */
@Composable
fun ProfileScreen(store: Store, call: (Talk) -> Unit) {
    val chat = store.open ?: return
    val context = LocalContext.current
    var tab by remember { mutableStateOf(Shared.PHOTOS_AND_VIDEOS) }
    var about by remember { mutableStateOf("") }
    var line by remember { mutableStateOf("") }
    var asking by remember { mutableStateOf<String?>(null) }
    var reporting by remember { mutableStateOf(false) }
    var tagging by remember { mutableStateOf(false) }
    var saving by remember { mutableStateOf(false) }
    var privately by remember { mutableStateOf<String?>(null) }
    var calling by remember { mutableStateOf(false) }
    val scroll = rememberLazyGridState()
    val later = rememberCoroutineScope()
    val export = androidx.activity.compose.rememberLauncherForActivityResult(androidx.activity.result.contract.ActivityResultContracts.CreateDocument("text/plain")) { to ->
        if (to != null) store.exportTo(chat.id, to)
    }
    LaunchedEffect(chat.id) {
        if (chat.userId == 0L) return@LaunchedEffect
        store.ask(org.json.JSONObject().put("@type", "getUserFullInfo").put("user_id", chat.userId)) { about = it.optJSONObject("bio")?.optString("text").orEmpty() }
        store.ask(org.json.JSONObject().put("@type", "getUser").put("user_id", chat.userId)) { u ->
            val name = u.optJSONObject("usernames")?.optString("editable_username").orEmpty()
            val phone = u.optString("phone_number")
            line = listOfNotNull(name.ifBlank { null }?.let { "@$it" }, phone.ifBlank { null }?.let { "+$it" }).joinToString(", ")
        }
    }
    LaunchedEffect(chat.id) { store.lookAt(chat.id) }
    var getting by remember { mutableStateOf(false) }
    LaunchedEffect(chat.id, tab) { store.loadShared(tab) }
    DisposableEffect(Unit) { onDispose { store.closeShared() } }
    val end by remember { derivedStateOf { (scroll.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: 0) >= scroll.layoutInfo.totalItemsCount - 6 } }
    LaunchedEffect(end, store.shared.size) { if (end && store.shared.size >= 60) store.loadShared(tab, true) }
    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val bottom = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    Box(Modifier.fillMaxSize()) {
        Water()
        LazyVerticalGrid(
            GridCells.Fixed(3), Modifier.fillMaxSize(), scroll, PaddingValues(14.dp, top + 10.dp, 14.dp, bottom + 20.dp),
            horizontalArrangement = Arrangement.spacedBy(5.dp), verticalArrangement = Arrangement.spacedBy(5.dp),
        ) {
            val wide: androidx.compose.foundation.lazy.grid.LazyGridItemSpanScope.() -> GridItemSpan = { GridItemSpan(3) }
            item(span = wide) {
                Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(5.dp), Alignment.CenterHorizontally) {
                    Box(Modifier.fillMaxWidth()) {
                        val all = if (store.slides.first == chat.id) store.slides.second else emptyList()
                        if (all.isEmpty()) Box(Modifier.fillMaxWidth().padding(top = 30.dp), Alignment.Center) { Face(chat.id, chat.title, chat.avatar, 128.dp, chat.online, saved = chat.kind == ChatKind.SAVED) }
                        else Slides(store, all, chat.title)
                        Round(R.drawable.ic_caret_left, "Back", Modifier.padding(8.dp)) { store.profile = false }
                    }
                    Row(Modifier.padding(top = 10.dp), Arrangement.spacedBy(7.dp), Alignment.CenterVertically) {
                        Txt(chat.title, Modifier.weight(1f, false), 27, FontWeight.Bold, align = androidx.compose.ui.text.style.TextAlign.Center)
                        Badges(store, chat.verified, chat.premium, chat.status, 24.dp)
                    }
                    if (chat.spam) SpamMark()
                    presence(chat)?.let { Txt(it, color = if (chat.online) look.accent else look.muted) }
                    if (line.isNotBlank()) Txt(line, size = 14, color = look.muted)
                    if (about.isNotBlank()) Txt(about, Modifier.padding(top = 4.dp), align = androidx.compose.ui.text.style.TextAlign.Center)
                    Row(Modifier.fillMaxWidth().padding(top = 14.dp, bottom = 10.dp), Arrangement.spacedBy(8.dp)) {
                        if (chat.kind == ChatKind.PERSON) {
                            Deed(R.drawable.ic_phone_fill, "Call", Modifier.weight(1f)) { calling = true }
                        }
                        Deed(if (chat.muted) R.drawable.ic_bell_fill else R.drawable.ic_bell_slash_fill, if (chat.muted) "Unmute" else "Mute", Modifier.weight(1f)) { store.mute(chat) }
                        Deed(R.drawable.ic_image_fill, "Wallpaper", Modifier.weight(1f)) { store.openPage("wallpaper/${chat.id}") }
                        Deed(R.drawable.ic_trash, if (chat.kind == ChatKind.GROUP || chat.kind == ChatKind.CHANNEL) "Leave" else "Delete", Modifier.weight(1f)) { asking = "remove" }
                        if (chat.userId != 0L) Deed(R.drawable.ic_prohibit, "Block", Modifier.weight(1f)) { asking = "block" }
                    }
                }
            }
            item(span = wide) { Box(Modifier.padding(bottom = 8.dp)) { Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(Modifier.fillMaxWidth().resting().clickable(role = androidx.compose.ui.semantics.Role.Button) { tagging = true }.padding(18.dp, 14.dp), Arrangement.spacedBy(15.dp), Alignment.CenterVertically) {
                    Icon(R.drawable.ic_tag, null, look.text, 22.dp)
                    Txt(if (chat.tags.isEmpty()) "Add tags" else "Tags", Modifier.weight(1f), 16, FontWeight.Medium)
                    TagMarks(chat.tags)
                }
                if (chat.unsaved || chat.spam) Column(Modifier.fillMaxWidth().resting().padding(vertical = 4.dp)) { StrangerRows(store, chat, {}) { saving = true } }
                val how = store.autoDownload(chat.id)
                Column(Modifier.fillMaxWidth().resting().padding(vertical = 4.dp)) {
                    val group = chat.kind == ChatKind.GROUP || chat.kind == ChatKind.CHANNEL
                    if (chat.kind != ChatKind.SAVED) {
                        SheetRow(R.drawable.ic_sliders_horizontal, if (group) "Members, links and rules" else "Name, note and more") { store.card(if (group) "chat/${chat.id}" else "person/${chat.userId}") }
                        SheetRow(R.drawable.ic_bell, "Notifications") { store.card("notify/${chat.id}") }
                    }
                    if (chat.topics) SheetRow(R.drawable.ic_article, "Topics") { store.card("topics/${chat.id}") }
                    SheetRow(R.drawable.ic_archive, if (chat.archived) "Take out of the archive" else "Archive") { store.archive(chat) }
                    SheetRow(if (chat.locked) R.drawable.ic_lock_open else R.drawable.ic_lock, if (chat.locked) "Unlock this chat" else "Lock this chat") { store.lockChat(chat) }
                    if (!chat.protected && chat.secret == null) SheetRow(R.drawable.ic_export, "Save the chat as a text file") { export.launch("${chat.title.filter { it.isLetterOrDigit() || it == ' ' }.trim().ifBlank { "Chat" }}.txt") }
                    SheetRow(R.drawable.ic_download_simple, "Media downloads: " + when (how) { "always" -> "Always"; "never" -> "Never"; else -> "As in the settings" }) { getting = true }
                }
                Privately(store, chat) { privately = it }
                if (chat.secret == null && chat.kind != ChatKind.SAVED) Column(Modifier.fillMaxWidth().resting().padding(vertical = 4.dp)) { SheetRow(R.drawable.ic_flag, "Report", true) { reporting = true } }
            } } }
            item(span = wide) {
                Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(bottom = 6.dp), Arrangement.spacedBy(5.dp)) {
                    tabs.forEach { (what, name) ->
                        val on = what == tab
                        Box(Modifier.clip(CircleShape).background(if (on) look.accent else look.card).clickable { tab = what }.padding(16.dp, 10.dp)) {
                            Txt(name, size = 14, weight = FontWeight.SemiBold, color = if (on) look.onAccent else look.text)
                        }
                    }
                }
            }
            val found = store.shared
            if (tab == Shared.PHOTOS_AND_VIDEOS || tab == Shared.GIFS) items(found, { it.id }) { m ->
                Box(Modifier.aspectRatio(1f).clip(RoundedCornerShape(14.dp)).background(look.card).clickable { store.viewing = m }, Alignment.Center) {
                    Icon(R.drawable.ic_image_fill, null, look.muted, 28.dp)
                    Picture(if (m.body == Body.PHOTO) m.media?.path ?: m.media?.thumb else m.media?.thumb, m.text.ifBlank { if (m.body == Body.PHOTO) "Photo" else "Video" }, Modifier.fillMaxSize(), 360)
                    if (m.spoiler) uncovered(store, m.chatId, m.id).let { if (it < 1f) Veil(m.media?.thumb, it, null, Modifier.fillMaxSize()) }
                    if (m.body == Body.VIDEO) Txt(length(m.seconds), Modifier.align(Alignment.BottomEnd).padding(6.dp).clip(CircleShape).background(Color(0x99000000)).padding(7.dp, 2.dp), 12, color = Color.White)
                }
            } else items(found, { it.id }, { GridItemSpan(3) }) { m ->
                Box(Modifier.fillMaxWidth().resting().clickable(m.link != null) { m.link?.let { openLink(context, it.url) } }.padding(14.dp)) {
                    // The rows are the bubbles' own, so playing, downloading and opening work the same here.
                    val plain = m.copy(outgoing = false)
                    when (tab) {
                        Shared.VOICE -> Voice(plain, store, look.text, look.muted, Modifier)
                        Shared.LINKS -> Column {
                            Txt(m.link?.title?.ifBlank { null } ?: m.text, weight = FontWeight.SemiBold, lines = 2)
                            Txt(m.link?.url ?: m.text, size = 13, color = look.muted, lines = 1)
                        }
                        else -> FileRow(plain, store, look.text, look.muted, Modifier)
                    }
                }
            }
            if (found.isEmpty()) item(span = wide) { Blank(R.drawable.art_media, "Nothing here yet", "What you share in this chat is collected here.") }
        }
        CallChoice(calling, chat, { calling = false }, call)
        Sheet(getting, { getting = false }) {
            val how = store.autoDownload(chat.id)
            SheetTitle("Download media in this chat")
            listOf("" to "As in the settings", "always" to "Always", "never" to "Never").forEach { (v, name) -> SheetRow(null, name, mark = how == v) { store.setAutoDownload(chat.id, v); getting = false } }
        }
        TagSheet(store, chat.takeIf { tagging }) { tagging = false }
        Sheet(saving, { saving = false }) { SaveForm(store, chat) { saving = false } }
        ReportSheet(store, chat.id, if (reporting) emptyList() else null) { reporting = false }
        PrivateSheets(store, chat, privately) { privately = null }
        Sheet(asking != null, { asking = null }) {
            val block = asking == "block"
            SheetTitle(if (block) "Block ${chat.title}?" else if (chat.kind == ChatKind.GROUP || chat.kind == ChatKind.CHANNEL) "Leave ${chat.title}?" else "Delete this chat?")
            Txt(if (block) "They can't write to you or call you any more." else "It is removed from your chat list on every device.", Modifier.padding(horizontal = 6.dp), color = look.muted)
            SheetRow(if (block) R.drawable.ic_prohibit else R.drawable.ic_trash, if (block) "Block" else "Yes", true) {
                asking = null
                if (block) store.ask(org.json.JSONObject("""{"@type":"setMessageSenderBlockList","sender_id":{"@type":"messageSenderUser","user_id":${chat.userId}},"block_list":{"@type":"blockListMain"}}""")) {
                    store.problem = if (it.optString("@type") == "ok") "Blocked. You can undo it in the settings, under Privacy." else it.optString("message", "It did not work.")
                } else { store.remove(chat); store.closeChat() }
            }
            SheetRow(R.drawable.ic_x, "Cancel") { asking = null }
        }
    }
}

@Composable
private fun Deed(icon: Int, text: String, modifier: Modifier, tap: () -> Unit) = Column(
    modifier.resting(RoundedCornerShape(20.dp)).clickable(onClick = tap).padding(vertical = 12.dp), Arrangement.spacedBy(5.dp), Alignment.CenterHorizontally,
) {
    Icon(icon, null, look.accent, 23.dp)
    Txt(text, size = 13, weight = FontWeight.Medium, lines = 1)
}

/** All profile pictures of somebody. They go on by themselves; a tap or a swipe moves them too. */
@Composable
fun Slides(store: Store, all: List<uniffi.telelink_core.Picture>, name: String, moved: (Int) -> Unit = {}) {
    val pager = androidx.compose.foundation.pager.rememberPagerState { all.size }
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    val held by pager.interactionSource.let { it.collectIsDraggedAsState() }
    LaunchedEffect(all.map { it.file }) { store.want(all.take(12).flatMap { listOf(it.thumbFile, it.file) }) }
    LaunchedEffect(pager.currentPage) { moved(pager.currentPage) }
    if (all.size > 1 && LocalMotion.current) LaunchedEffect(pager.settledPage, held) { if (!held) { delay(4500); pager.animateScrollToPage((pager.currentPage + 1) % all.size) } }
    Box(Modifier.fillMaxWidth().aspectRatio(1f).clip(RoundedCornerShape(28.dp)).background(look.muted.copy(alpha = .2f))) {
        androidx.compose.foundation.pager.HorizontalPager(pager, Modifier.fillMaxSize()) { i ->
            Box(Modifier.fillMaxSize().pointerInput(all.size) {
                detectTapGestures { at -> scope.launch { pager.animateScrollToPage((pager.currentPage + if (at.x < size.width / 3) all.size - 1 else 1) % all.size) } }
            }) {
                Picture(all[i].thumb, null, Modifier.fillMaxSize(), 320)
                Picture(all[i].path, "Picture ${i + 1} of ${all.size} of $name", Modifier.fillMaxSize(), 1000)
            }
        }
        if (all.size > 1) Row(Modifier.align(Alignment.BottomCenter).fillMaxWidth().padding(16.dp, 12.dp), Arrangement.spacedBy(4.dp)) {
            all.indices.forEach { Box(Modifier.weight(1f).height(3.dp).clip(CircleShape).background(Color.White.copy(alpha = if (it == pager.currentPage) .95f else .4f))) }
        }
    }
}
