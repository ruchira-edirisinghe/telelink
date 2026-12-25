package app.telelink

import android.graphics.Paint
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.staggeredgrid.LazyVerticalStaggeredGrid
import androidx.compose.foundation.lazy.staggeredgrid.StaggeredGridCells
import androidx.compose.foundation.lazy.staggeredgrid.items
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.telelink_core.EmojiGroup
import uniffi.telelink_core.Outgoing
import uniffi.telelink_core.Sticker
import uniffi.telelink_core.emojiGroups
import uniffi.telelink_core.findEmoji

/** All emoji this phone can draw, read once. */
private object Every {
    private val pen = Paint()
    var groups by mutableStateOf<List<EmojiGroup>>(emptyList())
    fun can(emoji: String) = pen.hasGlyph(emoji)
    suspend fun read() { if (groups.isEmpty()) groups = withContext(Dispatchers.Default) { emojiGroups().map { g -> g.copy(all = g.all.filter { can(it.text) }) }.filter { it.all.isNotEmpty() } } }
}

/** Stays on the shelf that was used last. */
private var lastShelf = 0
private val signs = listOf("😀", "👋", "🐻", "🍔", "⚽", "🚗", "💡", "❤️", "🏁")

/** Emoji, stickers and GIFs in one place under the message field. */
@Composable
fun Picker(store: Store, type: (String) -> Unit, erase: () -> Unit, send: (Outgoing) -> Unit) {
    var shelf by remember { mutableIntStateOf(lastShelf) }
    LaunchedEffect(shelf) { lastShelf = shelf }
    Column(Modifier.fillMaxWidth().height(340.dp).lifted(RoundedCornerShape(26.dp)).clip(RoundedCornerShape(26.dp)).background(look.solid)) {
        Row(Modifier.fillMaxWidth().padding(8.dp, 8.dp, 8.dp, 4.dp), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
            Row(Modifier.weight(1f).clip(CircleShape).background(look.muted.copy(alpha = .14f)).padding(3.dp)) {
                listOf("Emoji", "Stickers", "GIFs").forEachIndexed { i, name ->
                    val on = i == shelf
                    Box(Modifier.weight(1f).height(36.dp).clip(CircleShape).background(look.accent.copy(alpha = if (on) 1f else 0f)).selectable(on, role = Role.Tab) { shelf = i }, Alignment.Center) {
                        Txt(name, size = 14, weight = FontWeight.SemiBold, color = if (on) look.onAccent else look.text)
                    }
                }
            }
            if (shelf == 0) Box(Modifier.size(44.dp).clip(CircleShape).clickable(role = Role.Button, onClick = erase).semantics { contentDescription = "Delete the last one" }, Alignment.Center) { Icon(R.drawable.ic_backspace, null, look.muted, 22.dp) }
        }
        AnimatedContent(shelf, transitionSpec = { fadeIn() togetherWith fadeOut() }) { s ->
            when (s) {
                0 -> EmojiShelf(store, type)
                1 -> StickerShelfView(store) { send(Outgoing.Sticker(it.file, it.width, it.height, it.emoji)) }
                else -> GifShelfView(store) { send(Outgoing.Gif(it.file, it.width, it.height, it.seconds)) }
            }
        }
    }
}

@Composable
private fun Look(words: String, hint: String, change: (String) -> Unit) =
    Field(words, hint, Modifier.padding(horizontal = 8.dp).fillMaxWidth().clip(CircleShape).background(look.muted.copy(alpha = .12f)), R.drawable.ic_magnifying_glass, change = change)

@Composable
private fun EmojiShelf(store: Store, type: (String) -> Unit) {
    LaunchedEffect(Unit) { Every.read() }
    var words by remember { mutableStateOf("") }
    // Read once, so the row does not move under the finger.
    val recent = remember { store.recentEmoji().filter(Every::can) }
    val found = remember(words) { if (words.isBlank()) emptyList() else findEmoji(words).filter { Every.can(it.text) } }
    val grid = rememberLazyGridState()
    val scope = rememberCoroutineScope()
    val haptic = LocalHapticFeedback.current
    val groups = Every.groups
    val first = if (recent.isEmpty()) 0 else recent.size + 1
    val starts = remember(groups) { groups.runningFold(first) { at, g -> at + g.all.size + 1 }.dropLast(1) }
    val now by remember(starts) { derivedStateOf { starts.indexOfLast { it <= grid.firstVisibleItemIndex } } }
    fun tap(e: String) { haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove); store.usedEmoji(e); type(e) }
    Column(Modifier.fillMaxSize()) {
        Look(words, "Search emoji") { words = it }
        if (words.isBlank()) Row(Modifier.fillMaxWidth().padding(horizontal = 6.dp, vertical = 3.dp)) {
            groups.forEachIndexed { i, g ->
                Box(
                    Modifier.weight(1f).height(36.dp).clip(RoundedCornerShape(12.dp)).background(look.accent.copy(alpha = if (i == now) .18f else 0f))
                        .clickable(role = Role.Tab) { scope.launch { grid.scrollToItem(starts[i]) } }.semantics { contentDescription = g.name }, Alignment.Center,
                ) { Txt(signs.getOrElse(i) { g.all.first().text }, size = 17) }
            }
        }
        LazyVerticalGrid(GridCells.Adaptive(44.dp), Modifier.fillMaxSize(), grid, PaddingValues(8.dp, 2.dp, 8.dp, 10.dp)) {
            @Composable
            fun one(e: String, name: String) = Box(Modifier.aspectRatio(1f).clip(RoundedCornerShape(12.dp)).clickable { tap(e) }.semantics { contentDescription = name }, Alignment.Center) { Txt(e, size = 28, lines = 1) }
            fun title(text: String) = item(span = { GridItemSpan(maxLineSpan) }, contentType = "title") { Txt(text, Modifier.padding(6.dp, 8.dp, 6.dp, 3.dp), 13, FontWeight.SemiBold, look.muted) }
            if (words.isNotBlank()) items(found, contentType = { "emoji" }) { one(it.text, it.name) }
            else {
                if (recent.isNotEmpty()) { title("Recent"); items(recent, contentType = { "emoji" }) { one(it, it) } }
                groups.forEach { g -> title(g.name); items(g.all, contentType = { "emoji" }) { one(it.text, it.name) } }
            }
            if (words.isNotBlank() && found.isEmpty()) title("No emoji for that word")
        }
    }
}

@Composable
private fun Nothing(text: String) = Box(Modifier.fillMaxSize().padding(24.dp), Alignment.Center) { Txt(text, color = look.muted, align = androidx.compose.ui.text.style.TextAlign.Center) }

@Composable
private fun StickerShelfView(store: Store, send: (Sticker) -> Unit) {
    val shelf = store.stickers
    LaunchedEffect(Unit) { store.loadStickers() }
    var set by remember { mutableStateOf(0L) }
    val shown = when (set) {
        0L -> shelf.recent.ifEmpty { shelf.favourites }
        1L -> shelf.favourites
        else -> shelf.sets.find { it.id == set }?.stickers.orEmpty()
    }
    LaunchedEffect(set, shelf.sets.size) {
        if (set == 0L && shelf.recent.isEmpty() && shelf.favourites.isEmpty()) shelf.sets.firstOrNull()?.let { set = it.id }
        if (set > 1L && shown.isEmpty()) store.loadSet(set)
    }
    LaunchedEffect(shown.map { it.file }) { store.want(shown.take(60).flatMap { listOf(it.thumbFile, it.file) }) }
    Column(Modifier.fillMaxSize()) {
        LazyRow(Modifier.fillMaxWidth(), contentPadding = PaddingValues(8.dp, 4.dp), horizontalArrangement = Arrangement.spacedBy(5.dp)) {
            @Composable
            fun tab(id: Long, name: String) {
                val on = set == id
                Box(Modifier.clip(CircleShape).background(look.accent.copy(alpha = if (on) .2f else 0f)).clickable { set = id }.padding(13.dp, 8.dp)) {
                    Txt(name, size = 14, weight = FontWeight.SemiBold, color = if (on) look.accent else look.muted, lines = 1)
                }
            }
            if (shelf.recent.isNotEmpty() || shelf.sets.isEmpty()) item { tab(0, "Recent") }
            if (shelf.favourites.isNotEmpty()) item { tab(1, "Favourites") }
            items(shelf.sets, { it.id }) { tab(it.id, it.title) }
        }
        if (shown.isEmpty()) return@Column Nothing(if (store.demo) "Your own stickers show up here after you log in." else if (shelf.sets.isEmpty()) "No stickers on this account yet." else "Getting your stickers")
        LazyVerticalGrid(GridCells.Adaptive(72.dp), Modifier.fillMaxSize(), contentPadding = PaddingValues(8.dp)) {
            items(shown, { it.file }) { s ->
                Box(Modifier.aspectRatio(1f).clip(RoundedCornerShape(14.dp)).clickable { send(s) }.padding(5.dp)) {
                    // Still pictures while choosing; fifty moving ones at once would only heat the phone.
                    if (s.thumb != null || s.format == "webp") Picture(s.thumb ?: s.path, "${s.emoji} Sticker", Modifier.fillMaxSize(), 160, ContentScale.Fit)
                    else StickerView(s.path, s.thumb, s.format, "${s.emoji} Sticker", Modifier.fillMaxSize(), 160)
                }
            }
        }
    }
}

@Composable
private fun GifShelfView(store: Store, send: (uniffi.telelink_core.Gif) -> Unit) {
    var words by remember { mutableStateOf("") }
    val shelf = store.gifs
    val haptic = LocalHapticFeedback.current
    LaunchedEffect(Unit) { store.loadGifs() }
    LaunchedEffect(words) { if (words.isNotBlank()) { delay(450); store.findGifs(words.trim()) } }
    val shown = if (words.isBlank()) shelf.saved else shelf.found
    LaunchedEffect(shown.map { it.file }) { store.want(shown.take(60).map { it.thumbFile }) }
    Column(Modifier.fillMaxSize(), Arrangement.spacedBy(5.dp)) {
        Look(words, "Search GIFs") { words = it }
        if (shown.isEmpty()) return@Column Nothing(
            if (store.demo) "GIFs show up here after you log in." else if (words.isNotBlank()) (if (shelf.looking || shelf.words != words.trim()) "Looking" else "Nothing found") else "GIFs you keep show up here. Search for one above.",
        )
        LazyVerticalStaggeredGrid(StaggeredGridCells.Fixed(3), Modifier.fillMaxSize(), contentPadding = PaddingValues(8.dp, 2.dp, 8.dp, 10.dp), verticalItemSpacing = 5.dp, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
            items(shown, { it.file }) { g ->
                val ratio = if (g.width > 0u && g.height > 0u) (g.width.toFloat() / g.height.toFloat()).coerceIn(.6f, 1.9f) else 1.3f
                val kept = shelf.saved.any { it.file == g.file }
                Box(
                    Modifier.fillMaxWidth().aspectRatio(ratio).clip(RoundedCornerShape(12.dp)).background(look.muted.copy(alpha = .16f)).semantics { contentDescription = "GIF" }.combinedClickable(
                        onLongClickLabel = if (kept) "Remove from my GIFs" else "Keep with my GIFs",
                        onLongClick = { haptic.performHapticFeedback(HapticFeedbackType.LongPress); store.keepGif(g.file, !kept); store.problem = if (kept) "Removed from your GIFs." else "Kept with your GIFs." },
                    ) { send(g) },
                ) { Picture(g.thumb, null, Modifier.fillMaxSize(), 260) }
            }
        }
    }
}
