package app.telelink

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.ColorMatrix
import android.graphics.ColorMatrixColorFilter
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Typeface
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateCentroid
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import java.io.File
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

// Places are parts of the turned picture's width and height, sizes are parts of its longer side.
private class Ink(val color: Color, val width: Float, val points: List<Offset>)
private class Word(val text: String, val color: Color, val size: Float, val at: Offset)

private val WHOLE = Rect(0f, 0f, 1f, 1f)

private data class Change(
    val turns: Int = 0, val flip: Boolean = false, val crop: Rect = WHOLE, val inks: List<Ink> = emptyList(), val words: List<Word> = emptyList(),
    val light: Float = 0f, val contrast: Float = 0f, val colour: Float = 0f, val warmth: Float = 0f,
) {
    private fun moved(crop: Rect, to: (Offset) -> Offset) = copy(
        crop = crop, inks = inks.map { Ink(it.color, it.width, it.points.map(to)) }, words = words.map { Word(it.text, it.color, it.size, to(it.at)) },
    )

    /** A quarter to the right, with everything that was drawn. */
    fun turned() = moved(Rect(1 - crop.bottom, crop.left, 1 - crop.top, crop.right)) { Offset(1 - it.y, it.x) }.copy(turns = (turns + 1) % 4)
    /** The picture is flipped before it is turned, so a flip afterwards turns it the other way. */
    fun flipped() = moved(Rect(1 - crop.right, crop.top, 1 - crop.left, crop.bottom)) { Offset(1 - it.x, it.y) }.copy(turns = (4 - turns) % 4, flip = !flip)

    fun filter(): ColorMatrixColorFilter? {
        if (light == 0f && contrast == 0f && colour == 0f && warmth == 0f) return null
        val m = ColorMatrix().apply { setSaturation(1 + colour) }
        val c = 1 + contrast * .6f
        val t = (1 - c) * 127.5f + light * 80
        m.postConcat(ColorMatrix(floatArrayOf(c, 0f, 0f, 0f, t + warmth * 30, 0f, c, 0f, 0f, t, 0f, 0f, c, 0f, t - warmth * 30, 0f, 0f, 0f, 1f, 0f)))
        return ColorMatrixColorFilter(m)
    }
}

private fun straight(raw: Bitmap, c: Change): Bitmap {
    if (c.turns == 0 && !c.flip) return raw
    return Bitmap.createBitmap(raw, 0, 0, raw.width, raw.height, Matrix().apply { if (c.flip) postScale(-1f, 1f); postRotate(90f * c.turns) }, true)
}

/** The whole picture with its changes, `w` by `h` large. The screen and the file are drawn by the same code. */
private fun paint(on: Canvas, picture: Bitmap, c: Change, w: Float, h: Float) {
    on.drawBitmap(picture, null, RectF(0f, 0f, w, h), Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG).apply { colorFilter = c.filter() })
    val long = max(w, h)
    val pen = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeCap = Paint.Cap.ROUND; strokeJoin = Paint.Join.ROUND }
    c.inks.forEach { ink ->
        pen.color = ink.color.toArgb()
        pen.strokeWidth = ink.width * long
        val path = android.graphics.Path()
        ink.points.forEachIndexed { i, p ->
            if (i == 0) { path.moveTo(p.x * w, p.y * h); path.lineTo(p.x * w + .1f, p.y * h) }
            else { val b = ink.points[i - 1]; path.quadTo(b.x * w, b.y * h, (b.x + p.x) / 2 * w, (b.y + p.y) / 2 * h) }
        }
        on.drawPath(path, pen)
    }
    c.words.forEach { word ->
        val text = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = word.color.toArgb(); textSize = word.size * long; textAlign = Paint.Align.CENTER; typeface = Typeface.create("sans-serif", Typeface.BOLD)
            setShadowLayer(textSize * .08f, 0f, textSize * .03f, 0x73000000)
        }
        val lines = word.text.split('\n')
        lines.forEachIndexed { i, l -> on.drawText(l, word.at.x * w, word.at.y * h + (i - (lines.size - 1) / 2f) * text.textSize * 1.2f + text.textSize * .35f, text) }
    }
}

private enum class Tool(val icon: Int, val label: String) {
    CROP(R.drawable.ic_crop, "Crop"), DRAW(R.drawable.ic_paint_brush, "Draw"), TEXT(R.drawable.ic_text_t, "Text"), ADJUST(R.drawable.ic_sliders_horizontal, "Adjust")
}

private val INKS = listOf(0xFFFFFFFF, 0xFF111111, 0xFFFF4D4D, 0xFFFF9F2E, 0xFFFFD93B, 0xFF3DDC84, 0xFF35A7FF, 0xFFB46BFF, 0xFFFF6FB5).map { Color(it) }

/** Cuts, turns, draws on and brightens a picture before it is sent. The original stays as it is. */
@Composable
fun PhotoEditor(file: File, close: () -> Unit, done: (File) -> Unit) = Dialog(close, DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var raw by remember { mutableStateOf<Bitmap?>(null) }
    var now by remember { mutableStateOf(Change()) }
    val before = remember { mutableStateListOf<Change>() }
    var tool by remember { mutableStateOf(Tool.CROP) }
    var ink by remember { mutableStateOf(INKS[2]) }
    var thick by remember { mutableStateOf(.3f) }
    var saving by remember { mutableStateOf(false) }
    LaunchedEffect(file) {
        raw = withContext(Dispatchers.IO) {
            decode(file.path, 2560)?.let { b ->
                val most = max(b.width, b.height)
                if (most <= 2560) b else Bitmap.createScaledBitmap(b, max(1, b.width * 2560 / most), max(1, b.height * 2560 / most), true)
            }
        }
        if (raw == null) close()
    }
    val picture = remember(raw, now.turns, now.flip) { raw?.let { straight(it, now) } }
    fun keep() { before += now; if (before.size > 60) before.removeAt(0) }
    fun change(c: Change) { keep(); now = c }

    Column(Modifier.fillMaxSize().background(Color(0xFF0B0B0C)).safeDrawingPadding().imePadding(), horizontalAlignment = Alignment.CenterHorizontally) {
        Row(Modifier.fillMaxWidth().padding(10.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Knob(R.drawable.ic_x, "Close without changes", tap = close)
            Spacer(Modifier.weight(1f))
            if (before.isNotEmpty()) Knob(R.drawable.ic_arrow_counter_clockwise, "Undo") { now = before.removeAt(before.lastIndex) }
            Pill(if (saving) "One moment" else "Done") {
                val from = picture ?: return@Pill
                if (saving) return@Pill
                if (now == Change()) return@Pill close()
                saving = true
                scope.launch {
                    val made = withContext(Dispatchers.Default) { runCatching { save(context, from, now, file) }.getOrNull() }
                    saving = false
                    if (made != null) done(made) else close()
                }
            }
        }
        if (picture == null) Box(Modifier.weight(1f)) else Board(
            picture, now, tool, ink, .004f + thick * .036f, Modifier.weight(1f).fillMaxWidth().padding(horizontal = 14.dp), ::keep,
        ) { now = it }
        Column(Modifier.fillMaxWidth().padding(vertical = 10.dp), Arrangement.spacedBy(12.dp), Alignment.CenterHorizontally) {
            when (tool) {
                Tool.CROP -> {
                    var shape by remember { mutableStateOf("Free") }
                    Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 14.dp), Arrangement.spacedBy(7.dp), Alignment.CenterVertically) {
                        Knob(R.drawable.ic_arrow_clockwise, "Turn") { change(now.turned()) }
                        Knob(R.drawable.ic_flip_horizontal, "Mirror") { change(now.flipped()) }
                        listOf("Free" to 0f, "Square" to 1f, "4:3" to 4 / 3f, "3:4" to 3 / 4f, "16:9" to 16 / 9f, "9:16" to 9 / 16f).forEach { (name, ratio) ->
                            Chip(name, shape == name) {
                                shape = name
                                val p = picture ?: return@Chip
                                if (ratio == 0f) change(now.copy(crop = WHOLE)) else {
                                    val own = p.width.toFloat() / p.height
                                    val (w, h) = if (own > ratio) ratio / own to 1f else 1f to own / ratio
                                    change(now.copy(crop = Rect((1 - w) / 2, (1 - h) / 2, (1 + w) / 2, (1 + h) / 2)))
                                }
                            }
                        }
                    }
                }
                Tool.DRAW -> { Inks(ink) { ink = it }; Slide("Pen", thick, 0f..1f, {}) { thick = it } }
                Tool.TEXT -> {
                    var text by remember { mutableStateOf("") }
                    Inks(ink) { ink = it; now.words.lastOrNull()?.let { w -> change(now.copy(words = now.words.dropLast(1) + Word(w.text, ink, w.size, w.at))) } }
                    Row(Modifier.padding(horizontal = 14.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                        Field(text, "Write something", Modifier.weight(1f).clip(CircleShape).background(look.solid), lines = 3) { text = it }
                        Pill("Add") {
                            if (text.isNotBlank()) change(now.copy(words = now.words + Word(text.trim(), ink, .07f, now.crop.center)))
                            text = ""
                        }
                    }
                    Txt(if (now.words.isEmpty()) "Then move it with a finger, or make it larger with two." else "Move it with a finger, make it larger with two.", size = 13, color = Color(0xB3FFFFFF))
                }
                Tool.ADJUST -> {
                    Slide("Brightness", now.light, -1f..1f, ::keep) { now = now.copy(light = it) }
                    Slide("Contrast", now.contrast, -1f..1f, ::keep) { now = now.copy(contrast = it) }
                    Slide("Colour", now.colour, -1f..1f, ::keep) { now = now.copy(colour = it) }
                    Slide("Warmth", now.warmth, -1f..1f, ::keep) { now = now.copy(warmth = it) }
                }
            }
            Row(Modifier.clip(CircleShape).background(Color(0x1FFFFFFF)).padding(5.dp)) {
                Tool.entries.forEach { one ->
                    val on = one == tool
                    Column(
                        Modifier.clip(CircleShape).background(if (on) look.accent else Color.Transparent).clickable(role = Role.Tab) { tool = one }.padding(17.dp, 7.dp),
                        Arrangement.spacedBy(2.dp), Alignment.CenterHorizontally,
                    ) {
                        val tint = if (on) look.onAccent else Color.White
                        Icon(one.icon, null, tint, 22.dp)
                        Txt(one.label, size = 12, weight = FontWeight.SemiBold, color = tint)
                    }
                }
            }
        }
    }
}

@Composable
private fun Knob(icon: Int, label: String, tap: () -> Unit) = Box(
    Modifier.size(46.dp).clip(CircleShape).background(Color(0x26FFFFFF)).clickable(role = Role.Button, onClick = tap).semantics { contentDescription = label }, Alignment.Center,
) { Icon(icon, null, Color.White, 22.dp) }

@Composable
private fun Inks(on: Color, take: (Color) -> Unit) = Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 14.dp), Arrangement.spacedBy(4.dp)) {
    INKS.forEachIndexed { i, c ->
        Box(Modifier.size(38.dp).clip(CircleShape).clickable(role = Role.RadioButton) { take(c) }.semantics { contentDescription = "Colour ${i + 1}" }, Alignment.Center) {
            Box(Modifier.size(if (c == on) 32.dp else 24.dp).clip(CircleShape).background(c).border(if (c == on) 3.dp else 1.dp, Color(0xCCFFFFFF), CircleShape))
        }
    }
}

@Composable
private fun Slide(name: String, value: Float, range: ClosedFloatingPointRange<Float>, begin: () -> Unit, set: (Float) -> Unit) = Row(
    Modifier.fillMaxWidth().padding(horizontal = 20.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
) {
    val (first, change) = rememberUpdatedState(begin) to rememberUpdatedState(set)
    val span = range.endInclusive - range.start
    val accent = look.accent
    Txt(name, Modifier.width(86.dp), 14, FontWeight.Medium, Color.White, 1)
    Canvas(
        Modifier.weight(1f).height(34.dp).semantics { contentDescription = name; progressBarRangeInfo = ProgressBarRangeInfo(value, range); setProgress { begin(); set(it.coerceIn(range)); true } }
            .pointerInput(range) { detectTapGestures { first.value(); change.value(range.start + (it.x / size.width).coerceIn(0f, 1f) * span) } }
            .pointerInput(range) {
                detectHorizontalDragGestures({ first.value() }) { c, _ ->
                    c.consume()
                    val v = range.start + (c.position.x / size.width).coerceIn(0f, 1f) * span
                    // The middle holds on a little, so nothing is easy to find again.
                    change.value(if (range.start < 0 && abs(v) < .05f) 0f else v)
                }
            },
    ) {
        val y = size.height / 2
        val x = (value - range.start) / span * size.width
        val from = if (range.start < 0) size.width / 2 else 0f
        drawLine(Color(0x40FFFFFF), Offset(0f, y), Offset(size.width, y), 4.dp.toPx(), androidx.compose.ui.graphics.StrokeCap.Round)
        drawLine(accent, Offset(from, y), Offset(x, y), 4.dp.toPx(), androidx.compose.ui.graphics.StrokeCap.Round)
        drawCircle(Color.White, 9.dp.toPx(), Offset(x.coerceIn(9.dp.toPx(), size.width - 9.dp.toPx()), y))
    }
}

/** The picture itself, and what fingers do on it. */
@Composable
private fun Board(picture: Bitmap, now: Change, tool: Tool, ink: Color, thick: Float, modifier: Modifier, keep: () -> Unit, set: (Change) -> Unit) {
    val state = rememberUpdatedState(now)
    val put = rememberUpdatedState(set)
    // While cutting, the whole picture is there, otherwise only what stays of it.
    val part = if (tool == Tool.CROP) WHOLE else now.crop
    /** Where the whole picture would lie on a board of this size. */
    fun place(area: Size): Rect {
        val (w, h) = picture.width * part.width to picture.height * part.height
        val scale = min(area.width / w, area.height / h)
        val left = (area.width - w * scale) / 2 - part.left * picture.width * scale
        val top = (area.height - h * scale) / 2 - part.top * picture.height * scale
        return Rect(left, top, left + picture.width * scale, top + picture.height * scale)
    }
    Canvas(modifier.semantics { contentDescription = "The picture" }.pointerInput(tool, picture, ink, thick) {
        val edge = 30.dp.toPx()
        awaitEachGesture {
            val down = awaitFirstDown()
            val area = Size(size.width.toFloat(), size.height.toFloat())
            val at = place(area)
            fun spot(p: Offset) = Offset((p.x - at.left) / at.width, (p.y - at.top) / at.height)
            val begin = state.value
            val from = spot(down.position)
            when (tool) {
                Tool.ADJUST -> {}
                Tool.DRAW -> {
                    keep()
                    val points = mutableListOf(from)
                    while (true) {
                        put.value(begin.copy(inks = begin.inks + Ink(ink, thick * max(part.width, part.height), points.toList())))
                        val e = awaitPointerEvent()
                        val c = e.changes.firstOrNull { it.id == down.id } ?: break
                        if (!c.pressed) break
                        c.consume()
                        c.historical.forEach { points += spot(it.position) }
                        points += spot(c.position)
                    }
                }
                Tool.TEXT -> {
                    val i = begin.words.indices.minByOrNull { (begin.words[it].at - from).getDistanceSquared() } ?: return@awaitEachGesture
                    keep()
                    var word = begin.words[i]
                    while (true) {
                        val e = awaitPointerEvent()
                        if (e.changes.none { it.pressed }) break
                        val pan = e.calculatePan()
                        val zoom = e.calculateZoom()
                        if (e.calculateCentroid() != Offset.Unspecified) {
                            val to = Offset((word.at.x + pan.x / at.width).coerceIn(0f, 1f), (word.at.y + pan.y / at.height).coerceIn(0f, 1f))
                            word = Word(word.text, word.color, (word.size * zoom).coerceIn(.02f, .5f), to)
                            put.value(begin.copy(words = begin.words.toMutableList().also { it[i] = word }))
                        }
                        e.changes.forEach { it.consume() }
                    }
                }
                Tool.CROP -> {
                    val r = begin.crop
                    val near = Offset(edge / at.width, edge / at.height)
                    val (l, t) = (abs(from.x - r.left) < near.x) to (abs(from.y - r.top) < near.y)
                    val (rt, b) = (!l && abs(from.x - r.right) < near.x) to (!t && abs(from.y - r.bottom) < near.y)
                    if (!r.inflate(max(near.x, near.y)).contains(from)) return@awaitEachGesture
                    keep()
                    while (true) {
                        val e = awaitPointerEvent()
                        val c = e.changes.firstOrNull { it.id == down.id } ?: break
                        if (!c.pressed) break
                        c.consume()
                        val by = spot(c.position) - from
                        val least = .08f
                        put.value(begin.copy(crop = if (l || t || rt || b) Rect(
                            if (l) (r.left + by.x).coerceIn(0f, r.right - least) else r.left, if (t) (r.top + by.y).coerceIn(0f, r.bottom - least) else r.top,
                            if (rt) (r.right + by.x).coerceIn(r.left + least, 1f) else r.right, if (b) (r.bottom + by.y).coerceIn(r.top + least, 1f) else r.bottom,
                        ) else r.translate(by.x.coerceIn(-r.left, 1 - r.right), by.y.coerceIn(-r.top, 1 - r.bottom))))
                    }
                }
            }
        }
    }) {
        val at = place(size)
        drawContext.canvas.nativeCanvas.apply {
            save()
            clipRect(max(0f, at.left + part.left * at.width), max(0f, at.top + part.top * at.height), min(size.width, at.left + part.right * at.width), min(size.height, at.top + part.bottom * at.height))
            translate(at.left, at.top)
            paint(this, picture, now, at.width, at.height)
            restore()
        }
        if (tool == Tool.CROP) {
            val r = Rect(at.left + now.crop.left * at.width, at.top + now.crop.top * at.height, at.left + now.crop.right * at.width, at.top + now.crop.bottom * at.height)
            val shade = Color(0x99000000)
            drawRect(shade, at.topLeft, Size(at.width, r.top - at.top))
            drawRect(shade, Offset(at.left, r.bottom), Size(at.width, at.bottom - r.bottom))
            drawRect(shade, Offset(at.left, r.top), Size(r.left - at.left, r.height))
            drawRect(shade, Offset(r.right, r.top), Size(at.right - r.right, r.height))
            drawRect(Color(0xCCFFFFFF), r.topLeft, r.size, style = Stroke(1.dp.toPx()))
            for (i in 1..2) {
                drawLine(Color(0x59FFFFFF), Offset(r.left + r.width * i / 3, r.top), Offset(r.left + r.width * i / 3, r.bottom))
                drawLine(Color(0x59FFFFFF), Offset(r.left, r.top + r.height * i / 3), Offset(r.right, r.top + r.height * i / 3))
            }
            val arm = 20.dp.toPx()
            for ((c, d) in listOf(r.topLeft to Offset(1f, 1f), r.topRight to Offset(-1f, 1f), r.bottomLeft to Offset(1f, -1f), r.bottomRight to Offset(-1f, -1f))) {
                drawLine(Color.White, c, c + Offset(arm * d.x, 0f), 4.dp.toPx(), androidx.compose.ui.graphics.StrokeCap.Round)
                drawLine(Color.White, c, c + Offset(0f, arm * d.y), 4.dp.toPx(), androidx.compose.ui.graphics.StrokeCap.Round)
            }
        }
    }
}

private fun save(context: android.content.Context, picture: Bitmap, c: Change, of: File): File {
    val (w, h) = picture.width.toFloat() to picture.height.toFloat()
    val out = Bitmap.createBitmap(max(1, (w * c.crop.width).toInt()), max(1, (h * c.crop.height).toInt()), Bitmap.Config.ARGB_8888)
    Canvas(out).apply {
        // A JPEG knows no see-through parts.
        drawColor(android.graphics.Color.WHITE)
        translate(-c.crop.left * w, -c.crop.top * h)
        paint(this, picture, c, w, h)
    }
    val folder = File(outbox(context), System.nanoTime().toString()).apply { mkdirs() }
    return File(folder, "${of.nameWithoutExtension}.jpg").also { to -> to.outputStream().use { out.compress(Bitmap.CompressFormat.JPEG, 93, it) } }
}
