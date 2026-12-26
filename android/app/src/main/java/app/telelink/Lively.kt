package app.telelink

import android.graphics.Bitmap
import android.graphics.Paint
import android.os.SystemClock
import android.util.LruCache
import android.view.Choreographer
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.nio.ByteBuffer
import java.util.concurrent.ConcurrentHashMap
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.sin
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import uniffi.telelink_core.MessageRow
import uniffi.telelink_core.Media
import uniffi.telelink_core.Sticker
import uniffi.telelink_core.film

/** A sticker or emoji, drawn. */
class Reel(val frames: List<ImageBitmap>, val delay: Int) { val wide get() = frames[0].width; val high get() = frames[0].height }

/** The core draws every picture of a film once; after that a phone only has to show them. */
object Films {
    private data class Key(val path: String, val edge: Int, val still: Boolean, val tone: Int)

    private val calm get() = BuildConfig.CALM
    private val room = object : LruCache<Key, Reel>(if (calm) 24 shl 10 else 88 shl 10) {
        override fun sizeOf(key: Key, value: Reel) = (value.frames.size * value.wide * value.high * 4 / 1024).coerceAtLeast(1)
    }
    @OptIn(kotlinx.coroutines.ExperimentalCoroutinesApi::class)
    private val lanes = CoroutineScope(SupervisorJob() + Dispatchers.Default.limitedParallelism(if (BuildConfig.CALM) 2 else 3))
    private val coming = ConcurrentHashMap<Key, Deferred<Reel?>>()

    /** The next size that is large enough, so few sizes are drawn. */
    private fun edge(wide: Int) = listOf(48, 72, 112, 180, 270, 400).let { all -> (all.find { it >= wide } ?: all.last()).coerceAtMost(if (calm) 270 else 400) }
    private fun key(s: Sticker, wide: Int, moving: Boolean) = s.path?.let { Key(it, edge(wide), !moving, s.tone.toInt()) }

    fun here(s: Sticker, wide: Int, moving: Boolean): Reel? = key(s, wide, moving)?.let(room::get)

    suspend fun read(s: Sticker, wide: Int, moving: Boolean): Reel? {
        val key = key(s, wide, moving) ?: return null
        return room.get(key) ?: coming.getOrPut(key) { lanes.async { runCatching { make(key) }.getOrNull()?.also { room.put(key, it) }.also { coming.remove(key) } } }.await()
    }

    private fun make(k: Key): Reel? {
        if (!k.path.endsWith(".tgs") && !k.path.endsWith(".webm")) return decode(k.path, k.edge)?.let { Reel(listOf(it.asImageBitmap()), 1000) }
        val f = film(k.path, k.edge.toUInt(), if (k.still) 1u else if (calm) 20u else 30u, true, k.tone.toUByte()) ?: return null
        val frames = (if (k.still) f.frames.take(1) else f.frames).map {
            Bitmap.createBitmap(f.width.toInt(), f.height.toInt(), Bitmap.Config.ARGB_8888).apply { copyPixelsFromBuffer(ByteBuffer.wrap(it)) }.asImageBitmap()
        }
        return Reel(frames, f.delay.toInt().coerceAtLeast(16))
    }
}

/** One clock for everything that moves by itself. It stands still while nothing does, and while the app is away. */
object Beat : Choreographer.FrameCallback {
    private val now = mutableLongStateOf(SystemClock.uptimeMillis())
    private var users = 0
    private var running = false
    var awake = true
        set(on) { field = on; go() }

    /** To be read while drawing, so only the picture itself is drawn again. */
    val time: Long get() = now.longValue

    private fun go() { if (awake && users > 0 && !running) { running = true; Choreographer.getInstance().postFrameCallback(this) } }

    override fun doFrame(at: Long) {
        running = false
        val t = SystemClock.uptimeMillis()
        if (t - now.longValue >= if (BuildConfig.CALM) 45 else 28) now.longValue = t
        go()
    }

    @Composable
    fun Use(on: Boolean) { if (on) DisposableEffect(Unit) { users++; go(); onDispose { users-- } } }
}

/** What a message carries, as something that can be drawn. */
fun Media.drawn() = path?.takeIf { it.isNotEmpty() }?.let { Sticker(file, it, thumbFile, thumb, width, height, "", it.substringAfterLast('.'), 0, plain, false, tone, set) }

/** Shows a drawn sticker or emoji. With `once` it plays a single time and stays at its end, or with `past` is there already. */
@Composable
fun FilmView(s: Sticker, size: Dp, modifier: Modifier = Modifier, moving: Boolean = true, ink: Color = look.text, once: Boolean = false, past: Boolean = false, over: () -> Unit = {}, before: @Composable () -> Unit = {}) {
    val wide = with(LocalDensity.current) { size.roundToPx() }
    val moves = moving && LocalMotion.current
    var reel by remember(s.path, wide, moves) { mutableStateOf(Films.here(s, wide, moves)) }
    LaunchedEffect(s.path, wide, moves) { if (reel == null) reel = Films.read(s, wide, moves) }
    val r = reel ?: return Box(modifier.size(size), Alignment.Center) { before() }
    val many = r.frames.size > 1
    val since = remember(r) { SystemClock.uptimeMillis() }
    var ended by remember(r) { mutableStateOf(past) }
    Beat.Use(many && !ended)
    if (once && !past) {
        val done by rememberUpdatedState(over)
        LaunchedEffect(r) { kotlinx.coroutines.delay((r.frames.size * r.delay).toLong()); ended = true; done() }
    }
    val tint = if (s.plain) ColorFilter.tint(ink) else null
    Canvas(modifier.size(size)) {
        val at = if (!many) 0 else if (ended) r.frames.lastIndex else ((Beat.time - since).coerceAtLeast(0) / r.delay).toInt().let { if (once) it.coerceAtMost(r.frames.lastIndex) else it % r.frames.size }
        val by = minOf(this.size.width / r.wide, this.size.height / r.high)
        val shown = IntSize((r.wide * by).toInt(), (r.high * by).toInt())
        drawImage(r.frames[at], dstOffset = IntOffset(((this.size.width - shown.width) / 2).toInt(), ((this.size.height - shown.height) / 2).toInt()), dstSize = shown, colorFilter = tint, filterQuality = FilterQuality.Medium)
    }
}

/** An emoji. `key` is the emoji itself or the number of a custom one. Until Telegram's picture is here, the phone's own stands in. */
@Composable
fun Emoji(store: Store, key: String, plain: String, size: Dp, modifier: Modifier = Modifier, moving: Boolean = false, ink: Color = look.text) {
    val art = store.art(key)
    val own: @Composable () -> Unit = {
        val big = with(LocalDensity.current) { (size * .8f).toSp() }
        BasicText(plain, Modifier.wrapContentSize(unbounded = true), TextStyle(color = ink, fontSize = big, fontFamily = type), maxLines = 1)
    }
    val label = modifier.semantics { contentDescription = plain.ifBlank { "Custom emoji" } }
    if (art == null) Box(label.size(size), Alignment.Center) { own() }
    else FilmView(art, size, label, moving && store.pref("autoplay") == "1", ink, before = own)
}

/** Checked by Telegram, a custom emoji, or the star of Premium: what stands behind a name. */
@Composable
fun Badges(store: Store, verified: Boolean, premium: Boolean, status: Long, size: Dp = 15.dp) {
    if (!verified && !premium && status == 0L) return
    val violet = if (look.dark) Color(0xFF9B8CFF) else Color(0xFF6A55E0)
    Row(horizontalArrangement = Arrangement.spacedBy(3.dp), verticalAlignment = Alignment.CenterVertically) {
        if (verified) Icon(R.drawable.ic_seal_check_fill, "Verified", violet, size)
        val star: @Composable () -> Unit = { if (premium) Icon(R.drawable.ic_star_fill, "Premium", if (look.dark) Color(0xFFC79BFF) else Color(0xFF8A4FD8), size) }
        val art = if (status != 0L) store.art(status.toString()) else null
        if (art != null) FilmView(art, size + 3.dp, Modifier.semantics { contentDescription = "Premium" }, store.pref("autoplay") == "1", look.accent, before = star) else star()
    }
}

// Dust over hidden words and pictures

private fun noise(n: Int): Float {
    var v = (n xor 0x5bd1e995) * 0x9E3779B1.toInt()
    v = (v xor (v ushr 15)) * 0x85EBCA77.toInt()
    return ((v xor (v ushr 13)) and 0xffff) / 65536f
}

private val pens = List(8) { Paint().apply { isAntiAlias = true; strokeCap = Paint.Cap.ROUND } }
private val grains = Array(8) { FloatArray(3200) }
private val counts = IntArray(8)

/**
 * Telegram's dust: fine grains that drift, glow and fade. While it is uncovered they fly away from the finger.
 * `thin` is how many square dp there are for each grain.
 */
fun DrawScope.dust(areas: List<Rect>, ink: Color, seconds: Float, thin: Float, from: Offset? = null, away: Float = 0f) {
    val dp = density
    val most = if (BuildConfig.CALM) 350 else 1200
    areas.forEachIndexed { n, area ->
        counts.fill(0)
        val far = from?.let { hypot(maxOf(abs(it.x - area.left), abs(it.x - area.right)), maxOf(abs(it.y - area.top), abs(it.y - area.bottom))).coerceAtLeast(1f) } ?: 1f
        repeat((area.width * area.height / (thin * dp * dp)).toInt().coerceAtMost(most)) { i ->
            fun of(k: Int) = noise(i * 7 + k + n * 7919)
            val u = (seconds / (.9f + 1.1f * of(0)) + of(1)) % 1f
            val turn = of(2) * 2 * PI.toFloat()
            val reach = (3 + 5 * of(3)) * dp
            var x = area.left + of(4) * area.width + cos(turn) * reach * (u - .5f)
            var y = area.top + of(5) * area.height + sin(turn) * reach * (u - .5f) * .7f
            var glow = sin(u * PI.toFloat())
            if (from != null) {
                val dx = x - from.x
                val dy = y - from.y
                val d = hypot(dx, dy).coerceAtLeast(1f)
                // The wave starts at the finger and takes the grains with it.
                val gone = ((away * 1.5f - d / far * .9f) / .6f).coerceIn(0f, 1f)
                x += dx / d * gone * (14 + 26 * of(6)) * dp
                y += dy / d * gone * (8 + 18 * of(6)) * dp - gone * 5 * dp
                glow *= 1f - gone
            }
            if (glow > .1f) {
                val set = (glow * 3.99f).toInt() + if (of(6) > .72f) 4 else 0
                val at = counts[set]
                if (at + 2 <= grains[set].size) { grains[set][at] = x; grains[set][at + 1] = y; counts[set] = at + 2 }
            }
        }
        for (set in 0 until 8) if (counts[set] > 0) drawContext.canvas.nativeCanvas.drawPoints(grains[set], 0, counts[set], pens[set].apply {
            color = ink.copy(alpha = ink.alpha * ((set % 4) + 1) / 4f).toArgb()
            strokeWidth = (if (set > 3) 1.9f else 1.25f) * dp
        })
    }
}

/** Where a part of a laid out text stands, one area for each line. */
fun TextLayoutResult.areas(from: Int, to: Int): List<Rect> {
    val end = to.coerceAtMost(layoutInput.text.length)
    if (from >= end) return emptyList()
    return (getLineForOffset(from)..getLineForOffset(end - 1)).mapNotNull { line ->
        val a = maxOf(from, getLineStart(line))
        val b = minOf(end, getLineEnd(line, true))
        if (a >= b) return@mapNotNull null
        val x = getHorizontalPosition(a, true)
        val high = getLineBottom(line) - getLineTop(line)
        val w = if (b == getLineEnd(line, true)) getLineRight(line) else getHorizontalPosition(b, true)
        Rect(minOf(x, w), getLineTop(line) + high * .14f, maxOf(x, w), getLineBottom(line) - high * .14f)
    }
}

/** How far something hidden is uncovered: 0 when hidden, 1 when nothing covers it any more. */
@Composable
fun uncovered(store: Store, chat: Long, message: Long): Float {
    val on = store.bared.containsKey(chat to message)
    val t = remember(chat, message) { Animatable(if (on) 1f else 0f) }
    LaunchedEffect(on) { if (on) t.animateTo(1f, tween(900, easing = LinearEasing)) else t.snapTo(0f) }
    return t.value
}

private val secret = Regex("▒+")

/** One line with hidden words, which the core marks with "▒". */
@Composable
fun Hushed(text: String, modifier: Modifier = Modifier, size: Int = 15, color: Color = look.text) {
    if ('▒' !in text) return Txt(text, modifier, size, color = color, lines = 1)
    // "0" is about as wide as a letter, and every font has it.
    val parts = remember(text) { secret.findAll(text).map { it.range.first to it.range.last + 1 }.toList() }
    val shown = remember(text) { buildAnnotatedString { append(text.replace('▒', '0')); parts.forEach { (a, b) -> addStyle(SpanStyle(Color.Transparent), a, b) } } }
    var laid by remember { mutableStateOf<TextLayoutResult?>(null) }
    val moving = LocalMotion.current
    Beat.Use(moving)
    val big = size * LocalTextScale.current
    BasicText(shown, modifier.semantics { contentDescription = text.replace(secret, "hidden words") }.drawWithContent {
        drawContent()
        val l = laid ?: return@drawWithContent
        dust(parts.flatMap { (a, b) -> l.areas(a, b) }, color, if (moving) Beat.time % 1_000_000 / 1000f else .4f, 5.5f)
    }, TextStyle(color, big.sp, lineHeight = (big * 1.32f).sp, fontFamily = type), { laid = it }, TextOverflow.Ellipsis, maxLines = 1)
}

/** A hidden picture: its colours without anything to recognise, and dust over them. */
@Composable
fun Veil(picture: String?, away: Float, from: Offset?, modifier: Modifier = Modifier) {
    val moving = LocalMotion.current
    Beat.Use(moving)
    Box(modifier) {
        // A few points, drawn large again.
        Box(Modifier.fillMaxSize().graphicsLayer { alpha = 1f - away }) {
            Canvas(Modifier.fillMaxSize()) { drawRect(Color(0xFF5B6470)) }
            Picture(picture, null, Modifier.fillMaxSize(), 12)
        }
        Canvas(Modifier.fillMaxSize()) { dust(listOf(Rect(Offset.Zero, size)), Color.White, if (moving) Beat.time % 1_000_000 / 1000f else .4f, 26f, from, away) }
    }
}

// Effects

/** What plays around the reaction with this key, laid over its middle. It takes no room and no taps. */
@Composable
fun AtReaction(store: Store, message: Long, key: String) = store.shows.filter { !it.full && it.message == message && it.key == key }.forEach { s ->
    androidx.compose.runtime.key(s.id) {
        Box(Modifier.size(0.dp), Alignment.Center) { FilmView(s.art, 150.dp, Modifier.wrapContentSize(unbounded = true), once = true, over = { store.shows.remove(s) }) }
        Forget(store, s)
    }
}

/** What bursts out of a large emoji or a sticker, `wide` as it is, which stands at the right for own messages. */
@Composable
fun BoxScope.AtMessage(store: Store, m: MessageRow, wide: Dp) = store.shows.filter { !it.full && it.message == m.id && it.key.isEmpty() }.forEach { s ->
    androidx.compose.runtime.key(s.id) {
        // The sizes and places Telegram draws them for.
        val (big, past) = if (s.art.premium) wide * 1.49f to wide * .12f else wide * 3f to wide * .075f
        Box(Modifier.matchParentSize().wrapContentSize(if (m.outgoing) Alignment.CenterEnd else Alignment.CenterStart, unbounded = true)) {
            FilmView(s.art, big, Modifier.offset(x = if (m.outgoing) past else -past).graphicsLayer { scaleX = if (m.outgoing) 1f else -1f }, once = true, over = { store.shows.remove(s) })
        }
        Forget(store, s)
    }
}

/** Effects over the whole screen. */
@Composable
fun OverAll(store: Store) = store.shows.filter { it.full }.forEach { s ->
    androidx.compose.runtime.key(s.id) {
        androidx.compose.foundation.layout.BoxWithConstraints(Modifier.fillMaxSize(), Alignment.Center) {
            FilmView(s.art, maxOf(maxWidth, minOf(maxWidth * 1.35f, maxHeight)), Modifier.wrapContentSize(unbounded = true), once = true, over = { store.shows.remove(s) })
            if (s.key.isNotEmpty()) {
                // The emoji itself comes up in the middle and goes again.
                val t = remember { Animatable(0f) }
                LaunchedEffect(Unit) { t.animateTo(1f, tween(1900, easing = LinearEasing)) }
                Box(Modifier.graphicsLayer { val v = t.value; val grown = over.transform((v * 5).coerceAtMost(1f)) * (1f - ((v - .8f) * 5).coerceIn(0f, 1f)); scaleX = grown; scaleY = grown }) {
                    Emoji(store, s.key, if (s.key.toLongOrNull() == null) s.key else "", 140.dp, moving = true)
                }
            }
        }
        Forget(store, s)
    }
}

/** A file that can't be drawn must not wait for ever. */
@Composable
private fun Forget(store: Store, s: Show) = LaunchedEffect(Unit) { kotlinx.coroutines.delay(9000); store.shows.remove(s) }
