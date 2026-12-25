package app.telelink

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapShader
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.PorterDuff
import android.graphics.PorterDuffColorFilter
import android.graphics.PorterDuffXfermode
import android.graphics.Rect
import android.graphics.Shader
import android.util.LruCache
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.ui.graphics.toArgb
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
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
    // The theme's own has to be asked from the theme, which knows whether it is dark.
    val w = store.wallpaper(place)?.let { if (it.id == "theme") store.theme(look.dark)?.wallpaper else it }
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

/** A pattern as wide as asked. Only its transparency matters. */
private fun pattern(from: java.io.InputStream, wide: Int): Bitmap? = runCatching {
    // A picture has no business defining its own words, which can grow without end.
    SVG.setInternalEntitiesEnabled(false)
    val svg = from.use { SVG.getFromInputStream(it) }
    val box = svg.documentViewBox
    val w = if (svg.documentWidth > 0) svg.documentWidth else box?.width() ?: 1440f
    val h = if (svg.documentHeight > 0) svg.documentHeight else box?.height() ?: 2960f
    val scale = wide / w
    Bitmap.createBitmap(wide, (h * scale).toInt().coerceIn(1, 4000), Bitmap.Config.ARGB_8888).also {
        svg.setDocumentWidth(wide.toFloat())
        svg.setDocumentHeight(h * scale)
        svg.renderToCanvas(Canvas(it))
    }
}.getOrNull()

/** Finished backgrounds, so opening a chat only draws one picture. */
private val walls = object : LruCache<String, ImageBitmap>(48 shl 20) {
    override fun sizeOf(key: String, value: ImageBitmap) = value.width * value.height * 4
}

private fun bake(context: Context, w: Wallpaper, l: Palette, wide: Int, tall: Int, small: Boolean): Bitmap {
    val out = Bitmap.createBitmap(wide, tall, Bitmap.Config.ARGB_8888)
    val on = Canvas(out)
    val smooth = Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG)
    val all = Rect(0, 0, wide, tall)
    fun cover(b: Bitmap, paint: Paint) {
        val s = maxOf(wide.toFloat() / b.width, tall.toFloat() / b.height)
        val (bw, bh) = b.width * s to b.height * s
        on.drawBitmap(b, null, android.graphics.RectF((wide - bw) / 2, (tall - bh) / 2, (wide + bw) / 2, (tall + bh) / 2), paint)
    }
    on.drawColor(l.base.toArgb())
    if (w.colors.isNotEmpty()) {
        val fill = Bitmap.createBitmap(60, 100, Bitmap.Config.ARGB_8888).apply { copyPixelsFromBuffer(ByteBuffer.wrap(wallpaperPixels(w.colors, w.angle))) }
        on.drawBitmap(fill, null, all, smooth)
    }
    if (w.pattern) {
        val file = w.path?.let(::File)?.takeIf { it.extension == "svg" && it.length() in 1..(8L shl 20) }
        val sent = file?.let { pattern(it.inputStream(), wide) } ?: w.thumb?.let { decode(it, 900) }
        // TeleLink's own doodles repeat, and are drawn for a tile about as wide as a phone.
        val own = if (sent == null) pattern(context.assets.open("doodles.svg"), (wide * if (small) 1.5f else 1.1f).toInt()) else null
        val strength = (w.intensity * 2.55f).toInt().coerceIn(0, 255)
        fun marks(paint: Paint) {
            if (sent != null) cover(sent, paint)
            else if (own != null) on.drawRect(all, paint.apply { shader = BitmapShader(own, Shader.TileMode.REPEAT, Shader.TileMode.REPEAT) })
        }
        // Telegram's dark themes show the colours only in the lines of the pattern.
        if (w.inverted) {
            on.saveLayer(null, null)
            on.drawColor(if (w.id == "theme") l.base.toArgb() else android.graphics.Color.BLACK)
            marks(Paint(smooth).apply { alpha = strength; xfermode = PorterDuffXfermode(PorterDuff.Mode.DST_OUT) })
            on.restore()
        } else marks(Paint(smooth).apply { alpha = strength / 2; colorFilter = PorterDuffColorFilter(android.graphics.Color.BLACK, PorterDuff.Mode.SRC_IN) })
    } else {
        val path = if (small) w.thumb ?: w.path else w.path ?: w.thumb
        // A tiny copy stretched over the screen is a blur that every phone can do.
        path?.let { decode(it, if (w.blurred && !small) 40 else if (small) 300 else 1920) }?.let { cover(it, smooth) }
    }
    // A bright wallpaper at night is dimmed, as Telegram does.
    if (l.dark && !w.dark && !small && w.id != "theme") on.drawColor(0x80000000.toInt())
    return out
}

@Composable
fun Wall(w: Wallpaper, modifier: Modifier, small: Boolean = false) = BoxWithConstraints(modifier) {
    val context = LocalContext.current
    val l = look
    val wide = minOf(constraints.maxWidth, 1080).coerceAtLeast(1)
    val tall = (constraints.maxHeight.toLong() * wide / constraints.maxWidth.coerceAtLeast(1)).toInt().coerceIn(1, 3000)
    val key = "${w.id}|${w.path}|${w.thumb}|${w.colors}|${w.intensity}|${l.base.value}|${l.dark}|$wide|$tall"
    var shown by remember { mutableStateOf(walls.get(key)) }
    LaunchedEffect(key) {
        shown = walls.get(key) ?: withContext(Dispatchers.Default) { runCatching { bake(context, w, l, wide, tall, small) }.onFailure { android.util.Log.w("TeleLink", "wallpaper", it) }.getOrNull()?.asImageBitmap() }?.also { walls.put(key, it) } ?: shown
    }
    if (small) shown?.let { Image(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) }
    else {
        Box(Modifier.fillMaxSize().background(l.base))
        // One theme melts into the next.
        Crossfade(shown, animationSpec = tween(260)) { p -> p?.let { Image(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) } }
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
    val paper = store.theme(look.dark)?.wallpaper
    val tiles = buildList<Triple<String, String, Wallpaper?>> {
        if (own != null) add(Triple("", own, null))
        // The theme's own, for all chats.
        if (place.isEmpty()) add(Triple("theme", "From the theme", paper))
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
