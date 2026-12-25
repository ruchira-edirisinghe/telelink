package app.telelink

import android.graphics.Bitmap
import android.graphics.Canvas
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import com.caverock.androidsvg.SVG
import java.io.File
import java.nio.ByteBuffer
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.telelink_core.Wallpaper
import uniffi.telelink_core.wallpaperPixels

private val drawn = listOf("water" to "Water", "plain" to "Plain", "glow" to "Glow", "dots" to "Dots", "waves" to "Waves")

/** Behind a chat (its number as `place`) or the first screen ("home"). */
@Composable
fun Behind(store: Store, place: String) {
    val w = store.wallpaper(place)
    when {
        w == null || w.id.isEmpty() -> Water()
        drawn.any { it.first == w.id } -> Water(wallpaper = w.id)
        else -> {
            Wall(w, Modifier.fillMaxSize())
            // Titles stand straight on the first screen's wallpaper, so it is calmed down there.
            if (place == "home") Box(Modifier.fillMaxSize().background(look.base.copy(alpha = .55f)))
        }
    }
}

private fun pattern(path: String): Bitmap? = runCatching {
    // A picture has no business defining its own words, which can grow without end.
    SVG.setInternalEntitiesEnabled(false)
    val svg = File(path).also { check(it.length() <= 8 shl 20) }.inputStream().use { SVG.getFromInputStream(it) }
    val box = svg.documentViewBox
    val w = if (svg.documentWidth > 0) svg.documentWidth else box?.width() ?: 1440f
    val h = if (svg.documentHeight > 0) svg.documentHeight else box?.height() ?: 2960f
    val scale = 900f / w
    Bitmap.createBitmap(900, (h * scale).toInt().coerceIn(1, 3000), Bitmap.Config.ARGB_8888).also {
        svg.setDocumentWidth(900f)
        svg.setDocumentHeight(h * scale)
        svg.renderToCanvas(Canvas(it))
    }
}.getOrNull()

@Composable
fun Wall(w: Wallpaper, modifier: Modifier, small: Boolean = false) {
    val colors = remember(w.colors, w.angle) {
        if (w.colors.isEmpty()) null
        else Bitmap.createBitmap(60, 100, Bitmap.Config.ARGB_8888).apply { copyPixelsFromBuffer(ByteBuffer.wrap(wallpaperPixels(w.colors, w.angle))) }.asImageBitmap()
    }
    val path = if (small) w.thumb ?: w.path.takeUnless { w.pattern } else w.path ?: w.thumb
    // A tiny copy stretched over the screen is a blur that every phone can do.
    val edge = if (w.blurred) 40 else if (small) 300 else 1920
    var picture by remember(path) { mutableStateOf<ImageBitmap?>(null) }
    LaunchedEffect(path) {
        if (path != null) picture = withContext(Dispatchers.IO) { (if (path.endsWith(".svg")) pattern(path) else decode(path, edge))?.asImageBitmap() }
    }
    Box(modifier.background(if (w.pattern && w.inverted) Color.Black else look.base)) {
        val strength = w.intensity / 100f
        if (colors != null) {
            val mask = picture.takeIf { w.pattern && w.inverted }
            if (!(w.pattern && w.inverted) || mask != null) Box(
                Modifier.fillMaxSize().graphicsLayer { if (mask != null) { compositingStrategy = CompositingStrategy.Offscreen; alpha = strength } }.drawWithContent {
                    drawImage(colors, dstSize = IntSize(size.width.toInt() + 1, size.height.toInt() + 1), filterQuality = FilterQuality.High)
                    if (mask != null) {
                        val s = maxOf(size.width / mask.width, size.height / mask.height)
                        val (mw, mh) = (mask.width * s).toInt() + 1 to (mask.height * s).toInt() + 1
                        drawImage(mask, dstOffset = IntOffset(((size.width - mw) / 2).toInt(), ((size.height - mh) / 2).toInt()), dstSize = IntSize(mw, mh), blendMode = BlendMode.DstIn)
                    }
                },
            )
        }
        val shown = picture
        if (shown != null && !(w.pattern && w.inverted)) Image(
            shown, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop, filterQuality = FilterQuality.High,
            alpha = if (w.pattern) strength * .5f else 1f, colorFilter = if (w.pattern) ColorFilter.tint(Color.Black) else null,
        )
        // A bright wallpaper at night is dimmed, as Telegram does.
        if (look.dark && !w.dark && !small) Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = .5f)))
    }
}

/** The wallpapers to choose from, for all chats (""), the first screen ("home") or one chat. */
@Composable
fun Wallpapers(store: Store, place: String) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val picked = store.pickedWallpaper(place)
    val list = store.wallpapers
    LaunchedEffect(Unit) { store.loadWallpapers() }
    LaunchedEffect(list.map { it.thumbFile }) { store.want(list.map { it.thumbFile }) }
    fun pick(id: String) {
        // Every own picture is copied for one place only, so nothing else uses the old one.
        if (picked != id && picked.startsWith("file:")) File(picked.removePrefix("file:")).delete()
        store.setWallpaper(place, id)
    }
    val photo = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        if (uri != null) scope.launch {
            val saved = withContext(Dispatchers.IO) {
                fetch(context, uri)?.let { from ->
                    val to = File(File(context.filesDir, "own-wallpapers").apply { mkdirs() }, "${System.currentTimeMillis()}.jpg")
                    val fine = decode(from.path, 1920)?.let { b -> to.outputStream().use { b.compress(Bitmap.CompressFormat.JPEG, 90, it) } }
                    from.parentFile?.deleteRecursively()
                    to.takeIf { fine == true }
                }
            }
            if (saved != null) pick("file:${saved.path}") else store.problem = "That picture could not be read."
        }
    }
    val own = when (place) { "" -> null; "home" -> "Theme colours"; else -> "Same as other chats" }
    val tiles = buildList<Triple<String, String, Wallpaper?>> {
        if (own != null) add(Triple("", own, null))
        add(Triple("photo", "Your photo", null))
        drawn.forEach { (id, name) -> add(Triple(id, name, null)) }
        list.forEachIndexed { i, w -> add(Triple(w.id, "Telegram wallpaper ${i + 1}", w)) }
    }
    val now = if (place.isEmpty()) store.pref("wallpaper") else picked
    Column(verticalArrangement = Arrangement.spacedBy(9.dp)) {
        tiles.chunked(3).forEach { row ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(9.dp)) {
                row.forEach { (id, name, w) ->
                    val on = if (id == "photo") now.startsWith("file:") else now == id
                    Box(
                        Modifier.weight(1f).aspectRatio(.62f).clip(RoundedCornerShape(22.dp)).background(look.card).semantics { contentDescription = name }
                            .clickable(role = Role.RadioButton) { if (id == "photo") photo.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) else pick(id) },
                        Alignment.Center,
                    ) {
                        when {
                            w != null -> Wall(w, Modifier.fillMaxSize(), true)
                            id == "photo" -> {
                                if (on) Picture(now.removePrefix("file:"), null, Modifier.fillMaxSize(), 300)
                                else Icon(R.drawable.ic_image_fill, null, look.accent, 30.dp)
                            }
                            id == "" -> if (place == "home") Water() else store.wallpaper("")?.let { d -> if (drawn.any { it.first == d.id }) Water(wallpaper = d.id) else Wall(d, Modifier.fillMaxSize(), true) }
                            else -> Water(wallpaper = id)
                        }
                        if (w == null) Txt(
                            name, Modifier.align(Alignment.BottomCenter).padding(7.dp).clip(CircleShape).background(look.solid).padding(horizontal = 9.dp, vertical = 5.dp),
                            12, FontWeight.SemiBold, lines = 1,
                        )
                        if (on) Box(Modifier.align(Alignment.TopEnd).padding(8.dp).size(26.dp).clip(CircleShape).background(look.accent), Alignment.Center) { Icon(R.drawable.ic_check_bold, "Chosen", look.onAccent, 15.dp) }
                    }
                }
                repeat(3 - row.size) { Box(Modifier.weight(1f)) }
            }
        }
        if (place.isEmpty()) {
            val others = store.ownWallpapers()
            if (others > 0) Pill("Use this in every chat", Modifier.fillMaxWidth()) { store.sameWallpaper() }
            Txt("To give one chat its own wallpaper, open the chat, tap its name and choose Wallpaper.", Modifier.padding(8.dp), 13, color = look.muted)
        } else if (place != "home") Txt("Only you see it, on this phone.", Modifier.padding(8.dp), 13, color = look.muted)
    }
}
